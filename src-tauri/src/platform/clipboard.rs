use std::thread::sleep;
use std::time::Duration;

use arboard::{Clipboard, SetExtWindows};
use windows::Win32::System::DataExchange::{
    CountClipboardFormats, GetClipboardSequenceNumber, IsClipboardFormatAvailable,
};

const CF_UNICODETEXT: u32 = 13;

pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

fn with_clipboard<T>(mut f: impl FnMut(&mut Clipboard) -> Result<T, arboard::Error>) -> Option<T> {
    for _ in 0..5 {
        if let Ok(mut cb) = Clipboard::new() {
            match f(&mut cb) {
                Ok(v) => return Some(v),
                Err(arboard::Error::ContentNotAvailable) => return None,
                Err(_) => {}
            }
        }
        sleep(Duration::from_millis(30));
    }
    None
}

pub fn get_text() -> Option<String> {
    with_clipboard(|cb| cb.get_text())
}

/// Write text, asking Windows to keep it out of clipboard history (Win+V).
pub fn set_text(s: &str) -> bool {
    with_clipboard(|cb| cb.set().exclude_from_history().text(s.to_owned())).is_some()
}

/// True if the clipboard holds something but no Unicode text (image, files, ...).
fn holds_non_text() -> bool {
    unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT).is_err() && CountClipboardFormats() > 0 }
}

/// v1 limitation: only text is preserved. Non-text content is left alone.
pub struct ClipboardSnapshot {
    text: Option<String>,
    non_text: bool,
}

impl ClipboardSnapshot {
    pub fn save() -> Self {
        let non_text = holds_non_text();
        if non_text {
            log::info!("clipboard holds non-text content; it will not be restored");
        }
        Self {
            text: if non_text { None } else { get_text() },
            non_text,
        }
    }

    pub fn restore(&self) {
        if self.non_text {
            return;
        }
        match &self.text {
            Some(t) => {
                set_text(t);
            }
            None => {
                with_clipboard(|cb| cb.clear());
            }
        }
    }
}
