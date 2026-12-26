use std::{path::PathBuf,thread,time::Duration};
use tauri::{Emitter,Manager,PhysicalPosition,PhysicalSize,Position,Size,WebviewUrl,WebviewWindowBuilder,WebviewWindow};
use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos,HWND_TOPMOST,SWP_NOACTIVATE,SWP_NOMOVE,SWP_NOSIZE,SWP_NOZORDER,SWP_SHOWWINDOW,SWP_HIDEWINDOW};
fn native_visibility(w:&WebviewWindow,show:bool){let hwnd=w.hwnd().unwrap().0 as _;let flags=SWP_NOACTIVATE|SWP_NOMOVE|SWP_NOSIZE|if show{SWP_SHOWWINDOW}else{SWP_HIDEWINDOW|SWP_NOZORDER};assert_ne!(unsafe{SetWindowPos(hwnd,HWND_TOPMOST,0,0,0,0,flags)},0);}
fn main(){
 if std::env::var("GITHUB_ACTIONS").as_deref()!=Ok("true")||std::env::var("FREEFALL_CI_LOOPBACK_GUARD").as_deref()!=Ok("1"){return;}
 let root=PathBuf::from(std::env::args_os().nth(1).unwrap());
 let mode=std::env::args().nth(2).unwrap();assert!(matches!(mode.as_str(),"tauri"|"native"));let direct=mode=="native";
 tauri::Builder::default().setup(move|app|{
 let background=WebviewWindowBuilder::new(app,"main",WebviewUrl::App("ghost-paint-probe.html".into())).title("Freefall synthetic paint surface").inner_size(640.0,480.0).decorations(false).center().always_on_top(true).build()?;
 let ghost=WebviewWindowBuilder::new(app,"ghost-cursor",WebviewUrl::App("ghost-cursor.html".into())).title("Freefall virtual cursor").inner_size(48.0,48.0).visible(false).decorations(false).transparent(true).shadow(false).resizable(false).always_on_top(true).skip_taskbar(true).focused(false).focusable(false).build()?;
 ghost.set_ignore_cursor_events(true)?;ghost.set_focusable(false)?;
 background.set_focus()?;
 let a=app.handle().clone();
 thread::spawn(move||{
 thread::sleep(Duration::from_secs(3));
 let (tx,rx)=std::sync::mpsc::channel();let h=a.clone();
 a.run_on_main_thread(move||{
 let background=h.get_webview_window("main").unwrap();let ghost=h.get_webview_window("ghost-cursor").unwrap();
 background.set_always_on_top(true).unwrap();background.set_focus().unwrap();
 let monitor=background.current_monitor().unwrap().unwrap();let scale=monitor.scale_factor();
 let n=(48.0*scale).round() as u32;let p=background.inner_position().unwrap();let size=background.inner_size().unwrap();
 assert!(size.width>n+40&&size.height>n+40&&!ghost.is_visible().unwrap());
 ghost.set_size(Size::Physical(PhysicalSize::new(n,n))).unwrap();
 ghost.set_position(Position::Physical(PhysicalPosition::new(p.x+(size.width-n)as i32/2,p.y+(size.height-n)as i32/2))).unwrap();
 tx.send(()).unwrap();
 }).unwrap();rx.recv_timeout(Duration::from_secs(10)).unwrap();
 thread::sleep(Duration::from_millis(750));std::fs::write(root.join("probe-ready"),"ready").unwrap();
 for _ in 0..600{
 if root.join("probe-stop").exists(){a.exit(0);return;}
 let show=root.join("paint-show").exists();
 let h=a.clone();let _=a.run_on_main_thread(move||{
 let w=h.get_webview_window("ghost-cursor").unwrap();
 if show{w.emit("freefall:ghost-phase","applied").unwrap();if !w.is_visible().unwrap(){if direct{native_visibility(&w,true)}else{w.show().unwrap();}}}
 else{w.emit("freefall:ghost-phase","hidden").unwrap();if w.is_visible().unwrap(){if direct{native_visibility(&w,false)}else{w.hide().unwrap();}}}
 });
 thread::sleep(Duration::from_millis(100));
 }
 a.exit(1);
 });
 Ok(())
 }).run(tauri::generate_context!()).unwrap();
}
