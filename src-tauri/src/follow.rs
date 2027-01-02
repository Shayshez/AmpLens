//! Follow the Fractal editor's window: match its height, sit against its side, and scale the
//! content with it (the editor zooms its whole window when it's resized).
//!
//! The editor's window is found by its app name (FM9-Edit, FM3-Edit, Axe-Edit III, AM4-Edit).
//! Reading another app's window position and size needs no permission on macOS or Windows.
//! AmpLens only moves when the editor's window has moved or changed size, so moving AmpLens
//! yourself isn't undone.
//!
//! "Come up with the editor": with Keep on top off, AmpLens floats while the editor (or AmpLens
//! itself) is the app in front, and drops just behind the front window when another app is.

use crate::engine::Shared;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The zoom AmpLens's content is at now, and the width it last gave itself (logical pixels).
static ZOOM: Mutex<(f64, f64)> = Mutex::new((1.0, 0.0));

pub fn current_zoom() -> f64 {
    ZOOM.lock().unwrap().0
}

/// Collapsed to a thin strip, and the width (logical pixels) to go back to.
static COLLAPSED: AtomicBool = AtomicBool::new(false);
static EXPANDED_W: Mutex<f64> = Mutex::new(0.0);
/// The strip's width at 100% (it scales with the content).
const STRIP_W: f64 = 44.0;
/// AmpLens's smallest size when open (as in tauri.conf.json).
const MIN_W: f64 = 300.0;
const MIN_H: f64 = 180.0;

/// Collapse to the strip or open again, size and place in one go: when AmpLens follows the
/// editor, it goes straight to its place at the editor's side (the follow thread then finds
/// nothing left to do).
pub fn set_collapsed(w: &tauri::WebviewWindow, on: bool, height: bool, dock: bool) {
    if COLLAPSED.swap(on, Ordering::SeqCst) == on {
        return;
    }
    let Ok(scale) = w.scale_factor() else { return };
    let Ok(inner) = w.inner_size() else { return };
    let (iw, ih) = (inner.width as f64 / scale, inner.height as f64 / scale);
    let zoom = current_zoom();
    let editor = if height || dock { editor_frame() } else { None };
    let resize = |width: f64| match editor {
        Some(e) => place(w, e, height, dock, Some(width)),
        None => {
            let _ = w.set_size(tauri::LogicalSize::new(width, ih));
        }
    };
    if on {
        *EXPANDED_W.lock().unwrap() = iw;
        // While collapsed, a width you give the window isn't a new width to scale from.
        ZOOM.lock().unwrap().1 = 0.0;
        window_buttons(w, false);
        let strip = (STRIP_W * zoom).round();
        let _ = w.set_min_size(Some(tauri::LogicalSize::new(strip, MIN_H)));
        resize(strip);
    } else {
        let back = *EXPANDED_W.lock().unwrap();
        if back > 0.0 {
            resize(back);
        }
        let _ = w.set_min_size(Some(tauri::LogicalSize::new(MIN_W, MIN_H)));
        window_buttons(w, true);
    }
}

fn is_collapsed() -> bool {
    COLLAPSED.load(Ordering::SeqCst)
}
use tauri::{AppHandle, Emitter, Manager};

/// A window's frame on screen: macOS in points (top-left origin), Windows in pixels.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

const EDITOR_NAMES: [&str; 4] = ["FM9-Edit", "FM3-Edit", "Axe-Edit III", "AM4-Edit"];

#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn is_editor(name: &str) -> bool {
    let n = name.trim().trim_end_matches(".exe").to_ascii_lowercase();
    EDITOR_NAMES.iter().any(|e| n.starts_with(&e.to_ascii_lowercase()))
}

/// Whether the editor's window can be seen.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
enum EditorState {
    Visible,
    /// Running, but its window is minimized (or hidden, or on another Space on a Mac).
    Away,
    Closed,
}

/// Which app is in front.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
enum Front {
    Editor,
    Us,
    Other,
}

