// AmpLens - created by Shay Shezifi (https://synthesis.guru). MIT License.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod db;
mod engine;
mod follow;
mod link;
mod nam;
mod photos;
mod update;

use engine::{AppState, Settings, Shared};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

fn config_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok()
}

fn load_settings(app: &AppHandle) -> Settings {
    config_dir(app)
        .and_then(|d| std::fs::read_to_string(d.join("settings.json")).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_settings(app: &AppHandle, s: &Settings) {
    if let Some(d) = config_dir(app) {
        let _ = std::fs::create_dir_all(&d);
        if let Ok(t) = serde_json::to_string_pretty(s) {
            let _ = std::fs::write(d.join("settings.json"), t);
        }
    }
}

#[tauri::command]
fn get_state(shared: State<Arc<Shared>>) -> AppState {
    shared.state.lock().unwrap().clone()
}

#[tauri::command]
fn get_settings(shared: State<Arc<Shared>>) -> Settings {
    shared.settings.lock().unwrap().clone()
}

#[tauri::command]
fn set_settings(app: AppHandle, shared: State<Arc<Shared>>, settings: Settings) {
    // With "Come up with the editor", the follow thread decides when AmpLens is on top.
    if settings.always_on_top || !settings.with_editor {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.set_always_on_top(settings.always_on_top);
        }
    }
    save_settings(&app, &settings);
    *shared.settings.lock().unwrap() = settings;
}

// ---------- following the editor's window ----------

/// The editor's window size now (points on macOS, pixels on Windows), if it's open.
#[tauri::command]
fn editor_size() -> Option<follow::Frame> {
    follow::editor_frame()
}

/// Take the editor's current height as its 1:1 size, and AmpLens's current width as its
/// width at 100%. Returns the updated settings.
#[tauri::command]
fn calibrate_editor(app: AppHandle, shared: State<Arc<Shared>>) -> Result<Settings, String> {
    let frame = follow::editor_frame().ok_or("Open FM9-Edit (or FM3-Edit, Axe-Edit III) first.")?;
    let width = app
        .get_webview_window("main")
        .and_then(|w| Some(w.inner_size().ok()?.width as f64 / w.scale_factor().ok()?))
        .unwrap_or(0.0);
    let mut s = shared.settings.lock().unwrap().clone();
    s.editor_ref_height = frame.h;
    s.base_width = (width / follow::current_zoom()).round();
    save_settings(&app, &s);
    *shared.settings.lock().unwrap() = s.clone();
    Ok(s)
}

/// For Settings > About: the app's version and the computer it runs on.
#[tauri::command]
fn app_info(app: AppHandle) -> serde_json::Value {
    serde_json::json!({
        "version": app.package_info().version.to_string(),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
    })
}

/// Is a newer version out? Asks GitHub for the latest release. Runs off the UI thread.
#[tauri::command]
async fn check_update(app: AppHandle, shared: State<'_, Arc<Shared>>) -> Result<update::Update, String> {
    let current = app.package_info().version.to_string();
    let betas = shared.settings.lock().unwrap().beta_updates;
    tauri::async_runtime::spawn_blocking(move || update::check(&current, betas))
        .await
        .map_err(|e| e.to_string())?
}

/// Load a DynaCab into the first Cab block (Settings > Unit must allow it).
#[tauri::command]
fn load_dynacab(shared: State<Arc<Shared>>, name: String) -> Result<usize, String> {
    engine::load_dynacab(&shared, &name)
}

/// Put back what the last Load replaced.
#[tauri::command]
fn undo_dynacab(shared: State<Arc<Shared>>) -> Result<(), String> {
    engine::undo_dynacab(&shared)
}

/// Collapse AmpLens to a thin strip, or open it again.
#[tauri::command]
fn set_collapsed(app: AppHandle, shared: State<Arc<Shared>>, collapsed: bool) {
    let (height, dock) = {
        let s = shared.settings.lock().unwrap();
        (s.match_editor_height, s.dock_to_editor)
    };
    if let Some(w) = app.get_webview_window("main") {
        follow::set_collapsed(&w, collapsed, height, dock);
    }
}

// ---------- NAM library ----------

#[derive(serde::Serialize)]
struct NamStatus {
    folders: Vec<String>,
    count: usize,
    settings: Settings,
}

fn nam_status(shared: &Shared) -> NamStatus {
    // Lock once: a second lock in the same statement would wait forever for the first.
    let (folders, count) = {
        let lib = shared.nam.lock().unwrap();
        (lib.folders.clone(), lib.count())
    };
    let settings = shared.settings.lock().unwrap().clone();
    NamStatus { folders, count, settings }
}

/// Scan the NAM folders again (in the background: a large library takes a moment).
fn rescan_nam_in_background(app: AppHandle, shared: Arc<Shared>) {
    std::thread::spawn(move || {
        let folders = shared.settings.lock().unwrap().nam_folders.clone();
        let lib = nam::scan(&folders);
        *shared.nam.lock().unwrap() = lib;
        engine::refresh_nam_info(&app, &shared);
        let _ = tauri::Emitter::emit(&app, "nam", ());
    });
}

#[tauri::command]
async fn get_nam_status(shared: State<'_, Arc<Shared>>) -> Result<NamStatus, String> {
    Ok(nam_status(&shared))
}

#[tauri::command]
async fn add_nam_folder(app: AppHandle, shared: State<'_, Arc<Shared>>) -> Result<NamStatus, String> {
    let picked = app.dialog().file().set_title("Choose a folder with .nam captures").blocking_pick_folder();
    if let Some(p) = picked.and_then(|p| p.into_path().ok()) {
        let p = p.to_string_lossy().into_owned();
        let settings = {
            let mut s = shared.settings.lock().unwrap();
            if !s.nam_folders.contains(&p) {
                s.nam_folders.push(p);
            }
            s.clone()
        };
        save_settings(&app, &settings);
        rescan_nam_in_background(app.clone(), shared.inner().clone());
    }
    Ok(nam_status(&shared))
}

#[tauri::command]
fn remove_nam_folder(app: AppHandle, shared: State<Arc<Shared>>, folder: String) -> NamStatus {
    let settings = {
        let mut s = shared.settings.lock().unwrap();
        s.nam_folders.retain(|f| f != &folder);
        s.clone()
    };
    save_settings(&app, &settings);
    rescan_nam_in_background(app, shared.inner().clone());
    nam_status(&shared)
}

#[tauri::command]
fn rescan_nam(app: AppHandle, shared: State<Arc<Shared>>) {
    rescan_nam_in_background(app, shared.inner().clone());
}

/// A photo from a NAM folder, as a data URL (only files inside the NAM folders).
#[tauri::command]
fn get_nam_image(shared: State<Arc<Shared>>, path: String) -> Option<String> {
    if !shared.nam.lock().unwrap().contains_path(&path) {
        return None;
    }
    nam::image_data(&path)
}

/// Read the models once (they are not polled, see engine.rs).
#[tauri::command]
fn refresh_models(shared: State<Arc<Shared>>) {
    shared.refresh.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// Put text on the clipboard (more reliable than the webview's clipboard API).
#[tauri::command]
fn copy_text(text: String) -> Result<(), String> {
    arboard::Clipboard::new()
        .and_then(|mut c| c.set_text(text))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_ports() -> Vec<String> {
    engine::list_input_ports()
}

/// Folder where users can drop amps.user.json to add or correct entries.
#[tauri::command]
fn open_data_folder(app: AppHandle) {
    if let Some(d) = config_dir(&app) {
        let _ = std::fs::create_dir_all(&d);
        let _ = app.opener().open_path(d.to_string_lossy(), None::<&str>);
    }
}

fn photo_dir(app: &AppHandle) -> Result<PathBuf, String> {
    config_dir(app).ok_or_else(|| "No app data folder".to_string())
}

/// A photo the user added for this model, as a data: URL.
#[tauri::command]
fn get_user_photo(app: AppHandle, model: String) -> Option<String> {
    photos::get(&photo_dir(&app).ok()?, &model)
}

/// Save a dropped/pasted image given as base64 or a data: URL.
#[tauri::command]
fn save_photo_data(app: AppHandle, model: String, data: String) -> Result<(), String> {
    photos::save_base64(&photo_dir(&app)?, &model, &data)
}

/// Save an image from a link (dragged from a browser) or a file:// URL.
#[tauri::command]
async fn save_photo_url(app: AppHandle, model: String, url: String) -> Result<(), String> {
    let dir = photo_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || photos::save_url(&dir, &model, &url))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn paste_photo(app: AppHandle, model: String) -> Result<(), String> {
    let dir = photo_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || photos::paste(&dir, &model))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn set_no_photo(app: AppHandle, model: String) -> Result<(), String> {
    photos::set_none(&photo_dir(&app)?, &model)
}

#[tauri::command]
fn list_user_photos(app: AppHandle) -> Vec<String> {
    photo_dir(&app).map(|d| photos::list(&d)).unwrap_or_default()
}

#[derive(serde::Serialize)]
struct ModelRow {
    model: String,
    /// Name of the matching data entry (photo pack and notes are keyed by it too).
    entry: Option<String>,
    based_on: Option<String>,
    used_with: Option<String>,
}

/// Every model of one kind ("amp", "drive", "cab") the unit has, alphabetical.
#[tauri::command]
fn get_models(shared: State<Arc<Shared>>, kind: Option<String>) -> Vec<ModelRow> {
    let kind = kind.as_deref().and_then(db::Kind::parse).unwrap_or(db::Kind::Amp);
    let cat = shared.db.get(kind);
    let mut names = cat.types.clone();
    names.sort_by_key(|n| n.to_lowercase());
    names
        .into_iter()
        .map(|model| {
            let info = cat.lookup(&model);
            let get = |k: &str| info.as_ref().and_then(|i| i.get(k)).and_then(|v| v.as_str()).map(String::from);
            ModelRow { entry: get("name"), based_on: get("based_on"), used_with: get("used_with"), model }
        })
        .collect()
}

#[tauri::command]
fn remove_user_photo(app: AppHandle, model: String) {
    if let Ok(d) = photo_dir(&app) {
        photos::remove(&d, &model);
    }
}

#[tauri::command]
fn restore_user_photo(app: AppHandle, model: String) -> Result<(), String> {
    photos::restore(&photo_dir(&app)?, &model)
}

#[tauri::command]
fn open_link(app: AppHandle, url: String) {
    if url.starts_with("https://") {
        let _ = app.opener().open_url(url, None::<&str>);
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let settings = load_settings(&handle);
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_always_on_top(settings.always_on_top);
            }
            let cfg = config_dir(&handle);
            let shared = Arc::new(Shared {
                refresh: std::sync::atomic::AtomicBool::new(false),
                settings: Mutex::new(settings),
                state: Mutex::new(AppState::default()),
                db: db::Catalogs::load(cfg.as_deref()),
                cache: Mutex::new(engine::load_cache(cfg.as_deref())),
                cache_dirty: std::sync::atomic::AtomicBool::new(false),
                nam: Mutex::new(nam::NamLib::default()),
                learned: Mutex::new(engine::load_learned(cfg.as_deref())),
                config: cfg.clone(),
                outbox: Mutex::new(Vec::new()),
                undo_cab: Mutex::new(None),
            });
            app.manage(shared.clone());
            rescan_nam_in_background(handle.clone(), shared.clone());
            // On a Mac, a MIDI client made here on the main thread, whose run loop is
            // always running, keeps the app's list of MIDI devices current, so a unit
            // switched on after AmpLens opened is found. It stays open for the app's life.
            #[cfg(target_os = "macos")]
            if let Ok(watcher) = midir::MidiInput::new("AmpLens devices") {
                std::mem::forget(watcher);
            }
            follow::start(handle.clone(), shared.clone());
            engine::start(handle, shared);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state, get_settings, set_settings, list_ports, open_data_folder, open_link,
            get_user_photo, save_photo_data, save_photo_url, paste_photo, remove_user_photo, restore_user_photo,
            set_no_photo, list_user_photos, get_models, refresh_models, copy_text,
            get_nam_status, add_nam_folder, remove_nam_folder, rescan_nam, get_nam_image,
            editor_size, calibrate_editor, set_collapsed, load_dynacab, undo_dynacab, app_info, check_update
        ])
        .build(tauri::generate_context!())
        .expect("error while running AmpLens")
        .run(|_app, _event| {
            // Clicking AmpLens in the Dock brings back a window that was minimized with the editor.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                if let Some(w) = _app.get_webview_window("main") {
                    let _ = w.unminimize();
                    let _ = w.set_focus();
                }
            }
        });
}
