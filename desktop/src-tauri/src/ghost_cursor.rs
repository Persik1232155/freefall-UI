use std::{net::{Ipv4Addr,SocketAddrV4,UdpSocket},sync::{Arc,atomic::{AtomicBool,AtomicU64,Ordering}},thread,time::{Duration,Instant}};
use rand::RngCore;
use serde::Deserialize;
use sha2::{Digest,Sha256};
use tauri::{AppHandle,Emitter,Listener,Manager,WebviewUrl,WebviewWindowBuilder};
#[cfg(not(target_os="linux"))]
use tauri::{PhysicalPosition,PhysicalSize,Position,Size};
const LABEL:&str="ghost-cursor";
const SIDE:f64=48.0;
const HOTSPOT:f64=8.0;
const MAX_DATAGRAM:usize=1024;
const FRAME:Duration=Duration::from_millis(25);
static READY:AtomicBool=AtomicBool::new(false);
static MOTION:AtomicBool=AtomicBool::new(false);
static ACTIVE:AtomicU64=AtomicU64::new(0);
static VISUAL:AtomicU64=AtomicU64::new(0);
#[cfg(all(test,target_os="linux"))] static FIXTURE_RECEIPTS:AtomicU64=AtomicU64::new(0);
#[cfg(all(test,target_os="linux"))] static FIXTURE_RENDER_STAGE:AtomicU64=AtomicU64::new(0);

#[derive(Clone,Copy,Debug,Deserialize,PartialEq,Eq)]
#[serde(rename_all="lowercase")]
enum Phase{Preview,Planned,Applied,Clear}
impl Phase{fn label(self)->&'static str{match self{Self::Preview=>"preview",Self::Planned=>"planned",Self::Applied=>"applied",Self::Clear=>"hidden"}}fn ttl(self)->Duration{Duration::from_millis(match self{Self::Preview=>1400,Self::Planned=>1050,Self::Applied=>1050,Self::Clear=>0})}}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Body{sequence:u64,command:u64,phase:Phase,display:Option<u32>,point:Option<[f64;2]>,bounds:Option<[f64;4]>,scope:Option<[f64;4]>,animate:Option<bool>}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Packet{body:String,proof:String}
#[derive(Clone,Copy,Debug,PartialEq)]
struct Geometry{display:u32,point:[f64;2],bounds:[f64;4],scope:[f64;4],animate:bool}
#[derive(Clone,Copy)]
struct Event{sequence:u64,command:u64,phase:Phase,geometry:Option<Geometry>}

fn rect(r:[f64;4])->bool{r.iter().all(|n|n.is_finite()&&n.abs()<=131072.0)&&r[2]>0.0&&r[3]>0.0&&r[0]+r[2]<=131072.0&&r[1]+r[3]<=131072.0}
fn inside(p:[f64;2],r:[f64;4])->bool{p.iter().all(|v|v.is_finite())&&p[0]>=r[0]&&p[1]>=r[1]&&p[0]<r[0]+r[2]&&p[1]<r[1]+r[3]}
fn contained(a:[f64;4],b:[f64;4])->bool{a[0]>=b[0]&&a[1]>=b[1]&&a[0]+a[2]<=b[0]+b[2]&&a[1]+a[3]<=b[1]+b[3]}
fn proof(token:&str,body:&str)->String{let mut outer=[0x5cu8;64];let mut inner=[0x36u8;64];for(i,b)in token.bytes().take(64).enumerate(){outer[i]^=b;inner[i]^=b;}let mut h=Sha256::new();h.update(inner);h.update(b"freefall owner app\n");h.update(body.as_bytes());let sum=h.finalize();let mut h=Sha256::new();h.update(outer);h.update(sum);format!("{:x}",h.finalize())}
fn equal(a:&str,b:&str)->bool{a.len()==b.len()&&a.bytes().zip(b.bytes()).fold(0u8,|acc,(x,y)|acc|(x^y))==0}
fn decode(raw:&[u8],token:&str,last:u64)->Option<Event>{if raw.len()>MAX_DATAGRAM||token.len()!=64{return None;}let p:Packet=serde_json::from_slice(raw).ok()?;if p.body.len()>768||!equal(&p.proof,&proof(token,&p.body)){return None;}let b:Body=serde_json::from_str(&p.body).ok()?;if b.sequence<=last||b.command>999_999_999_999{return None;}let geometry=match b.phase{Phase::Clear=>{if b.display.is_some()||b.point.is_some()||b.bounds.is_some()||b.scope.is_some()||b.animate.is_some(){return None;}None},_=>{let (display,point,bounds,scope,animate)=(b.display?,b.point?,b.bounds?,b.scope?,b.animate?);if b.command==0||display==0||!rect(bounds)||!rect(scope)||!contained(scope,bounds)||!inside(point,scope){return None;}Some(Geometry{display,point,bounds,scope,animate})}};Some(Event{sequence:b.sequence,command:b.command,phase:b.phase,geometry})}
fn platform_supported()->bool{if cfg!(target_os="windows"){true}else if cfg!(target_os="linux"){!std::env::var_os("WAYLAND_DISPLAY").is_some_and(|x|!x.is_empty())&&!std::env::var("XDG_SESSION_TYPE").is_ok_and(|s|s.eq_ignore_ascii_case("wayland"))&&std::env::var_os("DISPLAY").is_some_and(|x|!x.is_empty())}else{false}}

#[cfg(target_os="linux")]
fn ignore_input(w:&tauri::WebviewWindow)->bool{crate::ghost_x11_input::prepare(w,SIDE as i32)}
#[cfg(not(target_os="linux"))]
fn ignore_input(w:&tauri::WebviewWindow)->bool{w.set_ignore_cursor_events(true).is_ok()}

pub(crate) fn initialize(app:&tauri::App){if !platform_supported(){return;}let Ok(w)=WebviewWindowBuilder::new(app,LABEL,WebviewUrl::App("ghost-cursor.html".into())).title("Freefall virtual cursor").inner_size(SIDE,SIDE).visible(false).decorations(false).transparent(true).shadow(false).resizable(false).always_on_top(true).skip_taskbar(true).focused(false).focusable(false).build() else{return};if !ignore_input(&w)||w.set_focusable(false).is_err(){let _=w.hide();return;}READY.store(true,Ordering::Release);app.listen("freefall:ghost-motion",|event|{if let Ok(v)=serde_json::from_str::<bool>(event.payload()){MOTION.store(v,Ordering::Release);}});}

pub(crate) struct GhostRun{app:AppHandle,id:u64,alive:Arc<AtomicBool>,authenticated_epoch:Arc<AtomicU64>}
impl GhostRun{
 pub(crate) fn start(app:&AppHandle,state:&crate::runner::RunnerState,id:u64,private:bool)->Option<(Self,[(String,String);2])>{if !private||!READY.load(Ordering::Acquire)||!platform_supported(){return None;}let s=UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST,0)).ok()?;let port=s.local_addr().ok()?.port();s.set_read_timeout(Some(FRAME)).ok()?;let mut random=[0u8;32];rand::rngs::OsRng.try_fill_bytes(&mut random).ok()?;let token:String=random.iter().map(|b|format!("{b:02x}")).collect();let env=[("FREEFALL_GHOST_PORT".into(),port.to_string()),("FREEFALL_GHOST_TOKEN".into(),token.clone())];let alive=Arc::new(AtomicBool::new(true));let a=app.clone();let r=state.clone();let live=alive.clone();let authenticated_epoch=Arc::new(AtomicU64::new(0));let observer_epoch=authenticated_epoch.clone();ACTIVE.store(id,Ordering::Release);hide(app,id,&authenticated_epoch);if thread::Builder::new().name("freefall-visual-cursor".into()).spawn(move||receive(s,token,a,r,id,live,observer_epoch)).is_err(){let _=ACTIVE.compare_exchange(id,0,Ordering::AcqRel,Ordering::Acquire);return None;}Some((Self{app:app.clone(),id,alive,authenticated_epoch},env))}
}
impl Drop for GhostRun{fn drop(&mut self){self.alive.store(false,Ordering::Release);if ACTIVE.compare_exchange(self.id,0,Ordering::AcqRel,Ordering::Acquire).is_ok(){hide(&self.app,0,&self.authenticated_epoch);}}}

