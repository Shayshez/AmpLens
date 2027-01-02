//! Minimal SysEx helpers for Fractal Audio Axe-Fx III, FM9 and FM3.
//!
//! Two kinds of messages are used:
//!
//! * Documented ones from Fractal's "Axe-Fx III MIDI for Third-Party Devices"
//!   guide (status dump `0x13`, patch name `0x0D`, scene `0x0C`).
//! * One undocumented message, function `0x01` / sub-function `0x10`
//!   ("get parameter with display text"). It was worked out by the community
//!   (see the AxeRecall / AxeControl projects) and is what the official editors
//!   use to show a parameter's text. Fractal may change it in any firmware.
//!
//! Findings from an FM9 (Dec 2026):
//! * The amp model is Amp block parameter 10. Its reply carries the model's
//!   index in the unit's internal amp list; the display text may be empty.
//! * The editor reads that list with sub-function `0x1F` (block definition
//!   strings), one reply per name, in index order.
//! * Reply layout after `F0 00 01 74 dd 01 ss 00`: block (2), parameter (2),
//!   value (5 septets), 2 unknown, buffer size (2), packed 7-bit text.
//!
//! The crate has no dependencies so it can be unit-tested anywhere.

/// Fractal's MIDI manufacturer ID.
pub const MANUFACTURER: [u8; 3] = [0x00, 0x01, 0x74];

/// Block IDs of the amp blocks (Amp 1, Amp 2; the Axe-Fx III also has 3 and 4).
pub const AMP_BLOCKS: [u16; 4] = [58, 59, 60, 61];
/// Parameter 10 of an Amp block is the amp type (model).
pub const PARAM_AMP_TYPE: u16 = 10;
/// Drive blocks (Drive 1-4) and their type parameter.
pub const DRIVE_BLOCKS: [u16; 4] = [118, 119, 120, 121];
pub const PARAM_DRIVE_TYPE: u16 = 0;
/// Cab blocks (Cab 1-4). Parameter 31 is the mode (LEGACY / DYNA-CAB),
/// 85/86 the DynaCab model of cab slot 1/2, 89/90 the mic of slot 1/2.
pub const CAB_BLOCKS: [u16; 4] = [62, 63, 64, 65];
pub const PARAM_CAB_MODE: u16 = 31;
pub const PARAM_CAB_DYNA: [u16; 2] = [85, 86];
pub const PARAM_CAB_MIC: [u16; 2] = [89, 90];
/// Legacy IR mode: each slot's bank ("FACTORY 1", "FACTORY 2", "LEGACY", ...) and number,
/// counted from 0 (the editor shows number + 1). Found with an FM9 scan, Jan 2027.
pub const PARAM_CAB_IR_BANK: [u16; 2] = [0, 1];
pub const PARAM_CAB_IR_NUM: [u16; 2] = [4, 5];
/// NAM Player blocks. 207 was seen as "NAM Player 2" on an FM9; 206 is assumed to be Player 1.
pub const NAM_BLOCKS: [u16; 2] = [206, 207];
/// NAM Player: the capture loaded in the active channel. The display text is the
/// capture's name (from the .nam file's metadata), or "<EMPTY>".
pub const PARAM_NAM_CAPTURE: u16 = 10;

pub const FUNC_PARAM: u8 = 0x01;
pub const SUB_GET_PARAM_DISPLAY: u8 = 0x10;
pub const SUB_BLOCK_STRING: u8 = 0x1F;
/// Sent by the unit on its own when a parameter changes (same layout as 0x10, text = list index).
/// From the host, the same sub-function sets a parameter (see set_param_ordinal).
pub const SUB_PARAM_CHANGED: u8 = 0x09;
/// Sent while an editor reads a whole block (same layout as 0x10, text = display name).
pub const SUB_PARAM_DUMP: u8 = 0x1A;
pub const FUNC_PATCH_NAME: u8 = 0x0D;
pub const FUNC_SCENE: u8 = 0x0C;
pub const FUNC_STATUS_DUMP: u8 = 0x13;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Device {
    AxeFxIII,
    FM3,
    FM9,
}

impl Device {
    pub fn id(self) -> u8 {
        match self {
            Device::AxeFxIII => 0x10,
            Device::FM3 => 0x11,
            Device::FM9 => 0x12,
        }
    }

