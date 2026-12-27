mod accent;
mod backup;
mod clipboard;
mod drag;
mod history;
mod hot_zone;
mod i18n;
mod icon_art;
mod image_meta;
mod ocr;
mod pdf;
mod qr;
mod store;
mod tray;
mod types;
mod version;
mod win_utils;
#[cfg(windows)]
mod win_v;

use accent::{current_windows_accent, AccentShades};
use clipboard::{
    allow_focus, foreground_paste_target, paste_into, write_item, write_text, CapturePolicy,
    ClipboardWatcher,
};
use drag::{
    build_drag_content, clean_temp, converted_files, item_from_dropped_paths, start_native_drag,
};
use hot_zone::{is_in_hot_zone, is_near_hot_zone};
use i18n::resolve_lang;
use ocr::{shared_ocr, OcrWorker};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use store::{read_patiently, set_aside, write_whole, HistoryStore, PruneRules};
use tauri::http::{header::CONTENT_TYPE, Response, StatusCode};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tray::TrayState;
use types::{
    apply_settings_patch, is_valid_shortcut, ActionResult, HistoryItem, ItemData, Settings,
    VALID_THEMES,
};
use uuid::Uuid;
use version::fetch_latest_update;
use win_utils::{
    apply_launch_at_login, cursor_and_logical_bounds, data_dir, install_noactivate_guard,
    installed_system_fonts, is_windows_dark_mode, open_path_in_shell, open_terminal_in, pick_zip,
    place_window, portable_data_dir, prepare_portable, set_window_focusable, show_in_folder, system_locale, window_hwnd,
    windows_version_label, SingleInstanceGuard,
};

const RELEASES_URL: &str = "https://github.com/alimwork85-web/hafaclip/releases/latest";

#[derive(Default)]
struct WindowBehavior {
    previous_window: isize,
    interactive: bool,
    hold_closed: bool,
    stay_open: bool,
    preview_open: bool,
    opened_by_key: bool,
    own_hwnd: isize,
    // When the panel was asked to open and the page has not answered yet (see the cursor loop).
    open_asked_at: Option<Instant>,
    last_reload: Option<Instant>,
    closed_at: Option<Instant>,
    tray_click_at: Option<Instant>,
}

pub struct AppState {
    pub store: Arc<HistoryStore>,
    pub watcher: Arc<ClipboardWatcher>,
    pub settings: Mutex<Settings>,
    settings_unread: bool,
    pub paused: AtomicBool,
    pub tray: Mutex<Option<TrayState>>,
    pub update_version: Mutex<Option<String>>,
    window_state: Mutex<WindowBehavior>,
    pub quitting: AtomicBool,
    pub _instance_guard: SingleInstanceGuard,
    /// Items still to paste one after another; see `queue_start`.
    paste_queue: Mutex<VecDeque<String>>,
    queue_pasting: AtomicBool,
}

impl AppState {
    fn save_settings(&self, s: &Settings) {
        if self.settings_unread {
            return; // what the file holds was never read, so it is not written over
        }
        if let Err(err) = store_settings(&self.store.data_dir(), s) {
            eprintln!("[settings] save failed: {err}");
        }
    }

    pub fn refresh_tray(&self, app: &AppHandle) {
        let s = self.settings.lock().unwrap().clone();
        let paused = self.paused.load(Ordering::Relaxed);
        let lang = resolve_lang(&s.language, &system_locale());
        if let Some(tray) = self.tray.lock().unwrap().as_ref() {
            tray.refresh(app, lang, &s.edge, s.launch_at_login, paused);
        }
    }

    pub fn toggle_paused(&self) -> bool {
        let prev = self.paused.load(Ordering::Relaxed);
        let next = !prev;
        self.paused.store(next, Ordering::Relaxed);
        next
    }

    pub fn toggle_launch_at_login(&self) -> bool {
        let mut s = self.settings.lock().unwrap();
        s.launch_at_login = !s.launch_at_login;
        let next = s.launch_at_login;
        self.save_settings(&s);
        next
    }

    pub fn set_edge(&self, app: &AppHandle, edge: &str) {
        if edge != "left" && edge != "right" {
            return;
        }
        let s = {
            let mut s = self.settings.lock().unwrap();
            s.edge = edge.to_string();
            self.save_settings(&s);
            s.clone()
        };
        if let Some(win) = app.get_webview_window("main") {
            let preview_open = self.window_state.lock().unwrap().preview_open;
            place_window(&win, &s.edge, &s.panel_width, preview_open);
        }
        let _ = app.emit("settings:changed", &s);
        self.refresh_tray(app);
    }
}

// Shown like the store's notices; the Arabic text is in i18n.js.
const SETTINGS_DAMAGED: &str = "The settings file was damaged and is kept in the data folder. Settings are back to defaults, ignored programs included";
const SETTINGS_HELD: &str = "Another program was holding the settings file. Restart HafaClip to get your settings back; changes made now are not saved";

fn store_settings(data_dir: &Path, s: &Settings) -> std::io::Result<()> {
    write_whole(&data_dir.join("settings.json"), &serde_json::to_vec_pretty(s)?)
}

/// The saved settings, or the defaults and what to tell the user about them.
fn load_settings(data_dir: &Path) -> (Settings, Option<&'static str>) {
    let settings_file = data_dir.join("settings.json");
    let mut notice = None;
    let mut settings = match read_patiently(&settings_file, 20) {
        Ok(raw) => serde_json::from_slice::<Settings>(&raw).unwrap_or_else(|_| {
            notice = Some(if set_aside(&settings_file).is_ok() { SETTINGS_DAMAGED } else { SETTINGS_HELD });
            Settings::default()
        }),
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => {
            notice = Some(SETTINGS_HELD);
            Settings::default()
        }
        Err(_) => {
            let mut s = Settings::default();
            if data_dir.join("items.json").exists() {
                s.handle_color = "purple".into();
            }
            s
        }
    };
    if !VALID_THEMES.contains(&settings.theme.as_str()) {
        settings.theme = if is_windows_dark_mode() {
            "dark".into()
        } else {
            "light".into()
        };
    }
    if notice == Some(SETTINGS_DAMAGED) {
        let _ = store_settings(data_dir, &settings); // so the next start does not tell it again
    }
    (settings, notice)
}

fn push_items(app: &AppHandle, items: &[HistoryItem]) {
    let _ = app.emit("items:changed", items);
}

