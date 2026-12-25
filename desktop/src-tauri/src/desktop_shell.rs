use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Listener, Manager, State, PhysicalPosition, Position};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use crate::runner;

#[derive(Clone, Serialize)]
#[serde(rename_all="camelCase")]
pub struct HotkeyStatus { pub binding: String, pub registered: bool, pub message: String }
#[derive(Default)]
pub struct DesktopState { hotkey: Mutex<Option<HotkeyStatus>>, plugin_ready: Mutex<bool> }

fn shortcut(binding: &str) -> Option<Shortcut> {
    match binding {
        "ctrl-space" => Some(Shortcut::new(Some(Modifiers::CONTROL), Code::Space)),
        "ctrl-shift-space" => Some(Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space)),
        "off" => None,
        _ => None,
    }
}
fn wayland() -> bool { std::env::var_os("WAYLAND_DISPLAY").is_some() && std::env::var("XDG_SESSION_TYPE").map_or(true, |v|v=="wayland") }
fn show_main(app: &AppHandle) {
    if let Some(w)=app.get_webview_window("main") { let _=w.unminimize();let _=w.show();let _=w.set_focus();let _=app.emit_to("main","freefall:focus-composer",()); }
}
fn overlay_position(app: &AppHandle) {
    if let Some(w)=app.get_webview_window("overlay") {
        if let Ok(Some(m))=app.get_webview_window("main").and_then(|m|m.current_monitor().ok()).map_or_else(||app.primary_monitor(),|m|Ok(m)) {
            let size=m.size();let origin=m.position();let width=(420.0*m.scale_factor()).round() as i32;
            let x=origin.x+(size.width as i32-width)/2;let y=origin.y+(22.0*m.scale_factor()).round() as i32;
            let _=w.set_position(Position::Physical(PhysicalPosition::new(x,y)));
        }
    }
}
fn set_overlay(app: &AppHandle, show: bool) {
    if cfg!(target_os = "macos") { return; }
    if let Some(w)=app.get_webview_window("overlay") {
        if show {overlay_position(app);let _=w.show();} else {let _=w.hide();}
    }
}
#[tauri::command]
pub fn reveal_main(app: AppHandle) { show_main(&app); }
#[tauri::command]
pub fn hide_overlay(app: AppHandle) { set_overlay(&app,false); }
#[tauri::command]
pub fn stop_active(app: AppHandle) { let _=runner::stop_active(&app,&app.state::<runner::RunnerState>()); }
#[tauri::command]
pub fn configure_shortcut(app: AppHandle, state: State<'_,DesktopState>, binding:String) -> Result<HotkeyStatus,String> {
    if !matches!(binding.as_str(),"ctrl-space"|"ctrl-shift-space"|"off") {return Err("Choose a supported shortcut.".into());}
    let ready=*state.plugin_ready.lock().unwrap_or_else(|e|e.into_inner());
    let previous=state.hotkey.lock().unwrap_or_else(|e|e.into_inner()).clone();
    if ready {
        if let Some(old)=previous.as_ref().filter(|x|x.registered).and_then(|x|shortcut(&x.binding)) {let _=app.global_shortcut().unregister(old);}
    }
    let (registered,message)=if binding=="off"{(false,"Global shortcut disabled.".to_string())}
        else if !ready || wayland(){(false,"Global shortcut is not available in this desktop session. Use tray, window controls or your compositor's shortcut settings. Upstream stop remains enabled.".into())}
        else if let Some(key)=shortcut(&binding){match app.global_shortcut().register(key){
            Ok(())=>(true,"Global shortcut registered. Press again to stop an active task.".into()),
            Err(_)=>(false,"The desktop refused this key binding. It may already be in use; choose another shortcut.".into())}}
        else{(false,"Unsupported shortcut.".into())};
    let result=HotkeyStatus{binding,registered,message};*state.hotkey.lock().unwrap_or_else(|e|e.into_inner())=Some(result.clone());Ok(result)
}
pub fn initialize(app:&mut tauri::App) {
    let ready=if wayland(){false}else{
        app.handle().plugin(tauri_plugin_global_shortcut::Builder::new()
            .with_handler(|app,_shortcut,event|{if event.state()==ShortcutState::Pressed{
                if runner::is_running(&app.state::<runner::RunnerState>()) {
                    let _=runner::stop_active(app,&app.state::<runner::RunnerState>());
                } else {
                    let visible=app.get_webview_window("main").is_some_and(|w|w.is_visible().unwrap_or(false)&&w.is_focused().unwrap_or(false));
                    if visible { if let Some(w)=app.get_webview_window("main"){let _=w.hide();} }
                    else {show_main(app);}
                }
            }}).build()).is_ok()
    };
    *app.state::<DesktopState>().plugin_ready.lock().unwrap_or_else(|e|e.into_inner())=ready;
    let handle=app.handle().clone();
    app.listen("freefall:state",move |event|{
        let Ok(payload)=serde_json::from_str::<serde_json::Value>(event.payload())else{return;};
        match payload.get("status").and_then(|x|x.as_str()) {
            Some("starting"|"running"|"stopping")=>set_overlay(&handle,true),
            Some("awaiting-consent")=>{set_overlay(&handle,true);if !cfg!(target_os="macos"){show_main(&handle);}},
            Some("exited"|"error")=>{set_overlay(&handle,false);show_main(&handle);},
            _=>{}
        }
    });
}
