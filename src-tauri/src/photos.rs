//! Photos the user adds to an amp: dropped files, images dragged from a browser,
//! or pasted from the clipboard. Stored as <app data>/photos/<MODEL KEY>.<ext>.

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use fractal_sysex::name_key;
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_BYTES: usize = 20 * 1024 * 1024;
const EXTS: [&str; 5] = ["jpg", "png", "webp", "gif", "avif"];

fn dir(config: &Path) -> PathBuf {
    config.join("photos")
}

fn find(config: &Path, model: &str) -> Option<PathBuf> {
    let key = name_key(model);
    EXTS.iter().map(|e| dir(config).join(format!("{key}.{e}"))).find(|p| p.exists())
}

/// Guess the image type from its first bytes.
fn sniff(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    match bytes {
        [0xFF, 0xD8, 0xFF, ..] => Some(("jpg", "image/jpeg")),
        [0x89, b'P', b'N', b'G', ..] => Some(("png", "image/png")),
        [b'G', b'I', b'F', b'8', ..] => Some(("gif", "image/gif")),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some(("webp", "image/webp")),
        [_, _, _, _, b'f', b't', b'y', b'p', b'a', b'v', b'i', b'f', ..] => Some(("avif", "image/avif")),
        _ => None,
    }
}

fn none_marker(config: &Path, model: &str) -> PathBuf {
    dir(config).join(format!("{}.none", name_key(model)))
}

/// The user's photo as a data: URL, or "none" if they chose to show no photo.
pub fn get(config: &Path, model: &str) -> Option<String> {
    if none_marker(config, model).exists() {
        return Some("none".into());
    }
    let path = find(config, model)?;
    let bytes = std::fs::read(&path).ok()?;
    let (_, mime) = sniff(&bytes)?;
    Some(format!("data:{mime};base64,{}", B64.encode(bytes)))
}

/// Show no photo for this model (hides a wrong default photo).
pub fn set_none(config: &Path, model: &str) -> Result<(), String> {
    std::fs::create_dir_all(dir(config)).map_err(|e| e.to_string())?;
    remove(config, model);
    std::fs::write(none_marker(config, model), b"").map_err(|e| e.to_string())
}

/// Keys of the models that have a user photo or a "no photo" choice.
pub fn list(config: &Path) -> Vec<String> {
    let mut keys: Vec<String> = std::fs::read_dir(dir(config))
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter_map(|e| {
                    let p = e.path();
                    let ext = p.extension()?.to_str()?.to_lowercase();
                    (ext == "none" || EXTS.contains(&ext.as_str())).then(|| p.file_stem()?.to_str().map(String::from))?
                })
                .collect()
        })
        .unwrap_or_default();
    keys.sort();
    keys.dedup();
    keys
}

/// Removed and replaced photos are kept here, one per model, so a slip can be undone.
fn deleted_dir(config: &Path) -> PathBuf {
    dir(config).join("Deleted")
}

fn find_deleted(config: &Path, model: &str) -> Option<PathBuf> {
    let key = name_key(model);
    EXTS.iter().map(|e| deleted_dir(config).join(format!("{key}.{e}"))).find(|p| p.exists())
}

/// Take the user's photo off this model. The file moves to photos/Deleted
/// (replacing any older copy for the same model) instead of being erased.
pub fn remove(config: &Path, model: &str) {
    let _ = std::fs::remove_file(none_marker(config, model));
    if find(config, model).is_none() {
        return;
    }
    let _ = std::fs::create_dir_all(deleted_dir(config));
    while let Some(old) = find_deleted(config, model) {
        if std::fs::remove_file(&old).is_err() {
            break;
        }
    }
    while let Some(p) = find(config, model) {
        let target = deleted_dir(config).join(p.file_name().unwrap_or_default());
        if std::fs::rename(&p, &target).is_err() && std::fs::remove_file(&p).is_err() {
            break;
        }
    }
}

/// Undo `remove` or `set_none`: bring back the last removed photo, if there is one.
pub fn restore(config: &Path, model: &str) -> Result<(), String> {
    let _ = std::fs::remove_file(none_marker(config, model));
    let Some(saved) = find_deleted(config, model) else { return Ok(()) };
    if find(config, model).is_some() {
        return Err("This model already has a new photo.".into());
    }
    let target = dir(config).join(saved.file_name().unwrap_or_default());
    std::fs::rename(&saved, &target).map_err(|e| e.to_string())
}

pub fn save_bytes(config: &Path, model: &str, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > MAX_BYTES {
        return Err("That image is too large (over 20 MB).".into());
    }
    let (ext, _) = sniff(bytes).ok_or("That isn't an image AmpLens can show (JPG, PNG, WebP, GIF or AVIF).")?;
    std::fs::create_dir_all(dir(config)).map_err(|e| e.to_string())?;
    remove(config, model);
    std::fs::write(dir(config).join(format!("{}.{ext}", name_key(model))), bytes).map_err(|e| e.to_string())
}