fn trigger_shortcut_toggle(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    let interactive = state.window_state.lock().unwrap().interactive;
    if interactive {
        let _ = app.emit("cursor:away", ());
        return;
    }
    {
        let mut ws = state.window_state.lock().unwrap();
        if let Some(fg) = foreground_paste_target() {
            ws.previous_window = fg;
        }
        ws.opened_by_key = true;
        ws.open_asked_at.get_or_insert_with(Instant::now);
    }
    set_window_focusable(&win, true);
    let _ = app.emit("cursor:edge", ());
    allow_focus();
    let _ = win.set_focus();
    let _ = win.set_skip_taskbar(true);
}

/// A left click on the tray icon opens the panel, or closes it when it is open.
pub fn tray_clicked(app: &AppHandle) {
    let now = Instant::now();
    let recent = |t: Option<Instant>| t.is_some_and(|t| now - t < Duration::from_millis(500));
    {
        let state = app.state::<AppState>();
        let mut ws = state.window_state.lock().unwrap();
        // Pressing the icon takes the focus, which has just closed an open panel; and a double click
        // is two clicks. Neither may open or close it again.
        if recent(ws.closed_at) || recent(ws.tray_click_at) {
            return;
        }
        ws.tray_click_at = Some(now);
    }
    trigger_shortcut_toggle(app);
}

fn register_main_shortcut(app: &AppHandle, accel: &str) -> bool {
    let handle = app.clone();
    app.global_shortcut()
        .on_shortcut(accel, move |_app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                trigger_shortcut_toggle(&handle);
            }
        })
        .is_ok()
}

fn set_win_v(app: &AppHandle, on: bool) -> bool {
    #[cfg(windows)]
    return win_v::set_enabled(app, on);
    #[cfg(not(windows))]
    {
        let _ = app;
        !on
    }
}

fn sync_slot_shortcuts(app: &AppHandle, on: bool, main_shortcut: &str) {
    let gs = app.global_shortcut();
    for n in 1..=9u8 {
        let key = format!("Alt+{n}");
        if key == main_shortcut {
            continue;
        }
        if !on {
            let _ = gs.unregister(key.as_str());
        } else if !gs.is_registered(key.as_str()) {
            let handle = app.clone();
            let _ = gs.on_shortcut(key.as_str(), move |_app, _shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    let _ = handle.emit("slot:paste", n);
                }
            });
        }
    }
}

async fn paste_back(app: &AppHandle) {
    let state = app.state::<AppState>();
    let prev_hwnd = {
        let mut ws = state.window_state.lock().unwrap();
        ws.hold_closed = true;
        ws.previous_window
    };
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_ignore_cursor_events(true);
    }
    let _ = tauri::async_runtime::spawn_blocking(move || paste_into(prev_hwnd)).await;
    let stay_open = state.window_state.lock().unwrap().stay_open;
    if stay_open {
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.set_ignore_cursor_events(false);
        }
    }
}

fn spawn_update_check(app: AppHandle) {
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let check_enabled = state.settings.lock().unwrap().check_updates;
        if !check_enabled {
            return;
        }
        let current = app.package_info().version.to_string();
        if let Some(latest) = fetch_latest_update(&current) {
            *state.update_version.lock().unwrap() = Some(latest.clone());
            let _ = app.emit("update:available", latest);
        }
    });
}

fn is_valid_image_name(name: &str) -> bool {
    name.ends_with(".png")
        && name.len() > 4
        && name[..name.len() - 4]
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f' | b'-'))
}

fn handle_clip_protocol(store: &HistoryStore, uri: &str) -> Response<Vec<u8>> {
    let without_query = uri.split('?').next().unwrap_or("");
    let path_part = without_query
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(without_query);
    let trimmed = path_part
        .trim_start_matches("clip.localhost/")
        .trim_start_matches("localhost/");
    let decoded = trimmed.replace("%2F", "/").replace("%2f", "/");
    let name = decoded.strip_prefix("image/").unwrap_or(&decoded);
    if !is_valid_image_name(name) {
        return Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(b"Not found".to_vec())
            .unwrap();
    }
    match fs::read(store.images_dir().join(name)) {
        Ok(bytes) => Response::builder()
            .status(StatusCode::OK)
            .header(CONTENT_TYPE, "image/png")
            .body(bytes)
            .unwrap(),
        Err(_) => Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(b"Not found".to_vec())
            .unwrap(),
    }
}

#[tauri::command]
async fn panel_set_interactive(app: AppHandle, win: WebviewWindow, on: bool) {
    let state = app.state::<AppState>();
    let main_shortcut = state.settings.lock().unwrap().shortcut.clone();
    {
        let mut ws = state.window_state.lock().unwrap();
        let was_interactive = ws.interactive;
        ws.interactive = on;
        if on {
            ws.open_asked_at = None;
        }
        if !on {
            ws.opened_by_key = false;
            if was_interactive {
                ws.hold_closed = true;
                ws.closed_at = Some(Instant::now());
            }
        } else if let Some(fg) = foreground_paste_target() {
            ws.previous_window = fg;
        }
    }
    set_window_focusable(&win, on);
    let _ = win.set_ignore_cursor_events(!on);
    if on && !win.is_focused().unwrap_or(false) {
        allow_focus();
        let _ = win.set_focus();
        let _ = win.set_skip_taskbar(true);
    }
    sync_slot_shortcuts(&app, on, &main_shortcut);
}

#[tauri::command]
fn panel_set_preview(win: WebviewWindow, state: tauri::State<AppState>, on: bool) {
    state.window_state.lock().unwrap().preview_open = on;
    let s = state.settings.lock().unwrap().clone();
    place_window(&win, &s.edge, &s.panel_width, on);
}

#[tauri::command]
fn panel_set_stay_open(state: tauri::State<AppState>, on: bool) {
    state.window_state.lock().unwrap().stay_open = on;
}

#[tauri::command]
fn settings_get(state: tauri::State<AppState>) -> Settings {
    state.settings.lock().unwrap().clone()
}

#[tauri::command]
fn settings_set(
    app: AppHandle,
    win: WebviewWindow,
    state: tauri::State<AppState>,
    patch: serde_json::Value,
) -> Settings {
    let Some(map) = patch.as_object() else {
        return state.settings.lock().unwrap().clone();
    };
    let (settings, flags) = {
        let mut guard = state.settings.lock().unwrap();
        let flags = apply_settings_patch(&mut guard, map);
        if !set_win_v(&app, guard.win_v) {
            guard.win_v = false; // the switch goes back to off rather than claim it works
        }
        if flags.changed {
            state.save_settings(&guard);
        }
        (guard.clone(), flags)
    };

    if flags.changed {
        let _ = app.emit("settings:changed", &settings);
    }
    if flags.edge_changed || flags.language_changed {
        state.refresh_tray(&app);
    }
    if flags.edge_changed || flags.panel_width_changed {
        let preview_open = state.window_state.lock().unwrap().preview_open;
        place_window(&win, &settings.edge, &settings.panel_width, preview_open);
    }
    if flags.prune_needed {
        let rules = PruneRules {
            limit: settings.history_limit,
            max_age_days: settings.auto_delete_days,
        };
        if state.store.prune(Some(rules)) {
            push_items(&app, &state.store.get_items());
        }
    }
    if flags.check_updates_now {
        spawn_update_check(app);
    }
    settings
}

