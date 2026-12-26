#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[cfg(target_os = "linux")]
mod providers;
#[cfg(windows)]
#[path = "providers_windows.rs"]
mod providers;
#[cfg(target_os = "macos")]
#[path = "providers_macos.rs"]
mod providers;
#[cfg(target_os = "linux")]
mod runner;
#[cfg(windows)]
#[path = "runner_windows.rs"]
mod runner;
#[cfg(target_os = "macos")]
#[path = "runner_macos.rs"]
mod runner;
mod bridge_consent;
#[cfg(target_os = "linux")]
mod opencode_bridge;
#[cfg(windows)]
#[path = "opencode_bridge_windows.rs"]
mod opencode_bridge;
#[cfg(target_os = "macos")]
#[path = "opencode_bridge_macos.rs"]
mod opencode_bridge;
#[cfg(target_os = "linux")]
mod desktop_shell;
#[cfg(windows)]
#[path = "desktop_shell_windows.rs"]
mod desktop_shell;
#[cfg(target_os = "macos")]
#[path = "desktop_shell_macos.rs"]
mod desktop_shell;
#[cfg(target_os = "macos")]
mod launcher_state;
#[cfg(target_os = "linux")]
mod ghost_cursor;
#[cfg(windows)]
#[path = "ghost_cursor_windows.rs"]
mod ghost_cursor;
#[cfg(target_os = "macos")]
#[path = "ghost_cursor_macos.rs"]
mod ghost_cursor;
#[cfg(target_os="linux")]
mod ghost_x11_input;
#[cfg(target_os = "linux")]
mod hyprland_shortcut;
#[cfg(not(windows))]
mod local_export;
#[cfg(windows)]
#[path = "local_export_windows.rs"]
mod local_export;
#[cfg(windows)]
mod windows_platform;
#[cfg(windows)]
mod windows_core;
#[cfg(windows)]
mod windows_terminal;
#[cfg(windows)]
mod windows_service_process;
#[cfg(target_os = "macos")]
mod macos_runtime;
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
    if windows_service_process::is_supervisor() { std::process::exit(if windows_service_process::supervisor().is_ok(){0}else{1}); }
    #[cfg(windows)]
    if !windows_runtime_available() { return; }

    #[cfg(target_os = "macos")]
    {
        let args:Vec<_>=std::env::args().skip(1).collect();
        if args.first().map(String::as_str)==Some("--desktop-opencode-owner"){std::process::exit(macos_runtime::owned_opencode(&args[1..]));}
        if std::env::args().skip(1).any(|a| a == "--desktop-self-test") {
            match macos_runtime::self_test() {
                Ok(()) => std::process::exit(0),
                Err(message) => { eprintln!("{message}"); std::process::exit(1); }
            }
        }
        if let Err(message) = macos_runtime::preflight() {
            if message != "The native Freefall startup check did not pass." { macos_runtime::show_startup_error(&message); }
            std::process::exit(1);
        }
    }
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = {
        let smoke = std::env::args().skip(1).any(|a| a == "--desktop-ui-test");
        let loaded = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(0));
        builder.on_page_load(move |webview, payload| {
            if !smoke || !matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) { return; }
            let app = webview.app_handle().clone();
            let (bit, script) = match webview.label() {
                "main" => (1, format!("Boolean(window.__TAURI__?.core?.invoke && typeof APP_VERSION !== 'undefined' && APP_VERSION === '{}' && Object.keys(window.FreefallTranslations || {{}}).length === 10 && document.querySelector('#platform-label') && document.querySelector('[data-nav=task]') && typeof macStageBlocked === 'function' && macStageBlocked() && document.querySelector('#start-task')?.disabled)", env!("CARGO_PKG_VERSION"))),
                "overlay" => (2, "Boolean(window.__TAURI__?.core?.invoke && Object.keys(window.FreefallTranslations || {}).length === 10 && typeof opened === 'function' && document.querySelector('#send')?.disabled && document.querySelector('#session-status') && !document.querySelector('#consent'))".to_owned()),
                _ => return,
            };
            if payload.url().scheme() != "tauri" || payload.url().host_str() != Some("localhost") { app.exit(1); return; }
            let end = app.clone();
            let checks = loaded.clone();
            if webview.eval_with_callback(&script, move |result| {
                if result.trim() != "true" { end.exit(1); return; }
                let previous = checks.fetch_or(bit, std::sync::atomic::Ordering::SeqCst);
                if (previous | bit) == 3 { end.exit(0); }
            }).is_err() { app.exit(1); }
        })
    };
    let app = builder
        .manage(runner::RunnerState::default())
        .manage(desktop_shell::DesktopState::default())
        .invoke_handler(tauri::generate_handler![
            providers::provider_catalog, providers::provider_settings, providers::save_provider_settings, providers::discover_models,
            providers::opencode_inventory::preview_opencode_import, providers::opencode_inventory::apply_opencode_profile,
            providers::opencode_service::opencode_service_status,providers::opencode_service::prepare_opencode_service,providers::opencode_service::select_opencode_service_profile,providers::opencode_service::disconnect_opencode_service,
            providers::codex_status, providers::codex_login, providers::cancel_codex_login,
            runner::engine_status, runner::verify_engine_integrity, runner::opencode_bridge_status, runner::start_task, runner::stop_task, runner::answer_consent,
            local_export::export_local_file,
            desktop_shell::reveal_main, desktop_shell::hide_overlay, desktop_shell::stop_active, desktop_shell::configure_shortcut,
            #[cfg(target_os="macos")] desktop_shell::mac_launcher_sync,
            #[cfg(target_os="macos")] desktop_shell::mac_launcher_publish,
            #[cfg(target_os="macos")] desktop_shell::mac_launcher_close,
            #[cfg(target_os="macos")] desktop_shell::mac_launcher_open_main
        ])
        .setup(|app| {
            desktop_shell::initialize(app);
            ghost_cursor::initialize(app);
            let show = MenuItem::with_id(app, "show", "Open Freefall", true, None::<&str>)?;
            let stop = MenuItem::with_id(app, "stop", "Stop active task", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            #[cfg(target_os="macos")]
            let command = MenuItem::with_id(app, "command", "Open command strip", true, None::<&str>)?;
            #[cfg(target_os="macos")]
            let menu = Menu::with_items(app, &[&command, &show, &stop, &quit])?;
            #[cfg(not(target_os="macos"))]
            let menu = Menu::with_items(app, &[&show, &stop, &quit])?;
            let mut tray = TrayIconBuilder::with_id("freefall")
                .tooltip("Freefall Desktop · no automatic screen capture")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => desktop_shell::show_main(app),
                    #[cfg(target_os="macos")]
                    "command" => desktop_shell::show_launcher(app),
                    "stop" => runner::shutdown(&app.state::<runner::RunnerState>()),
                    "quit" => { runner::shutdown(&app.state::<runner::RunnerState>()); app.exit(0); }
                    _ => {}
                })
                .on_tray_icon_event(|tray,event| {
                    if let TrayIconEvent::Click{button:MouseButton::Left,button_state:MouseButtonState::Up,..}=event {
                        #[cfg(target_os="macos")]
                        desktop_shell::show_launcher(tray.app_handle());
                        #[cfg(not(target_os="macos"))]
                        desktop_shell::show_main(tray.app_handle());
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
                }
                #[cfg(target_os="macos")]
                if window.label()=="overlay" {desktop_shell::close_launcher(app);}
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