pub fn start(app: AppHandle, shared: Arc<Shared>) {
    std::thread::spawn(move || {
        let mut last: Option<Frame> = None;
        let mut last_opts = (false, false, false, 0.0, false);
        // Some(true) = floating because the editor or AmpLens is in front; Some(false) = behind.
        let mut raised: Option<bool> = None;
        let mut tick = 0u32;
        let mut editor_was = EditorState::Closed;
        let mut we_minimized = false;
        // When the editor was last seen on screen (tick), and its frame one tick ago.
        let mut last_visible: Option<u32> = None;
        let mut prev_sample: Option<Frame> = None;
        loop {
            std::thread::sleep(Duration::from_millis(100));
            tick = tick.wrapping_add(1);
            let (height, dock, scale, reference, base_width, with_editor, on_top, min_with) = {
                let s = shared.settings.lock().unwrap();
                (
                    s.match_editor_height,
                    s.dock_to_editor,
                    s.scale_with_editor,
                    s.editor_ref_height,
                    s.base_width,
                    s.with_editor,
                    s.always_on_top,
                    s.minimize_with_editor,
                )
            };
            let scale = scale && reference > 0.0;
            let Some(w) = app.get_webview_window("main") else { continue };

            // Come up with the editor (checked every 100 ms, so switching apps feels immediate).
            // (Not while minimized with the editor: reordering a minimized window can bring it back.)
            if we_minimized {
                // leave it alone until it comes back
            } else if with_editor && !on_top {
                if let Some((front, id)) = front_app() {
                    let up = front != Front::Other;
                    if raised != Some(up) {
                        raised = Some(up);
                        let _ = w.set_always_on_top(up);
                        if !up {
                            lower_below(&w, id);
                        }
                    }
                }
            } else if raised.take().is_some() {
                let _ = w.set_always_on_top(on_top);
            }

            // Minimize with the editor, and come back with it. Only on a change, so bringing
            // AmpLens back yourself while the editor is minimized isn't undone. macOS only says the
            // editor's window is gone once its own Dock animation is over, so AmpLens follows right
            // after it: checked every 100 ms to keep that gap short.
            //
            // While the editor's window flies to the Dock, macOS reports it shrinking, then briefly
            // not at all, then minimized. So "Away" counts if the editor was on screen in the last
            // 2 seconds, even with a moment of "not there" in between.
            if min_with {
                let now = editor_state();
                if now == EditorState::Visible {
                    last_visible = Some(tick);
                }
                let recently_visible = last_visible.is_some_and(|t| tick.wrapping_sub(t) <= 20);
                if now != editor_was {
                    if now == EditorState::Away && editor_was != EditorState::Away && recently_visible {
                        if !w.is_minimized().unwrap_or(false) {
                            // A window kept on top may not go to the Dock: drop that first.
                            let _ = w.set_always_on_top(false);
                            let _ = w.minimize();
                            we_minimized = true;
                        }
                    } else if now == EditorState::Visible && we_minimized {
                        let _ = w.unminimize();
                        we_minimized = false;
                        // Back on top as the settings say (Come up with the editor decides again).
                        if with_editor && !on_top {
                            raised = None;
                        } else {
                            let _ = w.set_always_on_top(on_top);
                        }
                    }
                    editor_was = now;
                }
            } else {
                editor_was = EditorState::Closed;
                we_minimized = false;
                last_visible = None;
            }

            // The editor's frame, used only once it has held still for a tick (100 ms). While it
            // flies to or from the Dock (or while you drag it), its frame changes every moment,
            // and AmpLens shouldn't chase it.
            let sample = if height || dock || scale { editor_frame() } else { None };
            let steady = sample.is_some() && sample == prev_sample;
            prev_sample = sample;

            // Scaling just turned off: back to normal size.
            if !scale && last_opts.2 {
                let (_, base) = reset_zoom(&w, base_width);
                if base > 0.0 {
                    let h = w.inner_size().map(|s| s.height as f64 / w.scale_factor().unwrap_or(1.0)).unwrap_or(0.0);
                    let _ = w.set_size(tauri::LogicalSize::new(base, h));
                }
                last_opts.2 = false;
            }
            let collapsed = is_collapsed();
            let opts = (height, dock, scale, reference, collapsed);
            if !height && !dock && !scale {
                last = None;
                last_opts = opts;
                continue;
            }
            let Some(editor) = sample.filter(|_| steady) else { continue };
            // Act when the editor moved or was resized, or an option changed.
            if last_opts == opts && last == Some(editor) {
                continue;
            }
            let just_opened = last_opts.4 && !collapsed;
            last_opts = opts;
            last = Some(editor);
            let mut width = if scale && !collapsed { apply_zoom(&w, &shared, editor.h / reference, base_width) } else { None };
            if collapsed {
                width = Some((STRIP_W * current_zoom()).round());
            } else if just_opened && width.is_none() {
                let back = *EXPANDED_W.lock().unwrap();
                if back > 0.0 {
                    width = Some(back);
                }
            }
            place(&w, editor, height, dock, width);
        }
    });
}