    pub fn from_id(id: u8) -> Option<Self> {
        match id {
            0x10 => Some(Device::AxeFxIII),
            0x11 => Some(Device::FM3),
            0x12 => Some(Device::FM9),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Device::AxeFxIII => "Axe-Fx III",
            Device::FM3 => "FM3",
            Device::FM9 => "FM9",
        }
    }

    /// Amp blocks the unit has.
    pub fn amp_blocks(self) -> &'static [u16] {
        match self {
            Device::AxeFxIII => &AMP_BLOCKS,
            Device::FM9 => &AMP_BLOCKS[..2],
            Device::FM3 => &AMP_BLOCKS[..1],
        }
    }

    /// Drive blocks the unit has (Axe-Fx III 4, FM9 3, FM3 2).
    pub fn drive_blocks(self) -> &'static [u16] {
        match self {
            Device::AxeFxIII => &DRIVE_BLOCKS,
            Device::FM9 => &DRIVE_BLOCKS[..3],
            Device::FM3 => &DRIVE_BLOCKS[..2],
        }
    }

    /// Cab blocks the unit has.
    pub fn nam_blocks(self) -> &'static [u16] {
        &NAM_BLOCKS
    }

    pub fn cab_blocks(self) -> &'static [u16] {
        match self {
            Device::AxeFxIII => &CAB_BLOCKS,
            Device::FM9 => &CAB_BLOCKS[..2],
            Device::FM3 => &CAB_BLOCKS[..1],
        }
    }

    /// Guess the unit from a MIDI port name such as "FM9", "Axe-Fx III MIDI Out".
    pub fn from_port_name(name: &str) -> Option<Self> {
        let n = name.to_ascii_lowercase();
        if n.contains("fm9") {
            Some(Device::FM9)
        } else if n.contains("fm3") {
            Some(Device::FM3)
        } else if n.contains("axe-fx iii") || n.contains("axe fx iii") || n.contains("axefx iii") || n.contains("axe-fx 3") {
            Some(Device::AxeFxIII)
        } else {
            None
        }
    }
}

/// XOR of every byte from F0 up to the last data byte, masked to 7 bits.
pub fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |acc, b| acc ^ b) & 0x7F
}

/// Build a complete SysEx frame: F0 00 01 74 <device> <func> <data..> <cs> F7.
pub fn frame(device: Device, func: u8, data: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(8 + data.len());
    f.push(0xF0);
    f.extend_from_slice(&MANUFACTURER);
    f.push(device.id());
    f.push(func);
    f.extend_from_slice(data);
    let cs = checksum(&f);
    f.push(cs);
    f.push(0xF7);
    f
}

/// Split a 14-bit value into (low 7 bits, high 7 bits).
pub fn split14(v: u16) -> (u8, u8) {
    ((v & 0x7F) as u8, ((v >> 7) & 0x7F) as u8)
}

pub fn join14(lo: u8, hi: u8) -> u16 {
    (lo as u16 & 0x7F) | ((hi as u16 & 0x7F) << 7)
}

/// Ask for a parameter's value and display text (undocumented 0x01/0x10).
pub fn query_param_display(device: Device, block: u16, param: u16) -> Vec<u8> {
    let (bl, bh) = split14(block);
    let (pl, ph) = split14(param);
    frame(device, FUNC_PARAM, &[SUB_GET_PARAM_DISPLAY, 0x00, bl, bh, pl, ph])
}

/// Set a list parameter (a model, a DynaCab, a mic) to the entry at `ordinal`, in the
/// current preset's edit buffer: nothing is saved. Undocumented; the layout is from the
/// open-source ForgeFX project (forgefx-midi, Apache 2.0), which checked it against editor
/// captures on the Axe-Fx III, FM3 and FM9:
/// `F0 00 01 74 dd 01 09 00 <block:2> <param:2> <float32(ordinal):5 septets, LSB first> 00 00 00 00 cs F7`
pub fn set_param_ordinal(device: Device, block: u16, param: u16, ordinal: u32) -> Vec<u8> {
    let (bl, bh) = split14(block);
    let (pl, ph) = split14(param);
    let bits = (ordinal as f32).to_bits();
    let v = [
        (bits & 0x7F) as u8,
        ((bits >> 7) & 0x7F) as u8,
        ((bits >> 14) & 0x7F) as u8,
        ((bits >> 21) & 0x7F) as u8,
        ((bits >> 28) & 0x7F) as u8,
    ];
    frame(
        device,
        FUNC_PARAM,
        &[SUB_PARAM_CHANGED, 0x00, bl, bh, pl, ph, v[0], v[1], v[2], v[3], v[4], 0, 0, 0, 0],
    )
}

