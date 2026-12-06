//! Auto mode: keystroke buffer + idle timer that triggers background checks.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use uuid::Uuid;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, GetKeyboardLayout, ToUnicodeEx, VK_CAPITAL,
};
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

use crate::flow;
use crate::platform::hooks::HookEvent;
use crate::platform::{focus, keys, uia};
use crate::settings::Mode;
use crate::state::{AppState, AutoPending, CaptureSession, CaptureSource};
use crate::{engine, secrets};

#[derive(Default, Clone, Copy, Debug)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub win: bool,
    pub shift: bool,
}

pub trait CharTranslator {
    fn translate(&self, vk: u32, scan: u32, mods: Mods) -> Option<String>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum BufEffect {
    Changed,
    Reset,
    Ignored,
}

#[derive(Default)]
pub struct TypingBuffer {
    pub text: String,
    pub hwnd: isize,
}

const VK_BACK: u32 = 0x08;

fn is_modifier_key(vk: u32) -> bool {
    matches!(vk, 0x10 | 0x11 | 0x12 | 0x14 | 0x5B | 0x5C | 0xA0..=0xA5 | 0x90 | 0x91)
}

fn is_reset_key(vk: u32) -> bool {
    matches!(vk, 0x09 | 0x0D | 0x1B | 0x21..=0x28 | 0x2E)
}

impl TypingBuffer {
    pub fn reset(&mut self) {
        self.text.clear();
    }

    pub fn word_count(&self) -> usize {
        self.text.split_whitespace().count()
    }

    fn pop_word(&mut self) {
        while self.text.chars().last().is_some_and(char::is_whitespace) {
            self.text.pop();
        }
        while self.text.chars().last().is_some_and(|c| !c.is_whitespace()) {
            self.text.pop();
        }
    }

    pub fn on_key(&mut self, vk: u32, scan: u32, mods: Mods, tr: &dyn CharTranslator) -> BufEffect {
        if is_modifier_key(vk) {
            return BufEffect::Ignored;
        }
        if vk == VK_BACK {
            if mods.ctrl && !mods.alt {
                self.pop_word();
            } else {
                self.text.pop();
            }
            return BufEffect::Changed;
        }
        if is_reset_key(vk) {
            self.reset();
            return BufEffect::Reset;
        }
        let altgr = mods.ctrl && mods.alt;
        if (mods.ctrl || mods.alt || mods.win) && !altgr {
            self.reset();
            return BufEffect::Reset;
        }
        match tr.translate(vk, scan, mods) {
            Some(s) => {
                let before = self.text.len();
                self.text.extend(s.chars().filter(|c| !c.is_control()));
                if self.text.len() != before {
                    BufEffect::Changed
                } else {
                    BufEffect::Ignored
                }
            }
            None => BufEffect::Ignored,
        }
    }
}

struct WinTranslator;

impl CharTranslator for WinTranslator {
    fn translate(&self, vk: u32, scan: u32, mods: Mods) -> Option<String> {
        let mut state = [0u8; 256];
        if mods.shift {
            state[0x10] = 0x80;
        }
        if mods.ctrl && mods.alt {
            state[0x11] = 0x80;
            state[0x12] = 0x80;
        }
        if unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 != 0 {
            state[0x14] = 1;
        }
        let mut out = [0u16; 8];
        unsafe {
            let tid = GetWindowThreadProcessId(focus::to_hwnd(focus::foreground_hwnd()), None);
            let layout = GetKeyboardLayout(tid);
            // flags 0x4: don't change the keyboard (dead-key) state
            let n = ToUnicodeEx(vk, scan, &state, &mut out, 0x4, Some(layout));
            if n <= 0 {
                return None;
            }
            Some(String::from_utf16_lossy(&out[..n as usize]))
        }
    }
}

#[derive(Default)]
pub struct AutoMode {
    buf: TypingBuffer,
    deadline: Option<Instant>,
    last_checked: String,
}

fn current_mods() -> Mods {
    Mods {
        ctrl: keys::is_down(0x11),
        alt: keys::is_down(0x12),
        win: keys::is_down(0x5B) || keys::is_down(0x5C),
        shift: keys::is_down(0x10),
    }
}

impl AutoMode {
    fn active(app: &AppHandle) -> bool {
        let s = app.state::<AppState>().settings();
        s.mode == Mode::Auto && !s.paused && s.privacy_notice_accepted
    }

