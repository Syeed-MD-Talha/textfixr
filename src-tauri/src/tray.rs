use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::settings::Mode;
use crate::state::AppState;
use crate::{commands, flow};

const ICON_NORMAL: &[u8] = include_bytes!("../icons/tray-normal.png");
const ICON_AUTO: &[u8] = include_bytes!("../icons/tray-auto.png");
const ICON_PAUSED: &[u8] = include_bytes!("../icons/tray-paused.png");
const TRAY_ID: &str = "main";

pub struct TrayItems {
    manual: CheckMenuItem<Wry>,
    auto: CheckMenuItem<Wry>,
    pause: CheckMenuItem<Wry>,
    fixbtn: CheckMenuItem<Wry>,
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let s = app.state::<AppState>().settings();
    let manual = CheckMenuItem::with_id(app, "mode_manual", "Mode: Manual", true, s.mode == Mode::Manual, None::<&str>)?;
    let auto = CheckMenuItem::with_id(app, "mode_auto", "Mode: Auto", true, s.mode == Mode::Auto, None::<&str>)?;
    let pause = CheckMenuItem::with_id(app, "pause", "Pause TextFixr", true, s.paused, None::<&str>)?;
    let fixbtn = CheckMenuItem::with_id(app, "fixbtn", "Floating Fix button", true, s.show_fix_button, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &manual,
            &auto,
            &PredefinedMenuItem::separator(app)?,
            &pause,
            &fixbtn,
            &PredefinedMenuItem::separator(app)?,
            &settings,
            &quit,
        ],
    )?;
    app.manage(TrayItems { manual, auto, pause, fixbtn });

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(Image::from_bytes(ICON_NORMAL)?)
        .tooltip("TextFixr — Manual")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let mut s = app.state::<AppState>().settings();
            match event.id().as_ref() {
                "mode_manual" => s.mode = Mode::Manual,
                "mode_auto" => s.mode = Mode::Auto,
                "pause" => s.paused = !s.paused,
                "fixbtn" => s.show_fix_button = !s.show_fix_button,
                "settings" => return flow::open_settings(app),
                "quit" => return app.exit(0),
                _ => return,
            }
            if let Err(e) = commands::apply_settings(app, s) {
                log::warn!("tray settings change failed: {e}");
            }
            refresh(app);
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                flow::open_settings(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

/// Sync icon, tooltip and menu check marks with the current settings.
pub fn refresh(app: &AppHandle) {
    let s = app.state::<AppState>().settings();
    if let Some(items) = app.try_state::<TrayItems>() {
        let _ = items.manual.set_checked(s.mode == Mode::Manual);
        let _ = items.auto.set_checked(s.mode == Mode::Auto);
        let _ = items.pause.set_checked(s.paused);
        let _ = items.fixbtn.set_checked(s.show_fix_button);
    }
    let (bytes, tip) = if s.paused {
        (ICON_PAUSED, "TextFixr — Paused")
    } else if s.mode == Mode::Auto {
        (ICON_AUTO, "TextFixr — Auto")
    } else {
        (ICON_NORMAL, "TextFixr — Manual")
    };
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Ok(img) = Image::from_bytes(bytes) {
            let _ = tray.set_icon(Some(img));
        }
        let _ = tray.set_tooltip(Some(tip));
    }
}
