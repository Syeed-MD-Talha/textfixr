use std::thread::sleep;
use std::time::{Duration, Instant};

use tauri::AppHandle;
use thiserror::Error;
use uuid::Uuid;

use crate::platform::{clipboard, focus, keys};
use crate::settings::Settings;
use crate::state::{CaptureSession, CaptureSource};
use crate::windows_ui;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CaptureError {
    #[error("TextFixr window is focused")]
    OwnWindow,
    #[error("This app is excluded")]
    Excluded,
    #[error("No text selected")]
    NoSelection,
    #[error("Text too long (max {0} characters)")]
    TooLong(usize),
    #[error("No English text found")]
    NotEnglish,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ReplaceError {
    #[error("Copied — paste manually")]
    FocusFailed,
    #[error("Couldn't replace automatically — copied to clipboard")]
    AutoMismatch,
}

pub fn leading_ws(s: &str) -> &str {
    &s[..s.len() - s.trim_start().len()]
}

pub fn trailing_ws(s: &str) -> &str {
    &s[s.trim_end().len()..]
}

pub fn rebuild_with_whitespace(original: &str, chosen: &str) -> String {
    format!("{}{}{}", leading_ws(original), chosen.trim(), trailing_ws(original))
}

/// Copy the current selection of the foreground window via Ctrl+C. Restores the
/// user's clipboard before returning.
pub fn copy_selection(settings: &Settings, hotkey_vk: Option<u16>) -> Option<String> {
    keys::wait_modifiers_released(hotkey_vk, 600);
    keys::force_release_modifiers(hotkey_vk);
    let snapshot = clipboard::ClipboardSnapshot::save();
    // Slow apps (browsers, Electron) can need a second Ctrl+C or more than the configured
    // timeout right after the hotkey; waiting is free because we return as soon as the
    // clipboard changes.
    let timeout = Duration::from_millis(settings.copy_timeout_ms.max(900));
    let mut changed = false;
    for _attempt in 0..2 {
        let seq0 = clipboard::sequence();
        keys::send_copy();
        let start = Instant::now();
        while start.elapsed() < timeout {
            if clipboard::sequence() != seq0 {
                changed = true;
                break;
            }
            sleep(Duration::from_millis(20));
        }
        if changed {
            break;
        }
    }
    if !changed {
        snapshot.restore();
        return None;
    }
    let text = clipboard::get_text();
    snapshot.restore();
    text
}

pub fn capture_selection(
    settings: &Settings,
    source: CaptureSource,
) -> Result<CaptureSession, CaptureError> {
    let hwnd = focus::foreground_hwnd();
    if hwnd == 0 || focus::is_own_process(hwnd) {
        return Err(CaptureError::OwnWindow);
    }
    if focus::process_name(hwnd).is_some_and(|n| settings.is_excluded(&n)) {
        return Err(CaptureError::Excluded);
    }
    let vk = if source == CaptureSource::Hotkey {
        keys::vk_from_hotkey(&settings.hotkey)
    } else {
        None
    };
    let text = copy_selection(settings, vk).ok_or(CaptureError::NoSelection)?;
    if text.trim().is_empty() {
        return Err(CaptureError::NoSelection);
    }
    if text.chars().count() > settings.max_chars {
        return Err(CaptureError::TooLong(settings.max_chars));
    }
    if !text.chars().any(|c| c.is_ascii_alphabetic()) {
        return Err(CaptureError::NotEnglish);
    }
    Ok(CaptureSession {
        id: Uuid::new_v4(),
        target_hwnd: hwnd,
        original_text: text,
        source,
        auto_typed_len: None,
    })
}

/// Paste `chosen` over the selection (or the auto-typed text) in the original app.
pub fn replace_selection(
    app: &AppHandle,
    session: &CaptureSession,
    chosen: &str,
    settings: &Settings,
) -> Result<(), ReplaceError> {
    let final_text = rebuild_with_whitespace(&session.original_text, chosen);
    let snapshot = clipboard::ClipboardSnapshot::save();
    windows_ui::hide(app, "popup");

    if !focus::activate(session.target_hwnd) {
        clipboard::set_text(&final_text); // leave it for a manual paste
        return Err(ReplaceError::FocusFailed);
    }
    sleep(Duration::from_millis(60));

    if let Some(len) = session.auto_typed_len {
        // Select what was typed and verify it before overwriting anything.
        keys::send_shift_left(len);
        sleep(Duration::from_millis(40));
        let seq0 = clipboard::sequence();
        keys::send_copy();
        let start = Instant::now();
        while clipboard::sequence() == seq0
            && start.elapsed() < Duration::from_millis(settings.copy_timeout_ms)
        {
            sleep(Duration::from_millis(20));
        }
        let selected = if clipboard::sequence() != seq0 { clipboard::get_text() } else { None };
        let matches = selected
            .as_deref()
            .is_some_and(|s| s.trim_end() == session.original_text.trim_end());
        if !matches {
            keys::send_key(keys::VK_RIGHT_KEY);
            clipboard::set_text(&final_text);
            return Err(ReplaceError::AutoMismatch);
        }
    }

    clipboard::set_text(&final_text);
    sleep(Duration::from_millis(60));
    keys::send_paste();
    sleep(Duration::from_millis(settings.paste_delay_ms));
    snapshot.restore();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitespace_helpers() {
        assert_eq!(leading_ws("  \n hi there \t\n"), "  \n ");
        assert_eq!(trailing_ws("  \n hi there \t\n"), " \t\n");
        assert_eq!(leading_ws("x"), "");
        assert_eq!(trailing_ws(""), "");
    }

    #[test]
    fn rebuild_keeps_whitespace() {
        assert_eq!(rebuild_with_whitespace(" a b \n", "  A B  "), " A B \n");
    }
}
