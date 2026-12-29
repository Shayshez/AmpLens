//! NAM library: reads the metadata of every .nam capture in the user's folders, so a
//! capture name reported by the unit can be matched to its file, its gear and a photo
//! kept next to it (for example the pack photo in a Tone Junkie pack folder).

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub fn name_key(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '+').map(|c| c.to_ascii_uppercase()).collect()
}

#[derive(Clone, Serialize, Debug, Default)]
pub struct NamEntry {
    pub name: String,
    /// Path of the .nam file.
    pub file: String,
    /// Folder name the capture came in (e.g. "Purple Plexis"), without "NAM A2 Pack".
    pub pack: String,
    /// The nearest photo in the capture's folder or a folder above it (within the library).
    pub image: Option<String>,
    pub gear_make: String,
    pub gear_model: String,
    pub gear_type: String,
    pub tone_type: String,
    pub modeled_by: String,
}

#[derive(Default)]
pub struct NamLib {
    pub entries: Vec<NamEntry>,
    by_key: HashMap<String, usize>,
    pub folders: Vec<String>,
}

impl NamLib {
    pub fn lookup(&self, name: &str) -> Option<&NamEntry> {
        self.by_key.get(&name_key(name)).map(|&i| &self.entries[i])
    }
    pub fn count(&self) -> usize {
        self.entries.len()
    }
    /// True if `path` is inside one of the scanned folders (photos are only served from there).
    pub fn contains_path(&self, path: &str) -> bool {
        let p = Path::new(path);
        self.folders.iter().any(|f| p.starts_with(f))
    }
}

/// Values like "t3k-unset" mean "not filled in".
fn clean(v: Option<&Value>) -> String {
    let s = v.and_then(|v| v.as_str()).unwrap_or("").trim();
    let l = s.to_ascii_lowercase();
    if l.is_empty() || l.starts_with("t3k-") || l == "null" || l == "unknown" {
        String::new()
    } else {
        s.to_string()
    }
}

/// Pull the "metadata" object out of a .nam file without parsing the (large) weights.
pub fn read_metadata(text: &str) -> Option<Value> {
    let at = text.find("\"metadata\"")?;
    let start = at + text[at..].find('{')?;
    let bytes = text.as_bytes();
    let (mut depth, mut in_str, mut esc) = (0i32, false, false);
    for (i, &b) in bytes.iter().enumerate().skip(start) {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return serde_json::from_str(&text[start..=i]).ok();
                }
            }
            _ => {}
        }
    }
    None
}

fn is_image(p: &Path) -> bool {
    matches!(
        p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(),
        Some("jpg" | "jpeg" | "png" | "webp" | "gif")
    )
}

/// "Purple Plexis NAM A2 Pack" -> "Purple Plexis"
pub fn pack_name(folder: &str) -> String {
    let mut words: Vec<&str> = folder.split_whitespace().collect();
    while let Some(w) = words.last() {
        let l = w.to_ascii_lowercase();
        if ["nam", "a1", "a2", "pack", "packs", "captures", "-"].contains(&l.as_str()) {
            words.pop();
        } else {
            break;
        }
    }
    if words.is_empty() { folder.to_string() } else { words.join(" ") }
}