#[cfg(target_os="linux")]
fn hide_window(w:&tauri::WebviewWindow){crate::ghost_x11_input::conceal(w);}
#[cfg(not(target_os="linux"))]
fn hide_window(w:&tauri::WebviewWindow){let _=w.emit("freefall:ghost-phase","hidden");let _=w.hide();}
fn hide(app:&AppHandle,id:u64,authenticated_epoch:&AtomicU64){authenticated_epoch.fetch_add(1,Ordering::AcqRel);let serial=VISUAL.fetch_add(1,Ordering::AcqRel)+1;let a=app.clone();let _=app.run_on_main_thread(move||{if ACTIVE.load(Ordering::Acquire)==id&&VISUAL.load(Ordering::Acquire)==serial{if let Some(w)=a.get_webview_window(LABEL){hide_window(&w);}}});}
fn render(app:&AppHandle,state:&crate::runner::RunnerState,id:u64,phase:Phase,geometry:Geometry,position:[f64;2],expires:Instant,epoch:u64,authenticated_epoch:Arc<AtomicU64>){let serial=VISUAL.fetch_add(1,Ordering::AcqRel)+1;let a=app.clone();let r=state.clone();let _=app.run_on_main_thread(move||{
 if ACTIVE.load(Ordering::Acquire)!=id||VISUAL.load(Ordering::Acquire)!=serial{return;}
 #[cfg(target_os="linux")] if authenticated_epoch.load(Ordering::Acquire)!=epoch{return;}
 #[cfg(all(test,target_os="linux"))] FIXTURE_RENDER_STAGE.store(1,Ordering::Release);
 let Some(w)=a.get_webview_window(LABEL)else{return};let fail=||hide_window(&w);
 if !crate::runner::ghost_permitted(&r,id)||!inside(position,geometry.scope){fail();return;}
 let Ok(monitors)=w.available_monitors()else{fail();return};let mut matches=monitors.into_iter().filter(|m|{let p=m.position();let s=m.size();geometry.bounds==[p.x as f64,p.y as f64,s.width as f64,s.height as f64]});let Some(m)=matches.next()else{fail();return};if matches.next().is_some(){fail();return;}
 #[cfg(all(test,target_os="linux"))] FIXTURE_RENDER_STAGE.store(2,Ordering::Release);
 let scale=m.scale_factor();if !scale.is_finite()||!(0.5..=4.0).contains(&scale){fail();return;}
 let x=(position[0]-HOTSPOT*scale).round() as i32;let y=(position[1]-HOTSPOT*scale).round() as i32;let n=(SIDE*scale).round() as u32;
 #[cfg(target_os="linux")]
 {
  let allowed=||{
   let active=ACTIVE.load(Ordering::Acquire)==id;
   let current=authenticated_epoch.load(Ordering::Acquire)==epoch;
   let fresh=Instant::now()<expires;
   let consent=crate::runner::ghost_permitted(&r,id);
   #[cfg(test)] if !(active&&current&&fresh&&consent){eprintln!("synthetic native reveal revoked: active={active} authenticated_epoch={current} deadline={fresh} consent={consent}");}
   active&&current&&fresh&&consent
  };
  match crate::ghost_x11_input::present(&w,x,y,n,scale,phase.label(),allowed){
   Some(true)=>{#[cfg(test)] FIXTURE_RENDER_STAGE.store(5,Ordering::Release);},
   Some(false)=>{#[cfg(test)] FIXTURE_RENDER_STAGE.store(4,Ordering::Release);},
   None=>{#[cfg(test)] eprintln!("synthetic native present failed closed: current_authenticated_epoch={} deadline={} consent={}",authenticated_epoch.load(Ordering::Acquire)==epoch,Instant::now()<expires,crate::runner::ghost_permitted(&r,id));fail();},
  }
 }
 #[cfg(not(target_os="linux"))]
 {let _=(expires,epoch,authenticated_epoch); if !ignore_input(&w)||w.set_focusable(false).is_err(){fail();return;}

 if w.inner_size().ok().is_none_or(|s|s.width!=n||s.height!=n)&&w.set_size(Size::Physical(PhysicalSize::new(n,n))).is_err(){fail();return;}
 if w.outer_position().ok().is_none_or(|p|p.x!=x||p.y!=y)&&w.set_position(Position::Physical(PhysicalPosition::new(x,y))).is_err(){fail();return;}

 let Ok(p)=w.outer_position()else{fail();return};let Ok(size)=w.inner_size()else{fail();return};if (i64::from(p.x)-i64::from(x)).abs()>1||(i64::from(p.y)-i64::from(y)).abs()>1||size.width.abs_diff(n)>1||size.height.abs_diff(n)>1||w.is_focused().unwrap_or(true){fail();return;}

 if w.emit("freefall:ghost-phase",phase.label()).is_err()||(!w.is_visible().unwrap_or(false)&&w.show().is_err()){fail();}
 }
 });}
struct Pose{geometry:Geometry,position:[f64;2],from:[f64;2],phase:Phase,command:u64,start:Instant,expires:Instant,epoch:u64}
fn flight(from:[f64;2],to:[f64;2],elapsed:Duration)->[f64;2]{let t=(elapsed.as_secs_f64()/0.18).clamp(0.0,1.0);let q=1.0-(1.0-t).powi(3);[from[0]+(to[0]-from[0])*q,from[1]+(to[1]-from[1])*q]}
fn receive(socket:UdpSocket,token:String,app:AppHandle,state:crate::runner::RunnerState,id:u64,alive:Arc<AtomicBool>,authenticated_epoch:Arc<AtomicU64>){let mut raw=[0u8;MAX_DATAGRAM+1];let mut last=0;let mut pose:Option<Pose>=None;let mut last_tick=Instant::now()-FRAME;while alive.load(Ordering::Acquire)&&ACTIVE.load(Ordering::Acquire)==id{
 let incoming=match socket.recv_from(&mut raw){Ok((n,peer)) if peer.ip().is_loopback()=>{let e=decode(&raw[..n],&token,last);if e.is_none(){thread::sleep(Duration::from_millis(2));}e},_=>None};let now=Instant::now();let allowed=crate::runner::ghost_permitted(&state,id);
 if let Some(e)=incoming{last=e.sequence;if allowed{#[cfg(all(test,target_os="linux"))] FIXTURE_RECEIPTS.fetch_add(1,Ordering::Release);match e.phase{Phase::Clear=>{if e.command==0||pose.as_ref().is_some_and(|p|p.command==e.command){pose=None;hide(&app,id,&authenticated_epoch);}},_=>if let Some(g)=e.geometry{let previous=pose.as_ref().filter(|p|now<p.expires&&p.geometry.display==g.display&&p.geometry.bounds==g.bounds&&p.geometry.scope==g.scope&&p.geometry.animate&&g.animate&&MOTION.load(Ordering::Acquire)).map(|p|p.position).unwrap_or(g.point);let epoch=authenticated_epoch.fetch_add(1,Ordering::AcqRel)+1;pose=Some(Pose{geometry:g,position:previous,from:previous,phase:e.phase,command:e.command,start:now,expires:now+e.phase.ttl(),epoch});}}}}
 if !allowed||pose.as_ref().is_some_and(|p|now>=p.expires){if pose.take().is_some(){hide(&app,id,&authenticated_epoch);}}
 if now.duration_since(last_tick)>=FRAME{last_tick=now;if let Some(p)=pose.as_mut(){p.position=if MOTION.load(Ordering::Acquire)&&p.geometry.animate{flight(p.from,p.geometry.point,now.duration_since(p.start))}else{p.geometry.point};render(&app,&state,id,p.phase,p.geometry,p.position,p.expires,p.epoch,authenticated_epoch.clone());}}
 }
 if ACTIVE.compare_exchange(id,0,Ordering::AcqRel,Ordering::Acquire).is_ok(){hide(&app,0,&authenticated_epoch);}}

#[cfg(test)]
mod tests{use super::*;use serde_json::json;fn packet(b:&serde_json::Value,token:&str)->Vec<u8>{let body=b.to_string();serde_json::to_vec(&json!({"body":body,"proof":proof(token,&body)})).unwrap()}
fn valid()->serde_json::Value{json!({"sequence":4,"command":1,"phase":"applied","display":1,"point":[150.5,160.5],"bounds":[0.0,0.0,1920.0,1080.0],"scope":[100.0,100.0,400.0,300.0],"animate":true})}
#[test]fn authenticates_and_rejects_replay_unknown_out_of_scope(){let token="a".repeat(64);let b=valid();assert!(decode(&packet(&b,&token),&token,3).is_some());assert!(decode(&packet(&b,&token),&token,4).is_none());assert!(decode(&packet(&b,&token),&"b".repeat(64),0).is_none());let mut altered=b.clone();altered["point"]=json!([900.0,900.0]);assert!(decode(&packet(&altered,&token),&token,0).is_none());altered=b.clone();altered["label"]=json!("NEVER_RENDER_TEXT");assert!(decode(&packet(&altered,&token),&token,0).is_none());assert!(decode(&vec![0;1025],&token,0).is_none());assert!(decode(&packet(&json!({"sequence":5,"command":1,"phase":"clear"}),&token),&token,4).is_some());}
#[test]fn flight_stays_inside_same_attested_rectangle(){let from=[120.0,130.0];let to=[450.0,350.0];let r=[100.0,100.0,400.0,300.0];assert_eq!(flight(from,to,Duration::ZERO),from);for i in 0..180{assert!(inside(flight(from,to,Duration::from_millis(i)),r));}assert_eq!(flight(from,to,Duration::from_millis(180)),to);}
#[test]fn client_proof_domain_known_vector(){assert_eq!(proof(&"a".repeat(64),"fixture"),"953384e38922e0ef70f21926a1abc43ecaebb0c14816e2c05c4edd2514d3dcc5");}}

#[cfg(all(test,target_os="linux"))]
mod native_lifecycle_fixture{
 use super::*;
 use std::sync::Mutex;
 use gtk::{glib,prelude::*};
 use serde_json::json;
 use crate::ghost_x11_input::{fixture_snapshot,fixture_paint,FixtureSnapshot};

 fn send(socket:&UdpSocket,token:&str,body:serde_json::Value)->bool{
  let body=body.to_string();
  serde_json::to_vec(&json!({"body":body,"proof":proof(token,&body)})).ok().is_some_and(|p|socket.send(&p).is_ok())
 }
 fn exit(app:&AppHandle,code:i32){let app=app.clone();thread::spawn(move||app.exit(code));}
 fn python_root_pixels(x:i16,y:i16)->Option<(usize,usize,bool)>{
  use std::process::{Command,Stdio};
  let code="import importlib.util,json,sys;spec=importlib.util.spec_from_file_location('fixture',sys.argv[1]);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);rect=(int(sys.argv[2]),int(sys.argv[3]),48,48);wids=m.painted_windows();assert len(wids)==1;raw,at=m.wait_native_paint(wids[0],rect);pixels=[raw[i:i+3] for i in range(0,len(raw),3)];neutral=lambda p:all(abs(v-240)<=2 for v in p);print(json.dumps([m.matching_pixels(raw),sum(neutral(p) for p in pixels),all(neutral(pixels[i]) for i in (0,47,2256,2303))]))";
  let result=Command::new("python3").args(["-c",code]).arg(std::env::var_os("FREEFALL_NATIVE_PAINT_PY")?).arg(x.to_string()).arg(y.to_string()).env("PYTHONDONTWRITEBYTECODE","1").stderr(Stdio::null()).output().ok()?;
  if !result.status.success(){return None;}
  let output=std::str::from_utf8(&result.stdout).ok()?;serde_json::from_str::<(usize,usize,bool)>(output.lines().last()?).ok()
 }
 fn fixture_focus(xid:u64)->bool{
  let Ok(output)=std::process::Command::new("xdotool").args(["getwindowfocus","-f"]).output()else{return false;};
  output.status.success()&&String::from_utf8_lossy(&output.stdout).trim().parse::<u64>().ok()==Some(xid)
 }
 fn establish_fixture_focus(target:&gtk::Window)->Option<u64>{
  use std::process::Command;
  let native=target.window()?;native.raise();native.display().sync();
  let xid=native.downcast::<gdkx11::X11Window>().ok()?.xid() as u64;
  if xid==0{return None;}
  let id=xid.to_string();
  let owner=Command::new("xdotool").args(["getwindowpid",&id]).output().ok()?;
  if !owner.status.success()||String::from_utf8_lossy(&owner.stdout).trim().parse::<u32>().ok()!=Some(std::process::id()){return None;}
  if !Command::new("xdotool").args(["windowfocus",&id]).status().ok()?.success()||!fixture_focus(xid){return None;}
  eprintln!("synthetic exact independent target focus established: owned_native_xid={xid}");
  Some(xid)
 }
 fn verify_native_clear_boundary(x:i16,y:i16,expected_focus:u64,ready:Arc<AtomicBool>)->bool{
  use std::{io::{BufRead,BufReader},process::{Command,Stdio}};
  let code=r#"import importlib.util,sys,threading
spec=importlib.util.spec_from_file_location('fixture',sys.argv[1])
m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
rect=(int(sys.argv[2]),int(sys.argv[3]),48,48)
expected_focus=sys.argv[4]
original_proc=m.proc
def raw_focus_proc(*args,**kwargs):
    if args==('xdotool','getwindowfocus'):args=('xdotool','getwindowfocus','-f')
    return original_proc(*args,**kwargs)
m.proc=raw_focus_proc
assert m.proc('xdotool','getwindowfocus')==expected_focus, 'Independent exact native target focus not established'
wids=m.painted_windows();assert len(wids)==1 and m.geometry(wids[0])==rect
quiet=threading.Event();cancelled=threading.Event();started=False
original=m.input_shape_empty
def observed(wid):
    global started
    ok=original(wid)
    if ok and not started:
        started=True
        threading.Timer(.6,quiet.set).start()
        print('READY',flush=True)
    return ok
m.input_shape_empty=observed
m.wait_owned_clear(wids[0],rect,m.pointer(),expected_focus,quiet,cancelled)
assert started and quiet.is_set()
print('PASS focused actual native hide and input/focus/pointer through simulated owned quiet; no original engine claim',flush=True)
"#;
  let Some(path)=std::env::var_os("FREEFALL_NATIVE_PAINT_PY")else{return false;};
  let Ok(mut child)=Command::new("python3").args(["-c",code]).arg(path).arg(x.to_string()).arg(y.to_string()).arg(expected_focus.to_string()).env("PYTHONDONTWRITEBYTECODE","1").stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn()else{return false;};
  let Some(stdout)=child.stdout.take()else{return false;};
  for line in BufReader::new(stdout).lines(){let Ok(line)=line else{return false;};if line=="READY"{ready.store(true,Ordering::Release);}else{eprintln!("focused simulated owned-quiet test: {line}");}}
  child.wait().is_ok_and(|status|status.success())&&ready.load(Ordering::Acquire)
 }
 fn image_magick_pixels(x:i16,y:i16)->Option<usize>{
  use std::process::{Command,Stdio};
  let file=std::env::temp_dir().join("freefall-native-paint-synthetic.png");
  let result=(||{
   if !Command::new("import").args(["-window","root"]).arg(&file).stderr(Stdio::null()).status().ok()?.success(){return None;}
   let output=Command::new("convert").arg(&file).args(["-crop",&format!("48x48+{x}+{y}"),"+repage","-depth","8","rgb:-"]).stderr(Stdio::null()).output().ok()?;
   if !output.status.success()||output.stdout.len()!=48*48*3{return None;}
   Some(output.stdout.chunks_exact(3).filter(|rgb|[[133u8,173,205],[181,213,234]].iter().any(|c|c.iter().zip(*rgb).all(|(a,b)|a.abs_diff(*b)<=8))).count())
  })();
  let _=std::fs::remove_file(file);result
 }

 #[test]
 #[ignore="requires explicit isolated native Xvfb WebView lifecycle fixture"]
 fn actual_authenticated_hidden_webview_geometry(){
  assert_eq!(std::env::var("FREEFALL_ISOLATED_GHOST_NATIVE_TEST").as_deref(),Ok("1"));
  assert_eq!(std::env::var("FREEFALL_REQUIRE_COMPOSITOR").as_deref(),Ok("1"));
  assert_ne!(unsafe{libc::geteuid()},0);
  assert!(std::env::var("DISPLAY").is_ok_and(|v|v.starts_with(':')));
  assert!(std::env::var_os("WAYLAND_DISPLAY").is_none());
  assert_eq!(std::env::var("XDG_SESSION_TYPE").as_deref(),Ok("x11"));
  let net=std::fs::read_to_string("/proc/net/dev").unwrap();
  assert!(net.lines().skip(2).filter_map(|line|line.split_once(':')).all(|(name,_)|name.trim()=="lo"));
  let loaded=Arc::new(AtomicBool::new(false));
  let loaded_event=loaded.clone();
  let passed=Arc::new(AtomicBool::new(false));
  let passed_setup=passed.clone();
  let outcome=Arc::new(Mutex::new(String::from("setup not completed")));
  let outcome_setup=outcome.clone();
  let app=tauri::Builder::default().any_thread()
   .on_page_load(move|webview,payload|{if webview.label()==LABEL&&matches!(payload.event(),tauri::webview::PageLoadEvent::Finished){loaded_event.store(true,Ordering::Release);}})
   .setup(move|app|{
    initialize(app);
    let handle=app.handle().clone();
    let Some(w)=handle.get_webview_window(LABEL)else{*outcome_setup.lock().unwrap()="no native ghost window".into();exit(&handle,1);return Ok(());};
    let Some(before)=fixture_snapshot(&w)else{*outcome_setup.lock().unwrap()="no independent initial X11 snapshot".into();exit(&handle,1);return Ok(());};
    eprintln!("synthetic initial native geometry: {before:?}");
    if before.mapped||!before.empty_input||!before.empty_bounding||!READY.load(Ordering::Acquire){*outcome_setup.lock().unwrap()="initial hidden/empty-input readiness failed".into();exit(&handle,1);return Ok(());}
    let target_window=gtk::Window::new(gtk::WindowType::Toplevel);
    target_window.set_title("Synthetic native paint target");
    target_window.set_decorated(false);
    target_window.set_accept_focus(true);target_window.set_focus_on_map(true);
    target_window.set_default_size(650,430);
    let background=gtk::DrawingArea::new();
    background.connect_draw(|_,cr|{cr.set_source_rgb(0.94,0.94,0.94);let _=cr.paint();glib::Propagation::Stop});
    target_window.add(&background);target_window.show_all();target_window.move_(200,120);
    let Some(target_xid)=establish_fixture_focus(&target_window)else{*outcome_setup.lock().unwrap()="independent owned target focus setup failed".into();exit(&handle,1);return Ok(());};
    let state=crate::runner::ghost_fixture_state(123);
    let Some((guard,env))=GhostRun::start(&handle,&state,123,true)else{*outcome_setup.lock().unwrap()="authenticated observer did not start".into();exit(&handle,1);return Ok(());};
    let token=env[1].1.clone();
    let socket=UdpSocket::bind("127.0.0.1:0").unwrap();
    socket.connect(format!("127.0.0.1:{}",env[0].1)).unwrap();

    fn pose_body(sequence:u64,command:u64,point:[f64;2])->serde_json::Value{json!({"sequence":sequence,"command":command,"phase":"applied","display":1,"point":point,"bounds":[0.0,0.0,1280.0,1024.0],"scope":[200.0,120.0,650.0,430.0],"animate":true})}
    let start=Instant::now();let mut loaded_at=None;
    let mut stage=0u8;let mut sent_at=Instant::now();let mut transition_at=Instant::now();
    let mut paint_seen=None::<Instant>;let mut stationary_checks=0u32;
    let mut last=None::<FixtureSnapshot>;let mut last_eval=Instant::now()-Duration::from_secs(1);
    let dom_ready=Arc::new(AtomicBool::new(false));let mut guard=Some(guard);
    let mut last_paint:Option<(usize,Option<usize>,bool,Option<u32>,bool,usize,bool)>=None;
    let mut maximum_root=0usize;let mut maximum_own=0usize;
    let mut intermediate_mapped=0u32;let mut intermediate_visible=0u32;let mut intermediate_painted=0u32;
    let mut image_magick=None::<std::sync::mpsc::Receiver<(Option<usize>,Option<(usize,usize,bool)>)>>;
    let mut image_magick_count=None::<usize>;let mut python_count=None::<(usize,usize,bool)>;
    let mut terminal_probe=None::<std::sync::mpsc::Receiver<bool>>;let terminal_ready=Arc::new(AtomicBool::new(false));let mut clear_seen=false;
    glib::timeout_add_local(Duration::from_millis(25),move||{
     let now=Instant::now();let mut fail=None;
     if let Some(snapshot)=fixture_snapshot(&w){
      if last!=Some(snapshot){eprintln!("synthetic independent native geometry: {snapshot:?}; tao position={:?}; tao size={:?}",w.outer_position().ok(),w.inner_size().ok());last=Some(snapshot);}
      if snapshot.pointer!=before.pointer||!snapshot.empty_input||w.is_focused().unwrap_or(true)||!fixture_focus(target_xid){fail=Some("pointer/input/focus invariant failed");}
      let target=if stage==2||stage==3{(596,476,48,48)}else{(496,396,48,48)};
      let stationary=paint_seen.is_some()&&(matches!(stage,1|2|4|6)||(stage==5&&now.duration_since(sent_at)<Duration::from_millis(1000)));
      if stage==2&&paint_seen.is_none()&&snapshot.mapped&&snapshot.rect!=target{
       let (x,y,width,height)=snapshot.rect;
       let on_path=width==48&&height==48&&(496..=596).contains(&x)&&(396..=476).contains(&y)&&((x-496)*80-(y-396)*100).abs()<=180;
       if snapshot.rect!=(496,396,48,48)&&on_path{
        intermediate_mapped+=1;
        if !snapshot.empty_bounding{
         intermediate_visible+=1;
         let count=fixture_paint(&w,&target_window,x,y).map_or(0,|p|p.root.matches);
         if count>=20{intermediate_painted+=1;}
         eprintln!("synthetic animated visible intermediate rect={:?} elapsed_ms={} palette_pixels={count}",snapshot.rect,now.duration_since(sent_at).as_millis());
        }
       }else if !on_path&&!snapshot.empty_bounding{fail=Some("animated native pose exposed geometry outside authenticated path");}
      }else if snapshot.mapped&&snapshot.rect!=target&&!snapshot.empty_bounding{fail=Some("native pending map exposed paint at wrong geometry");}
      if stationary&&(!snapshot.mapped||snapshot.empty_bounding||snapshot.rect!=target){fail=Some("stationary authenticated pose re-masked or moved after actual paint");}
      if fail.is_none(){
       match stage{
        0=>{
         if snapshot.mapped{fail=Some("ghost mapped before authenticated fixture pose");}
         else if loaded.load(Ordering::Acquire){
          let at=*loaded_at.get_or_insert(now);
          if now.duration_since(at)>Duration::from_millis(300){
           let baseline=fixture_paint(&w,&target_window,496,396);
           if baseline.as_ref().is_none_or(|p|p.root.matches>=20||!p.compositor||p.root.neutral<2000){fail=Some("synthetic target baseline is not independently neutral");}
           else if !MOTION.load(Ordering::Acquire){fail=Some("actual ghost WebView did not enable motion");}
           else if send(&socket,&token,pose_body(1,1,[504.0,404.0])){sent_at=now;stage=1;eprintln!("synthetic authenticated first stationary pose sent");}
           else{fail=Some("authenticated packet send failed");}
          }
         }else if now.duration_since(start)>Duration::from_secs(15){fail=Some("hidden WebView never finished loading");}
        },
        1|2|4|6=>{
         if snapshot.mapped&&snapshot.rect==target&&!snapshot.empty_bounding{
          let paint=fixture_paint(&w,&target_window,snapshot.rect.0,snapshot.rect.1);
          let mut pixels_ready=false;
          if let Some(paint)=paint{
           maximum_root=maximum_root.max(paint.root.matches);maximum_own=maximum_own.max(paint.own.as_ref().map_or(0,|p|p.matches));
           let signature=(paint.root.matches,paint.own.as_ref().map(|p|p.matches),paint.above_target,paint.opacity,dom_ready.load(Ordering::Acquire),paint.root.neutral,paint.compositor);
           if last_paint!=Some(signature){
            eprintln!("synthetic independent paint: stage={stage} elapsed_ms={} dom={} root={:?}/{} own={:?} above_target={} compositor={} opacity={:?} gtk_opacity={} neutral={} corners={:?}",now.saturating_duration_since(sent_at).as_millis(),dom_ready.load(Ordering::Acquire),paint.root.leading,paint.root.matches,paint.own.as_ref().map(|p|(&p.leading,p.matches)),paint.above_target,paint.compositor,paint.opacity,paint.gtk_opacity,paint.root.neutral,paint.root.corners);last_paint=Some(signature);
           }
           pixels_ready=paint.root.matches>=20&&paint.above_target&&paint.compositor&&paint.root.neutral>=1000&&paint.root.corners.iter().all(|rgb|rgb.iter().all(|v|v.abs_diff(240)<=2));
           if pixels_ready{paint_seen.get_or_insert(now);stationary_checks+=1;}else if stationary{fail=Some("stationary authenticated pose lost real painted pixels");}
           if pixels_ready&&dom_ready.load(Ordering::Acquire)&&stage==1&&image_magick.is_none(){
            let (tx,rx)=std::sync::mpsc::channel();image_magick=Some(rx);
            let (x,y)=(snapshot.rect.0,snapshot.rect.1);thread::spawn(move||{let py=thread::spawn(move||python_root_pixels(x,y));let mag=image_magick_pixels(x,y);let _=tx.send((mag,py.join().ok().flatten()));});
           }
           if let Some(rx)=image_magick.as_ref(){if let Ok((result,python))=rx.try_recv(){image_magick_count=result;python_count=python;eprintln!("synthetic original ImageMagick root crop matches={result:?}; actual Python XGetImage bounded positive=(matches,neutral,transparent_corners)={python:?}");}}
           if stage==1{pixels_ready&=image_magick_count.is_some_and(|n|n>=20)&&python_count.is_some_and(|(m,n,c)|m>=20&&n>=1000&&c);}
          }else if stationary{fail=Some("stationary authenticated pose could not be independently sampled");}
          if fail.is_none()&&dom_ready.load(Ordering::Acquire)&&pixels_ready&&paint_seen.is_some_and(|at|now.duration_since(at)>=Duration::from_millis(100))&&stationary_checks>=3{
           eprintln!("PASS synthetic stationary exact composited native pose: stage={stage} consecutive_painted_samples={stationary_checks} elapsed_after_first_paint_ms={}",paint_seen.map_or(0,|at|now.duration_since(at).as_millis()));
           match stage{
            1=>{if send(&socket,&token,pose_body(2,2,[604.0,484.0])){stage=2;sent_at=now;paint_seen=None;stationary_checks=0;last_paint=None;dom_ready.store(false,Ordering::Release);}else{fail=Some("second authenticated pose send failed");}},
            2=>{if intermediate_mapped==0{fail=Some("animated native test did not observe intermediate geometry");}
              else if terminal_probe.is_none(){
               eprintln!("PASS synthetic animated final native pose: intermediate_mapped={intermediate_mapped} intermediate_visible={intermediate_visible} intermediate_painted={intermediate_painted} final={target:?} elapsed_ms={}",now.duration_since(sent_at).as_millis());
               let (tx,rx)=std::sync::mpsc::channel();terminal_probe=Some(rx);
               let (x,y)=(snapshot.rect.0,snapshot.rect.1);let ready=terminal_ready.clone();
               thread::spawn(move||{let _=tx.send(verify_native_clear_boundary(x,y,target_xid,ready));});
              }else if terminal_ready.load(Ordering::Acquire){if send(&socket,&token,json!({"sequence":3,"command":2,"phase":"clear"})){stage=3;transition_at=now;}else{fail=Some("clear packet send failed");}}
              else if terminal_probe.as_ref().is_some_and(|rx|rx.try_recv().is_ok()){fail=Some("independent terminal probe stopped before clear");}},
            4=>{stage=5;eprintln!("synthetic expiry pose continuously observed; no clear sent");},
            6=>{crate::runner::ghost_fixture_revoke(&state);stage=7;transition_at=now;eprintln!("synthetic consent/run revoked; observe strict mask");},
            _=>{}
           }
          }else if now.duration_since(last_eval)>Duration::from_millis(100){
           last_eval=now;let flag=dom_ready.clone();
           let _=w.eval_with_callback("Boolean(document.documentElement.dataset.phase === 'applied' && getComputedStyle(document.querySelector('svg')).visibility === 'visible')",move|value|{if value.trim()=="true"{flag.store(true,Ordering::Release);}});
           let _=w.eval_with_callback("JSON.stringify({phase:document.documentElement.dataset.phase,fill:getComputedStyle(document.querySelector('.ghost-shape')).fill,visibility:getComputedStyle(document.querySelector('svg')).visibility,viewport:[innerWidth,innerHeight],documentVisible:document.visibilityState})",|value|{if value.len()<512{eprintln!("synthetic frozen DOM paint metadata: {value}");}});
          }
         }
         if matches!(stage,1|2|4|6)&&now.duration_since(sent_at)>Duration::from_secs(2){fail=Some("authenticated pose never reached continuously painted exact geometry");}
        },
        3=>{
         if !snapshot.mapped&&snapshot.empty_bounding{
          if !clear_seen{eprintln!("PASS synthetic explicit clear unmapped and masked within {}ms",now.duration_since(transition_at).as_millis());clear_seen=true;}
          if let Some(rx)=terminal_probe.as_ref(){if let Ok(result)=rx.try_recv(){
           if !result{fail=Some("independent Python actual native terminal boundary failed");}
           else if send(&socket,&token,pose_body(4,3,[504.0,404.0])){stage=4;sent_at=now;paint_seen=None;stationary_checks=0;last_paint=None;dom_ready.store(false,Ordering::Release);}else{fail=Some("expiry pose packet send failed");}
          }}
          if now.duration_since(transition_at)>Duration::from_secs(2){fail=Some("independent terminal boundary did not finish");}
         }else if clear_seen{fail=Some("native ghost remapped before simulated owned quiet");}
         else if now.duration_since(transition_at)>Duration::from_millis(250){fail=Some("explicit clear did not promptly unmap native window");}
        },
        5=>{
         if stationary{
          let still=fixture_paint(&w,&target_window,snapshot.rect.0,snapshot.rect.1).is_some_and(|paint|paint.root.matches>=20&&paint.above_target&&paint.compositor&&paint.root.neutral>=1000&&paint.root.corners.iter().all(|rgb|rgb.iter().all(|v|v.abs_diff(240)<=2)));
          if !still{fail=Some("stationary expiry pose lost actual painted pixels early");}else{stationary_checks+=1;}
         }
         if !snapshot.mapped&&snapshot.empty_bounding{
          let elapsed=now.duration_since(sent_at);
          if elapsed<Duration::from_millis(1000)||elapsed>Duration::from_millis(1300){fail=Some("native original expiry not within verified lifetime");}
          else{
           eprintln!("PASS synthetic original expiry masked and unmapped at {}ms with {} painted stationary samples",elapsed.as_millis(),stationary_checks);
           if send(&socket,&token,pose_body(5,4,[504.0,404.0])){stage=6;sent_at=now;paint_seen=None;stationary_checks=0;last_paint=None;dom_ready.store(false,Ordering::Release);}else{fail=Some("revocation pose packet send failed");}
          }
         }else if now.duration_since(sent_at)>Duration::from_millis(1300){fail=Some("native original expiry did not promptly unmap");}
        },
        7=>{
         if !snapshot.mapped&&snapshot.empty_bounding{
          eprintln!("PASS synthetic revoked run hidden within {}ms",now.duration_since(transition_at).as_millis());
          if send(&socket,&token,pose_body(6,5,[604.0,484.0])){stage=8;transition_at=now;}else{fail=Some("revoked test packet send failed");}
         }else if now.duration_since(transition_at)>Duration::from_millis(250){fail=Some("revoked consent/run did not promptly unmap");}
        },
        8=>{
         if snapshot.mapped||!snapshot.empty_bounding{fail=Some("authenticated packet painted after run revocation");}
         else if now.duration_since(transition_at)>=Duration::from_millis(200){
          eprintln!("PASS synthetic valid packet after revoke cannot restore ghost");*outcome_setup.lock().unwrap()="stationary composited pixels, new pose, clear, original expiry and revoke passed".into();passed_setup.store(true,Ordering::Release);guard.take();exit(&handle,0);return glib::ControlFlow::Break;
         }
        },
        _=>fail=Some("invalid fixture state")
       }
      }
     }else if now.duration_since(start)>Duration::from_secs(15){fail=Some("native snapshot unavailable");}
     if let Some(reason)=fail{*outcome_setup.lock().unwrap()=reason.into();eprintln!("synthetic focused failure: {reason}; stage={stage}; authenticated receipts={}; native render stage={}; maximum_root_pixels={maximum_root}; maximum_own_pixels={maximum_own}",FIXTURE_RECEIPTS.load(Ordering::Acquire),FIXTURE_RENDER_STAGE.load(Ordering::Acquire));guard.take();exit(&handle,1);return glib::ControlFlow::Break;}
     glib::ControlFlow::Continue
    });
    Ok(())
   })
   .build(tauri::generate_context!()).expect("native isolated Tauri lifecycle fixture builds");
  let code=app.run_return(|_,_|{});
  assert!(passed.load(Ordering::Acquire)&&code==0,"{}",outcome.lock().unwrap());
 }
}