#[tauri::command]
async fn shortcut_set(app: AppHandle, accelerator: String) -> ActionResult {
    if !is_valid_shortcut(&accelerator) {
        return ActionResult::err("Use Ctrl, Alt or Win with a letter, digit or F-key");
    }
    let state = app.state::<AppState>();
    let current = state.settings.lock().unwrap().shortcut.clone();
    if accelerator == current {
        return ActionResult::ok();
    }
    let _ = app.global_shortcut().unregister(current.as_str());
    if !register_main_shortcut(&app, &accelerator) {
        let _ = register_main_shortcut(&app, &current);
        return ActionResult::err("This shortcut is used by another app");
    }
    let updated = {
        let mut guard = state.settings.lock().unwrap();
        guard.shortcut = accelerator;
        state.save_settings(&guard);
        guard.clone()
    };
    let _ = app.emit("settings:changed", &updated);
    ActionResult::ok()
}

#[tauri::command]
fn items_get(state: tauri::State<AppState>) -> Vec<HistoryItem> {
    state.store.get_items()
}

#[tauri::command]
fn notices_get(state: tauri::State<AppState>) -> Vec<&'static str> {
    state.store.notices()
}

#[tauri::command]
fn notice_dismiss(state: tauri::State<AppState>, notice: String) {
    state.store.dismiss_notice(&notice);
}

#[tauri::command]
fn ocr_languages() -> Vec<String> {
    shared_ocr()
        .get_or_init(OcrWorker::start)
        .languages()
}

#[tauri::command]
fn system_fonts() -> Vec<String> {
    installed_system_fonts()
}

#[tauri::command]
fn update_get(state: tauri::State<AppState>) -> Option<String> {
    state.update_version.lock().unwrap().clone()
}

#[tauri::command]
fn update_open() {
    open_path_in_shell(RELEASES_URL);
}

#[tauri::command]
fn data_open(state: tauri::State<AppState>) {
    open_path_in_shell(&state.store.data_dir().to_string_lossy());
}

/// The checked backup waiting for the user to merge it, put it in place of the history, or cancel.
#[derive(Default)]
struct PendingImport(Mutex<Option<backup::Staged>>);

/// Shows the file window with the panel held open: otherwise the panel closes as it loses the focus.
fn pick_backup(app: &AppHandle, save_as: Option<&str>) -> Option<PathBuf> {
    let owner = {
        let state = app.state::<AppState>();
        let mut ws = state.window_state.lock().unwrap();
        ws.stay_open = true;
        ws.own_hwnd
    };
    pick_zip(owner, save_as)
}

fn failed(error: &str) -> serde_json::Value {
    serde_json::json!({ "ok": false, "error": error })
}

/// Runs work that may take seconds away from the window's thread.
async fn in_background(work: impl FnOnce() -> serde_json::Value + Send + 'static) -> serde_json::Value {
    tauri::async_runtime::spawn_blocking(work).await.unwrap_or_else(|_| failed("Something went wrong"))
}

fn export_to(app: &AppHandle, dest: &Path) -> std::io::Result<usize> {
    let state = app.state::<AppState>();
    let settings = state.settings.lock().unwrap().clone();
    backup::export(&state.store.get_items(), &settings, &state.store.images_dir(), dest)
}

#[tauri::command]
async fn backup_export(app: AppHandle) -> serde_json::Value {
    in_background(move || {
        let name = format!("HafaClip-backup-{}.zip", &local_time()[..10]);
        let Some(dest) = pick_backup(&app, Some(&name)) else {
            return serde_json::json!({ "ok": true, "cancelled": true });
        };
        match export_to(&app, &dest) {
            Ok(count) => serde_json::json!({ "ok": true, "count": count }),
            Err(err) => {
                eprintln!("[backup] export failed: {err}");
                failed("Could not save the backup")
            }
        }
    })
    .await
}

#[tauri::command]
async fn backup_open(app: AppHandle) -> serde_json::Value {
    in_background(move || {
        let Some(file) = pick_backup(&app, None) else {
            return serde_json::json!({ "ok": true, "cancelled": true });
        };
        let store = Arc::clone(&app.state::<AppState>().store);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        match backup::open(&file, &store.data_dir().join("temp"), now) {
            Ok(staged) => {
                let (added, dropped, left_out) = store.preview_import(&staged.items);
                let total = staged.items.len();
                *app.state::<PendingImport>().0.lock().unwrap() = Some(staged);
                serde_json::json!({ "ok": true, "total": total, "added": added, "dropped": dropped, "leftOut": left_out })
            }
            Err(error) => failed(error),
        }
    })
    .await
}

#[tauri::command]
fn backup_cancel(pending: tauri::State<PendingImport>) {
    pending.0.lock().unwrap().take();
}

#[tauri::command]
async fn backup_apply(app: AppHandle, win: WebviewWindow, replace: bool) -> serde_json::Value {
    const FAILED: &str = "Could not import the backup; nothing was changed";
    let Some(staged) = app.state::<PendingImport>().0.lock().unwrap().take() else {
        return failed(FAILED);
    };
    let settings = replace.then(|| staged.settings.clone());
    let handle = app.clone();
    let result = in_background(move || {
        let store = Arc::clone(&handle.state::<AppState>().store);
        if replace {
            // Replacing is only offered with a way back.
            let folder = store.data_dir().join("backups");
            let name = format!("before-import-{}.zip", local_time().replace(':', "-").replace(' ', "_"));
            if fs::create_dir_all(&folder).and_then(|_| export_to(&handle, &folder.join(name))).is_err() {
                return failed(FAILED);
            }
        }
        match store.import(&staged, replace) {
            Ok(items) => {
                push_items(&handle, &items);
                let count = items.iter().filter(|i| staged.items.iter().any(|s| s.id == i.id)).count();
                serde_json::json!({ "ok": true, "count": count })
            }
            Err(err) => {
                eprintln!("[backup] import failed: {err}");
                failed(FAILED)
            }
        }
    })
    .await;
    if let (Some(settings), Some(true)) = (settings, result["ok"].as_bool()) {
        // The same checks as a change made in Settings; whatever is not valid stays as it was.
        // Starting with Windows belongs to this PC, not to the backup.
        if let Some(shortcut) = settings["shortcut"].as_str() {
            shortcut_set(app.clone(), shortcut.to_string()).await;
        }
        let updated = settings_set(app.clone(), win, app.state(), settings);
        let _ = app.emit("settings:changed", &updated);
    }
    result
}