/// Zoom the content to `zoom` and return the width (logical pixels) that goes with it.
/// If you resized AmpLens yourself since the last zoom, your width becomes the new base.
fn apply_zoom(w: &tauri::WebviewWindow, shared: &Shared, zoom: f64, base_width: f64) -> Option<f64> {
    let zoom = zoom.clamp(0.5, 3.0);
    let scale = w.scale_factor().ok()?;
    let now_w = w.inner_size().ok()?.width as f64 / scale;
    let (old_zoom, set_w) = *ZOOM.lock().unwrap();
    let mut base = if base_width > 0.0 { base_width } else { now_w / old_zoom };
    if set_w > 0.0 && (now_w - set_w).abs() > 3.0 {
        base = now_w / old_zoom;
        shared.settings.lock().unwrap().base_width = base;
    }
    if (zoom - old_zoom).abs() > 0.004 {
        let _ = w.set_zoom(zoom);
        let _ = w.emit("zoom", zoom);
    }
    let width = (base * zoom).round();
    *ZOOM.lock().unwrap() = (zoom, width);
    Some(width)
}

fn reset_zoom(w: &tauri::WebviewWindow, base_width: f64) -> (f64, f64) {
    let _ = w.set_zoom(1.0);
    let _ = w.emit("zoom", 1.0);
    *ZOOM.lock().unwrap() = (1.0, 0.0);
    (1.0, base_width)
}

