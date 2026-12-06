use std::mem::size_of;
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub const VK_C: u16 = 0x43;
pub const VK_V: u16 = 0x56;
pub const VK_RIGHT_KEY: u16 = 0x27;

fn is_extended(vk: u16) -> bool {
    matches!(
        VIRTUAL_KEY(vk),
        VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_INSERT | VK_DELETE
    )
}

fn key_input(vk: u16, up: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    if is_extended(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send(inputs: &[INPUT]) {
    if inputs.is_empty() {
        return;
    }
    unsafe {
        SendInput(inputs, size_of::<INPUT>() as i32);
    }
}

pub fn is_down(vk: u16) -> bool {
    unsafe { (GetAsyncKeyState(vk as i32) as u16) & 0x8000 != 0 }
}

const MODIFIERS: [u16; 5] = [0x11, 0x10, 0x12, 0x5B, 0x5C]; // Ctrl Shift Alt LWin RWin

/// Map the last token of a hotkey string ("Ctrl+Shift+G") to a virtual-key code.
pub fn vk_from_hotkey(hotkey: &str) -> Option<u16> {
    let tok = hotkey.rsplit('+').next()?.trim().to_uppercase();
    let b = tok.as_bytes();
    if b.len() == 1 && (b[0].is_ascii_uppercase() || b[0].is_ascii_digit()) {
        return Some(b[0] as u16);
    }
    if let Some(n) = tok.strip_prefix('F').and_then(|n| n.parse::<u16>().ok()) {
        if (1..=24).contains(&n) {
            return Some(0x70 + n - 1);
        }
    }
    match tok.as_str() {
        "SPACE" => Some(0x20),
        "ENTER" => Some(0x0D),
        "TAB" => Some(0x09),
        _ => None,
    }
}

/// Wait until the hotkey's modifiers and main key are physically released.
pub fn wait_modifiers_released(main_key: Option<u16>, timeout_ms: u64) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(timeout_ms) {
        let any = MODIFIERS.iter().any(|&k| is_down(k)) || main_key.is_some_and(is_down);
        if !any {
            return;
        }
        sleep(Duration::from_millis(10));
    }
}

/// If keys are still held after the timeout, synthesise key-up events for them.
pub fn force_release_modifiers(main_key: Option<u16>) {
    let mut ups = vec![];
    for k in MODIFIERS.iter().copied().chain(main_key) {
        if is_down(k) {
            ups.push(key_input(k, true));
        }
    }
    send(&ups);
}

pub fn send_key(vk: u16) {
    send(&[key_input(vk, false), key_input(vk, true)]);
}

fn send_combo(modifier: u16, key: u16) {
    send(&[
        key_input(modifier, false),
        key_input(key, false),
        key_input(key, true),
        key_input(modifier, true),
    ]);
}

pub fn send_copy() {
    send_combo(VK_CONTROL.0, VK_C);
}

pub fn send_paste() {
    send_combo(VK_CONTROL.0, VK_V);
}

/// Shift+Left × n, in chunks of 50 with a short pause between chunks.
pub fn send_shift_left(n: usize) {
    send(&[key_input(VK_SHIFT.0, false)]);
    let mut left = n;
    while left > 0 {
        let chunk = left.min(50);
        let mut v = Vec::with_capacity(chunk * 2);
        for _ in 0..chunk {
            v.push(key_input(VK_LEFT.0, false));
            v.push(key_input(VK_LEFT.0, true));
        }
        send(&v);
        left -= chunk;
        sleep(Duration::from_millis(5));
    }
    send(&[key_input(VK_SHIFT.0, true)]);
}

#[cfg(test)]
mod tests {
    use super::vk_from_hotkey;

    #[test]
    fn parses_hotkey_main_key() {
        assert_eq!(vk_from_hotkey("Ctrl+Shift+G"), Some(0x47));
        assert_eq!(vk_from_hotkey("Alt+F5"), Some(0x74));
        assert_eq!(vk_from_hotkey("Ctrl+1"), Some(0x31));
        assert_eq!(vk_from_hotkey("Ctrl+Space"), Some(0x20));
    }
}