pub fn save_base64(config: &Path, model: &str, data: &str) -> Result<(), String> {
    // Accept both plain base64 and data: URLs.
    let b64 = data.split_once(";base64,").map(|(_, b)| b).unwrap_or(data);
    let bytes = B64.decode(b64.trim()).map_err(|_| "Could not read that image.".to_string())?;
    save_bytes(config, model, &bytes)
}

pub fn save_url(config: &Path, model: &str, url: &str) -> Result<(), String> {
    let url = url.trim();
    if let Some(rest) = url.strip_prefix("data:") {
        return save_base64(config, model, rest);
    }
    if let Some(path) = url.strip_prefix("file://") {
        let bytes = std::fs::read(percent_decode(path)).map_err(|e| e.to_string())?;
        return save_bytes(config, model, &bytes);
    }
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("That isn't an image link.".into());
    }
    let resp = ureq::get(url)
        .set("User-Agent", "Mozilla/5.0 (Macintosh) AmpLens")
        .timeout(std::time::Duration::from_secs(20))
        .call()
        .map_err(|e| format!("Could not download the image: {e}"))?;
    let mut bytes = Vec::new();
    resp.into_reader()
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    save_bytes(config, model, &bytes)
}

/// Paste: an image on the clipboard, or a link / file path to one.
pub fn paste(config: &Path, model: &str) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    if let Ok(img) = cb.get_image() {
        let mut png_bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut png_bytes, img.width as u32, img.height as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().map_err(|e| e.to_string())?;
            w.write_image_data(&img.bytes).map_err(|e| e.to_string())?;
        }
        return save_bytes(config, model, &png_bytes);
    }
    if let Ok(text) = cb.get_text() {
        let t = text.trim();
        if t.starts_with("http") || t.starts_with("data:") || t.starts_with("file://") {
            return save_url(config, model, t);
        }
        if t.starts_with('/') && Path::new(t).exists() {
            let bytes = std::fs::read(t).map_err(|e| e.to_string())?;
            return save_bytes(config, model, &bytes);
        }
    }
    Err("The clipboard has no image. In the browser, right-click the photo and choose Copy Image.".into())
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_get_replace_remove() {
        let tmp = std::env::temp_dir().join(format!("amplens-test-{}", std::process::id()));
        let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0];
        save_bytes(&tmp, "Plexi 2204", &png).unwrap();
        assert!(get(&tmp, "PLEXI 2204").unwrap().starts_with("data:image/png;base64,"));
        let jpg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 0];
        save_base64(&tmp, "Plexi 2204", &format!("data:image/jpeg;base64,{}", B64.encode(jpg))).unwrap();
        assert!(get(&tmp, "Plexi 2204").unwrap().starts_with("data:image/jpeg"));
        assert!(!dir(&tmp).join("PLEXI2204.png").exists(), "old photo should be replaced");
        assert!(save_bytes(&tmp, "Plexi 2204", b"not an image").is_err());
        assert_eq!(list(&tmp), vec!["PLEXI2204".to_string()]);
        set_none(&tmp, "Plexi 2204").unwrap();
        assert_eq!(get(&tmp, "Plexi 2204").as_deref(), Some("none"));
        save_bytes(&tmp, "Plexi 2204", &png).unwrap();
        assert!(get(&tmp, "Plexi 2204").unwrap().starts_with("data:image/png"), "a new photo clears 'none'");
        remove(&tmp, "Plexi 2204");
        assert!(get(&tmp, "Plexi 2204").is_none());
        assert!(list(&tmp).is_empty());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn decodes_file_urls() {
        assert_eq!(percent_decode("/Users/me/My%20Amp.jpg"), "/Users/me/My Amp.jpg");
    }
}

#[cfg(test)]
mod undo_tests {
    use super::*;

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 1, 2, 3, 4];
    const JPG: &[u8] = &[0xFF, 0xD8, 0xFF, 9, 9];

    #[test]
    fn removed_and_hidden_photos_can_be_brought_back() {
        let tmp = std::env::temp_dir().join(format!("amplens-photos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        save_bytes(&tmp, "Plexi 100W High", PNG).unwrap();
        remove(&tmp, "Plexi 100W High");
        assert!(get(&tmp, "Plexi 100W High").is_none());
        restore(&tmp, "Plexi 100W High").unwrap();
        assert!(get(&tmp, "Plexi 100W High").unwrap().starts_with("data:image/png"));

        set_none(&tmp, "Plexi 100W High").unwrap();
        assert_eq!(get(&tmp, "Plexi 100W High").as_deref(), Some("none"));
        restore(&tmp, "Plexi 100W High").unwrap();
        assert!(get(&tmp, "Plexi 100W High").unwrap().starts_with("data:image/png"));

        // Replacing a photo keeps the previous one too, and only the latest copy.
        save_bytes(&tmp, "Plexi 100W High", JPG).unwrap();
        remove(&tmp, "Plexi 100W High");
        restore(&tmp, "Plexi 100W High").unwrap();
        assert!(get(&tmp, "Plexi 100W High").unwrap().starts_with("data:image/jpeg"));
        assert_eq!(list(&tmp), vec![name_key("Plexi 100W High")]);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
