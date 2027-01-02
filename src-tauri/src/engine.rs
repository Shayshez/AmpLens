//! MIDI engine: finds the Fractal unit, asks it which amp, drive and cab models are
//! loaded, listens to everything it sends, and publishes the result to the window.

use crate::db::{Catalogs, Kind};
use fractal_sysex as fx;
use crate::link::{self, SerialLink};
use midir::{Ignore, MidiInput, MidiOutput, MidiOutputConnection};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

fn default_show() -> Vec<String> {
    ["amp1", "amp2", "drive1", "drive2", "cab1"].iter().map(|s| s.to_string()).collect()
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Ask the unit every `poll_ms`. Off = listen only (never send anything).
    pub poll: bool,
    pub poll_ms: u64,
    /// How often to ask for channel / bypass (status dump).
    pub status_ms: u64,
    /// Part of the MIDI port name to use. Empty = detect FM9 / FM3 / Axe-Fx III.
    pub port_filter: String,
    pub always_on_top: bool,
    /// Show the raw MIDI log in the window.
    pub log: bool,
    /// Cycle through models when no unit is connected, to preview the window.
    pub demo: bool,
    /// Which blocks to show (and ask about): "amp1", "drive2", "cab1", ...
    pub show: Vec<String>,
    /// Show the blocks that are on (in the preset and not bypassed), following preset, scene
    /// and channel changes, instead of the fixed list in `show`.
    pub auto_show: bool,
    /// Cards folded to their header (slot ids).
    pub folded: Vec<String>,
    /// Let AmpLens change the unit: the Load button next to a suggested DynaCab. Off by
    /// default, when AmpLens only reads from the unit.
    pub allow_write: bool,
    /// Ask for the model when a scene / channel change lands on a channel not seen yet.
    /// On the unit this can undo unsaved scene edits unless Scene Revert is on.
    pub read_on_channel: bool,
    /// Ask drives, cabs and NAM blocks for their model after a preset or channel change.
    /// Each question is a short audible gap; off = their cards offer "Read it now".
    pub read_fx_on_preset: bool,
    /// Folders with .nam captures (and their photos), for NAM Player blocks.
    pub nam_folders: Vec<String>,
    /// Order of the block types, in the toggle row and the cards (drag to reorder).
    pub kind_order: Vec<String>,
    /// What each card shows, as "kind.field" ("amp.dynacab", "amp.drive_pairs", ...).
    /// The rest goes under More.
    pub card_items: Vec<String>,
    /// Match the Fractal editor window's height, and sit against its side.
    pub match_editor_height: bool,
    pub dock_to_editor: bool,
    /// Zoom the content with the editor, from the editor's height at its 1:1 size
    /// (`editor_ref_height`, 0 = not calibrated) and AmpLens's width at 100% (`base_width`).
    pub scale_with_editor: bool,
    pub editor_ref_height: f64,
    pub base_width: f64,
    /// When "Keep window on top" is off: stay above other windows while the editor (or AmpLens)
    /// is the app in front, and go behind the app in front otherwise.
    pub with_editor: bool,
    /// Collapse to a thin strip when the mouse leaves; open on hover.
    pub auto_hide: bool,
    /// When collapsed, open for a few seconds on a preset change.
    pub peek_on_preset: bool,
    /// Minimize AmpLens when the editor is minimized, and bring it back with the editor.
    pub minimize_with_editor: bool,
    /// Ask GitHub once at startup whether a newer version is out (the only thing AmpLens
    /// looks up online by itself).
    pub check_updates: bool,
    /// Count beta versions (GitHub pre-releases) as new versions too.
    pub beta_updates: bool,
}

pub fn default_card_items() -> Vec<String> {
    ["amp.original_cab", "amp.dynacab", "amp.factory_cabs", "amp.power_tubes", "amp.preamp_tubes", "amp.drive_pairs"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            poll: true,
            poll_ms: 1000,
            status_ms: 1000,
            port_filter: String::new(),
            always_on_top: true,
            log: false,
            demo: false,
            show: default_show(),
            auto_show: false,
            folded: Vec::new(),
            allow_write: false,
            read_on_channel: true,
            read_fx_on_preset: true,
            nam_folders: Vec::new(),
            kind_order: ["amp", "nam", "drive", "cab"].iter().map(|s| s.to_string()).collect(),
            card_items: default_card_items(),
            match_editor_height: false,
            dock_to_editor: false,
            scale_with_editor: false,
            editor_ref_height: 0.0,
            base_width: 0.0,
            with_editor: false,
            auto_hide: false,
            peek_on_preset: false,
            minimize_with_editor: false,
            check_updates: true,
            beta_updates: false,
        }
    }
}

/// One cab slot inside a Cab block (each Cab block holds two).
#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct CabPart {
    pub model: String,
    pub mic: String,
    pub info: Option<Value>,
    /// Legacy IR mode: the bank as the unit names it ("FACTORY 2") and the number the editor shows.
    pub bank: String,
    pub number: Option<u32>,
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct Slot {
    /// "amp1", "drive2", "cab1" ...
    pub id: String,
    /// "amp" | "drive" | "cab"
    pub kind: String,
    pub block: u16,
    pub label: String,
    /// None until a status dump tells us; false = block not in the preset.
    pub present: Option<bool>,
    pub bypassed: bool,
    pub channel: Option<char>,
    /// Amp / drive model (empty for cabs).
    pub model: String,
    pub index: Option<usize>,
    pub info: Option<Value>,
    /// Cab blocks: "LEGACY" or "DYNA-CAB", and the two cab slots.
    pub mode: String,
    pub parts: Vec<CabPart>,
    /// The channel changed and its model hasn't been read (reading on channel change is off).
    pub stale: bool,
}

#[derive(Clone, Serialize, Default, Debug)]
pub struct AppState {
    pub connected: bool,
    pub demo: bool,
    pub device: Option<String>,
    pub port: Option<String>,
    pub preset: Option<String>,
    pub slots: Vec<Slot>,
    pub message: String,
}

#[derive(Clone, Serialize)]
struct LogLine {
    dir: &'static str,
    hex: String,
    text: String,
}

pub struct Shared {
    /// Set by the window's Refresh button: read the models once.
    pub refresh: AtomicBool,
    pub settings: Mutex<Settings>,
    pub state: Mutex<AppState>,
    pub db: Catalogs,
    /// Models already seen, by preset + block + channel, so returning to a channel
    /// needs no question to the unit.
    pub cache: Mutex<HashMap<String, Slot>>,
    /// The cache changed since it was last saved (it's kept between launches).
    pub cache_dirty: AtomicBool,
    /// .nam files found in the NAM folders, by capture name.
    pub nam: Mutex<crate::nam::NamLib>,
    /// Model name lists learned from the unit itself, by "device|kind" (see resolve_list).
    pub learned: Mutex<HashMap<String, Learned>>,
    /// Where learned lists are saved.
    pub config: Option<PathBuf>,
    /// Parameters to set on the unit (block, param, list entry), sent by the main loop.
    pub outbox: Mutex<Vec<(u16, u16, u32)>>,
    /// What a Load replaced, to put it back (see load_dynacab).
    pub undo_cab: Mutex<Option<UndoCab>>,
}

/// The Cab block's cab and mic before a Load, in the preset it was loaded in.
#[derive(Clone, Debug)]
pub struct UndoCab {
    pub block: u16,
    pub preset: String,
    /// Cab slot 1 and 2: the cab and the mic.
    pub cab: [Option<u32>; 2],
    pub mic: [Option<u32>; 2],
    /// The block was in Legacy IR mode: Undo switches it back (the unit keeps its IRs).
    pub was_legacy: bool,
}

/// A Legacy IR's number as the editor and the wiki count it (from 1). From the value, which
/// is the same in every kind of message (index / 1023); the text isn't: the unit's answer to
/// a question (0x10) counts from 0, its change and block-read messages from 1.
fn ir_number(pd: &fx::ParamDisplay) -> Option<u32> {
    if let Some(v) = pd.value {
        let x = v as f64 * 1023.0;
        if (0.0..=1023.5).contains(&x) && (x - x.round()).abs() < 0.05 {
            return Some(x.round() as u32 + 1);
        }
    }
    pd.text.trim().parse::<u32>().ok().filter(|n| *n >= 1)
}

/// Is a cab slot in use? An empty slot shows no cab (or "NONE"): Load leaves it empty.
fn slot_in_use(part: &CabPart) -> bool {
    let m = part.model.trim();
    !m.is_empty() && !m.eq_ignore_ascii_case("none") && !m.eq_ignore_ascii_case("<empty>")
}

/// A few DynaCab names in the amp list differ from the unit's spelling.
const DYNACAB_ALIASES: [(&str, &str); 4] = [
    ("1x12 Div13 CJ", "1x12 DIV13 CJ11"),
    ("1x15 Vibratoverb", "1x15 VIBROVERB"),
    ("2x12 Super 6G4", "2x10 SUPER 6G4"),
    ("4x12 V30 5153 Stealth", "4x12 5153 STEALTH"),
];

fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase()
}

