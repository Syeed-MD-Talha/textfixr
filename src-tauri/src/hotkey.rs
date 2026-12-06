use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::flow;
use crate::state::CaptureSource;

pub fn register(app: &AppHandle, hotkey: &str) -> Result<(), String> {
    app.global_shortcut()
        .on_shortcut(hotkey, |app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                let app = app.clone();
                tauri::async_runtime::spawn(flow::trigger(app, CaptureSource::Hotkey));
            }
        })
        .map_err(|e| e.to_string())
}

pub fn unregister(app: &AppHandle, hotkey: &str) {
    let _ = app.global_shortcut().unregister(hotkey);
}

/// Swap hotkeys. On failure the old one stays registered.
pub fn change(app: &AppHandle, old: &str, new: &str) -> Result<(), String> {
    if old == new {
        return Ok(());
    }
    unregister(app, old);
    if register(app, new).is_err() {
        let _ = register(app, old);
        return Err("Hotkey already in use".into());
    }
    Ok(())
}