/// Ask an Amp block which model it is running on its current channel.
pub fn query_amp_model(device: Device, block: u16) -> Vec<u8> {
    query_param_display(device, block, PARAM_AMP_TYPE)
}

/// Ask for bypass/channel status of every block in the preset (documented).
pub fn query_status_dump(device: Device) -> Vec<u8> {
    frame(device, FUNC_STATUS_DUMP, &[])
}

/// Ask for the current preset's number and name (documented).
pub fn query_patch_name(device: Device) -> Vec<u8> {
    frame(device, FUNC_PATCH_NAME, &[0x7F, 0x7F])
}

/// Ask for the current scene (documented).
pub fn query_scene(device: Device) -> Vec<u8> {
    frame(device, FUNC_SCENE, &[0x7F])
}

/// 32-bit float sent as five 7-bit bytes, least significant first.
pub fn pack_float(v: f32) -> [u8; 5] {
    let b = v.to_bits();
    [
        (b & 0x7F) as u8,
        ((b >> 7) & 0x7F) as u8,
        ((b >> 14) & 0x7F) as u8,
        ((b >> 21) & 0x7F) as u8,
        ((b >> 28) & 0x7F) as u8,
    ]
}

pub fn unpack_float(s: &[u8]) -> Option<f32> {
    if s.len() < 5 {
        return None;
    }
    let mut bits: u32 = 0;
    for (i, b) in s[..5].iter().enumerate() {
        bits |= ((*b & 0x7F) as u32) << (7 * i);
    }
    Some(f32::from_bits(bits))
}

/// Pack 8-bit bytes into a big-endian stream of 7-bit bytes.
pub fn pack_7bit(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity((bytes.len() * 8).div_ceil(7));
    let mut acc: u32 = 0;
    let mut bits = 0;
    for &b in bytes {
        acc = (acc << 8) | b as u32;
        bits += 8;
        while bits >= 7 {
            bits -= 7;
            out.push(((acc >> bits) & 0x7F) as u8);
        }
    }
    if bits > 0 {
        out.push(((acc << (7 - bits)) & 0x7F) as u8);
    }
    out
}

/// Reverse of [`pack_7bit`]; stops at the first zero byte.
pub fn unpack_7bit_string(septets: &[u8]) -> String {
    let mut out = Vec::new();
    let mut acc: u32 = 0;
    let mut bits = 0;
    'outer: for &s in septets {
        acc = (acc << 7) | (s & 0x7F) as u32;
        bits += 7;
        while bits >= 8 {
            bits -= 8;
            let byte = ((acc >> bits) & 0xFF) as u8;
            if byte == 0 {
                break 'outer;
            }
            out.push(byte);
        }
        acc &= (1 << bits) - 1;
    }
    clean_text(&out)
}

fn clean_text(bytes: &[u8]) -> String {
    let s: String = bytes
        .iter()
        .map(|&b| if (0x20..=0x7E).contains(&b) { b as char } else { ' ' })
        .collect();
    s.trim().to_string()
}

/// Does this look like a model name? (letters, digits and the punctuation Fractal uses)
fn looks_like_name(s: &str) -> bool {
    !s.is_empty()
        && s.chars().any(|c| c.is_ascii_alphanumeric())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || " +-#/'.&()!,:".contains(c))
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParamDisplay {
    pub block: u16,
    pub param: u16,
    /// The value field read as a float (continuous parameters are 0..1).
    pub value: Option<f32>,
    /// The same 5 septets as a plain integer (list parameters send an index).
    pub raw: u32,
    pub text: String,
}

