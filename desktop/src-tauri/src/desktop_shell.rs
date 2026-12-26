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
#[cfg(not(target_os="linux"))]
fn wayland() -> bool { false }
#[cfg(target_os="linux")]
fn wayland() -> bool { std::env::var_os("WAYLAND_DISPLAY").is_some() && std::env::var("XDG_SESSION_TYPE").map_or(true, |v|v=="wayland") }
pub(crate) fn launcher_guard(app:&AppHandle)->std::sync::MutexGuard<'_,crate::launcher_state::LauncherState>{
    app.state::<DesktopState>().inner().launcher.lock().unwrap_or_else(|e|e.into_inner())
}
fn send_closed(app:&AppHandle,generation:u64){
    let _=app.emit_to("main","freefall:launcher-closed",generation);
    let _=app.emit_to("overlay","freefall:launcher-closed",generation);
}
fn finish_launcher_close(app:&AppHandle,generation:Option<u64>){
    if let Some(g)=generation{send_closed(app,g);}
    if launcher_guard(app).current().is_none()&&!runner::is_running(&app.state::<runner::RunnerState>()){set_overlay(app,false,false,"active");}
}
fn close_launcher(app:&AppHandle){let generation=launcher_guard(app).close();finish_launcher_close(app,generation);}
pub(crate) fn show_main(app: &AppHandle) {
    if launcher_guard(app).pending(){return}
    close_launcher(app);
    if let Some(w)=app.get_webview_window("main") { let _=w.unminimize();let _=w.show();let _=w.set_focus();let _=app.emit_to("main","freefall:focus-composer",()); }
}
pub(crate) fn show_launcher(app:&AppHandle){
    let mut state=launcher_guard(app);
    if runner::is_running(&app.state::<runner::RunnerState>()){let pending=state.pending();drop(state);set_overlay(app,true,true,if pending{"question"}else{active_overlay_kind(app)});return;}
    let current=state.current().unwrap_or_else(||state.open());drop(state);
    set_overlay(app,true,true,"idle");
    let _=app.emit_to("overlay","freefall:launcher-open",current);
    let _=app.emit_to("main","freefall:launcher-open",current);
    #[cfg(target_os="linux")]
    if crate::hyprland_shortcut::available(){std::thread::spawn(crate::hyprland_shortcut::focus_launcher);}
}
fn shortcut_pressed(app: &AppHandle) {
    let mut launcher=launcher_guard(app);
    if let Ok(id)=runner::set_stop(&app.state::<runner::RunnerState>(),None){launcher.stop_and_close();drop(launcher);runner::emit_stopping(app,id);return;}
    if launcher.current().is_some(){let generation=launcher.close();drop(launcher);finish_launcher_close(app,generation);}else{drop(launcher);show_launcher(app);}
}
#[cfg(target_os="linux")]
fn x11_hotkey_current(app:&AppHandle,key:u32)->bool{
    !wayland()&&app.state::<DesktopState>().hotkey.lock().unwrap_or_else(|e|e.into_inner()).as_ref()
        .filter(|s|s.registered&&!s.hyprland).and_then(|s|shortcut(&s.binding)).is_some_and(|s|s.id()==key)
}
#[cfg(target_os="linux")]
fn x11_hotkey_eligible(app:&AppHandle,state:&crate::launcher_state::LauncherState,generation:u64,key:u32)->bool{
    state.can_submit(generation)&&!runner::is_running(&app.state::<runner::RunnerState>())&&x11_hotkey_current(app,key)
}
#[cfg(target_os="linux")]
fn x11_overlay_ready(window:&gtk::ApplicationWindow)->bool{
    use gtk::prelude::*;
    window.is_mapped()&&window.is_visible()&&window.accepts_focus()&&window.window().is_some_and(|w|w.is_viewable())
}
#[cfg(target_os="linux")]
fn open_x11_hotkey(app:&AppHandle,mut state:std::sync::MutexGuard<'_,crate::launcher_state::LauncherState>,key:u32){
    use gtk::{glib,prelude::*};
    use std::{cell::RefCell,rc::Rc,time::{Duration,Instant}};
    if state.current().is_some()||state.active_run().is_some()||state.closing()
        ||runner::is_running(&app.state::<runner::RunnerState>())||!x11_hotkey_current(app,key){return}
    let Some(w)=app.get_webview_window("overlay")else{return};
    let Ok(native)=w.gtk_window()else{return};
    let generation=state.open();
    let delay=Duration::from_millis(500);
    let deadline=Instant::now()+delay;
    let pending=Rc::new(RefCell::new(None::<glib::SignalHandlerId>));
    let draw=pending.clone();
    let handle=app.clone();
    let web=w.clone();
    let id=native.connect_draw(move|window,_|{
        let valid=Instant::now()<deadline&&{
            let state=launcher_guard(&handle);
            x11_hotkey_eligible(&handle,&state,generation,key)
        };
        if !valid||x11_overlay_ready(window){
            let handler=draw.borrow_mut().take();
            if let Some(handler)=handler{
                window.disconnect(handler);
                if valid{
                    let handle=handle.clone();
                    let web=web.clone();
                    let native=window.clone();
                    glib::source::idle_add_local_once(move||{
                        let state=launcher_guard(&handle);
                        if Instant::now()<deadline&&x11_hotkey_eligible(&handle,&state,generation,key)
                            &&x11_overlay_ready(&native)&&!native.is_active(){
                            let _=web.set_focus();
                        }
                    });
                }
            }
        }
        glib::Propagation::Proceed
    });
    pending.replace(Some(id));
    let cleanup=native.clone();
    glib::source::timeout_add_local_once(delay,move||{
        let handler=pending.borrow_mut().take();
        if let Some(handler)=handler{cleanup.disconnect(handler);}
    });
    native.queue_draw();
    set_overlay(app,true,false,"idle");
    drop(state);
    let _=app.emit_to("overlay","freefall:launcher-open",generation);
    let _=app.emit_to("main","freefall:launcher-open",generation);
}
#[cfg(target_os="linux")]
fn shortcut_pressed_x11(app:&AppHandle,key:u32){
    let mut launcher=launcher_guard(app);
    if !x11_hotkey_current(app,key){return}
    if let Ok(id)=runner::set_stop(&app.state::<runner::RunnerState>(),None){launcher.stop_and_close();drop(launcher);runner::emit_stopping(app,id);return;}
    if launcher.current().is_some(){
        let generation=launcher.close();drop(launcher);finish_launcher_close(app,generation);
    }else{
        open_x11_hotkey(app,launcher,key);
    }
}
pub fn has_global_shortcut(app: &AppHandle) -> bool {
    app.state::<DesktopState>().hotkey.lock().unwrap_or_else(|e|e.into_inner()).as_ref().is_some_and(|s|s.registered)
}
pub fn shutdown(app: &AppHandle) {
    #[cfg(target_os="linux")]
    app.state::<DesktopState>().hyprland.lock().unwrap_or_else(|e|e.into_inner()).clear();
}
fn active_overlay_kind(app:&AppHandle)->&'static str{let launcher=launcher_guard(app);if launcher.current().is_some()&&!launcher.pending()&&!launcher.closing()&&launcher.active_run().is_some_and(|id|runner::ghost_permitted(&app.state::<runner::RunnerState>(),id)){"next"}else{"active"}}
fn overlay_dimensions(kind:&str)->Option<(f64,f64)>{match kind{"active"=>Some((540.0,64.0)),"next"=>Some((540.0,154.0)),"idle"=>Some((540.0,118.0)),"medium"=>Some((540.0,146.0)),"large"=>Some((540.0,180.0)),"question"=>Some((540.0,408.0)),_=>None}}
fn overlay_position(app:&AppHandle,kind:&str,current:bool){
    let Some(w)=app.get_webview_window("overlay")else{return};
    let Some((logical_width,logical_height))=overlay_dimensions(kind)else{return};
    let monitor=if current{w.current_monitor().ok().flatten()}else{app.cursor_position().ok().and_then(|p|app.monitor_from_point(p.x,p.y).ok().flatten())}
       .or_else(||app.primary_monitor().ok().flatten());
    let Some(m)=monitor else{return};
    let scale=m.scale_factor();if !scale.is_finite()||!(0.5..=4.0).contains(&scale){return}
    let size=m.size();let origin=m.position();let margin=(12.0*scale).round() as u32;
    let width=((logical_width*scale).round() as u32).min(size.width.saturating_sub(margin.saturating_mul(2)).max(1));
    let height=((logical_height*scale).round() as u32).min(size.height.saturating_sub(margin.saturating_mul(2)).max(1));
    let x=origin.x.saturating_add((size.width.saturating_sub(width)/2) as i32);
    let y=origin.y.saturating_add(margin as i32);
    let _=w.set_size(Size::Physical(PhysicalSize::new(width,height)));
    let _=w.set_position(Position::Physical(PhysicalPosition::new(x,y)));
}
#[cfg(windows)]
fn show_overlay_inactive(w:&tauri::WebviewWindow){
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetAncestor,GetWindowThreadProcessId,IsWindow,SetWindowPos,GA_ROOT,HWND_TOPMOST,SWP_NOACTIVATE,SWP_NOMOVE,SWP_NOSIZE,SWP_SHOWWINDOW};
    if w.label()!="overlay"{return}
    let Ok(raw)=w.hwnd()else{return};let hwnd=raw.0 as windows_sys::Win32::Foundation::HWND;
    unsafe{let mut owner=0;if hwnd.is_null()||IsWindow(hwnd)==0||GetWindowThreadProcessId(hwnd,&mut owner)==0||owner!=std::process::id()||GetAncestor(hwnd,GA_ROOT)!=hwnd{return}let _=SetWindowPos(hwnd,HWND_TOPMOST,0,0,0,0,SWP_NOACTIVATE|SWP_NOMOVE|SWP_NOSIZE|SWP_SHOWWINDOW);}
}
#[cfg(not(windows))]
fn show_overlay_inactive(w:&tauri::WebviewWindow){let _=w.show();}
fn set_overlay(app:&AppHandle,show:bool,focus:bool,kind:&str){
    if let Some(w)=app.get_webview_window("overlay"){
        if show{
            let visible=w.is_visible().unwrap_or(false);overlay_position(app,kind,visible);
            if !visible{if focus{let _=w.show();}else{show_overlay_inactive(&w);}}
            if focus{let _=w.set_focus();}
        }else{let _=w.hide();}
    }
}
fn launcher_window(window:&tauri::WebviewWindow,label:&str)->Result<(),String>{if window.label()==label{Ok(())}else{Err("Unsupported launcher window.".into())}}
fn bounded(value:&str,max:usize)->bool{value.len()<=max&&!value.contains('\0')}
#[tauri::command]
pub fn reveal_main(app:AppHandle,window:tauri::WebviewWindow,route:Option<String>,generation:Option<u64>)->Result<(),String>{
    launcher_window(&window,"overlay")?;
    let route=route.as_deref().unwrap_or("settings");
    if !matches!(route,"settings"|"model"){return Err("Unsupported workspace destination.".into());}
    let mut launcher=launcher_guard(&app);
    if launcher.current()!=generation||launcher.pending()||launcher.closing(){return Err("The command strip closed or a confirmation is pending.".into());}
    let closed=launcher.close();drop(launcher);finish_launcher_close(&app,closed);
    if let Some(w)=app.get_webview_window("main"){let _=w.unminimize();let _=w.show();let _=w.set_focus();let _=app.emit_to("main","freefall:launcher-workspace",route);}
    Ok(())
}
fn close_or_stop(app:&AppHandle,mut launcher:std::sync::MutexGuard<'_,crate::launcher_state::LauncherState>){
    if let Ok(id)=runner::set_stop(&app.state::<runner::RunnerState>(),None){launcher.stop_and_close();drop(launcher);runner::emit_stopping(app,id);}else{let generation=launcher.close();drop(launcher);finish_launcher_close(app,generation);}
}
pub(crate) fn request_hide_overlay(app:&AppHandle){close_or_stop(app,launcher_guard(app));}
#[tauri::command]
pub fn hide_overlay(app:AppHandle,window:tauri::WebviewWindow,generation:u64)->Result<(),String>{
    launcher_window(&window,"overlay")?;
    let launcher=launcher_guard(&app);
    if !launcher.accepts(generation){return Err("The command strip is no longer active.".into())}
    close_or_stop(&app,launcher);Ok(())
}
#[tauri::command]
pub fn launcher_sync(app:AppHandle,window:tauri::WebviewWindow)->Result<Option<u64>,String>{
    launcher_window(&window,"overlay")?;
    let generation=launcher_guard(&app).current();
    if let Some(g)=generation{app.emit_to("main","freefall:launcher-open",g).map_err(|_|"Could not synchronize the launcher.")?;}
    Ok(generation)
}
#[tauri::command]
pub fn launcher_publish(app:AppHandle,window:tauri::WebviewWindow,generation:u64,draft:String,model:String,ready:bool,busy:bool,active:bool,terminal_run_id:Option<u64>,completed_attempt:Option<u64>,notice:String)->Result<(),String>{
    launcher_window(&window,"main")?;
    if !launcher_guard(&app).accepts(generation)||!bounded(&draft,65536)||!bounded(&model,512)||!bounded(&notice,2048)||completed_attempt.is_some_and(|id|id==0||id>9_007_199_254_740_991){return Err("Launcher state expired.".into())}
    app.emit_to("overlay","freefall:launcher-view",serde_json::json!({"generation":generation,"draft":draft,"model":model,"ready":ready,"busy":busy,"active":active,"terminalRunId":terminal_run_id,"completedAttempt":completed_attempt,"notice":notice})).map_err(|_|"Could not update the launcher.".into())
}
#[tauri::command]
pub fn launcher_submit(app:AppHandle,window:tauri::WebviewWindow,generation:u64,prompt:String,attempt:Option<u64>)->Result<(),String>{
    launcher_window(&window,"overlay")?;
    if !launcher_guard(&app).can_submit(generation)||!bounded(&prompt,65536)||prompt.trim().is_empty()||attempt.is_some_and(|id|id==0||id>9_007_199_254_740_991)||runner::is_running(&app.state::<runner::RunnerState>()){return Err("Launcher cannot submit this task.".into())}
    app.emit_to("main","freefall:launcher-submit",serde_json::json!({"generation":generation,"prompt":prompt,"attempt":attempt})).map_err(|_|"Could not deliver the task.".into())
}
#[tauri::command]
pub fn launcher_question(app:AppHandle,window:tauri::WebviewWindow,generation:u64,id:u64,title:String,body:String,confirm:String)->Result<(),String>{
    launcher_window(&window,"main")?;
    if !bounded(&title,512)||!bounded(&body,65536)||!bounded(&confirm,256)||!launcher_guard(&app).question(generation,id){return Err("Launcher confirmation expired.".into())}
    set_overlay(&app,true,true,"question");
    if app.emit_to("overlay","freefall:launcher-question",serde_json::json!({"generation":generation,"id":id,"title":title,"body":body,"confirm":confirm})).is_err(){
        launcher_guard(&app).clear_question(generation,id);return Err("Could not display the confirmation.".into());
    }
    Ok(())
}
#[tauri::command]
pub fn launcher_answer(app:AppHandle,window:tauri::WebviewWindow,generation:u64,id:u64,accepted:bool)->Result<(),String>{
    launcher_window(&window,"overlay")?;
    if !launcher_guard(&app).answer(generation,id){return Err("Launcher confirmation expired.".into())}
    set_overlay(&app,true,false,if runner::is_running(&app.state::<runner::RunnerState>()){active_overlay_kind(&app)}else{"idle"});
    app.emit_to("main","freefall:launcher-answer",serde_json::json!({"generation":generation,"id":id,"accepted":accepted})).map_err(|_|"Could not deliver the confirmation.".into())
}
#[tauri::command]
pub fn launcher_clear_question(app:AppHandle,window:tauri::WebviewWindow,generation:u64,id:u64)->Result<(),String>{
    launcher_window(&window,"main")?;
    let cleared=launcher_guard(&app).clear_question(generation,id);if cleared{
        let _=app.emit_to("overlay","freefall:launcher-question-cleared",serde_json::json!({"generation":generation,"id":id}));
        set_overlay(&app,true,false,if runner::is_running(&app.state::<runner::RunnerState>()){active_overlay_kind(&app)}else{"idle"});
    }
    Ok(())
}
#[tauri::command]
pub fn launcher_resize(app:AppHandle,window:tauri::WebviewWindow,generation:u64,kind:String)->Result<(),String>{
    launcher_window(&window,"overlay")?;
    if !matches!(kind.as_str(),"idle"|"medium"|"large")||!launcher_guard(&app).can_submit(generation){return Err("Launcher size cannot change now.".into());}
    overlay_position(&app,&kind,true);Ok(())
}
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
                    #[cfg(target_os="linux")]
                    {
                        let key=pressed.id();
                        let handle=app.clone();
                        let _=app.run_on_main_thread(move||shortcut_pressed_x11(&handle,key));
                    }
                    #[cfg(not(target_os="linux"))]
                    {let _=pressed;shortcut_pressed(app);}
                }
            }).build()).is_ok()
    };
    *app.state::<DesktopState>().plugin_ready.lock().unwrap_or_else(|e|e.into_inner())=ready;
    let handle=app.handle().clone();
    app.listen("freefall:state",move |event|{
        let Ok(payload)=serde_json::from_str::<serde_json::Value>(event.payload())else{return;};
        let Some(status)=payload.get("status").and_then(|x|x.as_str())else{return};let Some(id)=payload.get("runId").and_then(|x|x.as_u64())else{return};
        let (generation,closing,pending,closed)={let mut state=launcher_guard(&handle);if !state.state(id,status){return};let generation=state.current();let closing=state.closing();let pending=state.pending();let closed=if matches!(status,"stopped"|"exited"|"error")&&closing{state.close()}else{None};(generation,closing,pending,closed)};
        if let Some(g)=closed{send_closed(&handle,g)}
        let h=handle.clone();let status=status.to_owned();
        let _=handle.run_on_main_thread(move||{
            let state=launcher_guard(&h);let current=state.current();let active=state.active_run();let now_closing=state.closing();let now_pending=state.pending();drop(state);
            match status.as_str(){
                "starting"|"running"|"stopping" if active==Some(id)&&!pending&&!closing&&!now_pending&&!now_closing=>set_overlay(&h,true,false,active_overlay_kind(&h)),
                "awaiting-consent" if active==Some(id)&&generation.is_none()&&current.is_none()&&!closing&&!now_closing=>{set_overlay(&h,true,false,"active");show_main(&h);},
                "stopped"|"exited"|"error" if active.is_none()=>{if (closing||generation.is_none())&&current.is_none(){set_overlay(&h,false,false,"active");}else if !closing&&current==generation&&current.is_some(){set_overlay(&h,true,false,"idle");}},
                _=>{}
            }
        });
    });
}
