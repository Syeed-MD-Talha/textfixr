//! Orchestration: trigger → capture → popup → engine → apply.

use std::sync::atomic::Ordering;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use crate::capture::{self, CaptureError};
use crate::engine::{self, EngineError};
use crate::settings::{self, EngineMode, Settings};
use crate::state::{AppState, AutoPending, CaptureSession, CaptureSource, PopupState};
use crate::{secrets, windows_ui};

#[derive(Serialize, Clone)]
struct ToastPayload {
    text: String,
    variant: &'static str,
    clickable: bool,
}

pub fn toast(app: &AppHandle, text: &str, variant: &'static str, clickable: bool, ttl_ms: u64) {
    let st = app.state::<AppState>();
    let gen = st.toast_gen.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = app.emit_to(
        "toast",
        "toast://show",
        ToastPayload { text: text.to_string(), variant, clickable },
    );
    windows_ui::show_overlay_near_cursor(app, "toast", windows_ui::TOAST_W, windows_ui::TOAST_H);
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(ttl_ms)).await;
        if app2.state::<AppState>().toast_gen.load(Ordering::SeqCst) == gen {
            windows_ui::hide(&app2, "toast");
        }
    });
}

pub fn set_popup_state(app: &AppHandle, state: PopupState) {
    *app.state::<AppState>().popup_state.lock().unwrap() = Some(state.clone());
    let _ = app.emit_to("popup", "popup://state", state);
}

pub fn open_settings(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("settings") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn setup_complete(s: &Settings) -> bool {
    s.privacy_notice_accepted && (s.engine_mode != EngineMode::Llm || s.active_profile().is_some())
}

/// Entry point for the hotkey and the Fix button.
pub async fn trigger(app: AppHandle, source: CaptureSource) {
    let st = app.state::<AppState>();
    let settings = st.settings();
    if settings.paused {
        return;
    }
    if !setup_complete(&settings) {
        toast(&app, "Finish setup in Settings first", "info", false, 2500);
        open_settings(&app);
        return;
    }
    if st.capturing.swap(true, Ordering::SeqCst) {
        return; // a capture is already running (hotkey pressed twice quickly)
    }
    windows_ui::hide_fix_button(&app);
    if settings.active_profile().is_some_and(|p| p.kind == crate::settings::ProfileKind::Embedded) {
        engine::local::preload();
    }
    let s2 = settings.clone();
    let res = tokio::task::spawn_blocking(move || capture::capture_selection(&s2, source)).await;
    st.capturing.store(false, Ordering::SeqCst);

    let session = match res {
        Ok(Ok(s)) => s,
        Ok(Err(CaptureError::OwnWindow)) | Err(_) => return,
        Ok(Err(e)) => {
            toast(&app, &e.to_string(), "info", false, 2000);
            return;
        }
    };
    start_session(&app, session);
}

fn start_session(app: &AppHandle, session: CaptureSession) {
    let st = app.state::<AppState>();
    let id = session.id;
    let original = session.original_text.clone();
    *st.session.lock().unwrap() = Some(session);
    *st.auto_pending.lock().unwrap() = None;
    set_popup_state(
        app,
        PopupState::Loading { session_id: id.to_string(), original: original.clone() },
    );
    windows_ui::show_popup(app);
    spawn_check(app, id, original);
}

/// Open the popup for an already-computed auto-mode result.
pub fn open_auto_popup(app: &AppHandle) {
    let st = app.state::<AppState>();
    let Some(p) = st.auto_pending.lock().unwrap().take() else { return };
    let AutoPending { session, result, model } = p;
    let state = PopupState::Result {
        session_id: session.id.to_string(),
        original: session.original_text.clone(),
        result,
        model,
        refining: false,
        note: None,
    };
    *st.session.lock().unwrap() = Some(session);
    set_popup_state(app, state);
    windows_ui::show_popup(app);
}

/// Run the engine for the current session, cancelling any in-flight request.
pub fn spawn_check(app: &AppHandle, session_id: Uuid, original: String) {
    let st = app.state::<AppState>();
    if let Some(h) = st.check_task.lock().unwrap().take() {
        h.abort();
    }
    let app2 = app.clone();
    let handle = tauri::async_runtime::spawn(async move {
        let st = app2.state::<AppState>();
        let settings = st.settings();
        let sid = session_id.to_string();
        let still_current = |app: &AppHandle| {
            app.state::<AppState>().session.lock().unwrap().as_ref().map(|s| s.id) == Some(session_id)
        };
        let profile = settings.active_profile().cloned();
        let quick_only = settings.engine_mode == EngineMode::Quick
            || (settings.engine_mode == EngineMode::Both && profile.is_none());

        // 1. Instant offline check.
        let mut quick = None;
        if settings.engine_mode != EngineMode::Llm {
            let q = engine::check_quick(&original, settings.sensitivity).await;
            if !still_current(&app2) {
                return;
            }
            if quick_only {
                set_popup_state(
                    &app2,
                    PopupState::Result {
                        session_id: sid,
                        original,
                        result: q,
                        model: engine::quick::LABEL.to_string(),
                        refining: false,
                        note: None,
                    },
                );
                return;
            }
            // Show quick fixes right away; stay on "Checking…" if it found nothing.
            if q.has_error {
                set_popup_state(
                    &app2,
                    PopupState::Result {
                        session_id: sid.clone(),
                        original: original.clone(),
                        result: q.clone(),
                        model: engine::quick::LABEL.to_string(),
                        refining: true,
                        note: None,
                    },
                );
            }
            quick = Some(q);
        }

        // 2. The language model.
        let model = profile.as_ref().map(|p| p.model.clone()).unwrap_or_default();
        let outcome = match &profile {
            None => Err(EngineError::NoProfile),
            Some(profile) => {
                let key = secrets::get(&profile.id);
                engine::check_text(
                    profile,
                    key.as_deref(),
                    &original,
                    settings.alternatives_count,
                    settings.sensitivity,
                    true,
                )
                .await
            }
        };
        if !still_current(&app2) {
            return;
        }
        let state = match outcome {
            Ok(o) => {
                if o.json_mode_unsupported {
                    disable_json_mode(&app2);
                }
                PopupState::Result { session_id: sid, original, result: o.result, model, refining: false, note: None }
            }
            Err(e) => {
                log::warn!("engine error: {e}");
                match quick {
                    // Keep the instant result and say why the smart check is missing.
                    Some(q) => PopupState::Result {
                        session_id: sid,
                        original,
                        result: q,
                        model: engine::quick::LABEL.to_string(),
                        refining: false,
                        note: Some(format!("Smart check unavailable: {e}")),
                    },
                    None => PopupState::Error {
                        session_id: sid,
                        original,
                        can_retry: !matches!(e, EngineError::NoProfile),
                        message: e.to_string(),
                    },
                }
            }
        };
        set_popup_state(&app2, state);
    });
    *st.check_task.lock().unwrap() = Some(handle);
}

fn disable_json_mode(app: &AppHandle) {
    let st = app.state::<AppState>();
    let mut s = st.settings.lock().unwrap();
    if let Some(id) = s.active_profile_id.clone() {
        if let Some(p) = s.profiles.iter_mut().find(|p| p.id == id) {
            p.json_mode = false;
        }
    }
    let _ = settings::save(app, &s);
    drop(s);
    let _ = app.emit("settings://changed", ());
}

pub fn cancel_check(app: &AppHandle) {
    if let Some(h) = app.state::<AppState>().check_task.lock().unwrap().take() {
        h.abort();
    }
}
