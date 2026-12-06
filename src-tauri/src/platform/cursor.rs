use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

pub fn cursor_pos() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

/// (work area, scale factor) of the monitor containing the point (physical pixels).
pub fn monitor_at(x: i32, y: i32) -> (RECT, f64) {
    unsafe {
        let mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(mon, &mut info);
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        (info.rcWork, dx as f64 / 96.0)
    }
}

/// Place a `w`x`h` (physical) rectangle near (cx, cy): offset down-right, flipped
/// left/up when it would overflow the work area, then clamped inside it.
pub fn place_near(cx: i32, cy: i32, w: i32, h: i32, off_x: i32, off_y: i32, area: RECT) -> (i32, i32) {
    let mut x = cx + off_x;
    if x + w > area.right {
        x = cx - off_x - w;
    }
    let mut y = cy + off_y;
    if y + h > area.bottom {
        y = cy - off_y - h;
    }
    (
        x.clamp(area.left, (area.right - w).max(area.left)),
        y.clamp(area.top, (area.bottom - h).max(area.top)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> RECT {
        RECT { left: 0, top: 0, right: 1000, bottom: 800 }
    }

    #[test]
    fn offsets_down_right() {
        assert_eq!(place_near(100, 100, 200, 100, 12, 16, area()), (112, 116));
    }

    #[test]
    fn flips_left_and_up() {
        assert_eq!(place_near(950, 780, 200, 100, 12, 16, area()), (738, 664));
    }

    #[test]
    fn clamps_inside() {
        let (x, y) = place_near(5, 5, 2000, 2000, 12, 16, area());
        assert_eq!((x, y), (0, 0));
    }
}