#[tauri::command]
fn accent_get() -> Option<AccentShades> {
    current_windows_accent()
}

#[tauri::command]
fn app_diagnostics(app: AppHandle, win: WebviewWindow, state: tauri::State<AppState>) -> ActionResult {
    let items = state.store.get_items();
    let mut counts: HashMap<&'static str, usize> = HashMap::new();
    for i in &items {
        let k = match &i.data {
            ItemData::Text { .. } => "text",
            ItemData::Image { .. } => "image",
            ItemData::Files { .. } => "files",
            ItemData::Group { .. } => "group",
        };
        *counts.entry(k).or_insert(0) += 1;
    }

    let settings = state.settings.lock().unwrap().clone();
    let ignored_count = settings.ignored_apps.len();
    let mut settings_json = serde_json::to_value(&settings).unwrap_or_default();
    if let Some(obj) = settings_json.as_object_mut() {
        obj.remove("ignoredApps");
    }

    let screens = win
        .available_monitors()
        .unwrap_or_default()
        .into_iter()
        .map(|m| {
            let sz = m.size();
            let scale = m.scale_factor();
            let lw = (sz.width as f64 / scale).round() as u32;
            let lh = (sz.height as f64 / scale).round() as u32;
            format!("{lw}x{lh}@{}%", (scale * 100.0).round() as u32)
        })
        .collect::<Vec<_>>()
        .join(", ");

    let mut folder = state.store.data_dir().to_string_lossy().into_owned();
    if let Ok(profile) = std::env::var("USERPROFILE") {
        if !profile.is_empty() {
            folder = folder.replace(&profile, "%USERPROFILE%");
        }
    }

    let webview_ver = tauri::webview_version().unwrap_or_else(|_| "unknown".into());
    let report = [
        format!("HafaClip {}", app.package_info().version),
        windows_version_label(),
        format!("Tauri {}, WebView2 {webview_ver}", tauri::VERSION),
        format!("Screens: {screens}"),
        format!("Data folder: {folder}"),
        format!(
            "History: {}, ignored programs: {ignored_count}",
            serde_json::to_string(&counts).unwrap_or_else(|_| "{}".into())
        ),
        format!("Settings: {settings_json}"),
    ]
    .join("\r\n");

    match write_text(&report) {
        Ok(()) => {
            state.watcher.skip_current();
            ActionResult::ok()
        }
        Err(e) => ActionResult::err(e),
    }
}

fn copy_item_inner(app: &AppHandle, id: &str) -> ActionResult {
    let state = app.state::<AppState>();
    let Some(item) = state.store.find_item(id) else {
        return ActionResult::err("Item not found");
    };
    if let Err(err) = write_item(&item, &state.store.images_dir()) {
        return ActionResult::err(err);
    }
    state.watcher.skip_current();
    let items = state.store.touch(id);
    push_items(app, &items);
    ActionResult::ok()
}

#[tauri::command]
fn items_copy(app: AppHandle, id: String) -> ActionResult {
    copy_item_inner(&app, &id)
}

#[tauri::command]
async fn items_paste(app: AppHandle, id: String) -> ActionResult {
    let res = copy_item_inner(&app, &id);
    if res.ok {
        paste_back(&app).await;
    }
    res
}

#[tauri::command]
async fn items_paste_part(app: AppHandle, id: String, part_id: String) -> ActionResult {
    let state = app.state::<AppState>();
    let Some(item) = state.store.find_item(&id) else {
        return ActionResult::err("Item not found");
    };
    let part = match &item.data {
        ItemData::Group { parts, .. } => parts.iter().find(|p| p.id == part_id).cloned(),
        _ => None,
    };
    let Some(part) = part else {
        return ActionResult::err("Item not found");
    };
    if let Err(err) = write_item(&part, &state.store.images_dir()) {
        return ActionResult::err(err);
    }
    state.watcher.skip_current();
    paste_back(&app).await;
    ActionResult::ok()
}

/// Pressed in any program, pastes the next item of the paste stack.
const QUEUE_KEY: &str = "Alt+0";

/// The next item of the stack that still exists; deleted ones are passed over.
fn take_next(queue: &mut VecDeque<String>, exists: impl Fn(&str) -> bool) -> Option<String> {
    while let Some(id) = queue.pop_front() {
        if exists(&id) {
            return Some(id);
        }
    }
    None
}

fn queue_changed(app: &AppHandle, left: usize) {
    if left == 0 {
        let _ = app.global_shortcut().unregister(QUEUE_KEY);
    }
    let _ = app.emit("queue:changed", left);
}

/// Alt+0: pastes the next item into the program in front. A press while one is still pasting is left alone,
/// so the items cannot come out of order.
fn paste_next_queued(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.queue_pasting.swap(true, Ordering::SeqCst) {
        return;
    }
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = handle.state::<AppState>();
        let (next, left) = {
            let mut queue = state.paste_queue.lock().unwrap();
            let next = take_next(&mut queue, |id| state.store.find_item(id).is_some());
            (next, queue.len())
        };
        if let Some(id) = next {
            if copy_item_inner(&handle, &id).ok {
                let (interactive, previous) = {
                    let ws = state.window_state.lock().unwrap();
                    (ws.interactive, ws.previous_window)
                };
                if interactive {
                    paste_back(&handle).await;
                } else {
                    let target = foreground_paste_target().unwrap_or(previous);
                    let _ = tauri::async_runtime::spawn_blocking(move || paste_into(target)).await;
                }
            }
        }
        queue_changed(&handle, left);
        state.queue_pasting.store(false, Ordering::SeqCst);
    });
}

/// Pastes the first of `ids` now and keeps the rest, in the order they were chosen, for Alt+0.
#[tauri::command]
async fn queue_start(app: AppHandle, ids: Vec<String>) -> ActionResult {
    let state = app.state::<AppState>();
    if state.settings.lock().unwrap().shortcut.eq_ignore_ascii_case(QUEUE_KEY) {
        return ActionResult::err("Alt+0 opens the panel, so it cannot paste the next item");
    }
    let mut queue: VecDeque<String> = ids.into_iter().collect();
    let Some(first) = take_next(&mut queue, |id| state.store.find_item(id).is_some()) else {
        return ActionResult::err("Item not found");
    };
    let left = queue.len();
    let gs = app.global_shortcut();
    if left > 0 && !gs.is_registered(QUEUE_KEY) {
        let handle = app.clone();
        let registered = gs.on_shortcut(QUEUE_KEY, move |_app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                paste_next_queued(&handle);
            }
        });
        if registered.is_err() {
            return ActionResult::err("Another program uses Alt+0");
        }
    }
    *state.paste_queue.lock().unwrap() = queue;
    let res = copy_item_inner(&app, &first);
    if !res.ok {
        state.paste_queue.lock().unwrap().clear();
        queue_changed(&app, 0);
        return res;
    }
    queue_changed(&app, left);
    paste_back(&app).await;
    res
}

