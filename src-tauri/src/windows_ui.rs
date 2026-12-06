//! Showing / hiding / positioning the reusable overlay windows.

use std::time::Instant;

use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, GWL_STYLE, HWND_TOPMOST,
    SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOZORDER, WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP,
    WS_SYSMENU, WS_THICKFRAME,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST,
};

use crate::platform::{cursor, focus};
use crate::state::AppState;

pub const POPUP_WIDTH: f64 = 420.0;
pub const POPUP_INITIAL_HEIGHT: f64 = 150.0;
pub const FIXBUTTON_SIZE: f64 = 56.0;
pub const TOAST_W: f64 = 340.0;
pub const TOAST_H: f64 = 44.0;

fn hwnd_of(win: &WebviewWindow) -> Option<isize> {
    win.hwnd().ok().map(|h| h.0 as isize)
}

/// Make `fixbutton` and `toast` no-activate tool windows so clicking them
/// never steals focus (and the selection) from the target app.
pub fn init_overlays(app: &AppHandle) {
    for label in ["fixbutton", "toast"] {
        if let Some(win) = app.get_webview_window(label) {
            if let Some(h) = hwnd_of(&win) {
                unsafe {
                    let hwnd = focus::to_hwnd(h);
                    let cur = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                    let extra = (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0) as isize;
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, cur | extra);
                    // Drop the frame bits: with them Windows enforces a minimum window width
                    // (~136 px), leaving an invisible strip that swallows clicks.
                    let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
                    let frame = (WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0) as isize;
                    SetWindowLongPtrW(hwnd, GWL_STYLE, (style & !frame) | WS_POPUP.0 as isize);
                    let (lw, lh) = if label == "fixbutton" { (FIXBUTTON_SIZE, FIXBUTTON_SIZE) } else { (TOAST_W, TOAST_H) };
                    let sc = win.scale_factor().unwrap_or(1.0);
                    let (w, h) = ((lw * sc).round() as i32, (lh * sc).round() as i32);
                    let _ = SetWindowPos(hwnd, None, 0, 0, w, h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
                }
            }
        }
    }
}

/// Show a no-activate overlay near the cursor. Returns its physical rect.
pub fn show_overlay_near_cursor(
    app: &AppHandle,
    label: &str,
    w_logical: f64,
    h_logical: f64,
) -> Option<(i32, i32, i32, i32)> {
    let win = app.get_webview_window(label)?;
    let hwnd: HWND = focus::to_hwnd(hwnd_of(&win)?);
    let (cx, cy) = cursor::cursor_pos();
    let (area, scale) = cursor::monitor_at(cx, cy);
    let (w, h) = ((w_logical * scale).round() as i32, (h_logical * scale).round() as i32);
    let off = |v: f64| (v * scale).round() as i32;
    let (x, y) = cursor::place_near(cx, cy, w, h, off(12.0), off(16.0), area);
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    Some((x, y, w, h))
}

/// Hide a window. The overlays are shown with raw Win32 calls (so they never take focus),
/// which Tauri does not know about, so `win.hide()` alone would be a no-op for them.
pub fn hide(app: &AppHandle, label: &str) {
    if let Some(win) = app.get_webview_window(label) {
        if let Some(h) = hwnd_of(&win) {
            unsafe {
                let _ = ShowWindow(focus::to_hwnd(h), SW_HIDE);
            }
        }
        let _ = win.hide();
    }
}

/// Start dragging the Fix button: remember where inside it the cursor grabbed it.
pub fn fix_button_drag_begin(app: &AppHandle) {
    let st = app.state::<AppState>();
    let rect = *st.fixbtn_rect.lock().unwrap();
    if let Some((x, y, _, _)) = rect {
        let (cx, cy) = cursor::cursor_pos();
        *st.fixbtn_drag.lock().unwrap() = Some((cx - x, cy - y));
    }
}