    pub fn on_event(&mut self, app: &AppHandle, ev: &HookEvent) {
        match *ev {
            HookEvent::MouseDown { .. } => {
                self.buf.reset();
                self.deadline = None;
            }
            HookEvent::Key { vk, scan, down: true, .. } => {
                if !Self::active(app) {
                    return;
                }
                let st = app.state::<AppState>();
                let fg = focus::foreground_hwnd();
                if focus::is_own_process(fg) {
                    self.buf.reset();
                    self.deadline = None;
                    return;
                }
                if fg != self.buf.hwnd {
                    self.buf.reset();
                    self.buf.hwnd = fg;
                }
                match self.buf.on_key(vk, scan, current_mods(), &WinTranslator) {
                    BufEffect::Changed => {
                        st.auto_gen.fetch_add(1, Ordering::SeqCst);
                        let idle = st.settings().auto_idle_delay_ms;
                        self.deadline = Some(Instant::now() + Duration::from_millis(idle));
                    }
                    BufEffect::Reset => {
                        st.auto_gen.fetch_add(1, Ordering::SeqCst);
                        self.deadline = None;
                    }
                    BufEffect::Ignored => {}
                }
            }
            _ => {}
        }
    }

    pub fn tick(&mut self, app: &AppHandle) {
        let st = app.state::<AppState>();
        if st.auto_reset.swap(false, Ordering::SeqCst) {
            self.buf.reset();
            self.deadline = None;
        }
        let Some(d) = self.deadline else { return };
        if Instant::now() < d {
            return;
        }
        self.deadline = None;
        let settings = st.settings();
        let text = self.buf.text.clone();
        if !Self::active(app)
            || self.buf.word_count() < settings.auto_min_words as usize
            || text == self.last_checked
            || text.chars().count() > settings.max_chars
            || !text.chars().any(|c| c.is_ascii_alphabetic())
        {
            return;
        }
        let hwnd = self.buf.hwnd;
        if focus::foreground_hwnd() != hwnd
            || focus::process_name(hwnd).is_some_and(|n| settings.is_excluded(&n))
        {
            return;
        }
        self.last_checked = text.clone();
        let gen = st.auto_gen.load(Ordering::SeqCst);
        let app2 = app.clone();
        tauri::async_runtime::spawn(async move {
            run_auto_check(app2, text, hwnd, gen).await;
        });
    }
}

async fn run_auto_check(app: AppHandle, text: String, hwnd: isize, gen: u64) {
    let st = app.state::<AppState>();
    if tokio::task::spawn_blocking(uia::focused_is_password).await.unwrap_or(true) {
        return;
    }
    let settings = st.settings();
    let profile = settings.active_profile();
    let use_quick = settings.engine_mode == crate::settings::EngineMode::Quick
        || (profile.is_none() && settings.engine_mode == crate::settings::EngineMode::Both);
    if profile.is_none() && !use_quick {
        return;
    }
    let (res, model_name) = if use_quick {
        let r = engine::check_quick(&text, settings.sensitivity).await;
        (Ok(engine::Outcome { result: r, json_mode_unsupported: false }), engine::quick::LABEL.to_string())
    } else {
        let profile = profile.unwrap();
        let key = secrets::get(&profile.id);
        let r = engine::check_text(
            profile,
            key.as_deref(),
            &text,
            settings.alternatives_count,
            settings.sensitivity,
            true,
        )
        .await;
        (r, profile.model.clone())
    };
    if st.auto_gen.load(Ordering::SeqCst) != gen {
        return; // user kept typing; a newer check will follow
    }
    match res {
        Ok(o) if o.result.has_error => {
            let session = CaptureSession {
                id: Uuid::new_v4(),
                target_hwnd: hwnd,
                original_text: text.clone(),
                source: CaptureSource::Auto,
                auto_typed_len: Some(text.chars().count()),
            };
            *st.auto_pending.lock().unwrap() =
                Some(AutoPending { session, result: o.result, model: model_name.clone() });
            flow::toast(&app, "Issue found — click to fix", "issue", true, 6000);
        }
        Ok(_) => {
            if settings.auto_show_looks_good {
                flow::toast(&app, "Looks good ✓", "ok", false, 1500);
            }
        }
        Err(e) => {
            log::warn!("auto check failed: {e}");
            return;
        }
    }
    st.auto_reset.store(true, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Maps vk to itself as a lower/upper-case ASCII char; space for 0x20.
    struct Ascii;
    impl CharTranslator for Ascii {
        fn translate(&self, vk: u32, _scan: u32, mods: Mods) -> Option<String> {
            let c = char::from_u32(vk)?;
            if c == ' ' {
                return Some(" ".into());
            }
            c.is_ascii_alphanumeric()
                .then(|| if mods.shift { c } else { c.to_ascii_lowercase() }.to_string())
        }
    }

    fn type_str(b: &mut TypingBuffer, s: &str) {
        for c in s.chars() {
            let vk = c.to_ascii_uppercase() as u32;
            b.on_key(vk, 0, Mods::default(), &Ascii);
        }
    }

    #[test]
    fn typing_builds_text() {
        let mut b = TypingBuffer::default();
        type_str(&mut b, "i has a apple");
        assert_eq!(b.text, "i has a apple");
        assert_eq!(b.word_count(), 4);
    }

    #[test]
    fn backspace_pops_one_char() {
        let mut b = TypingBuffer::default();
        type_str(&mut b, "helloo");
        assert_eq!(b.on_key(VK_BACK, 0, Mods::default(), &Ascii), BufEffect::Changed);
        assert_eq!(b.text, "hello");
    }

    #[test]
    fn ctrl_backspace_pops_word() {
        let mut b = TypingBuffer::default();
        type_str(&mut b, "one two three ");
        b.on_key(VK_BACK, 0, Mods { ctrl: true, ..Default::default() }, &Ascii);
        assert_eq!(b.text, "one two ");
        b.on_key(VK_BACK, 0, Mods { ctrl: true, ..Default::default() }, &Ascii);
        assert_eq!(b.text, "one ");
    }

    #[test]
    fn reset_keys_and_combos_clear() {
        for vk in [0x0D, 0x09, 0x1B, 0x25, 0x24, 0x2E] {
            let mut b = TypingBuffer::default();
            type_str(&mut b, "abc def");
            assert_eq!(b.on_key(vk, 0, Mods::default(), &Ascii), BufEffect::Reset);
            assert!(b.text.is_empty());
        }
        let mut b = TypingBuffer::default();
        type_str(&mut b, "abc");
        b.on_key(0x56, 0, Mods { ctrl: true, ..Default::default() }, &Ascii); // Ctrl+V
        assert!(b.text.is_empty());
    }

    #[test]
    fn modifiers_alone_are_ignored_and_altgr_types() {
        let mut b = TypingBuffer::default();
        type_str(&mut b, "ab");
        assert_eq!(b.on_key(0x10, 0, Mods::default(), &Ascii), BufEffect::Ignored);
        assert_eq!(b.text, "ab");
        b.on_key(0x43, 0, Mods { ctrl: true, alt: true, ..Default::default() }, &Ascii);
        assert_eq!(b.text, "abc");
    }
}