#[tauri::command]
fn queue_cancel(app: AppHandle, state: tauri::State<AppState>) {
    state.paste_queue.lock().unwrap().clear();
    queue_changed(&app, 0);
}

#[tauri::command]
fn queue_get(state: tauri::State<AppState>) -> usize {
    state.paste_queue.lock().unwrap().len()
}

#[tauri::command]
fn items_extract(app: AppHandle, state: tauri::State<AppState>, id: String, part_id: String) {
    let items = state.store.extract(&id, &part_id);
    push_items(&app, &items);
}

#[tauri::command]
fn items_rename(app: AppHandle, state: tauri::State<AppState>, id: String, name: String) {
    let items = state.store.rename_group(&id, &name);
    push_items(&app, &items);
}

#[tauri::command]
fn items_pin(app: AppHandle, state: tauri::State<AppState>, id: String, pinned: bool) {
    let items = state.store.set_pinned(&id, pinned);
    push_items(&app, &items);
}

#[tauri::command]
fn items_slot(app: AppHandle, state: tauri::State<AppState>, id: String, slot: Option<u8>) {
    if slot.is_none_or(|s| (1..=9).contains(&s)) {
        let items = state.store.set_slot(&id, slot);
        push_items(&app, &items);
    }
}

#[tauri::command]
fn items_tag(app: AppHandle, state: tauri::State<AppState>, id: String, tag: String) {
    let items = state.store.set_tag(&id, &tag);
    push_items(&app, &items);
}

#[tauri::command]
fn items_rename_tag(app: AppHandle, state: tauri::State<AppState>, from: String, to: String) {
    let items = state.store.rename_tag(&from, &to);
    push_items(&app, &items);
}

#[tauri::command]
fn items_delete(app: AppHandle, state: tauri::State<AppState>, id: String) {
    let items = state.store.remove(&id);
    push_items(&app, &items);
}

#[tauri::command]
fn items_undo(app: AppHandle, state: tauri::State<AppState>) -> ActionResult {
    let Some(items) = state.store.undo_delete() else {
        return ActionResult::err("Too late to undo");
    };
    push_items(&app, &items);
    ActionResult::ok()
}

#[tauri::command]
async fn emoji_paste(app: AppHandle, text: String) -> ActionResult {
    if text.is_empty() || text.encode_utf16().count() > 64 {
        return ActionResult::err("Invalid emoji");
    }
    if let Err(err) = write_text(&text) {
        return ActionResult::err(err);
    }
    app.state::<AppState>().watcher.skip_current();
    paste_back(&app).await;
    ActionResult::ok()
}

#[tauri::command]
async fn text_paste(app: AppHandle, text: String) -> ActionResult {
    if text.is_empty() {
        return ActionResult::err("Nothing to add");
    }
    if let Err(err) = write_text(&text) {
        return ActionResult::err(err);
    }
    app.state::<AppState>().watcher.skip_current();
    paste_back(&app).await;
    ActionResult::ok()
}

#[derive(Debug, Clone, serde::Serialize)]
struct QrResult {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    svg: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[tauri::command]
fn qr_svg(text: String) -> QrResult {
    match qr::text_to_qr_svg(&text) {
        Ok(svg) => QrResult {
            ok: true,
            svg: Some(svg),
            error: None,
        },
        Err(error) => QrResult {
            ok: false,
            svg: None,
            error: Some(error),
        },
    }
}

#[tauri::command]
async fn items_paste_ocr(app: AppHandle, id: String) -> ActionResult {
    let state = app.state::<AppState>();
    let Some(item) = state.store.find_item(&id) else {
        return ActionResult::err("Item not found");
    };
    let ItemData::Image {
        image, ocr_text, ..
    } = item.data
    else {
        return ActionResult::err("Item not found");
    };

    let existing = ocr_text.filter(|t| !t.trim().is_empty());
    let img_path = state.store.images_dir().join(&image);
    let fresh = tauri::async_runtime::spawn_blocking(move || {
        shared_ocr()
            .get_or_init(OcrWorker::start)
            .recognize_sync(img_path)
    })
    .await
    .ok()
    .flatten()
    .filter(|t| !t.trim().is_empty());

    let text = match fresh {
        Some(extracted) => {
            if state.store.set_image_text(&image, &extracted) {
                push_items(&app, &state.store.get_items());
            }
            extracted
        }
        None => match existing {
            Some(t) => t,
            None => return ActionResult::err("No text found in image"),
        },
    };

    if let Err(err) = write_text(&text) {
        return ActionResult::err(err);
    }
    state.watcher.skip_current();
    paste_back(&app).await;
    ActionResult::ok()
}

#[tauri::command]
async fn items_paste_converted(app: AppHandle, id: String, mode: String) -> ActionResult {
    let state = app.state::<AppState>();
    let Some(item) = state.store.find_item(&id) else {
        return ActionResult::err("Item not found");
    };
    let data_dir = state.store.data_dir();
    let files = match tauri::async_runtime::spawn_blocking(move || {
        converted_files(&item, &mode, &data_dir)
    })
    .await
    {
        Ok(Ok(files)) => files,
        Ok(Err(err)) => return ActionResult::err(err),
        Err(err) => return ActionResult::err(err.to_string()),
    };
    let synthetic = HistoryItem {
        id: String::new(),
        created_at: 0,
        pinned: false,
        slot: None,
        app: None,
        tag: None,
        data: ItemData::Files { files },
    };
    if let Err(err) = write_item(&synthetic, &state.store.images_dir()) {
        return ActionResult::err(err);
    }
    state.watcher.skip_current();
    paste_back(&app).await;
    ActionResult::ok()
}

#[tauri::command]
fn files_action(state: tauri::State<AppState>, id: String, action: String) -> ActionResult {
    let Some(item) = state.store.find_item(&id) else {
        return ActionResult::err("These files no longer exist");
    };
    let ItemData::Files { files } = item.data else {
        return ActionResult::err("These files no longer exist");
    };
    let existing: Vec<String> = files
        .into_iter()
        .filter(|f| Path::new(f).exists())
        .collect();
    if existing.is_empty() {
        return ActionResult::err("These files no longer exist");
    }
    match action.as_str() {
        "path" => match write_text(&existing.join("\r\n")) {
            Ok(()) => {
                state.watcher.skip_current();
                ActionResult::ok()
            }
            Err(e) => ActionResult::err(e),
        },
        "folder" => {
            show_in_folder(&existing[0]);
            ActionResult::ok()
        }
        "terminal" => {
            if let Some(dir) = Path::new(&existing[0]).parent() {
                open_terminal_in(dir);
            }
            ActionResult::ok()
        }
        _ => ActionResult::err("Nothing to add"),
    }
}

#[tauri::command]
fn items_merge(app: AppHandle, state: tauri::State<AppState>, ids: Vec<String>) {
    if state.settings.lock().unwrap().groups {
        let items = state.store.merge(&ids);
        push_items(&app, &items);
    }
}

#[tauri::command]
fn items_split(app: AppHandle, state: tauri::State<AppState>, id: String) {
    let items = state.store.split(&id);
    push_items(&app, &items);
}

#[tauri::command]
fn items_clear(app: AppHandle, state: tauri::State<AppState>) {
    let items = state.store.clear_history();
    push_items(&app, &items);
}

#[tauri::command]
fn items_drag(app: AppHandle, state: tauri::State<AppState>, id: String, as_file: bool) {
    let Some(item) = state.store.find_item(&id) else {
        let _ = app.emit("drag:ended", ());
        return;
    };
    let Some(content) = build_drag_content(&item, as_file, &state.store.data_dir()) else {
        let _ = app.emit("drag:ended", ());
        return;
    };
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        start_native_drag(content);
        let _ = handle.emit("drag:ended", ());
    });
}

