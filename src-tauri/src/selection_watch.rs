//! Mouse-hook logic that decides when to show the floating Fix button.

use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;

use crate::flow;
use crate::platform::hooks::{HookEvent, MouseButton};
use crate::platform::{cursor, focus, keys};
use crate::state::AppState;
use crate::windows_ui;

const DRAG_PX: i32 = 8;
const DBL_CLICK_PX: i32 = 4;
const SHOW_DELAY: Duration = Duration::from_millis(150);

#[derive(Default)]
pub struct SelectionWatch {
    down_pos: (i32, i32),
    down_in_button: bool,
    last_down: Option<((i32, i32), u32)>,
    click_count: u32,
    show_at: Option<Instant>,
    shown_at: Option<Instant>,
    shown_hwnd: isize,
    last_fg_poll: Option<Instant>,
}

fn inside(rect: (i32, i32, i32, i32), x: i32, y: i32) -> bool {
    x >= rect.0 && x < rect.0 + rect.2 && y >= rect.1 && y < rect.1 + rect.3
}

impl SelectionWatch {
    pub fn on_event(&mut self, app: &AppHandle, ev: &HookEvent) {
        let st = app.state::<AppState>();
        match *ev {
            HookEvent::MouseDown { x, y, button, time } => {
                self.show_at = None;
                if button != MouseButton::Left {
                    self.hide(app);
                    return;
                }
                let rect = *st.fixbtn_rect.lock().unwrap();
                self.down_in_button = rect.is_some_and(|r| inside(r, x, y));
                if !self.down_in_button {
                    self.hide(app);
                }
                let dbl = unsafe { GetDoubleClickTime() };
                self.click_count = match self.last_down {
                    Some(((lx, ly), lt))
                        if time.wrapping_sub(lt) <= dbl
                            && (x - lx).abs() <= DBL_CLICK_PX
                            && (y - ly).abs() <= DBL_CLICK_PX =>
                    {
                        self.click_count + 1
                    }
                    _ => 1,
                };
                self.last_down = Some(((x, y), time));
                self.down_pos = (x, y);
            }
            HookEvent::MouseUp { x, y, button, .. } => {
                if button != MouseButton::Left || self.down_in_button {
                    return;
                }
                let dist = (x - self.down_pos.0).abs().max((y - self.down_pos.1).abs());
                let shift = keys::is_down(0x10);
                if dist >= DRAG_PX || self.click_count >= 2 || shift {
                    self.show_at = Some(Instant::now() + SHOW_DELAY);
                }
            }
            HookEvent::Key { down, .. } => {
                if down {
                    self.show_at = None;
                    self.hide(app);
                }
            }
        }
    }

    fn hide(&mut self, app: &AppHandle) {
        if windows_ui::fix_button_visible(app) {
            windows_ui::hide_fix_button(app);
        }
        self.shown_at = None;
    }

    pub fn tick(&mut self, app: &AppHandle) {
        let st = app.state::<AppState>();
        if let Some(t) = self.show_at {
            if Instant::now() >= t {
                self.show_at = None;
                let s = st.settings();
                let hwnd = focus::foreground_hwnd();
                let allowed = s.show_fix_button
                    && !s.paused
                    && s.privacy_notice_accepted
                    && hwnd != 0
                    && !focus::is_own_process(hwnd)
                    && !focus::process_name(hwnd).is_some_and(|n| s.is_excluded(&n));
                if allowed {
                    let _ = cursor::cursor_pos();
                    if let Some(rect) = windows_ui::show_overlay_near_cursor(
                        app,
                        "fixbutton",
                        windows_ui::FIXBUTTON_SIZE,
                        windows_ui::FIXBUTTON_SIZE,
                    ) {
                        *st.fixbtn_rect.lock().unwrap() = Some(rect);
                        self.shown_at = Some(Instant::now());
                        self.shown_hwnd = hwnd;
                        self.last_fg_poll = Some(Instant::now());
                    }
                }
            }
        }
        if !windows_ui::fix_button_visible(app) {
            self.shown_at = None;
            return;
        }
        let held = st.fixbtn_hover.load(std::sync::atomic::Ordering::SeqCst)
            || st.fixbtn_drag.lock().unwrap().is_some();
        if held {
            self.shown_at = Some(Instant::now()); // restart the timeout once the pointer leaves
            return;
        }
        let Some(shown) = self.shown_at else { return };
        let timeout = Duration::from_millis(st.settings().fix_button_timeout_ms);
        if shown.elapsed() >= timeout {
            self.hide(app);
            return;
        }
        if self.last_fg_poll.is_none_or(|t| t.elapsed() >= Duration::from_millis(250)) {
            self.last_fg_poll = Some(Instant::now());
            if focus::foreground_hwnd() != self.shown_hwnd {
                self.hide(app);
            }
        }
    }
}

/// Called by the `fix_button_clicked` command.
pub async fn fix_button_clicked(app: AppHandle) {
    windows_ui::hide_fix_button(&app);
    flow::trigger(app, crate::state::CaptureSource::FixButton).await;
}
