#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod providers;
mod runner;
mod desktop_shell;
mod local_export;
#[cfg(windows)]
mod windows_platform;
#[cfg(windows)]
mod windows_core;
#[cfg(windows)]
mod windows_terminal;
use tauri::{Manager, menu::{Menu, MenuItem}, tray::{TrayIconBuilder, TrayIconEvent, MouseButton, MouseButtonState}};
#[cfg(windows)]
fn windows_runtime_available() -> bool {
    if tauri::webview_version().is_ok_and(|version| !version.trim().is_empty()) {
        return true;
    }
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    let text: Vec<u16> = "Microsoft Edge WebView2 Runtime is missing or unavailable. Run the official Freefall Desktop setup again to install the runtime. No task or screen access has started.".encode_utf16().chain([0]).collect();
    let title: Vec<u16> = "Freefall Desktop".encode_utf16().chain([0]).collect();
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR); }
    false
}

fn main() {
    #[cfg(windows)]
    if !windows_runtime_available() { return; }
    let app = tauri::Builder::default()
        .manage(runner::RunnerState::default())
        .manage(desktop_shell::DesktopState::default())
        .invoke_handler(tauri::generate_handler![
            providers::provider_catalog, providers::provider_settings, providers::save_provider_settings, providers::discover_models,
            providers::opencode_inventory::preview_opencode_import, providers::opencode_inventory::apply_opencode_profile,
            providers::codex_status, providers::codex_login, providers::cancel_codex_login,
            runner::engine_status, runner::verify_engine_integrity, runner::start_task, runner::stop_task, runner::answer_consent,
            local_export::export_local_file,
            desktop_shell::reveal_main, desktop_shell::hide_overlay, desktop_shell::stop_active, desktop_shell::configure_shortcut
        ])
        .setup(|app| {
            desktop_shell::initialize(app);
            let show = MenuItem::with_id(app, "show", "Open Freefall", true, None::<&str>)?;
            let stop = MenuItem::with_id(app, "stop", "Stop active task", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &stop, &quit])?;
            let mut tray = TrayIconBuilder::with_id("freefall")
                .tooltip("Freefall Desktop · no automatic screen capture")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => { if let Some(w) = app.get_webview_window("main") { let _ = w.show(); let _ = w.set_focus(); } }
                    "stop" => runner::shutdown(&app.state::<runner::RunnerState>()),
                    "quit" => { runner::shutdown(&app.state::<runner::RunnerState>()); app.exit(0); }
                    _ => {}
                })
                .on_tray_icon_event(|tray,event| {
                    if let TrayIconEvent::Click{button:MouseButton::Left,button_state:MouseButtonState::Up,..}=event {
                        if let Some(w)=tray.app_handle().get_webview_window("main"){let _=w.show();let _=w.set_focus();}
                    }
                });
            if let Some(icon) = app.default_window_icon().cloned() { tray = tray.icon(icon); }
            let _ = tray.build(app);
            Ok(())
        })
        .on_window_event(|window,event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let app=window.app_handle();
                if window.label()=="main" {
                    if runner::is_running(&app.state::<runner::RunnerState>()) { let _=window.set_focus(); }
                    else { app.exit(0); }
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("Freefall Desktop could not start");
    app.run(|app,event| {
        if let tauri::RunEvent::ExitRequested{..}=event {
            runner::shutdown(&app.state::<runner::RunnerState>());
        }
    });
}
