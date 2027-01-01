//! Follow the Fractal editor's window: match its height and, if asked, sit against its side.
//!
//! The editor's window is found by its app name (FM9-Edit, FM3-Edit, Axe-Edit III, AM4-Edit).
//! Reading another app's window position and size needs no permission on macOS or Windows.
//! AmpLens only moves when the editor's window has moved or changed size, so moving AmpLens
//! yourself isn't undone.

use crate::engine::Shared;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// A window's frame on screen: macOS in points (top-left origin), Windows in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

const EDITOR_NAMES: [&str; 4] = ["FM9-Edit", "FM3-Edit", "Axe-Edit III", "AM4-Edit"];

fn is_editor(name: &str) -> bool {
    let n = name.trim().trim_end_matches(".exe").to_ascii_lowercase();
    EDITOR_NAMES.iter().any(|e| n.starts_with(&e.to_ascii_lowercase()))
}

pub fn start(app: AppHandle, shared: Arc<Shared>) {
    std::thread::spawn(move || {
        let mut last: Option<Frame> = None;
        let mut was_on = false;
        loop {
            std::thread::sleep(Duration::from_millis(400));
            let (height, dock) = {
                let s = shared.settings.lock().unwrap();
                (s.match_editor_height, s.dock_to_editor)
            };
            if !height && !dock {
                was_on = false;
                last = None;
                continue;
            }
            let Some(editor) = editor_frame() else { continue };
            // Act when the editor moved or was resized, or the option was just turned on.
            if was_on && last == Some(editor) {
                continue;
            }
            was_on = true;
            last = Some(editor);
            if let Some(w) = app.get_webview_window("main") {
                place(&w, editor, height, dock);
            }
        }
    });
}

fn place(w: &tauri::WebviewWindow, editor: Frame, height: bool, dock: bool) {
    // Work in the units the editor's frame comes in: points on macOS, pixels on Windows.
    let mac = cfg!(target_os = "macos");
    let Ok(scale) = w.scale_factor() else { return };
    let k = if mac { scale } else { 1.0 };
    let (Ok(outer), Ok(inner), Ok(pos)) = (w.outer_size(), w.inner_size(), w.outer_position()) else { return };
    let out_w = outer.width as f64 / k;
    let chrome = outer.height.saturating_sub(inner.height) as f64 / k;
    let mut x = pos.x as f64 / k;
    let mut y = pos.y as f64 / k;
    if height || dock {
        y = editor.y;
    }
    if dock {
        let right = editor.x + editor.w;
        // The right edge of the screen the editor's right edge is on.
        let screen_right = w
            .available_monitors()
            .ok()
            .and_then(|ms| {
                ms.into_iter()
                    .map(|m| {
                        let f = if mac { m.scale_factor() } else { 1.0 };
                        (m.position().x as f64 / f, (m.position().x as f64 + m.size().width as f64) / f)
                    })
                    .find(|(l, r)| right >= *l && right < *r + 1.0)
                    .map(|(_, r)| r)
            })
            .unwrap_or(f64::MAX);
        // Against the editor's right edge, or its left edge if AmpLens doesn't fit on the right.
        x = if right + out_w <= screen_right + 1.0 { right } else { editor.x - out_w };
    }
    if height && editor.h > 200.0 {
        let inner_h = (editor.h - chrome).max(200.0);
        let inner_w = inner.width as f64 / k;
        if mac {
            let _ = w.set_size(tauri::LogicalSize::new(inner_w, inner_h));
        } else {
            let _ = w.set_size(tauri::PhysicalSize::new(inner_w.round() as u32, inner_h.round() as u32));
        }
    }
    if mac {
        let _ = w.set_position(tauri::LogicalPosition::new(x, y));
    } else {
        let _ = w.set_position(tauri::PhysicalPosition::new(x.round() as i32, y.round() as i32));
    }
}

// ---------------------------------------------------------------- macOS

#[cfg(target_os = "macos")]
pub fn editor_frame() -> Option<Frame> {
    use mac::*;
    use std::ffi::{c_void, CStr};
    unsafe {
        let list = CGWindowListCopyWindowInfo(K_ON_SCREEN_ONLY | K_EXCLUDE_DESKTOP, 0);
        if list.is_null() {
            return None;
        }
        let mut best: Option<Frame> = None;
        for i in 0..CFArrayGetCount(list) {
            let d = CFArrayGetValueAtIndex(list, i);
            let owner = CFDictionaryGetValue(d, kCGWindowOwnerName);
            if owner.is_null() {
                continue;
            }
            let mut buf = [0i8; 256];
            if CFStringGetCString(owner, buf.as_mut_ptr(), buf.len() as isize, UTF8) == 0 {
                continue;
            }
            let name = CStr::from_ptr(buf.as_ptr()).to_string_lossy();
            if !is_editor(&name) {
                continue;
            }
            // Normal windows only (layer 0): not menus, tooltips or the menu bar icon.
            let layer = CFDictionaryGetValue(d, kCGWindowLayer);
            let mut l: i32 = -1;
            if !layer.is_null() {
                CFNumberGetValue(layer, NUMBER_SINT32, &mut l as *mut i32 as *mut c_void);
            }
            if l != 0 {
                continue;
            }
            let bounds = CFDictionaryGetValue(d, kCGWindowBounds);
            let mut r = CGRect::default();
            if bounds.is_null() || !CGRectMakeWithDictionaryRepresentation(bounds, &mut r) {
                continue;
            }
            let f = Frame { x: r.x, y: r.y, w: r.w, h: r.h };
            // The list is front to back: the first big window is the editor's main one.
            if f.w > 300.0 && f.h > 200.0 && best.is_none() {
                best = Some(f);
            }
        }
        CFRelease(list);
        best
    }
}

