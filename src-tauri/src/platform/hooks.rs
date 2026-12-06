//! Low-level mouse/keyboard hooks on a dedicated thread. Callbacks only push
//! lightweight events into a channel; nothing blocking happens inside them.

use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::OnceLock;

use tokio::sync::mpsc::UnboundedSender;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Copy, Debug)]
pub enum HookEvent {
    MouseDown { x: i32, y: i32, button: MouseButton, time: u32 },
    MouseUp { x: i32, y: i32, button: MouseButton },
    Key { vk: u32, scan: u32, down: bool },
}

static TX: OnceLock<UnboundedSender<HookEvent>> = OnceLock::new();
static THREAD_ID: AtomicU32 = AtomicU32::new(0);
static KB_HOOK: AtomicIsize = AtomicIsize::new(0);

const WM_TEXTFIXR_KB_ON: u32 = WM_APP + 1;
const WM_TEXTFIXR_KB_OFF: u32 = WM_APP + 2;

fn emit(ev: HookEvent) {
    if let Some(tx) = TX.get() {
        let _ = tx.send(ev);
    }
}

unsafe extern "system" fn mouse_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let ms = &*(lp.0 as *const MSLLHOOKSTRUCT);
        if ms.flags & 0x1 == 0 {
            // not LLMHF_INJECTED
            let (x, y, time) = (ms.pt.x, ms.pt.y, ms.time);
            match wp.0 as u32 {
                WM_LBUTTONDOWN => emit(HookEvent::MouseDown { x, y, button: MouseButton::Left, time }),
                WM_LBUTTONUP => emit(HookEvent::MouseUp { x, y, button: MouseButton::Left }),
                WM_RBUTTONDOWN => emit(HookEvent::MouseDown { x, y, button: MouseButton::Right, time }),
                WM_RBUTTONUP => emit(HookEvent::MouseUp { x, y, button: MouseButton::Right }),
                WM_MBUTTONDOWN => emit(HookEvent::MouseDown { x, y, button: MouseButton::Middle, time }),
                WM_MBUTTONUP => emit(HookEvent::MouseUp { x, y, button: MouseButton::Middle }),
                _ => {}
            }
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

unsafe extern "system" fn keyboard_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let kb = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        if kb.flags.0 & 0x10 == 0 {
            // not LLKHF_INJECTED
            let down = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let up = matches!(wp.0 as u32, WM_KEYUP | WM_SYSKEYUP);
            if down || up {
                emit(HookEvent::Key { vk: kb.vkCode, scan: kb.scanCode, down });
            }
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

/// Spawn the hook thread (mouse hook is always installed).
pub fn start(tx: UnboundedSender<HookEvent>) {
    if TX.set(tx).is_err() {
        return;
    }
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<()>();
    std::thread::Builder::new()
        .name("textfixr-hooks".into())
        .spawn(move || unsafe {
            let mut msg = MSG::default();
            // Force creation of this thread's message queue before announcing the id.
            let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
            THREAD_ID.store(GetCurrentThreadId(), Ordering::SeqCst);
            let hmod = GetModuleHandleW(None).ok().map(|h| h.into());
            let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), hmod, 0).ok();
            if mouse.is_none() {
                log::error!("failed to install mouse hook");
            }
            let _ = ready_tx.send(());
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                match msg.message {
                    WM_TEXTFIXR_KB_ON => {
                        if KB_HOOK.load(Ordering::SeqCst) == 0 {
                            match SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), hmod, 0) {
                                Ok(h) => KB_HOOK.store(h.0 as isize, Ordering::SeqCst),
                                Err(e) => log::error!("failed to install keyboard hook: {e}"),
                            }
                        }
                    }
                    WM_TEXTFIXR_KB_OFF => remove_kb_hook(),
                    _ => {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
            remove_kb_hook();
            if let Some(m) = mouse {
                let _ = UnhookWindowsHookEx(m);
            }
        })
        .expect("spawn hook thread");
    let _ = ready_rx.recv();
}

unsafe fn remove_kb_hook() {
    let h = KB_HOOK.swap(0, Ordering::SeqCst);
    if h != 0 {
        let _ = UnhookWindowsHookEx(HHOOK(h as *mut _));
    }
}

fn post(msg: u32) {
    let tid = THREAD_ID.load(Ordering::SeqCst);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, msg, WPARAM(0), LPARAM(0));
        }
    }
}

pub fn start_keyboard_hook() {
    post(WM_TEXTFIXR_KB_ON);
}

pub fn stop_keyboard_hook() {
    post(WM_TEXTFIXR_KB_OFF);
}

pub fn shutdown() {
    post(WM_QUIT);
}