/// Follow the cursor while dragging (kept inside the monitor's work area).
pub fn fix_button_drag_move(app: &AppHandle) {
    let st = app.state::<AppState>();
    let Some((ox, oy)) = *st.fixbtn_drag.lock().unwrap() else { return };
    let Some((_, _, w, h)) = *st.fixbtn_rect.lock().unwrap() else { return };
    let Some(win) = app.get_webview_window("fixbutton") else { return };
    let Some(hv) = hwnd_of(&win) else { return };
    let (cx, cy) = cursor::cursor_pos();
    let (area, _) = cursor::monitor_at(cx, cy);
    let x = (cx - ox).clamp(area.left, (area.right - w).max(area.left));
    let y = (cy - oy).clamp(area.top, (area.bottom - h).max(area.top));
    unsafe {
        let _ = SetWindowPos(focus::to_hwnd(hv), Some(HWND_TOPMOST), x, y, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE);
    }
    *st.fixbtn_rect.lock().unwrap() = Some((x, y, w, h));
}

pub fn fix_button_drag_end(app: &AppHandle) {
    *app.state::<AppState>().fixbtn_drag.lock().unwrap() = None;
}

/// Close the popup when the user clicks anywhere outside it.
pub fn dismiss_if_outside(app: &AppHandle, x: i32, y: i32) {
    let Some(win) = app.get_webview_window("popup") else { return };
    if !win.is_visible().unwrap_or(false) {
        return;
    }
    let st = app.state::<AppState>();
    let recent = st
        .popup_shown_at
        .lock()
        .unwrap()
        .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(400));
    if recent || st.applying.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let (Ok(pos), Ok(size)) = (win.outer_position(), win.outer_size()) else { return };
    let inside = x >= pos.x && x < pos.x + size.width as i32 && y >= pos.y && y < pos.y + size.height as i32;
    if !inside {
        let _ = win.hide();
        crate::flow::cancel_check(app);
        *st.session.lock().unwrap() = None;
    }
}

pub fn hide_fix_button(app: &AppHandle) {
    hide(app, "fixbutton");
    let st = app.state::<AppState>();
    *st.fixbtn_rect.lock().unwrap() = None;
    *st.fixbtn_drag.lock().unwrap() = None;
    st.fixbtn_hover.store(false, std::sync::atomic::Ordering::SeqCst);
}

pub fn fix_button_visible(app: &AppHandle) -> bool {
    app.state::<AppState>().fixbtn_rect.lock().unwrap().is_some()
}

/// Show the popup near the cursor and give it keyboard focus.
pub fn show_popup(app: &AppHandle) {
    let Some(win) = app.get_webview_window("popup") else { return };
    let (cx, cy) = cursor::cursor_pos();
    let (area, scale) = cursor::monitor_at(cx, cy);
    let (w, h) = (
        (POPUP_WIDTH * scale).round() as i32,
        (POPUP_INITIAL_HEIGHT * scale).round() as i32,
    );
    let off = |v: f64| (v * scale).round() as i32;
    let (x, y) = cursor::place_near(cx, cy, w, h, off(12.0), off(16.0), area);
    // Move first so a DPI change happens before the size is applied.
    let _ = win.set_position(PhysicalPosition::new(x, y));
    let _ = win.set_size(PhysicalSize::new(w as u32, h as u32));
    *app.state::<AppState>().popup_shown_at.lock().unwrap() = Some(Instant::now());
    let _ = win.show();
    if let Some(h) = hwnd_of(&win) {
        focus::activate(h);
    }
    let _ = win.set_focus();
}

/// Resize the popup to fit its content, keeping it inside the monitor work area.
pub fn resize_popup(app: &AppHandle, height_logical: f64) {
    let Some(win) = app.get_webview_window("popup") else { return };
    let Ok(pos) = win.outer_position() else { return };
    let (area, scale) = cursor::monitor_at(pos.x, pos.y);
    let max_h = ((area.bottom - area.top) as f64 * 0.9).max(100.0);
    let h = (height_logical * scale).min(max_h).max(60.0).round() as i32;
    let w = (POPUP_WIDTH * scale).round() as i32;
    let mut y = pos.y;
    if y + h > area.bottom {
        y = (area.bottom - h).max(area.top);
    }
    let _ = win.set_size(PhysicalSize::new(w as u32, h as u32));
    if y != pos.y {
        let _ = win.set_position(PhysicalPosition::new(pos.x, y));
    }
}
