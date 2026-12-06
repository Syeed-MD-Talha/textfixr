mod auto_mode;
mod capture;
mod commands;
mod engine;
mod flow;
mod hotkey;
mod platform;
mod secrets;
mod selection_watch;
mod settings;
mod state;
mod tray;
mod windows_ui;

use std::time::Duration;

use tauri::{Manager, RunEvent, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;

use state::AppState;

async fn dispatch_loop(app: tauri::AppHandle, mut rx: tokio::sync::mpsc::UnboundedReceiver<platform::hooks::HookEvent>) {
    let mut watch = selection_watch::SelectionWatch::default();
    let mut auto = auto_mode::AutoMode::default();
    let mut ticker = tokio::time::interval(Duration::from_millis(50));
    loop {
        tokio::select! {
            ev = rx.recv() => match ev {
                Some(ev) => {
                    if let platform::hooks::HookEvent::MouseDown { x, y, .. } = &ev {
                        windows_ui::dismiss_if_outside(&app, *x, *y);
                    }
                    watch.on_event(&app, &ev);
                    auto.on_event(&app, &ev);
                }
                None => break,
            },
            _ = ticker.tick() => {
                watch.tick(&app);
                auto.tick(&app);
            }
        }
    }
}

pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            flow::open_settings(app);
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, None))
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::set_api_key,
            commands::delete_api_key,
            commands::test_profile,
            commands::list_local_models,
            commands::popup_ready,
            commands::popup_resize,
            commands::apply_choice,
            commands::copy_choice,
            commands::dismiss_popup,
            commands::retry_check,
            commands::fix_button_clicked,
            commands::dismiss_fix_button,
            commands::fix_button_hover,
            commands::fix_button_drag,
            commands::local_model_status,
            commands::download_local_model,
            commands::cancel_local_download,
            commands::delete_local_model,
            commands::toast_clicked,
            commands::open_settings,
            commands::clear_cache,
            commands::get_app_info,
            commands::pick_current_app,
        ])
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                // Windows are reused: closing only hides.
                api.prevent_close();
                let _ = window.hide();
            }
            WindowEvent::Focused(false) if window.label() == "popup" => {
                let app = window.app_handle();
                let st = app.state::<AppState>();
                let recent = st
                    .popup_shown_at
                    .lock()
                    .unwrap()
                    .is_some_and(|t| t.elapsed() < Duration::from_millis(400));
                let applying = st.applying.load(std::sync::atomic::Ordering::SeqCst);
                if !recent && !applying && window.is_visible().unwrap_or(false) {
                    let _ = window.hide();
                    flow::cancel_check(app);
                    *st.session.lock().unwrap() = None;
                }
            }
            _ => {}
        })
        .setup(|app| {
            let handle = app.handle().clone();
            let settings = settings::load(&handle);
            let first_run = !settings.privacy_notice_accepted;
            let hotkey_str = settings.hotkey.clone();
            app.manage(AppState::new(settings));
            if let Ok(dir) = handle.path().app_local_data_dir() {
                engine::local::set_models_dir(dir.join("models"));
            }

            engine::quick::warm_up();
            tray::build(&handle)?;
            windows_ui::init_overlays(&handle);
            if let Err(e) = hotkey::register(&handle, &hotkey_str) {
                log::warn!("could not register hotkey: {e}");
            }

            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
            platform::hooks::start(tx);
            tauri::async_runtime::spawn(dispatch_loop(handle.clone(), rx));
            commands::sync_hooks(&handle.state::<AppState>().settings());
            tray::refresh(&handle);

            if first_run {
                flow::open_settings(&handle);
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building TextFixr");

    app.run(|_app, event| {
        if let RunEvent::Exit = event {
            platform::hooks::shutdown();
        }
    });
}