/// Where a DynaCab is in this unit's list: from what the unit has told us, or the bundled
/// FM9 list when it's really the FM9's list (as in resolve_list).
pub fn dynacab_ordinal(shared: &Shared, name: &str) -> Option<u32> {
    let name = DYNACAB_ALIASES.iter().find(|(a, _)| squash(a) == squash(name)).map(|(_, b)| *b).unwrap_or(name);
    let want = squash(name);
    let device = device_name(shared);
    let map = shared.learned.lock().unwrap();
    let entry = map.get(&format!("{device}|cab"));
    if let Some((i, _)) = entry.and_then(|e| e.names.iter().find(|(_, n)| squash(n) == want)) {
        return Some(*i as u32);
    }
    let count = entry.map(|e| e.count).unwrap_or(0);
    let bundled = &shared.db.cabs.types;
    // Another unit (Axe-Fx III, FM3) or firmware: the bundled FM9 list only when the unit's
    // list is as long and every cab learned from it sits where the bundled list has it.
    let agrees = entry.is_some_and(|e| {
        !e.names.is_empty()
            && count == bundled.len()
            && e.names.iter().all(|(i, n)| bundled.get(*i).is_some_and(|b| squash(b) == squash(n)))
    });
    if (device == "FM9" && (count == 0 || count == bundled.len())) || agrees {
        return bundled.iter().position(|n| squash(n) == want).map(|i| i as u32);
    }
    None
}

/// Load a DynaCab into the first Cab block (it must be in DynaCab mode): into cab slot 1,
/// and into slot 2 too when the preset uses it, so both sides of the cab change. Each slot
/// keeps its own mic (presets often pair two different mics). What was there is kept so
/// Undo can put it back. Only the preset being played changes; nothing is saved.
/// Returns how many slots were loaded.
pub fn load_dynacab(shared: &Shared, name: &str) -> Result<usize, String> {
    if !shared.settings.lock().unwrap().allow_write {
        return Err("Turn on \"Let AmpLens change the Cab block\" in Settings > Unit first.".into());
    }
    let st = shared.state.lock().unwrap().clone();
    if !st.connected {
        return Err("No unit connected.".into());
    }
    let cab = st
        .slots
        .iter()
        .find(|s| s.kind == "cab" && s.present == Some(true))
        .ok_or("This preset has no Cab block.")?;
    if cab.mode.is_empty() {
        return Err(format!("AmpLens hasn't read {} yet. Try again in a moment.", cab.label));
    }
    // A Legacy IR block is switched to DynaCab first. Switching back (Undo) brings its IRs
    // back: the unit keeps them.
    let legacy = cab.mode != "DYNA-CAB";
    let ordinal = dynacab_ordinal(shared, name).ok_or_else(|| {
        format!("AmpLens doesn't know where {name} is in this unit's DynaCab list yet. Click the Cab block in the editor once, then try again.")
    })?;
    let parts: Vec<CabPart> = (0..2).map(|i| cab.parts.get(i).cloned().unwrap_or_default()).collect();
    // Slot 1 always; slot 2 when it holds a cab. From Legacy mode the DynaCab slots aren't
    // known, so both (a slot the preset has muted stays muted).
    let slots: Vec<usize> = if legacy {
        vec![0, 1]
    } else {
        std::iter::once(0).chain(slot_in_use(&parts[1]).then_some(1)).collect()
    };
    let preset = st.preset.clone().unwrap_or_default();
    {
        let mut undo = shared.undo_cab.lock().unwrap();
        // Several Loads in a row: Undo goes back to what was there before the first one.
        let keep = undo.as_ref().is_some_and(|u| u.block == cab.block && u.preset == preset);
        if !keep {
            let mic = |p: &CabPart| shared.db.mics.iter().position(|m| m.eq_ignore_ascii_case(p.mic.trim())).map(|i| i as u32);
            *undo = Some(if legacy {
                UndoCab { block: cab.block, preset: preset.clone(), cab: [None; 2], mic: [None; 2], was_legacy: true }
            } else {
                UndoCab {
                    block: cab.block,
                    preset: preset.clone(),
                    cab: [dynacab_ordinal(shared, &parts[0].model), dynacab_ordinal(shared, &parts[1].model)],
                    mic: [mic(&parts[0]), mic(&parts[1])],
                    was_legacy: false,
                }
            });
        }
    }
    let mut out = shared.outbox.lock().unwrap();
    if legacy {
        out.push((cab.block, fx::PARAM_CAB_MODE, 1)); // DYNA-CAB
    }
    for &i in &slots {
        out.push((cab.block, fx::PARAM_CAB_DYNA[i], ordinal));
    }
    Ok(slots.len())
}

/// Put back the cab and mic a Load replaced.
pub fn undo_dynacab(shared: &Shared) -> Result<(), String> {
    let preset = shared.state.lock().unwrap().preset.clone().unwrap_or_default();
    let undo = shared.undo_cab.lock().unwrap().take().ok_or("Nothing to undo.")?;
    if undo.preset != preset {
        return Err("The preset changed since the Load.".into());
    }
    let mut out = shared.outbox.lock().unwrap();
    for i in 0..2 {
        if let Some(c) = undo.cab[i] {
            out.push((undo.block, fx::PARAM_CAB_DYNA[i], c));
        }
        if let Some(m) = undo.mic[i] {
            out.push((undo.block, fx::PARAM_CAB_MIC[i], m));
        }
    }
    if undo.was_legacy {
        out.push((undo.block, fx::PARAM_CAB_MODE, 0)); // back to LEGACY, with its IRs
    }
    Ok(())
}

/// A model list as the unit itself reports it. The unit sends a list parameter as its
/// position in the list, and the order differs between units and firmware versions, so
/// the bundled FM9 list is only trusted when it's really the FM9's list.
#[derive(Clone, Default, Serialize, Deserialize, Debug)]
pub struct Learned {
    /// Number of entries, worked out from index / value (value = index / (count - 1)).
    pub count: usize,
    pub names: BTreeMap<usize, String>,
    /// The parameter that holds the model type, when it isn't the FM9's (learned, see learn_type_param).
    #[serde(default)]
    pub param: Option<u16>,
    /// The type parameter answered with a value ("1000.0 pF") instead of a model: its number
    /// differs on this unit or firmware, so learn it the next time the editor reads the block.
    #[serde(default)]
    pub bad: bool,
    /// Parameters already found not to hold the type (see mark_type_param_bad).
    #[serde(default)]
    pub tried: Vec<u16>,
    /// The parameter just asked as the next candidate: its answer is accepted as the type.
    #[serde(skip)]
    pub probing: Option<u16>,
    /// While the editor refreshes its Block Definitions: the next index and when it last grew.
    #[serde(skip)]
    pub next: usize,
    #[serde(skip)]
    pub last: Option<Instant>,
}

const LEARNED_FILE: &str = "learned-lists-v2.json";

