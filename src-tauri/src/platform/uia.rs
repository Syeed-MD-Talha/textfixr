//! Password-field detection through UI Automation, on a dedicated thread.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use super::focus;

const SENSITIVE_APPS: [&str; 7] = [
    "keepass.exe",
    "keepassxc.exe",
    "1password.exe",
    "bitwarden.exe",
    "lastpass.exe",
    "credentialuibroker.exe",
    "consent.exe",
];

type Req = Sender<bool>;

static WORKER: OnceLock<Mutex<Sender<Req>>> = OnceLock::new();

fn worker_loop(rx: Receiver<Req>) {
    let automation = uiautomation::UIAutomation::new().ok();
    while let Ok(reply) = rx.recv() {
        let is_pw = automation
            .as_ref()
            .and_then(|a| a.get_focused_element().ok())
            .and_then(|el| el.is_password().ok())
            .unwrap_or(false);
        let _ = reply.send(is_pw);
    }
}

fn worker() -> &'static Mutex<Sender<Req>> {
    WORKER.get_or_init(|| {
        let (tx, rx) = channel::<Req>();
        std::thread::Builder::new()
            .name("textfixr-uia".into())
            .spawn(move || worker_loop(rx))
            .expect("spawn uia thread");
        Mutex::new(tx)
    })
}

/// True if the focused element is a password field, or the foreground app is a
/// built-in sensitive app. Any error → false.
pub fn focused_is_password() -> bool {
    if let Some(name) = focus::process_name(focus::foreground_hwnd()) {
        if SENSITIVE_APPS.contains(&name.as_str()) {
            return true;
        }
    }
    let (reply_tx, reply_rx) = channel();
    if worker().lock().unwrap().send(reply_tx).is_err() {
        return false;
    }
    reply_rx
        .recv_timeout(Duration::from_millis(200))
        .unwrap_or(false)
}