impl ParamDisplay {
    /// Position in a list parameter's strings: the unit sends it as display text
    /// ("9") and as a 0..1 fraction of the list length.
    pub fn resolve_index(&self, count: usize) -> Option<usize> {
        self.text
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|i| *i < count)
            .or_else(|| self.list_index(count))
    }

    /// Index into a list parameter's strings (`count` = list length).
    pub fn list_index(&self, count: usize) -> Option<usize> {
        if count == 0 {
            return None;
        }
        // Small integers come through as tiny (denormal) floats: use them directly.
        if (self.raw as usize) < count.max(1024) && self.raw < 0x0080_0000 {
            return ((self.raw as usize) < count).then_some(self.raw as usize);
        }
        let f = self.value?;
        if !f.is_finite() || f < 0.0 {
            return None;
        }
        let idx = if f <= 1.0 && count > 1 { (f * (count - 1) as f32).round() } else { f.round() };
        let idx = idx as usize;
        (idx < count).then_some(idx)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockStatus {
    pub block: u16,
    pub bypassed: bool,
    /// 0 = A, 1 = B, 2 = C, 3 = D
    pub channel: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    ParamDisplay(ParamDisplay),
    /// One string of a list parameter, as sent while the editor reads block definitions.
    BlockString { block: u16, param: u16, text: String },
    StatusDump(Vec<BlockStatus>),
    PatchName { number: u16, name: String },
    Scene(u8),
    Other { func: u8 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub device: Device,
    pub checksum_ok: bool,
    pub message: Message,
}

/// Is this a SysEx frame from a supported Fractal unit?
pub fn is_fractal(bytes: &[u8]) -> bool {
    bytes.len() >= 8
        && bytes[0] == 0xF0
        && bytes[1..4] == MANUFACTURER
        && Device::from_id(bytes[4]).is_some()
        && *bytes.last().unwrap() == 0xF7
}

pub fn parse(bytes: &[u8]) -> Option<Parsed> {
    if !is_fractal(bytes) {
        return None;
    }
    let device = Device::from_id(bytes[4])?;
    let n = bytes.len();
    let checksum_ok = checksum(&bytes[..n - 2]) == bytes[n - 2];
    let func = bytes[5];
    let data = &bytes[6..n - 2];

    let message = match func {
        FUNC_PARAM
            if data.len() >= 6
                && matches!(data[0], SUB_GET_PARAM_DISPLAY | SUB_PARAM_CHANGED | SUB_PARAM_DUMP) =>
        {
            let block = join14(data[2], data[3]);
            let param = join14(data[4], data[5]);
            let value = data.get(6..11).and_then(unpack_float);
            let raw = data.get(6..11).map(raw_septets).unwrap_or(0);
            let text = text_field(data);
            Message::ParamDisplay(ParamDisplay { block, param, value, raw, text })
        }
        FUNC_PARAM if data.len() >= 6 && data[0] == SUB_BLOCK_STRING => Message::BlockString {
            block: join14(data[2], data[3]),
            param: join14(data[4], data[5]),
            text: text_field(data),
        },
        FUNC_STATUS_DUMP => {
            let list = data
                .chunks_exact(3)
                .map(|c| BlockStatus {
                    block: join14(c[0], c[1]),
                    bypassed: c[2] & 0x01 != 0,
                    channel: ((c[2] >> 1) & 0x03),
                })
                .collect();
            Message::StatusDump(list)
        }
        FUNC_PATCH_NAME if data.len() >= 2 => Message::PatchName {
            number: join14(data[0], data[1]),
            name: clean_text(&data[2..].iter().copied().take_while(|&b| b != 0).collect::<Vec<_>>()),
        },
        FUNC_SCENE if !data.is_empty() => Message::Scene(data[0] & 0x07),
        _ => Message::Other { func },
    };
    Some(Parsed { device, checksum_ok, message })
}

fn raw_septets(s: &[u8]) -> u32 {
    s.iter().take(5).enumerate().fold(0u32, |acc, (i, b)| acc | (((*b & 0x7F) as u32) << (7 * i)))
}

/// Text of a 0x10 / 0x1F reply: packed 7-bit, starting 15 bytes into the data.
/// Falls back to the layout used by older code (11 bytes in) or to plain ASCII.
fn text_field(data: &[u8]) -> String {
    let at15 = data.get(15..).map(unpack_7bit_string).unwrap_or_default();
    if looks_like_name(&at15) {
        return at15;
    }
    let rest = data.get(11..).unwrap_or(&[]);
    let at11 = unpack_7bit_string(rest);
    if looks_like_name(&at11) {
        return at11;
    }
    let plain = clean_text(&rest.iter().copied().take_while(|&b| b != 0).collect::<Vec<_>>());
    if looks_like_name(&plain) {
        return plain;
    }
    at15
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

/// Normalise a model name for matching: upper case, letters and digits only.
/// "USA Mk V Red IIC+ Bright" and "USA MK V RED IIC+ BRIGHT" give the same key.
pub fn name_key(name: &str) -> String {
    name.chars()
        .filter_map(|c| match c {
            '+' => Some('+'),
            c if c.is_ascii_alphanumeric() => Some(c.to_ascii_uppercase()),
            _ => None,
        })
        .collect()
}

/// Build a reply the way the unit sends it. Used by tests and the demo mode.
pub fn build_param_display_reply(device: Device, block: u16, param: u16, value: f32, text: &str) -> Vec<u8> {
    let (bl, bh) = split14(block);
    let (pl, ph) = split14(param);
    let mut data = vec![SUB_GET_PARAM_DISPLAY, 0x00, bl, bh, pl, ph];
    data.extend_from_slice(&pack_float(value));
    data.extend_from_slice(&[0x00, 0x00, 0x20, 0x00]);
    let mut txt = text.as_bytes().to_vec();
    txt.push(0);
    data.extend(pack_7bit(&txt));
    frame(device, FUNC_PARAM, &data)
}

#[cfg(test)]
mod tests {
    #[test]
    fn set_param_matches_forgefx_capture() {
        // ForgeFX's FM9 capture: Reverb 1 (block 66) type (param 0) = ordinal 16, whose value
        // is float32 16.0 = septets 00 00 00 0C 04.
        let f = set_param_ordinal(Device::FM9, 66, 0, 16);
        assert_eq!(&f[..17], &[0xF0, 0x00, 0x01, 0x74, 0x12, 0x01, 0x09, 0x00, 66, 0, 0, 0, 0x00, 0x00, 0x00, 0x0C, 0x04]);
        assert_eq!(&f[17..21], &[0, 0, 0, 0]);
        assert_eq!(f.len(), 23);
        assert_eq!(f[21], checksum(&f[..21]));
        assert_eq!(f[22], 0xF7);
        // And byte for byte a frame from ForgeFX's tests (Axe-Fx III, Reverb 1, param 0, 65534).
        let hex: String = set_param_ordinal(Device::AxeFxIII, 66, 0, 65534).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "f00001741001090042000000007c7f3b040000000063f7");
    }

    use super::*;

    #[test]
    fn query_frame_layout() {
        let q = query_amp_model(Device::FM9, 58);
        assert_eq!(&q[..12], &[0xF0, 0x00, 0x01, 0x74, 0x12, 0x01, 0x10, 0x00, 0x3A, 0x00, 0x0A, 0x00]);
        assert_eq!(q[12], checksum(&q[..12]));
        assert_eq!(*q.last().unwrap(), 0xF7);
        assert!(q.iter().skip(1).take(q.len() - 2).all(|b| *b < 0x80), "data bytes must be 7-bit");
    }

    #[test]
    fn known_documented_checksum() {
        // Status dump query for an Axe-Fx III: F0 00 01 74 10 13 cs F7
        let q = query_status_dump(Device::AxeFxIII);
        let expect = (0xF0u8 ^ 0x00 ^ 0x01 ^ 0x74 ^ 0x10 ^ 0x13) & 0x7F;
        assert_eq!(q, vec![0xF0, 0x00, 0x01, 0x74, 0x10, 0x13, expect, 0xF7]);
    }

    #[test]
    fn fourteen_bit_roundtrip() {
        for v in [0u16, 1, 58, 127, 128, 1023, 16383] {
            let (l, h) = split14(v);
            assert_eq!(join14(l, h), v);
        }
    }

    #[test]
    fn float_roundtrip() {
        for v in [0.0f32, 1.0, 213.0, 0.5, -3.25, 1e-3] {
            assert_eq!(unpack_float(&pack_float(v)), Some(v));
        }
    }

    #[test]
    fn string_roundtrip() {
        for s in ["Plexi 2204", "USA MK V RED IIC+ Bright", "A", "'59 BASSGUY RI JUMPED"] {
            let mut b = s.as_bytes().to_vec();
            b.push(0);
            assert_eq!(unpack_7bit_string(&pack_7bit(&b)), s);
        }
    }

    #[test]
    fn parse_amp_reply() {
        let r = build_param_display_reply(Device::FM9, 59, 10, 213.0, "Plexi 2204");
        let p = parse(&r).unwrap();
        assert_eq!(p.device, Device::FM9);
        assert!(p.checksum_ok);
        match p.message {
            Message::ParamDisplay(pd) => {
                assert_eq!(pd.block, 59);
                assert_eq!(pd.param, 10);
                assert_eq!(pd.value, Some(213.0));
                assert_eq!(pd.text, "Plexi 2204");
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|h| u8::from_str_radix(h, 16).unwrap()).collect()
    }

    #[test]
    fn real_fm9_replies() {
        // Captured from an FM9: Amp 1, parameter 1 (value 0.7, text "-10.0 dB")
        let f = hex("F0 00 01 74 12 01 10 00 3A 00 01 00 66 66 4C 79 03 00 00 20 00 16 4C 26 02 71 40 40 64 21 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 61 F7");
        match parse(&f).unwrap().message {
            Message::ParamDisplay(pd) => {
                assert_eq!((pd.block, pd.param), (58, 1));
                assert!((pd.value.unwrap() - 0.7).abs() < 1e-4);
                assert_eq!(pd.text, "-10.0 dB");
            }
            other => panic!("unexpected {other:?}"),
        }
        // Amp 1, parameter 0: an integer (86) and no text
        let f = hex("F0 00 01 74 12 01 10 00 3A 00 00 00 56 00 00 00 00 00 00 20 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 4A F7");
        match parse(&f).unwrap().message {
            Message::ParamDisplay(pd) => {
                assert_eq!(pd.raw, 86);
                assert_eq!(pd.list_index(336), Some(86));
                assert_eq!(pd.text, "");
            }
            other => panic!("unexpected {other:?}"),
        }
        // Block definition string
        let f = hex("F0 00 01 74 12 01 1F 00 01 00 03 00 00 00 00 00 00 00 00 07 00 20 50 6A 44 4A 59 0A 00 4B F7");
        assert_eq!(
            parse(&f).unwrap().message,
            Message::BlockString { block: 1, param: 3, text: "ACTIVE".into() }
        );
    }

    #[test]
    fn real_amp_type_readings() {
        // FM9 replies for Amp 1 parameter 10 with Brit JM45 (9), 5F1 Tweed (153), SV Bass 1 (264)
        for (frame, idx) in [
            ("F0 00 01 74 12 01 10 00 3A 00 0A 00 66 2A 70 66 03 00 00 20 00 1C 40 00 00 00 13 F7", 9usize),
            ("F0 00 01 74 12 01 10 00 3A 00 0A 00 3C 2D 27 77 03 00 00 20 00 18 4D 26 30 00 17 F7", 153),
            ("F0 00 01 74 12 01 10 00 3A 00 0A 00 48 7C 26 7A 03 00 00 20 00 19 0D 46 40 00 6F F7", 264),
        ] {
            match parse(&hex(frame)).unwrap().message {
                Message::ParamDisplay(pd) => {
                    assert_eq!(pd.list_index(336), Some(idx));
                    assert_eq!(pd.text, idx.to_string());
                }
                other => panic!("unexpected {other:?}"),
            }
        }
    }

    #[test]
    fn list_index_from_normalised_float() {
        let pd = ParamDisplay { block: 58, param: 10, value: Some(0.5), raw: 0.5f32.to_bits(), text: String::new() };
        assert_eq!(pd.list_index(3), Some(1));
    }

    #[test]
    fn parse_plain_ascii_fallback() {
        let mut data = vec![0x10, 0x00, 58, 0, 0, 0];
        data.extend_from_slice(&pack_float(1.0));
        data.extend_from_slice(b"Brit 800 2204 High\0");
        let f = frame(Device::AxeFxIII, 0x01, &data);
        match parse(&f).unwrap().message {
            Message::ParamDisplay(pd) => assert_eq!(pd.text, "Brit 800 2204 High"),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn parse_status_dump() {
        // Amp 1 (58) channel C, active; Cab 1 (62) channel A, bypassed
        let f = frame(Device::FM9, 0x13, &[58, 0, 0b0000_0100, 62, 0, 0b0000_0001]);
        match parse(&f).unwrap().message {
            Message::StatusDump(v) => {
                assert_eq!(v[0], BlockStatus { block: 58, bypassed: false, channel: 2 });
                assert_eq!(v[1], BlockStatus { block: 62, bypassed: true, channel: 0 });
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn parse_patch_name() {
        let mut data = vec![0x05, 0x01];
        data.extend_from_slice(b"My Clean Preset     ");
        let f = frame(Device::FM9, 0x0D, &data);
        match parse(&f).unwrap().message {
            Message::PatchName { number, name } => {
                assert_eq!(number, 133);
                assert_eq!(name, "My Clean Preset");
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn rejects_foreign_sysex() {
        assert!(parse(&[0xF0, 0x43, 0x10, 0x4C, 0x00, 0x00, 0x7E, 0x00, 0xF7]).is_none());
        assert!(parse(&[0x90, 60, 100]).is_none());
    }

    #[test]
    fn device_from_port() {
        assert_eq!(Device::from_port_name("FM9"), Some(Device::FM9));
        assert_eq!(Device::from_port_name("Axe-Fx III MIDI Out"), Some(Device::AxeFxIII));
        assert_eq!(Device::from_port_name("FM3 Port 1"), Some(Device::FM3));
        assert_eq!(Device::from_port_name("IAC Driver Bus 1"), None);
    }

    #[test]
    fn name_keys_match_case_and_punctuation() {
        assert_eq!(name_key("USA Mk V Red IIC+ Bright"), name_key("USA MK V RED IIC+ BRIGHT"));
        assert_eq!(name_key("'59 Bassguy RI Jumped"), name_key("59 BASSGUY RI JUMPED"));
        assert_ne!(name_key("USA MK IIC+"), name_key("USA MK IIC++"));
    }

    #[test]
    fn real_fm9_change_notice_is_read() {
        // Amp 1 switched to "Deluxe Tweed Normal" (index 331) in FM9-Edit.
        let f = hex("F0 00 01 74 12 01 09 00 3A 00 0A 00 7B 62 73 7B 03 00 00 20 00 19 4C 66 10 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 3E F7");
        let Some(Parsed { message: Message::ParamDisplay(pd), .. }) = parse(&f) else { panic!("not read") };
        assert_eq!((pd.block, pd.param), (58, 10));
        assert_eq!(pd.text, "331");
        assert_eq!(pd.resolve_index(336), Some(331));
    }

    #[test]
    fn real_fm9_block_dump_carries_the_name() {
        let f = hex("F0 00 01 74 12 01 1A 00 3A 00 0A 00 4F 2E 1A 75 03 00 00 20 00 21 18 2D 66 21 35 06 6F 36 5B 2C 16 73 11 4A 72 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 13 F7");
        let Some(Parsed { message: Message::ParamDisplay(pd), .. }) = parse(&f) else { panic!("not read") };
        assert_eq!((pd.block, pd.param), (58, 10));
        assert_eq!(pd.text, "Band-Commander");
        assert_eq!(pd.resolve_index(336), Some(109));
    }

    #[test]
    fn real_fm9_nam_capture_name() {
        // FM9-Edit reading NAM Player 2 with "Express D 4" (a Tone Junkie capture) loaded.
        let f = hex("F0 00 01 74 12 01 1A 00 4F 01 0A 00 4C 19 33 72 03 00 00 20 00 22 5E 0E 07 13 15 66 73 10 11 04 03 20 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 3F F7");
        let Some(Parsed { message: Message::ParamDisplay(pd), .. }) = parse(&f) else { panic!("not read") };
        assert_eq!((pd.block, pd.param), (207, PARAM_NAM_CAPTURE));
        assert!(NAM_BLOCKS.contains(&pd.block));
        assert_eq!(pd.text, "Express D 4");
    }
}