/// `width`: the content width to set, in logical pixels (when scaling with the editor).
fn place(w: &tauri::WebviewWindow, editor: Frame, height: bool, dock: bool, width: Option<f64>) {
    // Work in the units the editor's frame comes in: points on macOS, pixels on Windows.
    let mac = cfg!(target_os = "macos");
    let Ok(scale) = w.scale_factor() else { return };
    let k = if mac { scale } else { 1.0 };
    let (Ok(outer), Ok(inner), Ok(pos)) = (w.outer_size(), w.inner_size(), w.outer_position()) else { return };
    let frame_w = outer.width.saturating_sub(inner.width) as f64 / k;
    // The width AmpLens will have: in the editor's units (points on macOS, pixels on Windows).
    let new_inner_w = width.map(|lw| if mac { lw } else { lw * scale }).unwrap_or(inner.width as f64 / k);
    let out_w = new_inner_w + frame_w;
    let chrome = outer.height.saturating_sub(inner.height) as f64 / k;
    // Windows 10/11 windows have invisible resize borders (about 7 px left, right and bottom):
    // the editor's frame is its visible edge, so line up AmpLens's visible edge, not its outer one.
    let (il, it, ir, ib) = invisible_borders(w);
    let vis_w = out_w - il - ir;
    let mut x = pos.x as f64 / k;
    let mut y = pos.y as f64 / k;
    if height || dock {
        y = editor.y - it;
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
        x = if right + vis_w <= screen_right + 1.0 { right - il } else { editor.x - vis_w - il };
    }
    if (height && editor.h > 200.0) || width.is_some() {
        let visible_chrome = chrome - it - ib;
        let inner_h = if height && editor.h > 200.0 { (editor.h - visible_chrome).max(200.0) } else { inner.height as f64 / k };
        let inner_w = new_inner_w;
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

/// How far AmpLens's outer frame reaches past its visible edge: left, top, right, bottom, in
/// pixels. Only Windows has such invisible borders.
#[cfg(target_os = "windows")]
fn invisible_borders(w: &tauri::WebviewWindow) -> (f64, f64, f64, f64) {
    use win::*;
    let Ok(h) = w.hwnd() else { return (0.0, 0.0, 0.0, 0.0) };
    let hwnd = h.0 as isize;
    let (mut outer, mut vis) = (Rect::default(), Rect::default());
    unsafe {
        if GetWindowRect(hwnd, &mut outer) == 0
            || DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut vis as *mut Rect as *mut _, 16) != 0
        {
            return (0.0, 0.0, 0.0, 0.0);
        }
    }
    let d = |a: i32, b: i32| ((a - b) as f64).clamp(0.0, 30.0);
    (d(vis.left, outer.left), d(vis.top, outer.top), d(outer.right, vis.right), d(outer.bottom, vis.bottom))
}

#[cfg(not(target_os = "windows"))]
fn invisible_borders(_w: &tauri::WebviewWindow) -> (f64, f64, f64, f64) {
    (0.0, 0.0, 0.0, 0.0)
}

/// Show or hide the window's own buttons (they don't fit on the strip).
#[cfg(target_os = "macos")]
fn window_buttons(w: &tauri::WebviewWindow, show: bool) {
    use mac::*;
    let Ok(ns) = w.ns_window() else { return };
    let ns = ns as usize;
    let _ = w.run_on_main_thread(move || unsafe {
        let button: unsafe extern "C" fn(Id, Sel, usize) -> Id = std::mem::transmute(objc_msgSend as *const ());
        let hide: unsafe extern "C" fn(Id, Sel, bool) = std::mem::transmute(objc_msgSend as *const ());
        // Close, minimize, zoom
        for kind in 0..3usize {
            let b = button(ns as Id, sel_registerName(c"standardWindowButton:".as_ptr()), kind);
            if !b.is_null() {
                hide(b, sel_registerName(c"setHidden:".as_ptr()), !show);
            }
        }
    });
}

/// Windows: the title bar is wider than the strip, so the strip has none.
#[cfg(not(target_os = "macos"))]
fn window_buttons(w: &tauri::WebviewWindow, show: bool) {
    let _ = w.set_decorations(show);
}

// ---------------------------------------------------------------- macOS

#[cfg(target_os = "macos")]
pub fn editor_frame() -> Option<Frame> {
    find_editor(mac::K_ON_SCREEN_ONLY | mac::K_EXCLUDE_DESKTOP)
}

#[cfg(target_os = "macos")]
fn editor_state() -> EditorState {
    if editor_frame().is_some() {
        EditorState::Visible
    } else if find_editor(0).is_some() {
        // All windows, also the ones not on screen: minimized, hidden, or on another Space.
        EditorState::Away
    } else {
        EditorState::Closed
    }
}

#[cfg(target_os = "macos")]
fn find_editor(options: u32) -> Option<Frame> {
    use mac::*;
    use std::ffi::{c_void, CStr};
    unsafe {
        let list = CGWindowListCopyWindowInfo(options, 0);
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

/// The app in front, with its process id.
#[cfg(target_os = "macos")]
fn front_app() -> Option<(Front, isize)> {
    use mac::*;
    use std::ffi::{c_char, CStr};
    unsafe {
        let pool = objc_autoreleasePoolPush();
        let found = (|| {
            let send: unsafe extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as *const ());
            let send_i32: unsafe extern "C" fn(Id, Sel) -> i32 = std::mem::transmute(objc_msgSend as *const ());
            let send_str: unsafe extern "C" fn(Id, Sel) -> *const c_char =
                std::mem::transmute(objc_msgSend as *const ());
            let class = objc_getClass(c"NSWorkspace".as_ptr());
            if class.is_null() {
                return None;
            }
            let ws = send(class, sel_registerName(c"sharedWorkspace".as_ptr()));
            if ws.is_null() {
                return None;
            }
            let app = send(ws, sel_registerName(c"frontmostApplication".as_ptr()));
            if app.is_null() {
                return None;
            }
            let pid = send_i32(app, sel_registerName(c"processIdentifier".as_ptr()));
            if pid as u32 == std::process::id() {
                return Some((Front::Us, pid as isize));
            }
            let name = send(app, sel_registerName(c"localizedName".as_ptr()));
            let text = if name.is_null() { std::ptr::null() } else { send_str(name, sel_registerName(c"UTF8String".as_ptr())) };
            let editor = !text.is_null() && is_editor(&CStr::from_ptr(text).to_string_lossy());
            Some((if editor { Front::Editor } else { Front::Other }, pid as isize))
        })();
        objc_autoreleasePoolPop(pool);
        found
    }
}

/// Put AmpLens just behind the front window of the app with process id `pid`.
#[cfg(target_os = "macos")]
fn lower_below(w: &tauri::WebviewWindow, pid: isize) {
    use mac::*;
    use std::ffi::c_void;
    let Some(number) = (unsafe {
        let list = CGWindowListCopyWindowInfo(K_ON_SCREEN_ONLY | K_EXCLUDE_DESKTOP, 0);
        if list.is_null() {
            None
        } else {
            let mut found = None;
            for i in 0..CFArrayGetCount(list) {
                let d = CFArrayGetValueAtIndex(list, i);
                let get = |key: Ref| {
                    let v = CFDictionaryGetValue(d, key);
                    let mut n: i32 = -1;
                    if !v.is_null() {
                        CFNumberGetValue(v, NUMBER_SINT32, &mut n as *mut i32 as *mut c_void);
                    }
                    n
                };
                // The list is front to back: the first normal window of that app is its front one.
                if get(kCGWindowOwnerPID) as isize == pid && get(kCGWindowLayer) == 0 {
                    found = Some(get(kCGWindowNumber));
                    break;
                }
            }
            CFRelease(list);
            found
        }
    }) else {
        return; // that app has no window on screen (the desktop, say): leave AmpLens where it is
    };
    let Ok(ns) = w.ns_window() else { return };
    let ns = ns as usize;
    // After set_always_on_top (queued on the main thread before this).
    let _ = w.run_on_main_thread(move || unsafe {
        let order: unsafe extern "C" fn(Id, Sel, isize, isize) = std::mem::transmute(objc_msgSend as *const ());
        // NSWindowBelow = -1
        order(ns as Id, sel_registerName(c"orderWindow:relativeTo:".as_ptr()), -1, number as isize);
    });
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
        pub static kCGWindowOwnerPID: Ref;
        pub static kCGWindowNumber: Ref;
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

    pub type Id = *mut c_void;
    pub type Sel = *const c_void;
    #[link(name = "objc")]
    extern "C" {
        pub fn objc_getClass(name: *const std::ffi::c_char) -> Id;
        pub fn sel_registerName(name: *const std::ffi::c_char) -> Sel;
        pub fn objc_msgSend();
        pub fn objc_autoreleasePoolPush() -> *mut c_void;
        pub fn objc_autoreleasePoolPop(pool: *mut c_void);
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
        let Some(exe) = exe_name(pid) else { return 1 };
        if !is_editor(&exe) {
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

/// Visible, minimized, or not running.
#[cfg(target_os = "windows")]
fn editor_state() -> EditorState {
    use win::*;
    struct Seen {
        visible: bool,
        minimized: bool,
    }
    unsafe extern "system" fn each(hwnd: isize, lparam: isize) -> i32 {
        let seen = &mut *(lparam as *mut Seen);
        if IsWindowVisible(hwnd) == 0 || GetWindow(hwnd, GW_OWNER) != 0 {
            return 1;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if !exe_name(pid).map(|e| is_editor(&e)).unwrap_or(false) {
            return 1;
        }
        if IsIconic(hwnd) != 0 {
            seen.minimized = true;
        } else {
            let mut r = Rect::default();
            if GetWindowRect(hwnd, &mut r) != 0 && r.right - r.left > 300 && r.bottom - r.top > 200 {
                seen.visible = true;
            }
        }
        1
    }
    let mut seen = Seen { visible: false, minimized: false };
    unsafe {
        EnumWindows(each, &mut seen as *mut Seen as isize);
    }
    if seen.visible {
        EditorState::Visible
    } else if seen.minimized {
        EditorState::Away
    } else {
        EditorState::Closed
    }
}

/// The file name of process `pid`'s program ("FM9-Edit.exe").
#[cfg(target_os = "windows")]
unsafe fn exe_name(pid: u32) -> Option<String> {
    use win::*;
    let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if proc == 0 {
        return None;
    }
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &mut len);
    CloseHandle(proc);
    if ok == 0 {
        return None;
    }
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    Some(path.rsplit(['\\', '/']).next().unwrap_or("").to_string())
}

/// The app in front, with its front window.
#[cfg(target_os = "windows")]
fn front_app() -> Option<(Front, isize)> {
    use win::*;
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd == 0 {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == GetCurrentProcessId() {
            return Some((Front::Us, hwnd));
        }
        let editor = exe_name(pid).map(|e| is_editor(&e)).unwrap_or(false);
        Some((if editor { Front::Editor } else { Front::Other }, hwnd))
    }
}

/// Put AmpLens just behind the window `front`.
#[cfg(target_os = "windows")]
fn lower_below(w: &tauri::WebviewWindow, front: isize) {
    use win::*;
    let Ok(h) = w.hwnd() else { return };
    let ours = h.0 as isize;
    // After set_always_on_top (queued on the main thread before this).
    let _ = w.run_on_main_thread(move || unsafe {
        SetWindowPos(ours, front, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    });
}

#[cfg(target_os = "windows")]
mod win {
    use std::ffi::c_void;
    pub const GW_OWNER: u32 = 4;
    pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    pub const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;
    pub const SWP_NOSIZE: u32 = 0x0001;
    pub const SWP_NOMOVE: u32 = 0x0002;
    pub const SWP_NOACTIVATE: u32 = 0x0010;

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
        pub fn GetForegroundWindow() -> isize;
        pub fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        pub fn QueryFullProcessImageNameW(proc: isize, flags: u32, name: *mut u16, size: *mut u32) -> i32;
        pub fn CloseHandle(h: isize) -> i32;
        pub fn GetCurrentProcessId() -> u32;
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

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn editor_state() -> EditorState {
    EditorState::Closed
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn front_app() -> Option<(Front, isize)> {
    None
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn lower_below(_w: &tauri::WebviewWindow, _front: isize) {}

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
