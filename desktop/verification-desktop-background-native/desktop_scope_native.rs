#![cfg(windows)]
use std::io::{BufRead,BufReader};
use std::process::{Child,Command,Stdio};
use std::sync::mpsc::{self,Receiver};
use std::time::{Duration,Instant};
use freefall_client_core::desktop_scope::{DesktopActionKind,DesktopRect,DesktopScope,request_desktop_approval};
use freefall_client_core::plan::PlannedEvent;
use freefall_client_core::backend::Capture;
use freefall_client_core::privacy::CapturePlan;
use freefall_client_core::lines::Button;
use freefall_windows::win::{self,desktop_scope,probe,input};
use windows::Win32::Foundation::{HWND,POINT,RECT};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos,GetDlgItem,GetForegroundWindow,GetSystemMetrics,GetWindowRect,HWND_TOP,SM_CXSCREEN,SM_CYSCREEN,SWP_NOACTIVATE,SWP_NOZORDER,SetWindowPos};
struct Fixture { child:Child, rx:Receiver<String> }
impl Drop for Fixture {fn drop(&mut self){let _=self.child.kill();let _=self.child.wait();}}
impl Fixture {
 fn new()->Self{
  let mut child=Command::new(env!("CARGO_BIN_EXE_freefall-fixture")).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("launch owned fixture");
  let stream=child.stdout.take().unwrap();let (tx,rx)=mpsc::channel();
  std::thread::spawn(move||{for line in BufReader::new(stream).lines().map_while(Result::ok){let _=tx.send(line);}});
  let fixture=Self{child,rx};
  assert!(fixture.rx.recv_timeout(Duration::from_secs(8)).expect("fixture ready").starts_with("ready pid="));
  fixture
 }
 fn hwnd(&self)->HWND{
  let pid=self.child.id();let deadline=Instant::now()+Duration::from_secs(5);
  loop{if let Some(w)=probe::raw_windows().into_iter().find(|w|w.pid==pid&&w.on_screen()){return probe::hwnd(w.hwnd)}
   assert!(Instant::now()<deadline,"owned fixture window missing");std::thread::sleep(Duration::from_millis(50));}
 }
 fn click_receipt(&self){assert_eq!(self.rx.recv_timeout(Duration::from_secs(3)).expect("fixture button receipt"),"pressed name=");}
}
fn button_point(window:HWND)->(f64,f64){
 let h=unsafe{GetDlgItem(Some(window),3)}.unwrap();let mut rect=RECT::default();unsafe{GetWindowRect(h,&mut rect).unwrap()};
 ((rect.left+rect.right) as f64/2.0,(rect.top+rect.bottom) as f64/2.0)
}
fn cursor()->POINT{let mut p=POINT::default();unsafe{GetCursorPos(&mut p).unwrap()};p}
#[test]
fn actual_two_ordinary_windows_scoped_pointer_and_stop(){
 win::init().unwrap();
 assert!(desktop_scope::ordinary_input_desktop(),"actual ordinary input desktop unavailable; must not drive");
 let a=Fixture::new();let b=Fixture::new();let (aw,bw)=(a.hwnd(),b.hwnd());
 let width=unsafe{GetSystemMetrics(SM_CXSCREEN)};let height=unsafe{GetSystemMetrics(SM_CYSCREEN)};
 assert!(width>=980&&height>=380,"isolated desktop too small");
 unsafe {SetWindowPos(aw,Some(HWND_TOP),20,50,440,200,SWP_NOACTIVATE|SWP_NOZORDER).unwrap();SetWindowPos(bw,Some(HWND_TOP),500,50,440,200,SWP_NOACTIVATE|SWP_NOZORDER).unwrap();}
 std::thread::sleep(Duration::from_millis(250));
 let region=DesktopRect{x:0,y:0,w:width as u32,h:height as u32};
 let probe=probe::WinProbe;
 let mut capture=win::capture::WinCapture::new(None).expect("native WGC capture");
 let plan=CapturePlan{region:[0.,0.,width as f64,height as f64],keep:None,windows:None,hide:Vec::new(),hide_password_managers:true};
 let approval=request_desktop_approval(1,&[1],&mut |_|Some("ALLOW DESKTOP".to_string())).unwrap();
 let mut scope=DesktopScope::new(approval);let clock=Instant::now();
 let cursor_before=cursor();let foreground_before=unsafe{GetForegroundWindow()};
 for (seq,fixture,hwnd) in [(1,&a,aw),(2,&b,bw)]{
  let before=desktop_scope::snapshot(1,region);if !before.complete{println!("DESKTOP_SAFE_DIAGNOSTIC {}",desktop_scope::snapshot_diagnostic(1,region));}assert!(before.complete,"native snapshot unavailable; no input");
  assert!(before.windows.iter().all(|w|!w.eligible||w.owner.is_some_and(|o|o.pid==a.child.id()||o.pid==b.child.id())),"nonfixture window eligible; no capture");
  let captured=capture.grab_desktop(1,&plan).expect("actual fresh eligible-fixture capture");
  assert_eq!(captured.before,before);assert_eq!(captured.before,captured.after);assert!(captured.frame.owner.is_none()&&!captured.frame.jpeg.is_empty());
  let after=captured.after;scope.record_frame(seq,captured.before,after.clone(),clock.elapsed().as_millis() as u64).unwrap();
  let point=button_point(hwnd);let points=[point];
  let ticket=scope.resolve_points(seq,&points,&after,&probe,clock.elapsed().as_millis() as u64,DesktopActionKind::Click).unwrap();
  assert_eq!(ticket.target().binding.pid,fixture.child.id());assert_eq!(ticket.target().window_id,hwnd.0 as usize as u64);
  let events=[PlannedEvent::MouseMove{x:point.0,y:point.1},PlannedEvent::MouseDown{button:Button::Left},PlannedEvent::MouseUp{button:Button::Left}];
  let result=input::post_scoped_desktop_pointer(&events,ticket.target(),ticket.points(),&mut ||{
   let live=desktop_scope::snapshot(1,region);
   scope.validate_dispatch(&ticket,&live,&probe,clock.elapsed().as_millis() as u64,None).map(|_|())
  });
  assert_eq!(result.unwrap(),"desktop-bound-pid-events");scope.finish_dispatch(ticket,true).unwrap();
  fixture.click_receipt();assert_eq!(cursor(),cursor_before);assert_eq!(unsafe{GetForegroundWindow()},foreground_before);
 }
 let before=desktop_scope::snapshot(1,region);scope.record_frame(3,before.clone(),before.clone(),clock.elapsed().as_millis() as u64).unwrap();
 let p=button_point(aw);let ticket=scope.resolve_points(3,&[p],&before,&probe,clock.elapsed().as_millis() as u64,DesktopActionKind::Click).unwrap();
 unsafe{SetWindowPos(bw,Some(HWND_TOP),20,50,440,200,SWP_NOACTIVATE).unwrap();}
 let live=desktop_scope::snapshot(1,region);assert!(scope.validate_dispatch(&ticket,&live,&probe,clock.elapsed().as_millis() as u64,None).is_err());
 scope.stop();assert!(scope.resolve_points(3,&[p],&live,&probe,clock.elapsed().as_millis() as u64,DesktopActionKind::Click).is_err());
 assert_eq!(cursor(),cursor_before);assert_eq!(unsafe{GetForegroundWindow()},foreground_before);
 println!("WINDOWS_DESKTOP_BACKGROUND_NATIVE_FIXTURE two independent exact button receipts; stale occluder refused; stop refused; physical pointer/focus unchanged");
}