pub fn load_learned(config: Option<&std::path::Path>) -> HashMap<String, Learned> {
    config
        .and_then(|d| std::fs::read_to_string(d.join(LEARNED_FILE)).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_learned(shared: &Shared, map: &HashMap<String, Learned>) {
    if let Some(d) = &shared.config {
        let _ = std::fs::create_dir_all(d);
        if let Ok(t) = serde_json::to_string(map) {
            let _ = std::fs::write(d.join(LEARNED_FILE), t);
        }
    }
}

fn device_name(shared: &Shared) -> String {
    shared.state.lock().unwrap().device.clone().unwrap_or_default()
}

/// Name for a list parameter (amp, drive or DynaCab type), using what the unit has told
/// us about its own list, and the bundled list only when it matches. Returns the index
/// and the name; an empty name means "not known yet".
fn resolve_list(shared: &Shared, device: &str, kind: &str, pd: &fx::ParamDisplay, bundled: &[String]) -> (Option<usize>, String) {
    let text = pd.text.trim().to_string();
    let mut map = shared.learned.lock().unwrap();
    let entry = map.entry(format!("{device}|{kind}")).or_default();
    let mut changed = false;
    let num = text.parse::<usize>().ok();
    // The list's size, from a numeric reply: value = index / (count - 1).
    if let (Some(i), Some(v)) = (num, pd.value) {
        if i > 0 && v > 0.0 && v <= 1.0 {
            let n = (i as f32 / v).round() as usize + 1;
            if n > i && entry.count != n {
                entry.count = n;
                changed = true;
            }
        }
    }
    let result = if let Some(i) = num {
        if let Some(n) = entry.names.get(&i) {
            (Some(i), n.clone())
        } else if device == "FM9" && (entry.count == 0 || entry.count == bundled.len()) {
            (Some(i), bundled.get(i).cloned().unwrap_or_default())
        } else {
            (Some(i), String::new())
        }
    } else if text.is_empty() {
        (None, String::new())
    } else {
        // A name (from the editor reading the block): remember which index it is.
        let i = match (entry.count, pd.value) {
            (n, Some(v)) if n > 1 => Some((v * (n - 1) as f32).round() as usize),
            _ => None,
        };
        if let Some(i) = i {
            if entry.names.get(&i) != Some(&text) {
                entry.names.insert(i, text.clone());
                changed = true;
            }
        }
        (i, text)
    };
    if changed {
        save_learned(shared, &map);
    }
    result
}

/// Where the type usually is. The FM9 keeps the amp type in parameter 10, the Axe-Fx III
/// (firmware 32 and later, as AxeRecall found) in parameter 0, and the FM3 in parameter 6
/// (found by scanning two testers' FM3s).
fn default_type_param(device: &str, kind: &str) -> u16 {
    match (kind, device) {
        ("drive", _) => fx::PARAM_DRIVE_TYPE,
        // NAM Player capture: parameter 10 on the FM9. On an Axe-Fx III Turbo parameter 10 is
        // Bass (a tester saw "5.00" as the capture name), so try 0 there, as for the amp type.
        ("nam", "Axe-Fx III") => 0,
        ("nam", _) => fx::PARAM_NAM_CAPTURE,
        (_, "Axe-Fx III") => 0,
        (_, "FM3") => 6,
        _ => fx::PARAM_AMP_TYPE,
    }
}

/// Parameters worth trying for the type, in order.
fn type_param_candidates(device: &str, kind: &str) -> Vec<u16> {
    let mut c = vec![default_type_param(device, kind)];
    let more: &[u16] = match kind {
        "amp" => &[fx::PARAM_AMP_TYPE, 0, 6],
        "nam" => &[fx::PARAM_NAM_CAPTURE, 0, 1, 11, 6],
        _ => &[],
    };
    for &p in more {
        if !c.contains(&p) {
            c.push(p);
        }
    }
    c
}

/// Which parameter holds the amp or drive type on this unit (the FM9's unless learned otherwise).
fn type_param(shared: &Shared, device: &str, kind: &str) -> u16 {
    shared
        .learned
        .lock()
        .unwrap()
        .get(&format!("{device}|{kind}"))
        .and_then(|l| l.param)
        .unwrap_or_else(|| default_type_param(device, kind))
}

/// A parameter value with a unit ("1000.0 pF", "-3.5 dB", "50 %"), not a model or a list index.
fn looks_like_value(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() || t.parse::<usize>().is_ok() {
        return false;
    }
    let t = t.strip_prefix(['-', '+']).unwrap_or(t);
    let num_end = t.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(t.len());
    if num_end == 0 || !t[..num_end].chars().any(|c| c.is_ascii_digit()) {
        return false;
    }
    let unit = t[num_end..].trim();
    unit.is_empty()
        || ["pF", "nF", "uF", "\u{b5}F", "dB", "Hz", "kHz", "ms", "s", "%", "k", "K", "M", "V", "ohm", "\u{3a9}"].contains(&unit)
}

/// The type parameter gave a value instead of a model. Remember that, and return the next
/// parameter to try, if any is left; otherwise wait for the editor to read the block
/// (learn_type_param).
fn mark_type_param_bad(shared: &Shared, device: &str, kind: &str, bad_param: u16) -> Option<u16> {
    let mut map = shared.learned.lock().unwrap();
    let entry = map.entry(format!("{device}|{kind}")).or_default();
    entry.bad = true;
    if entry.param == Some(bad_param) {
        entry.param = None;
    }
    if !entry.tried.contains(&bad_param) {
        entry.tried.push(bad_param);
    }
    let next = type_param_candidates(device, kind).into_iter().find(|p| !entry.tried.contains(p));
    entry.probing = next;
    save_learned(shared, &map);
    next
}

/// When the editor reads a block it sends every parameter with its text. After a bad reply,
/// the parameter whose text is a known model name is the type parameter on this unit.
fn learn_type_param(shared: &Shared, device: &str, kind: &str, pd: &fx::ParamDisplay, bundled: &[String]) -> bool {
    let text = pd.text.trim();
    if text.is_empty() || looks_like_value(text) {
        return false;
    }
    let mut map = shared.learned.lock().unwrap();
    let entry = map.entry(format!("{device}|{kind}")).or_default();
    if !entry.bad {
        return false;
    }
    let known = bundled.iter().chain(entry.names.values()).any(|n| n.eq_ignore_ascii_case(text));
    // The answer to a candidate we asked for counts even for a model not in our lists.
    if !known && entry.probing != Some(pd.param) {
        return false;
    }
    entry.param = Some(pd.param);
    entry.bad = false;
    entry.tried.clear();
    entry.probing = None;
    entry.count = 0;
    entry.names.clear(); // a list learned before belonged to another parameter // worked out again from this parameter's replies
    save_learned(shared, &map);
    true
}

/// Name a Legacy-mode IR from its bank and number: factory and legacy banks have names,
/// user banks only a number.
fn legacy_name(db: &crate::db::Catalogs, part: &mut CabPart) {
    let Some(n) = part.number else { return };
    if part.bank.is_empty() {
        return;
    }
    if let Some(info) = db.factory_cab(&part.bank, n) {
        part.model = info.get("name").and_then(|v| v.as_str()).unwrap_or_default().to_string();
        part.info = Some(info);
    } else {
        part.model = format!("{} #{n}", title_case(&part.bank));
        part.info = None;
    }
    part.mic.clear();
}

fn title_case(s: &str) -> String {
    s.split_whitespace()
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The editor refreshing its Block Definitions sends every list, one name per message,
/// in order. Learn the amp, drive and DynaCab lists from the first block of each kind.
fn learn_block_string(shared: &Shared, block: u16, param: u16, text: &str) {
    let device = device_name(shared);
    let kind = if block == fx::AMP_BLOCKS[0] && param == type_param(shared, &device, "amp") {
        "amp"
    } else if block == fx::DRIVE_BLOCKS[0] && param == type_param(shared, &device, "drive") {
        "drive"
    } else if block == fx::CAB_BLOCKS[0] && param == fx::PARAM_CAB_DYNA[0] {
        "cab"
    } else {
        return;
    };
    let mut map = shared.learned.lock().unwrap();
    let entry = map.entry(format!("{device}|{kind}")).or_default();
    // A pause of more than 2 s means a new refresh: start the list over.
    if entry.last.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
        entry.next = 0;
        entry.names.clear();
    }
    entry.names.insert(entry.next, text.trim().to_string());
    entry.next += 1;
    entry.count = entry.count.max(entry.next);
    entry.last = Some(Instant::now());
    save_learned(shared, &map);
}

/// Card info for a NAM capture name: the library entry, if the name is in a NAM folder.
fn nam_info(shared: &Shared, name: &str) -> Option<Value> {
    shared.nam.lock().unwrap().lookup(name).and_then(|e| serde_json::to_value(e).ok())
}

/// After the NAM folders were scanned again: refresh what the NAM cards show.
pub fn refresh_nam_info(app: &AppHandle, shared: &Shared) {
    publish(app, shared, |st| {
        for slot in st.slots.iter_mut().filter(|s| s.kind == "nam" && !s.model.is_empty()) {
            slot.info = nam_info(shared, &slot.model);
        }
    });
}

fn cache_key(preset: &Option<String>, block: u16, channel: Option<char>) -> Option<String> {
    Some(format!("{}|{}|{}", preset.as_ref()?, block, channel?))
}

/// Remember what a slot shows now, for its current preset and channel.
fn remember(shared: &Shared, preset: &Option<String>, slot: &Slot) {
    let has_model = !slot.model.is_empty() || slot.parts.iter().any(|p| !p.model.is_empty());
    if let (true, Some(k)) = (has_model, cache_key(preset, slot.block, slot.channel)) {
        shared.cache.lock().unwrap().insert(k, slot.clone());
        shared.cache_dirty.store(true, Ordering::Relaxed);
    }
}

const CACHE_FILE: &str = "model-cache.json";

/// Models seen in earlier sessions, so presets read before need no question to the unit.
pub fn load_cache(config: Option<&std::path::Path>) -> HashMap<String, Slot> {
    config
        .and_then(|d| std::fs::read_to_string(d.join(CACHE_FILE)).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Save the cache without the database info (looked up again when restored).
fn save_cache(shared: &Shared) {
    let Some(d) = &shared.config else { return };
    let slim: HashMap<String, Slot> = shared
        .cache
        .lock()
        .unwrap()
        .iter()
        .map(|(k, v)| {
            let mut v = v.clone();
            v.info = None;
            v.parts.iter_mut().for_each(|p| p.info = None);
            (k.clone(), v)
        })
        .collect();
    if let Ok(t) = serde_json::to_string(&slim) {
        let _ = std::fs::create_dir_all(d);
        let _ = std::fs::write(d.join(CACHE_FILE), t);
    }
}

/// Copy a cached model into a slot, looking up its info again (the saved cache has none).
fn fill_from_cache(shared: &Shared, slot: &mut Slot, c: &Slot) {
    slot.model = c.model.clone();
    slot.index = c.index;
    slot.mode = c.mode.clone();
    slot.parts = c.parts.clone();
    slot.stale = false;
    slot.info = c.info.clone().or_else(|| match slot.kind.as_str() {
        "nam" if slot.model != "<EMPTY>" => nam_info(shared, &slot.model),
        k => Kind::parse(k).and_then(|kind| shared.db.get(kind).lookup(&slot.model)),
    });
    for p in slot.parts.iter_mut().filter(|p| p.info.is_none() && !p.model.is_empty()) {
        p.info = match p.number {
            Some(n) if !p.bank.is_empty() => shared.db.factory_cab(&p.bank, n),
            _ => shared.db.cabs.lookup(&p.model),
        };
    }
}

/// Fill blocks from the cache when this preset and channel were seen before, so they don't
/// have to be asked again. Returns the blocks that still need reading.
fn restore_from_cache(app: &AppHandle, shared: &Shared, blocks: Vec<u16>) -> Vec<u16> {
    if blocks.is_empty() {
        return blocks;
    }
    let cache = shared.cache.lock().unwrap().clone();
    let mut left = Vec::new();
    publish(app, shared, |st| {
        let preset = st.preset.clone();
        for b in &blocks {
            let Some(slot) = st.slots.iter_mut().find(|s| s.block == *b) else { continue };
            match cache_key(&preset, slot.block, slot.channel).and_then(|k| cache.get(&k)) {
                Some(c) => fill_from_cache(shared, slot, c),
                None => left.push(*b),
            }
        }
    });
    left
}

/// The blocks to show and read: the ones that are on (Auto), or the ones picked.
pub fn shown_ids(settings: &Settings, slots: &[Slot]) -> Vec<String> {
    if settings.auto_show {
        slots.iter().filter(|s| s.present == Some(true) && !s.bypassed).map(|s| s.id.clone()).collect()
    } else {
        settings.show.clone()
    }
}

/// What the main loop should read after a message: everything shown, or some blocks.
#[derive(Default)]
struct Need {
    all: bool,
    blocks: Vec<u16>,
    /// Blocks whose model just arrived without AmpLens asking (FM9-Edit reads it too).
    /// Cab blocks also report CAB_DETAIL + block when their DynaCab cabs arrived.
    heard: Vec<u16>,
    /// Cab blocks in DynaCab mode whose cabs and mics should be read next.
    cab_detail: Vec<u16>,
    /// (block, parameter) to ask next while looking for where this unit keeps the type.
    probe: Vec<(u16, u16)>,
    /// The editor is sending a file to the unit (a NAM capture dropped into the TEMP slot).
    upload: bool,
}

/// SysEx function the unit acknowledges file chunks with while the editor uploads a file.
/// The unit doesn't announce the new capture afterwards, so AmpLens asks once the upload ends.
const FUNC_FILE_ACK: u8 = 0x64;
/// Quiet time after the last chunk before asking the NAM blocks for their capture.
const UPLOAD_SETTLE: Duration = Duration::from_millis(800);

/// Key offset for "this cab's DynaCab cabs and mics" in the deferred and heard maps.
const CAB_DETAIL: u16 = 10_000;

/// How long to wait after a preset or channel change for the editor's own amp reads before
/// asking. Only amps wait: FM9-Edit reads them itself (they're in its top bar). Drives, cabs
/// and NAM are asked right away, so their short gap lands together with the preset change.
const LISTEN_WAIT: Duration = Duration::from_millis(700);
/// A DynaCab's cabs and mics: the editor sends them right after the mode when it reads the block.
const CAB_DETAIL_WAIT: Duration = Duration::from_millis(150);

/// Reads that are due: asked at least their wait ago and not answered by the editor's
/// traffic meanwhile. `lookback` covers models that arrived just before AmpLens noticed
/// the change (it notices a preset change only at its next preset-name check).
fn due_reads(deferred: &mut HashMap<u16, (Instant, Duration)>, heard: &HashMap<u16, Instant>, now: Instant, lookback: Duration) -> Vec<u16> {
    let mut due = Vec::new();
    deferred.retain(|block, (asked, wait)| {
        if now.duration_since(*asked) < *wait {
            return true;
        }
        let since = asked.checked_sub(lookback).unwrap_or(*asked);
        if !heard.get(block).is_some_and(|h| *h >= since) {
            due.push(*block);
        }
        false
    });
    due.sort_unstable();
    due
}

pub fn start(app: AppHandle, shared: Arc<Shared>) {
    thread::spawn(move || run(app, shared));
}

fn kind_of(block: u16) -> Option<Kind> {
    if fx::AMP_BLOCKS.contains(&block) {
        Some(Kind::Amp)
    } else if fx::DRIVE_BLOCKS.contains(&block) {
        Some(Kind::Drive)
    } else if fx::CAB_BLOCKS.contains(&block) {
        Some(Kind::Cab)
    } else {
        None
    }
}

fn slots_for(device: fx::Device) -> Vec<Slot> {
    let mut out = Vec::new();
    for (kind, blocks, title) in [
        (Kind::Amp, device.amp_blocks(), "Amp"),
        (Kind::Drive, device.drive_blocks(), "Drive"),
        (Kind::Cab, device.cab_blocks(), "Cab"),
    ] {
        for (i, b) in blocks.iter().enumerate() {
            out.push(Slot {
                id: format!("{}{}", kind.as_str(), i + 1),
                kind: kind.as_str().into(),
                block: *b,
                label: format!("{title} {}", i + 1),
                parts: if kind == Kind::Cab { vec![CabPart::default(), CabPart::default()] } else { vec![] },
                ..Default::default()
            });
        }
    }
    for (i, b) in device.nam_blocks().iter().enumerate() {
        out.push(Slot {
            id: format!("nam{}", i + 1),
            kind: "nam".into(),
            block: *b,
            label: format!("NAM {}", i + 1),
            ..Default::default()
        });
    }
    out
}

fn publish(app: &AppHandle, shared: &Shared, f: impl FnOnce(&mut AppState)) {
    let snapshot = {
        let mut st = shared.state.lock().unwrap();
        f(&mut st);
        st.clone()
    };
    let _ = app.emit("state", snapshot);
}

fn log(app: &AppHandle, shared: &Shared, dir: &'static str, bytes: &[u8]) {
    // Tempo (0x10) and tuner (0x11) messages arrive constantly; keep them out of the log.
    if fx::is_fractal(bytes) && matches!(bytes[5], 0x10 | 0x11) {
        return;
    }
    if shared.settings.lock().unwrap().log {
        let _ = app.emit("midi-log", LogLine { dir, hex: fx::to_hex(bytes), text: describe(bytes) });
    }
}

fn describe(bytes: &[u8]) -> String {
    match fx::parse(bytes).map(|p| p.message) {
        Some(fx::Message::ParamDisplay(pd)) => format!("block {} param {} = {} / {:?} \"{}\"", pd.block, pd.param, pd.raw, pd.value, pd.text),
        Some(fx::Message::BlockString { block, param, text }) => format!("string for block {block} param {param}: \"{text}\""),
        Some(fx::Message::StatusDump(v)) => format!("status dump, {} blocks", v.len()),
        Some(fx::Message::PatchName { number, name }) => format!("preset {number} \"{name}\""),
        Some(fx::Message::Scene(s)) => format!("scene {}", s + 1),
        Some(fx::Message::Other { func }) => format!("function 0x{func:02X}"),
        None => String::new(),
    }
}

fn port_matches(name: &str, filter: &str) -> bool {
    if filter.trim().is_empty() {
        fx::Device::from_port_name(name).is_some()
    } else {
        name.to_lowercase().contains(&filter.trim().to_lowercase())
    }
}

pub fn list_input_ports() -> Vec<String> {
    MidiInput::new("amplens-list")
        .map(|m| m.ports().iter().filter_map(|p| m.port_name(p).ok()).collect())
        .unwrap_or_default()
}

/// Wait before looking for the unit again. On a Mac, CoreMIDI keeps a program's list of
/// devices up to date through its run loop, and this thread has none of its own, so a
/// unit switched on after AmpLens opened could stay invisible. Running the loop here
/// while waiting lets those updates in.
fn wait_for_devices(d: Duration) {
    #[cfg(target_os = "macos")]
    {
        let end = Instant::now() + d;
        while Instant::now() < end {
            // Returns at once (1 = kCFRunLoopRunFinished) when there's nothing to run.
            if unsafe { cf::CFRunLoopRunInMode(cf::kCFRunLoopDefaultMode, 0.1, 0) } == 1 {
                thread::sleep(Duration::from_millis(100));
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    thread::sleep(d);
}

#[cfg(target_os = "macos")]
mod cf {
    use std::ffi::c_void;
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        pub static kCFRunLoopDefaultMode: *const c_void;
        pub fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, return_after_source_handled: u8) -> i32;
    }
}

fn run(app: AppHandle, shared: Arc<Shared>) {
    let mut demo_i = 0usize;
    loop {
        let settings = shared.settings.lock().unwrap().clone();
        if let Err(msg) = connect_and_serve(&app, &shared, &settings) {
            let demo = settings.demo;
            publish(&app, &shared, |st| {
                st.connected = false;
                st.device = None;
                st.port = None;
                st.preset = None;
                st.demo = demo;
                st.message = msg;
                if demo {
                    demo_fill(st, &shared.db, demo_i);
                } else {
                    st.slots.clear();
                }
            });
            demo_i += 1;
            wait_for_devices(Duration::from_millis(if demo { 3500 } else { 1500 }));
        }
    }
}

fn demo_fill(st: &mut AppState, db: &Catalogs, i: usize) {
    let mut slots = slots_for(fx::Device::FM9);
    for (k, s) in slots.iter_mut().enumerate() {
        s.present = Some(true);
        s.channel = Some((b'A' + ((i + k) % 4) as u8) as char);
        let pick = |list: &Vec<String>, salt: usize| -> String {
            if list.is_empty() { String::new() } else { list[(i * 37 + salt * 101) % list.len()].clone() }
        };
        match Kind::parse(&s.kind) {
            Some(Kind::Amp) => s.model = pick(&db.amps.types, k),
            Some(Kind::Drive) => s.model = pick(&db.drives.types, k),
            Some(Kind::Cab) => {
                s.mode = "DYNA-CAB".into();
                for (j, p) in s.parts.iter_mut().enumerate() {
                    p.model = pick(&db.cabs.types, k * 2 + j);
                    p.mic = db.mics.get((i + j) % db.mics.len().max(1)).cloned().unwrap_or_default();
                    p.info = db.cabs.lookup(&p.model);
                }
            }
            None => {}
        }
        if let Some(kind) = Kind::parse(&s.kind) {
            if kind != Kind::Cab {
                s.info = db.get(kind).lookup(&s.model);
            }
        }
    }
    st.preset = Some("Demo preset".into());
    st.slots = slots;
}

/// Where queries go: a MIDI output, or the FM3's serial port (which also does the reading).
enum Conn {
    Midi(MidiOutputConnection),
    Serial(SerialLink),
}

impl Conn {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        match self {
            Conn::Midi(c) => c.send(bytes).map_err(|e| e.to_string()),
            Conn::Serial(l) => l.send(bytes),
        }
    }
}

const FM3_EDIT_OPEN: &str =
    "FM3 found, but FM3-Edit is open. The FM3 can talk to only one of them at a time: close FM3-Edit to use AmpLens.";

/// Runs while the unit is connected. Returns Err(reason) when it isn't (or goes away),
/// and Ok(()) when settings changed and we should reconnect.
fn connect_and_serve(app: &AppHandle, shared: &Arc<Shared>, settings: &Settings) -> Result<(), String> {
    let mut input = MidiInput::new("AmpLens in").map_err(|e| e.to_string())?;
    input.ignore(Ignore::None);
    let output = MidiOutput::new("AmpLens out").map_err(|e| e.to_string())?;

    let in_port = input
        .ports()
        .into_iter()
        .find(|p| input.port_name(p).map(|n| port_matches(&n, &settings.port_filter)).unwrap_or(false));

    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    let mut _in_conn = None;
    let mut out_conn: Option<Conn>;
    // Set when connected to an FM3 over its serial port.
    let mut serial_port: Option<String> = None;
    let in_name: String;
    let mut device: fx::Device;

    if let Some(in_port) = in_port {
        in_name = input.port_name(&in_port).unwrap_or_default();
        device = fx::Device::from_port_name(&in_name).unwrap_or(fx::Device::FM9);
        let out_port = output
            .ports()
            .into_iter()
            .find(|p| output.port_name(p).map(|n| port_matches(&n, &settings.port_filter)).unwrap_or(false));
        let tx = tx.clone();
        _in_conn = Some(
            input
                .connect(&in_port, "AmpLens in", move |_, msg, _| {
                    let _ = tx.send(msg.to_vec());
                }, ())
                .map_err(|e| format!("Could not open \"{in_name}\": {e}"))?,
        );
        out_conn = out_port.and_then(|p| output.connect(&p, "AmpLens out").ok()).map(Conn::Midi);
    } else {
        // No Fractal MIDI port: maybe an FM3, which connects as a USB serial port.
        let filter = settings.port_filter.trim().to_lowercase();
        let Some(port) = link::find_fm3_port().filter(|_| filter.is_empty() || filter.contains("fm3")) else {
            return Err("Looking for a Fractal unit over USB...".into());
        };
        if link::fm3_edit_running() {
            return Err(FM3_EDIT_OPEN.into());
        }
        out_conn = Some(Conn::Serial(SerialLink::open(&port, tx.clone())?));
        in_name = "FM3 (USB)".into();
        device = fx::Device::FM3;
        serial_port = Some(port);
    }
    drop(tx);

    let can_send = out_conn.is_some();
    publish(app, shared, |st| {
        st.connected = true;
        st.demo = false;
        st.device = Some(device.name().to_string());
        st.port = Some(in_name.clone());
        st.preset = None;
        st.slots = slots_for(device);
        st.message = if can_send { String::new() } else { "Listening only (no output port)".into() };
    });

    let mut last_status = Instant::now() - Duration::from_secs(60);
    let mut last_port_check = Instant::now();
    let mut last_cache_save = Instant::now();
    // Asking a block for its model (0x01/0x10) makes that block glitch for a moment, and
    // when it lands right after a scene change it can undo unsaved scene edits (unless
    // Scene Revert is on). So models are read only on events: connect, preset change, a
    // block being shown, Refresh, and (if enabled) a channel this preset hasn't shown yet.
    // Channels already seen come from the cache; editor changes are heard without asking.
    // The first preset name from the unit counts as a preset change and starts the
    // first read, so nothing is read before the preset is known.
    let mut read_all = false;
    let mut to_read: HashSet<u16> = HashSet::new();
    // Reads caused by the unit (preset or channel changes) wait a moment: with FM9-Edit open
    // the editor asks for the amp model itself, and AmpLens hears the answer without asking,
    // so the block doesn't glitch twice. See due_reads.
    let mut deferred: HashMap<u16, (Instant, Duration)> = HashMap::new();
    let mut heard_at: HashMap<u16, Instant> = HashMap::new();
    let mut pending_all: Option<Instant> = None;
    let mut pending_blocks: Vec<u16> = Vec::new();
    let mut pending_probes: Vec<(u16, u16)> = Vec::new();
    let mut last_upload: Option<Instant> = None;
    let mut shown: Vec<String> = shown_ids(&settings, &shared.state.lock().unwrap().slots);

    loop {
        // 1. Handle what the unit sent, for at most ~50 ms. With FM9-Edit open the unit
        //    sends an almost continuous stream, so never wait for it to go quiet.
        let budget = Instant::now() + Duration::from_millis(50);
        while let Some(left) = budget.checked_duration_since(Instant::now()) {
            let Ok(msg) = rx.recv_timeout(left.min(Duration::from_millis(10))) else { break };
            if msg.first() != Some(&0xF0) {
                continue;
            }
            log(app, shared, "in", &msg);
            if let Some(p) = fx::parse(&msg) {
                if p.device != device {
                    device = p.device;
                    let d = device;
                    publish(app, shared, |st| {
                        st.device = Some(d.name().into());
                        st.slots = slots_for(d);
                    });
                }
                let need = handle(app, shared, p.message);
                let now = Instant::now();
                for b in need.heard {
                    heard_at.insert(b, now);
                }
                if need.all {
                    pending_all.get_or_insert(now);
                }
                pending_blocks.extend(need.blocks);
                if need.upload {
                    last_upload = Some(now);
                }
                pending_probes.extend(need.probe);
                for b in need.cab_detail {
                    deferred.entry(CAB_DETAIL + b).or_insert((now, CAB_DETAIL_WAIT));
                }
            }
        }

        // 2. Settings changed? Reconnect with the new ones.
        let now_settings = shared.settings.lock().unwrap().clone();
        if now_settings.port_filter != settings.port_filter {
            return Ok(());
        }

        if now_settings.poll {
            if let Some(conn) = out_conn.as_mut() {
                let mut queries = Vec::new();
                // 3a. Channel / bypass / which blocks are in the preset.
                if last_status.elapsed() >= Duration::from_millis(now_settings.status_ms.max(250)) {
                    last_status = Instant::now();
                    queries.push(fx::query_status_dump(device));
                    queries.push(fx::query_patch_name(device));
                }
                // Models: only on events (see above), never on a timer.
                let slots = shared.state.lock().unwrap().slots.clone();
                let show_now = shown_ids(&now_settings, &slots);
                let newly: Vec<String> = show_now.iter().filter(|id| !shown.contains(id)).cloned().collect();
                shown = show_now.clone();
                if shared.refresh.swap(false, Ordering::SeqCst) {
                    read_all = true;
                }
                // A block picked by hand is read right away. One that Auto shows because a
                // scene or channel turned it on goes the usual way: from memory if seen before.
                for s in slots.iter().filter(|s| newly.contains(&s.id)) {
                    if now_settings.auto_show {
                        pending_blocks.push(s.block);
                    } else {
                        to_read.insert(s.block);
                    }
                }
                if read_all {
                    read_all = false;
                    to_read.extend(slots.iter().map(|s| s.block));
                }
                // Amps wait for the editor's own reads; everything else is read right away.
                let mut immediate: Vec<u16> = Vec::new();
                let mut changed: Vec<(u16, Instant)> = Vec::new();
                if let Some(t) = pending_all.take() {
                    changed.extend(slots.iter().map(|s| (s.block, t)));
                }
                changed.extend(pending_blocks.drain(..).map(|b| (b, Instant::now())));
                for (b, t) in changed {
                    // Over the FM3's serial port FM3-Edit can't be open, so there's nothing to wait for.
                    if serial_port.is_none() && slots.iter().any(|s| s.block == b && s.kind == "amp") {
                        deferred.entry(b).or_insert((t, LISTEN_WAIT));
                    } else if !immediate.contains(&b) {
                        immediate.push(b);
                    }
                }
                let lookback = Duration::from_millis(now_settings.status_ms.max(250) + 700);
                let (detail, mut due): (Vec<u16>, Vec<u16>) =
                    due_reads(&mut deferred, &heard_at, Instant::now(), lookback).into_iter().partition(|k| *k >= CAB_DETAIL);
                due.extend(immediate.into_iter().filter(|b| !due.contains(b)).collect::<Vec<_>>());
                let left = restore_from_cache(app, shared, due);
                if now_settings.read_fx_on_preset {
                    to_read.extend(left);
                } else {
                    // Drives, cabs and NAM wait for "Read it now" (each question is audible).
                    let fx_kind = |b: &u16| slots.iter().any(|s| s.block == *b && matches!(s.kind.as_str(), "drive" | "cab" | "nam"));
                    let (wait, read): (Vec<u16>, Vec<u16>) = left.into_iter().partition(fx_kind);
                    to_read.extend(read);
                    if !wait.is_empty() {
                        publish(app, shared, |st| {
                            for s in st.slots.iter_mut().filter(|s| wait.contains(&s.block)) {
                                s.stale = true;
                            }
                        });
                    }
                }
                // A capture upload just ended: ask the NAM blocks directly (not from the cache,
                // which still holds the previous capture).
                if last_upload.is_some_and(|t| t.elapsed() >= UPLOAD_SETTLE) {
                    last_upload = None;
                    to_read.extend(slots.iter().filter(|s| s.kind == "nam").map(|s| s.block));
                }
                for (block, param) in pending_probes.drain(..) {
                    queries.push(fx::query_param_display(device, block, param));
                }
                // What's in the cab: DynaCab cabs and mics, or the bank and number of Legacy IRs.
                for k in detail {
                    let block = k - CAB_DETAIL;
                    if slots.iter().any(|s| s.block == block && show_now.contains(&s.id) && s.present != Some(false)) {
                        let legacy = shared.state.lock().unwrap().slots.iter().any(|s| s.block == block && s.mode == "LEGACY");
                        let params: Vec<u16> = if legacy {
                            // Only the banks. Never ask for the IR numbers (params 4/5): the
                            // unit answers with a 0-based number and then keeps that text, so
                            // FM9-Edit's next read of the block shows every IR one lower
                            // (seen in a MIDI capture, Jan 2027). The number arrives anyway
                            // when the editor reads the block or the IR changes.
                            fx::PARAM_CAB_IR_BANK.to_vec()
                        } else {
                            fx::PARAM_CAB_DYNA.iter().chain(fx::PARAM_CAB_MIC.iter()).copied().collect()
                        };
                        for p in params {
                            queries.push(fx::query_param_display(device, block, p));
                        }
                    }
                }
                if !to_read.is_empty() {
                    let dname = device_name(&shared);
                    for s in slots.iter().filter(|s| {
                        to_read.contains(&s.block) && show_now.contains(&s.id) && s.present != Some(false)
                    }) {
                        if s.kind == "nam" {
                            queries.push(fx::query_param_display(device, s.block, type_param(&shared, &dname, "nam")));
                        }
                        match Kind::parse(&s.kind) {
                            Some(Kind::Amp) => queries.push(fx::query_param_display(device, s.block, type_param(&shared, &dname, "amp"))),
                            Some(Kind::Drive) => queries.push(fx::query_param_display(device, s.block, type_param(&shared, &dname, "drive"))),
                            // Only the mode first: asking a cab block several questions is
                            // audible, and a Legacy IR cab has no DynaCab cabs to read.
                            Some(Kind::Cab) => queries.push(fx::query_param_display(device, s.block, fx::PARAM_CAB_MODE)),
                            None => {}
                        }
                    }
                    to_read.clear();
                }
                // Writes (Load / Undo), only with the setting on. Then read the cab and mic
                // back, so the card shows what the unit took.
                let writes: Vec<(u16, u16, u32)> = std::mem::take(&mut *shared.outbox.lock().unwrap());
                if now_settings.allow_write && !writes.is_empty() {
                    let mut blocks: Vec<u16> = Vec::new();
                    for (block, param, ordinal) in &writes {
                        queries.insert(0, fx::set_param_ordinal(device, *block, *param, *ordinal));
                        if !blocks.contains(block) {
                            blocks.push(*block);
                        }
                    }
                    queries[..writes.len()].reverse();
                    for b in blocks {
                        // The mode first: its answer also asks for what's in the cab (DynaCab
                        // cabs and mics, or the Legacy IRs).
                        queries.push(fx::query_param_display(device, b, fx::PARAM_CAB_MODE));
                    }
                }
                for q in queries {
                    log(app, shared, "out", &q);
                    if conn.send(&q).is_err() {
                        return Err("Lost connection to the unit".into());
                    }
                    thread::sleep(Duration::from_millis(25));
                }
            }
        }

        // 4. Keep the model cache for next time (at most every few seconds).
        if last_cache_save.elapsed() > Duration::from_secs(5) && shared.cache_dirty.swap(false, Ordering::Relaxed) {
            last_cache_save = Instant::now();
            save_cache(shared);
        }

        // 5. Is the port still there? For the FM3, also make way for FM3-Edit as soon as it opens.
        if let Some(port) = &serial_port {
            if last_port_check.elapsed() > Duration::from_secs(1) {
                last_port_check = Instant::now();
                if !link::serial_port_present(port) {
                    return Err("Unit disconnected".into());
                }
                if link::fm3_edit_running() {
                    return Err(FM3_EDIT_OPEN.into());
                }
            }
        } else if last_port_check.elapsed() > Duration::from_secs(2) {
            last_port_check = Instant::now();
            if !list_input_ports().iter().any(|n| n == &in_name) {
                return Err("Unit disconnected".into());
            }
        }
    }
}

/// Name for a list parameter's value, using the given list.
fn resolve(pd: &fx::ParamDisplay, list: &[String]) -> (Option<usize>, String) {
    let index = pd.resolve_index(list.len());
    let name = match index.and_then(|i| list.get(i)) {
        Some(n) => n.clone(),
        None if pd.text.parse::<f64>().is_err() => pd.text.clone(),
        None => String::new(),
    };
    (index, name)
}

/// Updates the state from one message and says which models need reading.
fn handle(app: &AppHandle, shared: &Shared, msg: fx::Message) -> Need {
    let mut need = Need::default();
    match msg {
        fx::Message::ParamDisplay(pd) if fx::NAM_BLOCKS.contains(&pd.block) => {
            let device = device_name(shared);
            let wanted = type_param(shared, &device, "nam");
            if pd.param != wanted && !learn_type_param(shared, &device, "nam", &pd, &[]) {
                return need;
            }
            let text = pd.text.trim().to_string();
            if looks_like_value(&text) {
                // A setting (Bass, Level...), not the capture: this unit keeps it in another
                // parameter. Ask the next likely one.
                if let Some(next) = mark_type_param_bad(shared, &device, "nam", pd.param) {
                    need.probe.push((pd.block, next));
                }
                publish(app, shared, |st| {
                    if let Some(slot) = st.slots.iter_mut().find(|s| s.block == pd.block) {
                        slot.model = "Reading the capture name...".into();
                        slot.info = None;
                        slot.stale = false;
                    }
                });
                return need;
            }
            // The display text is the capture name. A bare number would be a slot index.
            let name = if text.is_empty() {
                return need;
            } else if text.parse::<u32>().is_ok() {
                format!("Slot {}", text)
            } else {
                text
            };
            let info = if name == "<EMPTY>" { None } else { nam_info(shared, &name) };
            need.heard.push(pd.block);
            publish(app, shared, |st| {
                if let Some(slot) = st.slots.iter_mut().find(|s| s.block == pd.block) {
                    slot.model = name;
                    slot.info = info;
                    slot.stale = false;
                    remember(shared, &st.preset, slot);
                }
            });
        }
        fx::Message::ParamDisplay(pd) => {
            let Some(kind) = kind_of(pd.block) else { return need };
            let db = &shared.db;
            match kind {
                Kind::Amp | Kind::Drive => {
                    let cat = db.get(kind);
                    let device = device_name(shared);
                    let wanted = type_param(shared, &device, kind.as_str());
                    if pd.param != wanted && !learn_type_param(shared, &device, kind.as_str(), &pd, &cat.types) {
                        return need;
                    }
                    if looks_like_value(&pd.text) {
                        // Not a model: this unit keeps the type in another parameter. Ask the
                        // next likely one right away.
                        if let Some(next) = mark_type_param_bad(shared, &device, kind.as_str(), pd.param) {
                            need.probe.push((pd.block, next));
                        }
                        publish(app, shared, |st| {
                            if let Some(slot) = st.slots.iter_mut().find(|s| s.block == pd.block) {
                                slot.index = None;
                                slot.model = "Type #?".into();
                                slot.info = None;
                                slot.stale = false;
                            }
                        });
                        return need;
                    }
                    let (index, model) = resolve_list(shared, &device, kind.as_str(), &pd, &cat.types);
                    let info = cat.lookup(&model);
                    need.heard.push(pd.block);
                    publish(app, shared, |st| {
                        if let Some(slot) = st.slots.iter_mut().find(|s| s.block == pd.block) {
                            slot.index = index;
                            if !model.is_empty() {
                                slot.model = model;
                                slot.info = info;
                            } else if let Some(i) = index {
                                // The unit's list differs from the bundled one and this entry
                                // hasn't been learned yet (see resolve_list).
                                slot.model = format!("Type #{i}");
                                slot.info = None;
                            } else {
                                slot.model = format!("Unknown model (value {})", pd.raw);
                                slot.info = None;
                            }
                            slot.stale = false;
                            remember(shared, &st.preset, slot);
                        }
                    });
                }
                Kind::Cab => {
                    let modes = ["LEGACY".to_string(), "DYNA-CAB".to_string()];
                    let device = device_name(shared);
                    let dyna = fx::PARAM_CAB_DYNA
                        .contains(&pd.param)
                        .then(|| resolve_list(shared, &device, "cab", &pd, &db.cabs.types));
                    if pd.param == fx::PARAM_CAB_MODE {
                        need.heard.push(pd.block);
                        if !resolve(&pd, &modes).1.is_empty() {
                            need.cab_detail.push(pd.block);
                        }
                    } else if pd.param == fx::PARAM_CAB_DYNA[0] || pd.param == fx::PARAM_CAB_IR_BANK[0] {
                        need.heard.push(CAB_DETAIL + pd.block);
                    }
                    publish(app, shared, |st| {
                        let Some(slot) = st.slots.iter_mut().find(|s| s.block == pd.block) else { return };
                        if slot.parts.len() < 2 {
                            slot.parts = vec![CabPart::default(), CabPart::default()];
                        }
                        if pd.param == fx::PARAM_CAB_MODE {
                            let (_, m) = resolve(&pd, &modes);
                            if !m.is_empty() {
                                // The Legacy bank and number don't apply to DynaCabs.
                                if m == "DYNA-CAB" {
                                    for part in slot.parts.iter_mut() {
                                        part.bank.clear();
                                        part.number = None;
                                    }
                                }
                                slot.mode = m;
                            }
                        } else if let Some(i) = fx::PARAM_CAB_DYNA.iter().position(|p| *p == pd.param) {
                            let (index, name) = dyna.clone().unwrap_or_default();
                            slot.parts[i].bank.clear();
                            slot.parts[i].number = None;
                            if !name.is_empty() {
                                slot.parts[i].info = db.cabs.lookup(&name);
                                slot.parts[i].model = name;
                            } else if let Some(n) = index {
                                slot.parts[i].info = None;
                                slot.parts[i].model = format!("Type #{n}");
                            }
                        } else if let Some(i) = fx::PARAM_CAB_MIC.iter().position(|p| *p == pd.param) {
                            let (_, mic) = resolve(&pd, &db.mics);
                            slot.parts[i].mic = mic;
                        } else if slot.mode == "LEGACY" {
                            let bank_i = fx::PARAM_CAB_IR_BANK.iter().position(|p| *p == pd.param);
                            let num_i = fx::PARAM_CAB_IR_NUM.iter().position(|p| *p == pd.param);
                            if let Some(i) = bank_i {
                                if !pd.text.trim().is_empty() {
                                    slot.parts[i].bank = pd.text.trim().to_string();
                                }
                            } else if let Some(i) = num_i {
                                if let Some(n) = ir_number(&pd) {
                                    slot.parts[i].number = Some(n);
                                }
                            }
                            if let Some(i) = bank_i.or(num_i) {
                                legacy_name(&db, &mut slot.parts[i]);
                            }
                        }
                        slot.stale = false;
                        remember(shared, &st.preset, slot);
                    });
                }
            }
        }
        fx::Message::BlockString { block, param, text } => learn_block_string(shared, block, param, &text),
        fx::Message::StatusDump(list) => {
            // Only publish (and redraw) when something actually changed.
            let read_on_channel = shared.settings.lock().unwrap().read_on_channel;
            let mut st = shared.state.lock().unwrap();
            let preset = st.preset.clone();
            let mut any = false;
            for slot in st.slots.iter_mut() {
                let (present, bypassed, channel) = match list.iter().find(|b| b.block == slot.block) {
                    Some(b) => (Some(true), b.bypassed, Some((b'A' + b.channel) as char)),
                    None => (Some(false), false, None),
                };
                if slot.present == present && slot.bypassed == bypassed && slot.channel == channel {
                    continue;
                }
                let moved = slot.channel != channel || slot.present != present;
                slot.present = present;
                slot.bypassed = bypassed;
                slot.channel = channel;
                any = true;
                if moved && present == Some(true) {
                    // A different channel can hold a different model: use what we saw
                    // there before, or read it (or mark it as not read yet).
                    let cached = cache_key(&preset, slot.block, channel)
                        .and_then(|k| shared.cache.lock().unwrap().get(&k).cloned());
                    if let Some(c) = cached {
                        fill_from_cache(shared, slot, &c);
                    } else if read_on_channel {
                        need.blocks.push(slot.block);
                    } else {
                        slot.stale = true;
                    }
                }
            }
            if any {
                let snapshot = st.clone();
                drop(st);
                let _ = app.emit("state", snapshot);
            }
        }
        fx::Message::PatchName { name, .. } => {
            let same = shared.state.lock().unwrap().preset.as_deref() == Some(name.as_str());
            if !same {
                need.all = true;
                publish(app, shared, |st| {
                    st.preset = Some(name);
                    for slot in st.slots.iter_mut() {
                        slot.stale = false;
                    }
                });
            }
        }
        fx::Message::Other { func: FUNC_FILE_ACK } => need.upload = true,
        _ => {}
    }
    need
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fm9_slots() {
        let s = slots_for(fx::Device::FM9);
        let ids: Vec<_> = s.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["amp1", "amp2", "drive1", "drive2", "drive3", "cab1", "cab2", "nam1", "nam2"]);
        assert_eq!(s[8].block, 207);
        assert_eq!(s[2].block, 118);
        assert_eq!(s[5].block, 62);
        assert_eq!(s[5].parts.len(), 2);
    }

    #[test]
    fn cache_key_needs_preset_and_channel() {
        assert_eq!(cache_key(&Some("Ecstasy".into()), 58, Some('B')).as_deref(), Some("Ecstasy|58|B"));
        assert_eq!(cache_key(&None, 58, Some('B')), None);
        assert_eq!(cache_key(&Some("Ecstasy".into()), 58, None), None);
    }

    #[test]
    fn legacy_ir_number_from_the_value() {
        // From an FM9 capture: the same IR (#133) in a change message ("133"), the answer to
        // a question ("132", 0-based) and a block read.
        let mk = |v: f32, t: &str| fx::ParamDisplay { block: 62, param: 4, value: Some(v), raw: v.to_bits(), text: t.into() };
        assert_eq!(ir_number(&mk(0.129_032_25, "133")), Some(133));
        assert_eq!(ir_number(&mk(0.129_032_25, "132")), Some(133));
        assert_eq!(ir_number(&mk(0.131_964_8, "136")), Some(136));
        assert_eq!(ir_number(&mk(0.124_144_67, "127")), Some(128));
    }

    #[test]
    fn dynacab_names_to_the_units_list() {
        let shared = test_shared("FM9");
        assert_eq!(dynacab_ordinal(&shared, "4x12 Recto Straight"), Some(39));
        assert_eq!(dynacab_ordinal(&shared, "1x15 Vibratoverb"), Some(20)); // spelled differently
        assert_eq!(dynacab_ordinal(&shared, "No Such Cab"), None);
        // Another unit: only names it has told us about...
        let axe = test_shared("Axe-Fx III");
        assert_eq!(dynacab_ordinal(&axe, "4x12 Recto Straight"), None);
        // ...or the bundled list, once the unit's list is as long and agrees with it.
        {
            let mut map = axe.learned.lock().unwrap();
            let e = map.entry("Axe-Fx III|cab".into()).or_default();
            e.count = axe.db.cabs.types.len();
            e.names.insert(31, "4x12 1960TV".into());
        }
        assert_eq!(dynacab_ordinal(&axe, "4x12 Recto Straight"), Some(39));
        axe.learned.lock().unwrap().get_mut("Axe-Fx III|cab").unwrap().names.insert(39, "Something else".into());
        assert_eq!(dynacab_ordinal(&axe, "4x12 Recto Straight"), None);
        // Writing is off by default.
        assert!(load_dynacab(&shared, "4x12 Recto Straight").is_err());
        assert!(shared.outbox.lock().unwrap().is_empty());
        // On: both slots when slot 2 holds a cab, each keeping its mic; Undo puts both back.
        shared.settings.lock().unwrap().allow_write = true;
        {
            let mut st = shared.state.lock().unwrap();
            st.connected = true;
            st.preset = Some("P".into());
            let mk = |m: &str, mic: &str| CabPart { model: m.into(), mic: mic.into(), ..Default::default() };
            st.slots = vec![Slot {
                id: "cab1".into(),
                kind: "cab".into(),
                block: 62,
                label: "Cab 1".into(),
                present: Some(true),
                mode: "DYNA-CAB".into(),
                parts: vec![mk("4x12 1960TV", "Dynamic 1"), mk("4x12 CITRUS", "Ribbon")],
                ..Default::default()
            }];
        }
        assert_eq!(load_dynacab(&shared, "4x12 Recto Straight"), Ok(2));
        assert_eq!(*shared.outbox.lock().unwrap(), vec![(62, 85, 39), (62, 86, 39)]);
        shared.outbox.lock().unwrap().clear();
        undo_dynacab(&shared).unwrap();
        assert_eq!(*shared.outbox.lock().unwrap(), vec![(62, 85, 31), (62, 89, 2), (62, 86, 34), (62, 90, 1)]);
        // From Legacy mode: switch to DynaCab, load both slots; Undo switches back.
        shared.outbox.lock().unwrap().clear();
        shared.state.lock().unwrap().slots[0].mode = "LEGACY".into();
        assert_eq!(load_dynacab(&shared, "4x12 Recto Straight"), Ok(2));
        assert_eq!(*shared.outbox.lock().unwrap(), vec![(62, 31, 1), (62, 85, 39), (62, 86, 39)]);
        shared.outbox.lock().unwrap().clear();
        undo_dynacab(&shared).unwrap();
        assert_eq!(*shared.outbox.lock().unwrap(), vec![(62, 31, 0)]);
    }

    #[test]
    fn nam_capture_parameter_per_unit() {
        assert_eq!(default_type_param("FM9", "nam"), fx::PARAM_NAM_CAPTURE);
        assert_eq!(type_param_candidates("Axe-Fx III", "nam"), vec![0, fx::PARAM_NAM_CAPTURE, 1, 11, 6]);
        assert!(looks_like_value("5.00"));
        assert!(!looks_like_value("Friedman BE100 Deluxe"));
    }

    #[test]
    fn resolves_numeric_text_and_names() {
        let list: Vec<String> = ["A", "B", "C"].iter().map(|s| s.to_string()).collect();
        let pd = fx::ParamDisplay { block: 118, param: 0, value: Some(0.5), raw: 0.5f32.to_bits(), text: "2".into() };
        assert_eq!(resolve(&pd, &list), (Some(2), "C".into()));
        let pd = fx::ParamDisplay { block: 118, param: 0, value: Some(0.5), raw: 0.5f32.to_bits(), text: String::new() };
        assert_eq!(resolve(&pd, &list), (Some(1), "B".into()));
    }

    fn test_shared(device: &str) -> Shared {
        let st = AppState { device: Some(device.into()), ..Default::default() };
        Shared {
            refresh: AtomicBool::new(false),
            settings: Mutex::new(Settings::default()),
            state: Mutex::new(st),
            db: Catalogs::load(None),
            cache: Mutex::new(HashMap::new()),
            cache_dirty: AtomicBool::new(false),
            nam: Mutex::new(Default::default()),
            learned: Mutex::new(HashMap::new()),
            config: None,
            outbox: Mutex::new(Vec::new()),
            undo_cab: Mutex::new(None),
        }
    }

    fn pd(text: &str, index: usize, count: usize) -> fx::ParamDisplay {
        let v = index as f32 / (count - 1) as f32;
        fx::ParamDisplay { block: 58, param: 10, value: Some(v), raw: v.to_bits(), text: text.into() }
    }

    #[test]
    fn fm9_uses_the_bundled_list() {
        let sh = test_shared("FM9");
        let types = sh.db.amps.types.clone();
        assert_eq!(resolve_list(&sh, "FM9", "amp", &pd("331", 331, types.len()), &types), (Some(331), types[331].clone()));
    }

    #[test]
    fn other_lists_are_never_guessed_from_the_fm9_list() {
        // Axe-Fx III on a beta firmware: a longer list in another order.
        let sh = test_shared("Axe-Fx III");
        let types = sh.db.amps.types.clone();
        let (i, name) = resolve_list(&sh, "Axe-Fx III", "amp", &pd("9", 9, 350), &types);
        assert_eq!((i, name.as_str()), (Some(9), "")); // unknown, not "Brit JM45"
        // The editor reads the block and the unit sends the name: learned.
        resolve_list(&sh, "Axe-Fx III", "amp", &pd("Revv Gen Purple 1", 9, 350), &types);
        assert_eq!(resolve_list(&sh, "Axe-Fx III", "amp", &pd("9", 9, 350), &types).1, "Revv Gen Purple 1");
        // An FM9 on newer firmware with more amps than the bundled list: not guessed either.
        let sh = test_shared("FM9");
        assert_eq!(resolve_list(&sh, "FM9", "amp", &pd("9", 9, types.len() + 4), &types).1, "");
    }

    #[test]
    fn waits_for_the_editor_before_asking() {
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        let lookback = ms(1700);
        let mut deferred: HashMap<u16, (Instant, Duration)> =
            [(58, (t0, LISTEN_WAIT)), (118, (t0, LISTEN_WAIT)), (62, (t0, LISTEN_WAIT))].into_iter().collect();
        let mut heard = HashMap::new();
        // Too early: nothing is due yet.
        assert!(due_reads(&mut deferred, &heard, t0 + ms(300), lookback).is_empty());
        // The editor read the amp just before AmpLens noticed the preset change,
        // and the cab right after.
        heard.insert(58, t0.checked_sub(ms(800)).unwrap_or(t0));
        heard.insert(62, t0 + ms(400));
        assert_eq!(due_reads(&mut deferred, &heard, t0 + ms(800), lookback), vec![118]);
        assert!(deferred.is_empty());
        // An old answer (before the lookback) doesn't count.
        let later = t0 + ms(5000);
        deferred.insert(58, (later, LISTEN_WAIT));
        assert_eq!(due_reads(&mut deferred, &heard, later + ms(800), lookback), vec![58]);
    }

    #[test]
    fn spots_values_that_are_not_models() {
        for v in ["1000.0 pF", "-3.5 dB", "50 %", "0.010", "48000 Hz", "2.2 k"] {
            assert!(looks_like_value(v), "{v}");
        }
        for m in ["331", "59 Bassguy", "1959SLP Normal", "5F1 Tweed", "Plexi 50W 6CA7", "6G4 Super", ""] {
            assert!(!looks_like_value(m), "{m}");
        }
    }

    #[test]
    fn learns_the_type_parameter_when_it_differs() {
        let sh = test_shared("Axe-Fx III");
        let types = sh.db.amps.types.clone();
        // Defaults: parameter 10 on the FM9, 0 on the Axe-Fx III and FM3.
        assert_eq!(type_param(&sh, "FM9", "amp"), fx::PARAM_AMP_TYPE);
        assert_eq!(type_param(&sh, "Axe-Fx III", "amp"), 0);
        assert_eq!(type_param(&sh, "FM3", "amp"), 6);
        assert_eq!(type_param(&sh, "Axe-Fx III", "drive"), fx::PARAM_DRIVE_TYPE);

        // Before any bad reply, other parameters are ignored, even with a model-like text.
        let mut p = pd(&types[5], 5, types.len());
        p.param = 7;
        assert!(!learn_type_param(&sh, "Axe-Fx III", "amp", &p, &types));

        // A value instead of a model: try the next candidate, and take its answer
        // even for a model we don't know.
        assert_eq!(mark_type_param_bad(&sh, "FM9", "amp", 10), Some(0));
        let mut new_amp = pd("Brand New Amp", 0, 2);
        new_amp.param = 0;
        assert!(learn_type_param(&sh, "FM9", "amp", &new_amp, &types));
        assert_eq!(type_param(&sh, "FM9", "amp"), 0);

        // Both candidates bad: wait for the editor to read the block.
        assert_eq!(mark_type_param_bad(&sh, "Axe-Fx III", "amp", 0), Some(10));
        assert_eq!(mark_type_param_bad(&sh, "Axe-Fx III", "amp", 10), Some(6));
        assert_eq!(mark_type_param_bad(&sh, "Axe-Fx III", "amp", 6), None);
        let mut cap = pd("1000.0 pF", 0, 2);
        cap.param = 12;
        assert!(!learn_type_param(&sh, "Axe-Fx III", "amp", &cap, &types));
        assert!(learn_type_param(&sh, "Axe-Fx III", "amp", &p, &types));
        assert_eq!(type_param(&sh, "Axe-Fx III", "amp"), 7);
        // Block definition strings now follow the learned parameter.
        learn_block_string(&sh, 58, 7, "Some New Amp");
        assert_eq!(sh.learned.lock().unwrap()["Axe-Fx III|amp"].names.get(&0).map(String::as_str), Some("Some New Amp"));
    }

    #[test]
    fn learns_lists_from_block_definitions() {
        let sh = test_shared("Axe-Fx III");
        for name in ["1959SLP Normal", "1959SLP Treble", "Revv Gen Purple 1"] {
            // The Axe-Fx III keeps the amp type in parameter 0.
            learn_block_string(&sh, 58, 0, name);
            learn_block_string(&sh, 58, fx::PARAM_AMP_TYPE, "Not The Type"); // another list param: ignored
            learn_block_string(&sh, 59, 0, name); // other amp blocks repeat the list
        }
        let types = sh.db.amps.types.clone();
        assert_eq!(resolve_list(&sh, "Axe-Fx III", "amp", &pd("2", 2, 3), &types).1, "Revv Gen Purple 1");
    }
}