#[tauri::command]
fn items_drop(
    app: AppHandle,
    state: tauri::State<AppState>,
    paths: Vec<String>,
    text: Option<String>,
) -> ActionResult {
    let item = item_from_dropped_paths(&paths, &state.store.data_dir()).or_else(|| {
        text.filter(|t| !t.trim().is_empty()).map(|text| {
            let created_at = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            HistoryItem {
                id: Uuid::new_v4().to_string(),
                created_at,
                pinned: false,
                slot: None,
                app: None,
                tag: None,
                data: ItemData::Text { text, html: None, rtf: None },
            }
        })
    });
    let Some(item) = item else {
        return ActionResult::err("Nothing to add");
    };
    let items = state.store.add(item);
    push_items(&app, &items);
    ActionResult::ok()
}

fn spawn_background_loops(app: AppHandle) {
    // Cursor hot-zone + near-zone + mouse-away + focus-tracking loop (50ms).
    let cursor_app = app.clone();
    std::thread::Builder::new()
        .name("hafaclip-cursor-loop".into())
        .spawn(move || {
            let mut edge_since: Option<Instant> = None;
            let mut last_near = false;
            loop {
                std::thread::sleep(Duration::from_millis(50));
                let state = cursor_app.state::<AppState>();
                if state.quitting.load(Ordering::Relaxed) {
                    break;
                }
                // A page that does not answer "open" within 3s has lost its render process
                // (the transparent panel then stays invisible): load it again, at most every 20s.
                let page_dead = {
                    let mut ws = state.window_state.lock().unwrap();
                    let dead = ws.open_asked_at.is_some_and(|t| t.elapsed() >= Duration::from_secs(3))
                        && ws.last_reload.is_none_or(|t| t.elapsed() >= Duration::from_secs(20));
                    if dead {
                        ws.open_asked_at = None;
                        ws.last_reload = Some(Instant::now());
                    }
                    dead
                };
                if page_dead {
                    log_event("the page did not answer an open request; reloaded it");
                    if let Some(win) = cursor_app.get_webview_window("main") {
                        let _ = win.reload();
                    }
                }
                let s = state.settings.lock().unwrap().clone();
                let own_hwnd = {
                    let mut ws = state.window_state.lock().unwrap();
                    // Remembered all the time: by the time the tray icon is clicked, the taskbar is in front.
                    if let Some(fg) = foreground_paste_target() {
                        ws.previous_window = fg;
                    }
                    ws.own_hwnd
                };
                let Some((rx, ry, rw, rh)) = cursor_and_logical_bounds(own_hwnd) else {
                    continue;
                };
                let inside = rx >= 0.0 && rx < rw && ry >= 0.0 && ry < rh;
                if inside {
                    state.window_state.lock().unwrap().opened_by_key = false;
                }

                let in_zone = !s.handle_hidden && is_in_hot_zone(
                    rx,
                    ry,
                    rw,
                    rh,
                    &s.edge,
                    &s.handle_length,
                    &s.handle_thickness,
                    &s.handle_position,
                );
                let near_now = !in_zone
                    && !s.handle_hidden
                    && is_near_hot_zone(rx, ry, rw, rh, &s.edge, &s.handle_length, &s.handle_position);
                if near_now != last_near {
                    last_near = near_now;
                    let _ = cursor_app.emit("cursor:near", near_now);
                }

                if in_zone {
                    if state.window_state.lock().unwrap().hold_closed {
                        continue;
                    }
                    let since = *edge_since.get_or_insert_with(Instant::now);
                    if since.elapsed() >= Duration::from_millis(s.open_delay) {
                        let _ = cursor_app.emit("cursor:edge", ());
                        let mut ws = state.window_state.lock().unwrap();
                        if !ws.interactive {
                            ws.open_asked_at.get_or_insert_with(Instant::now);
                        }
                    }
                    continue;
                }

                edge_since = None;
                let (interactive, opened_by_key, stay_open) = {
                    let mut ws = state.window_state.lock().unwrap();
                    ws.hold_closed = false;
                    (ws.interactive, ws.opened_by_key, ws.stay_open)
                };

                if interactive && !inside && !opened_by_key && !stay_open {
                    let _ = cursor_app.emit("cursor:away", ());
                }
            }
        })
        .expect("failed to spawn cursor loop");

    // Hourly auto-prune timer + daily update check.
    let timer_app = app.clone();
    std::thread::Builder::new()
        .name("hafaclip-timers".into())
        .spawn(move || {
            let mut ticks = 0u64;
            loop {
                std::thread::sleep(Duration::from_secs(15));
                let state = timer_app.state::<AppState>();
                if state.quitting.load(Ordering::Relaxed) {
                    break;
                }
                ticks += 1;
                if ticks == 1 || ticks.is_multiple_of(5760) {
                    spawn_update_check(timer_app.clone());
                }
                if ticks.is_multiple_of(240) && state.store.prune(None) {
                    push_items(&timer_app, &state.store.get_items());
                }
            }
        })
        .expect("failed to spawn timers");

    // Periodic Windows accent check (catches personalization changes without extra WinRT plumbing).
    let accent_app = app;
    std::thread::Builder::new()
        .name("hafaclip-accent-poll".into())
        .spawn(move || {
            let mut prev = current_windows_accent();
            loop {
                std::thread::sleep(Duration::from_secs(5));
                if accent_app.state::<AppState>().quitting.load(Ordering::Relaxed) {
                    break;
                }
                let next = current_windows_accent();
                if next != prev {
                    prev = next.clone();
                    let _ = accent_app.emit("accent:changed", next);
                }
            }
        })
        .expect("failed to spawn accent watcher");
}

