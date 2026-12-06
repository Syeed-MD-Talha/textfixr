use std::ffi::c_void;
use std::thread::sleep;
use std::time::Duration;

use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentProcessId, GetCurrentThreadId, OpenProcess,
    QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindow, SetForegroundWindow,
    ShowWindow, SW_RESTORE,
};

pub fn to_hwnd(v: isize) -> HWND {
    HWND(v as *mut c_void)
}

pub fn foreground_hwnd() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

pub fn window_exists(hwnd: isize) -> bool {
    hwnd != 0 && unsafe { IsWindow(Some(to_hwnd(hwnd))).as_bool() }
}

fn pid_of(hwnd: isize) -> u32 {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(to_hwnd(hwnd), Some(&mut pid));
    }
    pid
}

/// Lower-case executable file name of the window's process, e.g. `whatsapp.exe`.
pub fn process_name(hwnd: isize) -> Option<String> {
    let pid = pid_of(hwnd);
    if pid == 0 {
        return None;
    }
    unsafe {
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let res = QueryFullProcessImageNameW(
            proc,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(proc);
        res.ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit('\\').next().map(|s| s.to_lowercase())
    }
}

pub fn is_own_process(hwnd: isize) -> bool {
    let pid = pid_of(hwnd);
    pid != 0 && pid == unsafe { GetCurrentProcessId() }
}

/// Bring `hwnd` to the foreground and wait (max 300 ms) until it is.
pub fn activate(hwnd: isize) -> bool {
    if !window_exists(hwnd) {
        return false;
    }
    let target = to_hwnd(hwnd);
    unsafe {
        if IsIconic(target).as_bool() {
            let _ = ShowWindow(target, SW_RESTORE);
        }
        if !SetForegroundWindow(target).as_bool() {
            // Fallback: attach to the foreground thread's input queue.
            let fg = GetForegroundWindow();
            let fg_thread = GetWindowThreadProcessId(fg, None);
            let me = GetCurrentThreadId();
            if fg_thread != 0 && fg_thread != me {
                let _ = AttachThreadInput(me, fg_thread, true);
                let _ = SetForegroundWindow(target);
                let _ = AttachThreadInput(me, fg_thread, false);
            }
        }
    }
    for _ in 0..30 {
        if foreground_hwnd() == hwnd {
            return true;
        }
        sleep(Duration::from_millis(10));
    }
    foreground_hwnd() == hwnd
}
