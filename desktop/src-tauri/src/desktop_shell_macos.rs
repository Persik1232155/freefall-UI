use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Listener, Manager, State, PhysicalPosition, Position, PhysicalSize, Size};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use crate::runner;

#[derive(Clone, Serialize)]
#[serde(rename_all="camelCase")]
pub struct HotkeyStatus { pub binding: String, pub registered: bool, pub message: String, pub hyprland: bool }
#[derive(Default)]
pub struct DesktopState { launcher: Mutex<crate::launcher_state::LauncherState>, hotkey: Mutex<Option<HotkeyStatus>>, plugin_ready: Mutex<bool>, #[cfg(target_os="linux")] hyprland: Mutex<crate::hyprland_shortcut::Controller> }

fn shortcut(binding: &str) -> Option<Shortcut> {
    match binding {
        "ctrl-space" => Some(Shortcut::new(Some(Modifiers::CONTROL), Code::Space)),
        "ctrl-shift-space" => Some(Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space)),
        "off" => None,
        _ => None,
    }
}
fn wayland() -> bool {false}
fn launcher_guard(app:&AppHandle)->std::sync::MutexGuard<'_,crate::launcher_state::LauncherState>{
    app.state::<DesktopState>().inner().launcher.lock().unwrap_or_else(|e|e.into_inner())
}
fn send_closed(app:&AppHandle,generation:u64){
    let _=app.emit_to("main","freefall:launcher-closed",generation);
    let _=app.emit_to("overlay","freefall:launcher-closed",generation);
}
pub(crate) fn close_launcher(app:&AppHandle){
    let closed=launcher_guard(app).close();
    if let Some(g)=closed{send_closed(app,g);}
    if let Some(w)=app.get_webview_window("overlay"){let _=w.hide();}
}
pub(crate) fn show_main(app: &AppHandle) {
    close_launcher(app);
    if let Some(w)=app.get_webview_window("main"){let _=w.unminimize();let _=w.show();let _=w.set_focus();let _=app.emit_to("main","freefall:focus-composer",());}
}
fn show_launcher_on_main(app:&AppHandle){
    if runner::is_running(&app.state::<runner::RunnerState>()){return}
    let Some(w)=app.get_webview_window("overlay")else{return};
    let monitor=app.cursor_position().ok().and_then(|p|app.monitor_from_point(p.x,p.y).ok().flatten()).or_else(||app.primary_monitor().ok().flatten());
    let Some(m)=monitor else{return};
    let scale=m.scale_factor();if !scale.is_finite()||!(0.5..=4.0).contains(&scale){return}
    let size=m.size();let origin=m.position();let margin=(12.0*scale).round() as u32;
    let width=((540.0*scale).round() as u32).min(size.width.saturating_sub(margin.saturating_mul(2)).max(1));
    let height=((118.0*scale).round() as u32).min(size.height.saturating_sub(margin.saturating_mul(2)).max(1));
    let x=origin.x.saturating_add((size.width.saturating_sub(width)/2) as i32);
    let y=origin.y.saturating_add(margin as i32);
    let mut state=launcher_guard(app);
    let generation=state.current().unwrap_or_else(||state.open());drop(state);
    if w.set_size(Size::Physical(PhysicalSize::new(width,height))).is_err()||w.set_position(Position::Physical(PhysicalPosition::new(x,y))).is_err()||w.show().is_err(){close_launcher(app);return}
    let _=w.set_focus();
    let _=app.emit_to("overlay","freefall:launcher-open",generation);
    let _=app.emit_to("main","freefall:launcher-open",generation);
}
pub(crate) fn show_launcher(app:&AppHandle){
    let handle=app.clone();let _=app.run_on_main_thread(move||show_launcher_on_main(&handle));
}
fn shortcut_pressed(app:&AppHandle,key:u32){
    let registered=app.state::<DesktopState>().hotkey.lock().unwrap_or_else(|e|e.into_inner()).as_ref()
        .filter(|s|s.registered&&!s.hyprland).and_then(|s|shortcut(&s.binding)).is_some_and(|s|s.id()==key);
    if !registered{return}
    if runner::is_running(&app.state::<runner::RunnerState>()){
        let _=runner::stop_active(app,&app.state::<runner::RunnerState>());
        close_launcher(app);return;
    }
    let open=launcher_guard(app).current().is_some();
    if open{close_launcher(app)}else{show_launcher_on_main(app)}
}
fn launcher_window(window:&tauri::WebviewWindow,label:&str)->Result<(),String>{
    if window.label()==label{Ok(())}else{Err("Unsupported launcher window.".into())}
}
#[tauri::command]
pub fn mac_launcher_sync(app:AppHandle,window:tauri::WebviewWindow)->Result<Option<u64>,String>{
    launcher_window(&window,"overlay")?;
    let generation=launcher_guard(&app).current();
    if let Some(g)=generation{let _=app.emit_to("main","freefall:launcher-open",g);}
    Ok(generation)
}
#[tauri::command]
pub fn mac_launcher_publish(app:AppHandle,window:tauri::WebviewWindow,generation:u64,draft:String,model:String)->Result<(),String>{
    launcher_window(&window,"main")?;
    if !launcher_guard(&app).accepts(generation)||draft.len()>65536||model.len()>512||draft.contains('\0')||model.contains('\0'){return Err("Launcher state expired.".into())}
    app.emit_to("overlay","freefall:launcher-view",serde_json::json!({"generation":generation,"draft":draft,"model":model,"ready":false})).map_err(|_|"Could not update the launcher.".into())
}
#[tauri::command]
pub fn mac_launcher_close(app:AppHandle,window:tauri::WebviewWindow,generation:u64)->Result<(),String>{
    launcher_window(&window,"overlay")?;
    let handle=app.clone();
    app.run_on_main_thread(move||{let valid=launcher_guard(&handle).accepts(generation);if valid{close_launcher(&handle)}}).map_err(|_|"Could not close the launcher.".into())
}
#[tauri::command]
pub fn mac_launcher_open_main(app:AppHandle,window:tauri::WebviewWindow,generation:u64,route:String)->Result<(),String>{
    launcher_window(&window,"overlay")?;
    if !matches!(route.as_str(),"model"|"settings"){return Err("Unsupported workspace destination.".into())}
    let handle=app.clone();
    app.run_on_main_thread(move||{
        let valid=launcher_guard(&handle).accepts(generation);
        if valid{show_main(&handle);let _=handle.emit_to("main","freefall:launcher-workspace",route);}
    }).map_err(|_|"Could not show the workspace.".into())
}
pub fn has_global_shortcut(app: &AppHandle) -> bool {
    app.state::<DesktopState>().hotkey.lock().unwrap_or_else(|e|e.into_inner()).as_ref().is_some_and(|s|s.registered)
}
pub fn shutdown(app: &AppHandle) {
    #[cfg(target_os="linux")]
    app.state::<DesktopState>().hyprland.lock().unwrap_or_else(|e|e.into_inner()).clear();
}
#[tauri::command]
pub fn reveal_main(app: AppHandle) {let handle=app.clone();let _=app.run_on_main_thread(move||show_main(&handle));}
#[tauri::command]
pub fn hide_overlay(app: AppHandle) {let handle=app.clone();let _=app.run_on_main_thread(move||close_launcher(&handle));}
#[tauri::command]
pub fn stop_active(app: AppHandle) {let _=runner::stop_active(&app,&app.state::<runner::RunnerState>());}
#[tauri::command]
pub fn configure_shortcut(app: AppHandle, state: State<'_,DesktopState>, binding:String, allow_hyprland:Option<bool>) -> Result<HotkeyStatus,String> {
    if !matches!(binding.as_str(),"ctrl-space"|"ctrl-shift-space"|"off") {return Err("Choose a supported shortcut.".into());}
    #[cfg(target_os="linux")]
    if wayland() && crate::hyprland_shortcut::available() {
        let mut controller=state.hyprland.lock().unwrap_or_else(|e|e.into_inner());
        let (registered,message)=if binding=="off" {
            controller.clear();(false,"Global shortcut disabled.".to_string())
        } else if allow_hyprland!=Some(true) {
            controller.clear();(false,"Enable the shortcut for this Hyprland session.".into())
        } else {
            let handle=app.clone();
            match controller.configure(&binding,move || {
                let app=handle.clone();
                let _=handle.run_on_main_thread(move || shortcut_pressed(&app));
            }) {
                Ok(())=>(true,"Hyprland shortcut registered. Press again to stop an active task.".into()),
                Err(error)=>(false,error),
            }
        };
        let result=HotkeyStatus{binding,registered,message,hyprland:true};*state.hotkey.lock().unwrap_or_else(|e|e.into_inner())=Some(result.clone());return Ok(result)
    }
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
    let result=HotkeyStatus{binding,registered,message,hyprland:false};*state.hotkey.lock().unwrap_or_else(|e|e.into_inner())=Some(result.clone());Ok(result)
}
pub fn initialize(app:&mut tauri::App) {
    let ready=if wayland(){false}else{
        app.handle().plugin(tauri_plugin_global_shortcut::Builder::new()
            .with_handler(|app,pressed,event|{
                if event.state()==ShortcutState::Pressed{
                    let handle=app.clone();let key=pressed.id();
                    let _=app.run_on_main_thread(move||shortcut_pressed(&handle,key));
                }
            }).build()).is_ok()
    };
    *app.state::<DesktopState>().plugin_ready.lock().unwrap_or_else(|e|e.into_inner())=ready;
    let handle=app.handle().clone();
    app.listen("freefall:consent",move |_|{
        let h=handle.clone();let _=handle.run_on_main_thread(move||show_main(&h));
    });
}
