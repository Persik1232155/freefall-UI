#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod providers;
mod runner;
mod bridge_consent;
mod opencode_bridge;
mod desktop_shell;
mod launcher_state;
mod ghost_cursor;
#[cfg(target_os = "linux")]
mod hyprland_shortcut;
mod local_export;
#[cfg(windows)]
mod windows_platform;
#[cfg(windows)]
mod windows_core;
#[cfg(windows)]
mod windows_terminal;
#[cfg(windows)]
mod windows_service_process;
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
    if std::env::args_os().skip(1).eq(std::iter::once(std::ffi::OsString::from("--verify-installed-runtime"))) {
        std::process::exit(windows_core::installed_verification_exit());
    }
    #[cfg(windows)]
    if windows_service_process::is_supervisor() { std::process::exit(if windows_service_process::supervisor().is_ok(){0}else{1}); }
    #[cfg(windows)]
    if !windows_runtime_available() { return; }
    let app = tauri::Builder::default()
        .manage(runner::RunnerState::default())
        .manage(desktop_shell::DesktopState::default())
        .invoke_handler(tauri::generate_handler![
            providers::provider_catalog, providers::provider_settings, providers::save_provider_settings, providers::discover_models,
            providers::opencode_inventory::preview_opencode_import, providers::opencode_inventory::apply_opencode_profile,
            providers::opencode_service::opencode_service_status,providers::opencode_service::prepare_opencode_service,providers::opencode_service::select_opencode_service_profile,providers::opencode_service::disconnect_opencode_service,
            providers::codex_status, providers::codex_login, providers::cancel_codex_login,
            runner::engine_status, runner::verify_engine_integrity, runner::opencode_bridge_status, runner::start_task, runner::stop_task, runner::answer_consent,
            local_export::export_local_file,
            desktop_shell::reveal_main, desktop_shell::hide_overlay, desktop_shell::configure_shortcut,
            desktop_shell::launcher_sync, desktop_shell::launcher_publish, desktop_shell::launcher_submit, desktop_shell::launcher_question, desktop_shell::launcher_answer, desktop_shell::launcher_clear_question, desktop_shell::launcher_resize
        ])
        .setup(|app| {
            desktop_shell::initialize(app);
            ghost_cursor::initialize(app);
            let show = MenuItem::with_id(app, "show", "Open Freefall", true, None::<&str>)?;
            let command = MenuItem::with_id(app, "command", "Open command strip", true, None::<&str>)?;
            let stop = MenuItem::with_id(app, "stop", "Stop active task", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&command, &show, &stop, &quit])?;
            let mut tray = TrayIconBuilder::with_id("freefall")
                .tooltip("Freefall Desktop · no automatic screen capture")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => desktop_shell::show_main(app),
                    "command" => desktop_shell::show_launcher(app),
                    "stop" => runner::shutdown(&app.state::<runner::RunnerState>()),
                    "quit" => { runner::shutdown(&app.state::<runner::RunnerState>()); app.exit(0); }
                    _ => {}
                })
                .on_tray_icon_event(|tray,event| {
                    if let TrayIconEvent::Click{button:MouseButton::Left,button_state:MouseButtonState::Up,..}=event {
                        desktop_shell::show_launcher(tray.app_handle());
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
                    else if desktop_shell::has_global_shortcut(app) { let _=window.hide(); } else { app.exit(0); }
                } else if window.label()=="overlay" { desktop_shell::request_hide_overlay(app); }
            }
        })
        .build(tauri::generate_context!())
        .expect("Freefall Desktop could not start");
    app.run(|app,event| {
        if let tauri::RunEvent::ExitRequested{..}=event {
            runner::shutdown(&app.state::<runner::RunnerState>());
            let until=std::time::Instant::now()+std::time::Duration::from_secs(6);while runner::is_running(&app.state::<runner::RunnerState>())&&std::time::Instant::now()<until{std::thread::sleep(std::time::Duration::from_millis(50));}
            providers::opencode_service::shutdown();
            desktop_shell::shutdown(app);
        }
    });
}