pub fn scan(folders: &[String]) -> NamLib {
    let mut lib = NamLib { folders: folders.to_vec(), ..Default::default() };
    let mut images: HashMap<PathBuf, Option<PathBuf>> = HashMap::new();
    for root in folders {
        let root = PathBuf::from(root);
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            let Ok(rd) = fs::read_dir(&dir) else { continue };
            let mut files: Vec<PathBuf> = Vec::new();
            for e in rd.flatten() {
                let p = e.path();
                let hidden = p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.'));
                if hidden {
                    continue;
                }
                if p.is_dir() {
                    stack.push(p);
                } else {
                    files.push(p);
                }
            }
            files.sort();
            images.insert(dir.clone(), files.iter().find(|p| is_image(p)).cloned());
            for f in files.iter().filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("nam"))) {
                let Ok(text) = fs::read_to_string(f) else { continue };
                let meta = read_metadata(&text).unwrap_or(Value::Null);
                let stem = f.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
                let name = meta.get("name").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&stem).to_string();
                // Pack = first folder under the library root (or the root itself).
                let rel = f.strip_prefix(&root).unwrap_or(f);
                let first = rel.components().next().and_then(|c| c.as_os_str().to_str()).unwrap_or("");
                let pack_dir = if rel.components().count() > 1 { first.to_string() } else { root.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string() };
                lib.entries.push(NamEntry {
                    name: name.clone(),
                    file: f.to_string_lossy().into_owned(),
                    pack: pack_name(&pack_dir),
                    image: None, // filled below, once every folder's photo is known
                    gear_make: clean(meta.get("gear_make")),
                    gear_model: clean(meta.get("gear_model")),
                    gear_type: clean(meta.get("gear_type")),
                    tone_type: clean(meta.get("tone_type")),
                    modeled_by: clean(meta.get("modeled_by")),
                });
                let i = lib.entries.len() - 1;
                lib.by_key.entry(name_key(&name)).or_insert(i);
                lib.by_key.entry(name_key(&stem)).or_insert(i);
            }
        }
        // Photo: nearest image walking up from the capture's folder to the library root.
        for e in lib.entries.iter_mut().filter(|e| e.image.is_none() && Path::new(&e.file).starts_with(&root)) {
            let mut dir = Path::new(&e.file).parent().map(Path::to_path_buf);
            while let Some(d) = dir {
                if let Some(Some(img)) = images.get(&d) {
                    e.image = Some(img.to_string_lossy().into_owned());
                    break;
                }
                if d == root {
                    break;
                }
                dir = d.parent().map(Path::to_path_buf);
            }
        }
    }
    lib
}

/// A photo from the library as a data URL.
pub fn image_data(path: &str) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let mime = match Path::new(path).extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "image/jpeg",
    };
    Some(format!("data:{mime};base64,{}", B64.encode(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_and_pack_names() {
        let text = r#"{"version":"0.5.4","metadata":{"name":"Express D 4","modeled_by":"tonejunkie","gear_make":"TrainWreck","gear_model":"TrainWreck","gear_type":"amp","tone_type":"t3k-unset","note":"a } in a string"},"architecture":"WaveNet","weights":[0.1,0.2]}"#;
        let m = read_metadata(text).unwrap();
        assert_eq!(m["name"], "Express D 4");
        assert_eq!(clean(m.get("tone_type")), "");
        assert_eq!(clean(m.get("gear_make")), "TrainWreck");
        assert_eq!(pack_name("Purple Plexis NAM A2 Pack"), "Purple Plexis");
        assert_eq!(pack_name("Twreck  Collection NAM A2 Pack"), "Twreck Collection");
        assert_eq!(pack_name("Tux Prince NAM A2 pack"), "Tux Prince");
    }

    #[test]
    fn scans_a_pack_folder() {
        let tmp = std::env::temp_dir().join(format!("amplens-nam-{}", std::process::id()));
        let pack = tmp.join("Test Amp NAM A2 Pack");
        fs::create_dir_all(pack.join("Directs")).unwrap();
        fs::write(pack.join("Test Amp.jpg"), [0xFF, 0xD8, 0xFF]).unwrap();
        fs::write(pack.join("Directs/Test D 1.nam"), r#"{"metadata":{"name":"Test D 1 Trainer","gear_model":"Fender Twin","gear_type":"amp"},"weights":[]}"#).unwrap();
        let lib = scan(&[tmp.to_string_lossy().into_owned()]);
        assert_eq!(lib.count(), 1);
        let e = lib.lookup("Test D 1 Trainer").unwrap();
        assert_eq!(e.pack, "Test Amp");
        assert_eq!(e.gear_model, "Fender Twin");
        assert!(e.image.as_deref().unwrap().ends_with("Test Amp.jpg"));
        assert!(lib.lookup("test d 1").is_some()); // the file name works too
        assert!(lib.contains_path(e.image.as_deref().unwrap()));
        fs::remove_dir_all(&tmp).ok();
    }
}
