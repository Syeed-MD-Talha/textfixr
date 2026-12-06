use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::Mutex;
use std::time::Instant;

use serde::Serialize;
use uuid::Uuid;

use crate::engine::CheckResult;
use crate::settings::Settings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureSource {
    Hotkey,
    FixButton,
    Auto,
}

#[derive(Clone, Debug)]
pub struct CaptureSession {
    pub id: Uuid,
    pub target_hwnd: isize,
    pub original_text: String,
    #[allow(dead_code)]
    pub source: CaptureSource,
    pub auto_typed_len: Option<usize>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PopupState {
    Loading {
        session_id: String,
        original: String,
    },
    Result {
        session_id: String,
        original: String,
        result: CheckResult,
        model: String,
        /// A slower, smarter check is still running and may replace this result.
        refining: bool,
        note: Option<String>,
    },
    Error {
        session_id: String,
        original: String,
        message: String,
        can_retry: bool,
    },
}

pub struct AutoPending {
    pub session: CaptureSession,
    pub result: CheckResult,
    pub model: String,
}

pub struct AppState {
    pub settings: Mutex<Settings>,
    pub session: Mutex<Option<CaptureSession>>,
    pub popup_state: Mutex<Option<PopupState>>,
    pub check_task: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    pub popup_shown_at: Mutex<Option<Instant>>,
    pub auto_pending: Mutex<Option<AutoPending>>,
    /// Bumped on every buffered keystroke; stale auto-check results are dropped.
    pub auto_gen: AtomicU64,
    /// Set by background tasks to ask the auto-mode loop to clear its typing buffer.
    pub auto_reset: AtomicBool,
    pub toast_gen: AtomicU64,
    /// Physical rect (x, y, w, h) of the Fix button while visible.
    pub fixbtn_rect: Mutex<Option<(i32, i32, i32, i32)>>,
    /// The pointer is over the Fix button: keep it on screen.
    pub fixbtn_hover: AtomicBool,
    /// Cursor offset inside the Fix button while it is being dragged.
    pub fixbtn_drag: Mutex<Option<(i32, i32)>>,
    pub capturing: AtomicBool,
    pub applying: AtomicBool,
}

impl AppState {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings: Mutex::new(settings),
            session: Mutex::new(None),
            popup_state: Mutex::new(None),
            check_task: Mutex::new(None),
            popup_shown_at: Mutex::new(None),
            auto_pending: Mutex::new(None),
            auto_gen: AtomicU64::new(0),
            auto_reset: AtomicBool::new(false),
            toast_gen: AtomicU64::new(0),
            fixbtn_rect: Mutex::new(None),
            fixbtn_hover: AtomicBool::new(false),
            fixbtn_drag: Mutex::new(None),
            capturing: AtomicBool::new(false),
            applying: AtomicBool::new(false),
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }
}