/// A panic ends the app at once (`panic = "abort"`) with no message, so record where it happened.
fn install_crash_log(log: PathBuf) {
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let line = format!(
            "[{}] v{} thread '{}': {info}",
            local_time(),
            env!("CARGO_PKG_VERSION"),
            thread.name().unwrap_or("unnamed")
        );
        append_capped(&log, &line);
        // Beside crash.log, not data_dir(): a test's hook must not write into the real data folder.
        append_capped(&log.with_file_name("events.log"), &event_line("closed by a panic: see crash.log"));
    }));
}

/// Appends one line to a log kept small: it starts over once past 64 KB.
fn append_capped(log: &Path, line: &str) {
    use std::io::Write;
    let keep = fs::metadata(log).is_ok_and(|m| m.len() < 64 * 1024);
    let file = fs::OpenOptions::new().create(true).append(keep).write(true).truncate(!keep).open(log);
    if let Ok(mut f) = file {
        let _ = writeln!(f, "{line}");
    }
}

/// The local time as `YYYY-MM-DD HH:MM:SS`.
fn local_time() -> String {
    #[cfg(windows)]
    {
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
    }
    #[cfg(not(windows))]
    {
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        format!("unix {secs}")
    }
}

/// One line in events.log for every start and every way the app ends, so an exit nobody chose
/// (no line for it) can be told from a chosen one.
pub(crate) fn log_event(what: &str) {
    append_capped(&data_dir().join("events.log"), &event_line(what));
}

