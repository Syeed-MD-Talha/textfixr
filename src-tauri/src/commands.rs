use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;

use crate::capture::{self, ReplaceError};
use crate::engine::{self, client};
use crate::platform::{clipboard, focus, hooks};
use crate::settings::{self, Mode, Settings};
use crate::state::{AppState, PopupState};
use crate::{flow, hotkey, secrets, selection_watch, tray, windows_ui};

#[derive(Serialize)]
pub struct SettingsView {
    settings: Settings,
    /// profile id → masked key hint (`None` = no key stored)
    keys: HashMap<String, Option<String>>,
}

#[derive(Serialize)]
pub struct TestResult {
    ok: bool,
    latency_ms: u64,
    message: String,
}

#[derive(Serialize)]
pub struct AppInfo {
    version: String,
}

/// Start/stop the keyboard hook to match the current settings.
pub fn sync_hooks(s: &Settings) {
    if s.mode == Mode::Auto && !s.paused && s.privacy_notice_accepted {
        hooks::start_keyboard_hook();
    } else {
        hooks::stop_keyboard_hook();
    }
}

/// Validate, persist and apply new settings live.
pub fn apply_settings(app: &AppHandle, mut new: Settings) -> Result<(), String> {
    new.sanitize();
    let st = app.state::<AppState>();
    let old = st.settings();
    hotkey::change(app, &old.hotkey, &new.hotkey)?;
    settings::save(app, &new)?;
    if new.autostart != old.autostart {
        let mgr = app.autolaunch();
        let r = if new.autostart { mgr.enable() } else { mgr.disable() };
        if let Err(e) = r {
            log::warn!("autostart change failed: {e}");
        }
    }
    *st.settings.lock().unwrap() = new.clone();
    sync_hooks(&new);
    if new.paused {
        windows_ui::hide_fix_button(app);
    }
    tray::refresh(app);
    let _ = app.emit("settings://changed", ());
    Ok(())
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> SettingsView {
    let settings = state.settings();
    let keys = settings
        .profiles
        .iter()
        .map(|p| (p.id.clone(), secrets::get(&p.id).map(|k| secrets::mask(&k))))
        .collect();
    SettingsView { settings, keys }
}

#[tauri::command]
pub fn save_settings(app: AppHandle, settings: Settings) -> Result<(), String> {
    apply_settings(&app, settings)
}

#[tauri::command]
pub fn set_api_key(app: AppHandle, profile_id: String, key: String) -> Result<(), String> {
    secrets::set(&profile_id, &key)?;
    let _ = app.emit("settings://changed", ());
    Ok(())
}

#[tauri::command]
pub fn delete_api_key(app: AppHandle, profile_id: String) -> Result<(), String> {
    secrets::delete(&profile_id)?;
    let _ = app.emit("settings://changed", ());
    Ok(())
}

/// Unambiguous errors (agreement and plural) that every usable model should fix.
const TEST_SENTENCE: &str = "He have two cat and they is very cute.";

#[tauri::command]
pub async fn test_profile(state: State<'_, AppState>, profile_id: String) -> Result<TestResult, String> {
    let settings = state.settings();
    let profile = settings
        .profiles
        .iter()
        .find(|p| p.id == profile_id)
        .cloned()
        .ok_or("Profile not found. Save it first.")?;
    let key = secrets::get(&profile.id);
    let start = Instant::now();
    let res = engine::check_text(
        &profile,
        key.as_deref(),
        TEST_SENTENCE,
        settings.alternatives_count,
        // Judge the test with "Everything" so the user's sensitivity can't hide the fix.
        crate::settings::Sensitivity::All,
        false,
    )
    .await;
    let latency_ms = start.elapsed().as_millis() as u64;
    Ok(match res {
        Ok(o) => TestResult {
            ok: true,
            latency_ms,
            message: if o.result.has_error {
                format!("Works. Test sentence “{TEST_SENTENCE}” was fixed to “{}”", o.result.corrected)
            } else {
                format!(
                    "Connected, but the model left the test sentence “{TEST_SENTENCE}” unchanged. It may be too small for grammar fixing; try another model."
                )
            },
        },
        Err(e) => TestResult { ok: false, latency_ms, message: e.to_string() },
    })
}

#[tauri::command]
pub async fn list_local_models(
    state: State<'_, AppState>,
    base_url: String,
    profile_id: Option<String>,
) -> Result<Vec<String>, String> {
    let key = profile_id.as_deref().and_then(secrets::get);
    let url = format!("{}/models", base_url.trim().trim_end_matches('/'));
    let http = client::http_client(15).map_err(|e| e.to_string())?;
    let mut req = http.get(&url);
    if let Some(k) = key {
        req = req.bearer_auth(k);
    }
    let _ = &state;
    let resp = req.send().await.map_err(|_| format!("Can't reach {base_url}. Is the server running?"))?;
    if !resp.status().is_success() {
        return Err(format!("Server answered {}", resp.status().as_u16()));
    }
    let v: serde_json::Value = resp.json().await.map_err(|_| "Unreadable model list".to_string())?;
    let mut names: Vec<String> = v["data"]
        .as_array()
        .map(|a| a.iter().filter_map(|m| m["id"].as_str().map(String::from)).collect())
        .unwrap_or_default();
    names.sort();
    Ok(names)
}

#[tauri::command]
pub fn popup_ready(state: State<'_, AppState>) -> Option<PopupState> {
    state.popup_state.lock().unwrap().clone()
}

#[tauri::command]
pub fn popup_resize(app: AppHandle, height: f64) {
    windows_ui::resize_popup(&app, height);
}

#[tauri::command]
pub async fn apply_choice(app: AppHandle, session_id: String, text: String) -> Result<(), String> {
    let st = app.state::<AppState>();
    let session = st
        .session
        .lock()
        .unwrap()
        .clone()
        .filter(|s| s.id.to_string() == session_id)
        .ok_or("This suggestion has expired.")?;
    if st.applying.swap(true, Ordering::SeqCst) {
        return Err("Already applying".into());
    }
    flow::cancel_check(&app);
    let settings = st.settings();
    let app2 = app.clone();
    let s2 = session.clone();
    let res = tokio::task::spawn_blocking(move || capture::replace_selection(&app2, &s2, &text, &settings)).await;
    st.applying.store(false, Ordering::SeqCst);
    match res {
        Ok(Ok(())) => {
            *st.session.lock().unwrap() = None;
            st.auto_reset.store(true, Ordering::SeqCst);
            Ok(())
        }
        Ok(Err(e)) => {
            // Text is on the clipboard; bring the popup back so the user can see why.
            windows_ui::show_popup(&app);
            if e == ReplaceError::AutoMismatch {
                flow::toast(&app, &e.to_string(), "error", false, 3500);
                st.auto_reset.store(true, Ordering::SeqCst);
            }
            Err(e.to_string())
        }
        Err(_) => Err("Internal error while pasting.".into()),
    }
}

#[tauri::command]
pub fn copy_choice(text: String) {
    clipboard::set_text(text.trim());
}

#[tauri::command]
pub async fn dismiss_popup(app: AppHandle) {
    let st = app.state::<AppState>();
    windows_ui::hide(&app, "popup");
    flow::cancel_check(&app);
    let session = st.session.lock().unwrap().take();
    if let Some(s) = session {
        st.auto_reset.store(true, Ordering::SeqCst);
        let _ = tokio::task::spawn_blocking(move || focus::activate(s.target_hwnd)).await;
    }
}

#[tauri::command]
pub fn retry_check(app: AppHandle, session_id: String) {
    let st = app.state::<AppState>();
    let session = st.session.lock().unwrap().clone().filter(|s| s.id.to_string() == session_id);
    if let Some(s) = session {
        flow::set_popup_state(
            &app,
            PopupState::Loading { session_id, original: s.original_text.clone() },
        );
        flow::spawn_check(&app, s.id, s.original_text);
    }
}

#[tauri::command]
pub fn fix_button_clicked(app: AppHandle) {
    tauri::async_runtime::spawn(selection_watch::fix_button_clicked(app));
}

/// The × on the floating button: turn the button off (hotkey keeps working).
#[tauri::command]
pub fn dismiss_fix_button(app: AppHandle) {
    windows_ui::hide_fix_button(&app);
    let mut s = app.state::<AppState>().settings();
    s.show_fix_button = false;
    if let Err(e) = apply_settings(&app, s) {
        log::warn!("disable fix button failed: {e}");
    }
    flow::toast(&app, "Floating button off — turn it back on from the tray menu", "info", false, 2800);
}

#[tauri::command]
pub fn fix_button_hover(app: AppHandle, on: bool) {
    app.state::<AppState>().fixbtn_hover.store(on, Ordering::SeqCst);
}

#[tauri::command]
pub fn fix_button_drag(app: AppHandle, phase: String) {
    match phase.as_str() {
        "begin" => windows_ui::fix_button_drag_begin(&app),
        "move" => windows_ui::fix_button_drag_move(&app),
        _ => windows_ui::fix_button_drag_end(&app),
    }
}

#[tauri::command]
pub fn local_model_status() -> engine::local::ModelStatus {
    engine::local::status()
}

#[tauri::command]
pub async fn download_local_model(app: AppHandle) -> Result<(), String> {
    engine::local::download(app).await
}

#[tauri::command]
pub fn cancel_local_download() {
    engine::local::cancel_download();
}

#[tauri::command]
pub fn delete_local_model() -> Result<(), String> {
    engine::local::delete()
}

#[tauri::command]
pub fn toast_clicked(app: AppHandle) {
    windows_ui::hide(&app, "toast");
    flow::open_auto_popup(&app);
}

#[tauri::command]
pub fn open_settings(app: AppHandle) {
    flow::open_settings(&app);
}

#[tauri::command]
pub fn clear_cache() {
    engine::clear_cache();
}

#[tauri::command]
pub fn get_app_info(app: AppHandle) -> AppInfo {
    AppInfo { version: app.package_info().version.to_string() }
}

/// "Add current app…": wait 3 s for the user to focus the target, then read its exe name.
#[tauri::command]
pub async fn pick_current_app() -> Result<String, String> {
    tokio::time::sleep(Duration::from_secs(3)).await;
    let hwnd = focus::foreground_hwnd();
    if focus::is_own_process(hwnd) {
        return Err("TextFixr itself was focused. Click the target app within 3 seconds.".into());
    }
    focus::process_name(hwnd).ok_or_else(|| "Couldn't read the app name.".into())
}