#[cfg(target_os = "macos")]
#[allow(non_upper_case_globals)]
mod mac {
    use std::ffi::c_void;
    pub type Ref = *const c_void;
    pub const K_ON_SCREEN_ONLY: u32 = 1 << 0;
    pub const K_EXCLUDE_DESKTOP: u32 = 1 << 4;
    pub const UTF8: u32 = 0x0800_0100;
    pub const NUMBER_SINT32: isize = 3;

    #[repr(C)]
    #[derive(Default)]
    pub struct CGRect {
        pub x: f64,
        pub y: f64,
        pub w: f64,
        pub h: f64,
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        pub static kCGWindowOwnerName: Ref;
        pub static kCGWindowBounds: Ref;
        pub static kCGWindowLayer: Ref;
        pub fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> Ref;
        pub fn CGRectMakeWithDictionaryRepresentation(dict: Ref, rect: *mut CGRect) -> bool;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        pub fn CFArrayGetCount(a: Ref) -> isize;
        pub fn CFArrayGetValueAtIndex(a: Ref, i: isize) -> Ref;
        pub fn CFDictionaryGetValue(d: Ref, key: Ref) -> Ref;
        pub fn CFStringGetCString(s: Ref, buf: *mut i8, size: isize, encoding: u32) -> u8;
        pub fn CFNumberGetValue(n: Ref, kind: isize, out: *mut c_void) -> u8;
        pub fn CFRelease(r: Ref);
    }
}

// ---------------------------------------------------------------- Windows

#[cfg(target_os = "windows")]
pub fn editor_frame() -> Option<Frame> {
    use win::*;
    struct Found(Option<Frame>);
    unsafe extern "system" fn each(hwnd: isize, lparam: isize) -> i32 {
        let found = &mut *(lparam as *mut Found);
        if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 || GetWindow(hwnd, GW_OWNER) != 0 {
            return 1;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc == 0 {
            return 1;
        }
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(proc);
        if ok == 0 {
            return 1;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let exe = path.rsplit(['\\', '/']).next().unwrap_or("");
        if !is_editor(exe) {
            return 1;
        }
        // The frame as drawn (without Windows 10/11's invisible resize border).
        let mut r = Rect::default();
        if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut Rect as *mut _, 16) != 0
            && GetWindowRect(hwnd, &mut r) == 0
        {
            return 1;
        }
        let f = Frame { x: r.left as f64, y: r.top as f64, w: (r.right - r.left) as f64, h: (r.bottom - r.top) as f64 };
        if f.w > 300.0 && f.h > 200.0 {
            found.0 = Some(f);
            return 0; // windows come front to back: the first one is enough
        }
        1
    }
    let mut found = Found(None);
    unsafe {
        EnumWindows(each, &mut found as *mut Found as isize);
    }
    found.0
}

#[cfg(target_os = "windows")]
mod win {
    use std::ffi::c_void;
    pub const GW_OWNER: u32 = 4;
    pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    pub const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;

    #[repr(C)]
    #[derive(Default)]
    pub struct Rect {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        pub fn EnumWindows(cb: unsafe extern "system" fn(isize, isize) -> i32, lparam: isize) -> i32;
        pub fn IsWindowVisible(hwnd: isize) -> i32;
        pub fn IsIconic(hwnd: isize) -> i32;
        pub fn GetWindow(hwnd: isize, cmd: u32) -> isize;
        pub fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        pub fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        pub fn QueryFullProcessImageNameW(proc: isize, flags: u32, name: *mut u16, size: *mut u32) -> i32;
        pub fn CloseHandle(h: isize) -> i32;
    }
    #[link(name = "dwmapi")]
    extern "system" {
        pub fn DwmGetWindowAttribute(hwnd: isize, attr: u32, out: *mut c_void, size: u32) -> i32;
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn editor_frame() -> Option<Frame> {
    None
}

#[cfg(test)]
mod tests {
    use super::is_editor;

    #[test]
    fn knows_the_editors_by_name() {
        assert!(is_editor("FM9-Edit"));
        assert!(is_editor("FM9-Edit.exe"));
        assert!(is_editor("Axe-Edit III"));
        assert!(is_editor("fm3-edit"));
        assert!(!is_editor("AmpLens"));
        assert!(!is_editor("Logic Pro"));
    }
}