fn event_line(what: &str) -> String {
    format!("[{}] v{} pid {}: {what}", local_time(), env!("CARGO_PKG_VERSION"), std::process::id())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let dir = data_dir();
    if portable_data_dir().is_some_and(|p| p == dir) && !prepare_portable(&dir) {
        return;
    }
    install_crash_log(dir.join("crash.log"));
    let Some(instance_guard) = SingleInstanceGuard::acquire(&dir) else {
        log_event("started while another copy runs; this one closed");
        return;
    };
    let _ = fs::create_dir_all(&dir);
    log_event("started");
    clean_temp(&dir);

    let store = Arc::new(HistoryStore::open(dir.clone()));
    let (settings, notice) = load_settings(&dir);
    let settings_unread = notice == Some(SETTINGS_HELD);
    if let Some(notice) = notice {
        store.add_notice(notice);
    }
    store.prune(Some(PruneRules {
        limit: settings.history_limit,
        max_age_days: settings.auto_delete_days,
    }));

    let store_for_protocol = Arc::clone(&store);

    tauri::Builder::default()
        // Otherwise the window library's raw input silences the Win+V hook while the panel has the focus.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .register_uri_scheme_protocol("clip", move |_ctx, req| {
            handle_clip_protocol(&store_for_protocol, &req.uri().to_string())
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            let store_for_watcher = Arc::clone(&store);
            let store_for_notices = Arc::clone(&store);
            let notices_handle = handle.clone();
            store.on_change(move || {
                push_items(&notices_handle, &store_for_notices.get_items());
                let _ = notices_handle.emit("notices:changed", store_for_notices.notices());
            });
            let watcher_handle = handle.clone();
            let watcher_handle2 = handle.clone();

            let watcher = Arc::new(ClipboardWatcher::start(
                Arc::clone(&store),
                move || {
                    let st = watcher_handle.state::<AppState>();
                    let s = st.settings.lock().unwrap().clone();
                    CapturePolicy {
                        capture_text: s.capture_text,
                        capture_images: s.capture_images,
                        capture_files: s.capture_files,
                        ignored_apps: s.ignored_apps.into_iter().collect(),
                    }
                },
                move |item| {
                    let is_image = matches!(item.data, ItemData::Image { .. });
                    let item_id = item.id.clone();
                    let items = store_for_watcher.add(item.clone());
                    push_items(&watcher_handle2, &items);

                    if is_image {
                        let st = watcher_handle2.state::<AppState>();
                        let ocr_enabled = st.settings.lock().unwrap().search_image_text;
                        if ocr_enabled && store_for_watcher.find_item(&item_id).is_some() {
                            if let ItemData::Image { image, .. } = item.data {
                                let img_path: PathBuf = store_for_watcher.images_dir().join(&image);
                                let ocr_app = watcher_handle2.clone();
                                let ocr_store = Arc::clone(&store_for_watcher);
                                shared_ocr()
                                    .get_or_init(OcrWorker::start)
                                    .read_image_text(img_path, move |text_opt| {
                                        if let Some(txt) = text_opt.filter(|t| !t.is_empty()) {
                                            if ocr_store.set_image_text(&image, &txt) {
                                                push_items(&ocr_app, &ocr_store.get_items());
                                            }
                                        }
                                    });
                            }
                        }
                    }
                },
            ));

            apply_launch_at_login(settings.launch_at_login);
            let lang = resolve_lang(&settings.language, &system_locale());
            let tray_state = TrayState::build(
                &handle,
                lang,
                &settings.edge,
                settings.launch_at_login,
                false,
            )?;

            let main_shortcut = settings.shortcut.clone();
            let win_v = settings.win_v;
            let edge = settings.edge.clone();
            let panel_width = settings.panel_width.clone();

            let win = app
                .get_webview_window("main")
                .expect("main window missing");
            let own_hwnd = window_hwnd(&win);

            app.manage(PendingImport::default());
            app.manage(AppState {
                store,
                watcher,
                settings: Mutex::new(settings),
                settings_unread,
                paused: AtomicBool::new(false),
                tray: Mutex::new(Some(tray_state)),
                update_version: Mutex::new(None),
                window_state: Mutex::new(WindowBehavior {
                    own_hwnd,
                    ..Default::default()
                }),
                quitting: AtomicBool::new(false),
                _instance_guard: instance_guard,
                paste_queue: Mutex::new(VecDeque::new()),
                queue_pasting: AtomicBool::new(false),
            });

            place_window(&win, &edge, &panel_width, false);
            let _ = win.set_always_on_top(true);
            let _ = win.set_skip_taskbar(true);
            let _ = win.set_ignore_cursor_events(true);
            // Show inactive without stealing focus from the current app.
            install_noactivate_guard(own_hwnd);
            set_window_focusable(&win, false);
            let _ = win.show();

            set_win_v(&handle, win_v);
            let shortcut_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                if !register_main_shortcut(&shortcut_handle, &main_shortcut) {
                    eprintln!("[shortcut] {main_shortcut} is taken by another program");
                }
            });

            spawn_background_loops(handle);
            Ok(())
        })
        .on_menu_event(|app, event| {
            tray::handle_menu_event(app, event.id().as_ref());
        })
        .on_window_event(|win, event| {
            let app = win.app_handle();
            match event {
                WindowEvent::Focused(true) => {
                    let _ = win.set_skip_taskbar(true);
                }
                WindowEvent::Focused(false) => {
                    let state = app.state::<AppState>();
                    let ws = state.window_state.lock().unwrap();
                    if ws.interactive && !ws.stay_open {
                        let _ = app.emit("cursor:away", ());
                    }
                }
                WindowEvent::CloseRequested { api, .. } => {
                    let state = app.state::<AppState>();
                    if !state.quitting.load(Ordering::Relaxed) {
                        api.prevent_close();
                        log_event("a close request reached the panel; it stays open");
                    }
                }
                WindowEvent::Destroyed => {
                    log_event("the panel window was destroyed");
                    let state = app.state::<AppState>();
                    state.quitting.store(true, Ordering::SeqCst);
                    state.store.shutdown();
                    state.watcher.stop();
                    if let Some(ocr) = shared_ocr().get() {
                        ocr.stop();
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            panel_set_interactive,
            panel_set_preview,
            panel_set_stay_open,
            settings_get,
            settings_set,
            shortcut_set,
            items_get,
            notices_get,
            notice_dismiss,
            ocr_languages,
            system_fonts,
            update_get,
            update_open,
            data_open,
            backup_export,
            backup_open,
            backup_apply,
            backup_cancel,
            accent_get,
            app_diagnostics,
            items_copy,
            items_paste,
            items_paste_part,
            queue_start,
            queue_cancel,
            queue_get,
            items_extract,
            items_rename,
            items_pin,
            items_slot,
            items_tag,
            items_rename_tag,
            items_delete,
            items_undo,
            emoji_paste,
            text_paste,
            qr_svg,
            items_paste_ocr,
            items_paste_converted,
            files_action,
            items_merge,
            items_split,
            items_clear,
            items_drag,
            items_drop,
        ])
        .build(tauri::generate_context!())
        .expect("error while building HafaClip")
        .run(|_app, event| match event {
            tauri::RunEvent::ExitRequested { code, .. } => {
                log_event(&format!("exit requested ({})", code.map_or("the last window closed".into(), |c| format!("code {c}"))));
            }
            tauri::RunEvent::Exit => log_event("exited"),
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    #[test]
    fn crash_log_records_the_panic_and_where() {
        let dir = std::env::temp_dir().join(format!("hafaclip-crash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("crash.log");
        super::install_crash_log(log.clone());
        let joined = std::thread::Builder::new()
            .name("crash-test".into())
            .spawn(|| panic!("boom 42"))
            .unwrap()
            .join();
        let _ = std::panic::take_hook();
        assert!(joined.is_err());
        let text = std::fs::read_to_string(&log).unwrap();
        let events = std::fs::read_to_string(dir.join("events.log")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(text.contains("boom 42") && text.contains("lib.rs") && text.contains("'crash-test'"), "{text}");
        assert!(events.contains("closed by a panic"), "{events}");
    }

    #[test]
    fn the_paste_stack_keeps_the_chosen_order_and_passes_over_deleted_items() {
        let mut queue: std::collections::VecDeque<String> = ["c", "gone", "a", "b"].map(String::from).into();
        let exists = |id: &str| id != "gone";
        assert_eq!(super::take_next(&mut queue, exists).as_deref(), Some("c"));
        assert_eq!(super::take_next(&mut queue, exists).as_deref(), Some("a"));
        assert_eq!(super::take_next(&mut queue, exists).as_deref(), Some("b"));
        assert_eq!(super::take_next(&mut queue, exists), None);
        assert!(queue.is_empty());
    }

    #[test]
    fn capped_log_appends_then_starts_over() {
        let log = std::env::temp_dir().join(format!("hafaclip-events-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&log);
        super::append_capped(&log, "one");
        super::append_capped(&log, "two");
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "one\ntwo\n");
        std::fs::write(&log, vec![b'x'; 64 * 1024]).unwrap();
        super::append_capped(&log, "fresh");
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "fresh\n");
        let _ = std::fs::remove_file(&log);
        assert!(super::local_time().len() >= 19);
    }

    #[test]
    fn damaged_settings_are_kept_and_told() {
        for damage in [&b""[..], b"{\"ignoredApps\": [\"kee", b"{\"theme\": \"\xff\"}"] {
            let dir = std::env::temp_dir().join(format!("hafaclip-settings-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("settings.json"), damage).unwrap();
            let (_, notice) = super::load_settings(&dir);
            let again = super::load_settings(&dir).1;
            let kept = std::fs::read_dir(&dir)
                .unwrap()
                .map(|f| f.unwrap().path())
                .find(|p| p.to_string_lossy().contains("settings.json.corrupt-"))
                .map(|p| std::fs::read(p).unwrap());
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(kept.as_deref(), Some(damage));
            assert_eq!((notice, again), (Some(super::SETTINGS_DAMAGED), None));
        }
    }

    #[test]
    fn settings_come_back_as_saved_and_a_failed_save_keeps_the_older_ones() {
        let dir = std::env::temp_dir().join(format!("hafaclip-settings-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(super::load_settings(&dir).1, None); // a first start has nothing to tell
        let mut s = super::Settings { ignored_apps: vec!["keepass.exe".into()], ..Default::default() };
        super::store_settings(&dir, &s).unwrap();
        std::fs::create_dir(dir.join("settings.json.tmp")).unwrap(); // the next save cannot be written
        s.ignored_apps.clear();
        assert!(super::store_settings(&dir, &s).is_err());
        let (back, notice) = super::load_settings(&dir);
        #[cfg(windows)]
        let held = {
            use std::os::windows::fs::OpenOptionsExt;
            let _hold = std::fs::OpenOptions::new().read(true).share_mode(0).open(dir.join("settings.json")).unwrap();
            super::load_settings(&dir).1
        };
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((back.ignored_apps, notice), (vec!["keepass.exe".to_string()], None));
        #[cfg(windows)]
        assert_eq!(held, Some(super::SETTINGS_HELD));
    }
}
