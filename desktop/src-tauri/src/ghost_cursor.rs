use std::{net::{Ipv4Addr,SocketAddrV4,UdpSocket},sync::{Arc,atomic::{AtomicBool,AtomicU64,Ordering}},thread,time::{Duration,Instant}};
use rand::RngCore;
use serde::Deserialize;
use sha2::{Digest,Sha256};
use tauri::{AppHandle,Emitter,Listener,Manager,PhysicalPosition,PhysicalSize,Position,Size,WebviewUrl,WebviewWindowBuilder};
const LABEL:&str="ghost-cursor";
const SIDE:f64=48.0;
const HOTSPOT:f64=8.0;
const MAX_DATAGRAM:usize=1024;
const FRAME:Duration=Duration::from_millis(25);
static READY:AtomicBool=AtomicBool::new(false);
static MOTION:AtomicBool=AtomicBool::new(false);
static ACTIVE:AtomicU64=AtomicU64::new(0);
static VISUAL:AtomicU64=AtomicU64::new(0);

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


#[cfg(windows)]
fn visibility(w:&tauri::WebviewWindow,show:bool)->bool{
 use windows_sys::Win32::UI::WindowsAndMessaging::{GetAncestor,GetForegroundWindow,GetWindowLongW,GetWindowThreadProcessId,IsWindow,IsWindowVisible,SetWindowPos,GA_ROOT,GWL_EXSTYLE,HWND_TOPMOST,SWP_NOACTIVATE,SWP_NOMOVE,SWP_NOSIZE,SWP_NOZORDER,SWP_SHOWWINDOW,SWP_HIDEWINDOW,WS_EX_NOACTIVATE,WS_EX_TRANSPARENT};
 if w.label()!=LABEL{return false;}
 let Ok(raw)=w.hwnd()else{return false};let hwnd=raw.0 as windows_sys::Win32::Foundation::HWND;
 unsafe{
  let mut owner=0;
  if hwnd.is_null()||IsWindow(hwnd)==0||GetWindowThreadProcessId(hwnd,&mut owner)==0||owner!=std::process::id()||GetAncestor(hwnd,GA_ROOT)!=hwnd{return false;}
  if show{let style=GetWindowLongW(hwnd,GWL_EXSTYLE) as u32;let required=WS_EX_NOACTIVATE|WS_EX_TRANSPARENT;if style&required!=required||GetForegroundWindow()==hwnd{return false;}}
  if (IsWindowVisible(hwnd)!=0)==show{return true;}
  let flags=SWP_NOACTIVATE|SWP_NOMOVE|SWP_NOSIZE|if show{SWP_SHOWWINDOW}else{SWP_HIDEWINDOW|SWP_NOZORDER};
  SetWindowPos(hwnd,HWND_TOPMOST,0,0,0,0,flags)!=0&&(IsWindowVisible(hwnd)!=0)==show&&(!show||GetForegroundWindow()!=hwnd)
 }
}
#[cfg(not(windows))]
fn visibility(w:&tauri::WebviewWindow,show:bool)->bool{if show{w.show().is_ok()}else{w.hide().is_ok()}}
fn hide_window(w:&tauri::WebviewWindow){if w.label()!=LABEL{return;}if !visibility(w,false){#[cfg(windows)]{READY.store(false,Ordering::Release);let _=w.destroy();}}}

pub(crate) fn initialize(app:&tauri::App){if !platform_supported(){return;}let Ok(w)=WebviewWindowBuilder::new(app,LABEL,WebviewUrl::App("ghost-cursor.html".into())).title("Freefall virtual cursor").inner_size(SIDE,SIDE).visible(false).decorations(false).transparent(true).shadow(false).resizable(false).always_on_top(true).skip_taskbar(true).focused(false).focusable(false).build() else{return};if w.set_ignore_cursor_events(true).is_err()||w.set_focusable(false).is_err(){hide_window(&w);return;}READY.store(true,Ordering::Release);app.listen("freefall:ghost-motion",|event|{if let Ok(v)=serde_json::from_str::<bool>(event.payload()){MOTION.store(v,Ordering::Release);}});}

pub(crate) struct GhostRun{app:AppHandle,id:u64,alive:Arc<AtomicBool>}
impl GhostRun{
 pub(crate) fn start(app:&AppHandle,state:&crate::runner::RunnerState,id:u64,private:bool)->Option<(Self,[(String,String);2])>{if !private||!READY.load(Ordering::Acquire)||!platform_supported(){return None;}let s=UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST,0)).ok()?;let port=s.local_addr().ok()?.port();s.set_read_timeout(Some(FRAME)).ok()?;let mut random=[0u8;32];rand::rngs::OsRng.try_fill_bytes(&mut random).ok()?;let token:String=random.iter().map(|b|format!("{b:02x}")).collect();let env=[("FREEFALL_GHOST_PORT".into(),port.to_string()),("FREEFALL_GHOST_TOKEN".into(),token.clone())];let alive=Arc::new(AtomicBool::new(true));let a=app.clone();let r=state.clone();let live=alive.clone();ACTIVE.store(id,Ordering::Release);hide(app,id);if thread::Builder::new().name("freefall-visual-cursor".into()).spawn(move||receive(s,token,a,r,id,live)).is_err(){let _=ACTIVE.compare_exchange(id,0,Ordering::AcqRel,Ordering::Acquire);return None;}Some((Self{app:app.clone(),id,alive},env))}
}
impl Drop for GhostRun{fn drop(&mut self){self.alive.store(false,Ordering::Release);if ACTIVE.compare_exchange(self.id,0,Ordering::AcqRel,Ordering::Acquire).is_ok(){hide(&self.app,0);}}}

fn hide(app:&AppHandle,id:u64){let serial=VISUAL.fetch_add(1,Ordering::AcqRel)+1;let a=app.clone();let _=app.run_on_main_thread(move||{if ACTIVE.load(Ordering::Acquire)==id&&VISUAL.load(Ordering::Acquire)==serial{if let Some(w)=a.get_webview_window(LABEL){let _=w.emit("freefall:ghost-phase","hidden");hide_window(&w);}}});}
fn render(app:&AppHandle,state:&crate::runner::RunnerState,id:u64,phase:Phase,geometry:Geometry,position:[f64;2]){let serial=VISUAL.fetch_add(1,Ordering::AcqRel)+1;let a=app.clone();let r=state.clone();let _=app.run_on_main_thread(move||{
 if ACTIVE.load(Ordering::Acquire)!=id||VISUAL.load(Ordering::Acquire)!=serial{return;}
 let Some(w)=a.get_webview_window(LABEL)else{return};let fail=||{let _=w.emit("freefall:ghost-phase","hidden");hide_window(&w);};
 if !crate::runner::ghost_permitted(&r,id)||!inside(position,geometry.scope){fail();return;}
 let Ok(monitors)=w.available_monitors()else{fail();return};let mut matches=monitors.into_iter().filter(|m|{let p=m.position();let s=m.size();geometry.bounds==[p.x as f64,p.y as f64,s.width as f64,s.height as f64]});let Some(m)=matches.next()else{fail();return};if matches.next().is_some(){fail();return;}
 let scale=m.scale_factor();if !scale.is_finite()||!(0.5..=4.0).contains(&scale){fail();return;}
 let x=(position[0]-HOTSPOT*scale).round() as i32;let y=(position[1]-HOTSPOT*scale).round() as i32;let n=(SIDE*scale).round() as u32;
 if w.set_ignore_cursor_events(true).is_err()||w.set_focusable(false).is_err(){fail();return;}
 if w.inner_size().ok().is_none_or(|s|s.width!=n||s.height!=n)&&w.set_size(Size::Physical(PhysicalSize::new(n,n))).is_err(){fail();return;}
 if w.outer_position().ok().is_none_or(|p|p.x!=x||p.y!=y)&&w.set_position(Position::Physical(PhysicalPosition::new(x,y))).is_err(){fail();return;}
 let Ok(p)=w.outer_position()else{fail();return};let Ok(size)=w.inner_size()else{fail();return};if (i64::from(p.x)-i64::from(x)).abs()>1||(i64::from(p.y)-i64::from(y)).abs()>1||size.width.abs_diff(n)>1||size.height.abs_diff(n)>1||w.is_focused().unwrap_or(true){fail();return;}
 if w.emit("freefall:ghost-phase",phase.label()).is_err()||(!w.is_visible().unwrap_or(false)&&!visibility(&w,true)){fail();}
 });}
struct Pose{geometry:Geometry,position:[f64;2],from:[f64;2],phase:Phase,command:u64,start:Instant,expires:Instant}
fn flight(from:[f64;2],to:[f64;2],elapsed:Duration)->[f64;2]{let t=(elapsed.as_secs_f64()/0.18).clamp(0.0,1.0);let q=1.0-(1.0-t).powi(3);[from[0]+(to[0]-from[0])*q,from[1]+(to[1]-from[1])*q]}
fn receive(socket:UdpSocket,token:String,app:AppHandle,state:crate::runner::RunnerState,id:u64,alive:Arc<AtomicBool>){let mut raw=[0u8;MAX_DATAGRAM+1];let mut last=0;let mut pose:Option<Pose>=None;let mut last_tick=Instant::now()-FRAME;while alive.load(Ordering::Acquire)&&ACTIVE.load(Ordering::Acquire)==id{
 let incoming=match socket.recv_from(&mut raw){Ok((n,peer)) if peer.ip().is_loopback()=>{let e=decode(&raw[..n],&token,last);if e.is_none(){thread::sleep(Duration::from_millis(2));}e},_=>None};let now=Instant::now();let allowed=crate::runner::ghost_permitted(&state,id);
 if let Some(e)=incoming{last=e.sequence;if allowed{match e.phase{Phase::Clear=>{if e.command==0||pose.as_ref().is_some_and(|p|p.command==e.command){pose=None;hide(&app,id);}},_=>if let Some(g)=e.geometry{let previous=pose.as_ref().filter(|p|now<p.expires&&p.geometry.display==g.display&&p.geometry.bounds==g.bounds&&p.geometry.scope==g.scope&&p.geometry.animate&&g.animate&&MOTION.load(Ordering::Acquire)).map(|p|p.position).unwrap_or(g.point);pose=Some(Pose{geometry:g,position:previous,from:previous,phase:e.phase,command:e.command,start:now,expires:now+e.phase.ttl()});}}}}
 if !allowed||pose.as_ref().is_some_and(|p|now>=p.expires){if pose.take().is_some(){hide(&app,id);}}
 if now.duration_since(last_tick)>=FRAME{last_tick=now;if let Some(p)=pose.as_mut(){p.position=if MOTION.load(Ordering::Acquire)&&p.geometry.animate{flight(p.from,p.geometry.point,now.duration_since(p.start))}else{p.geometry.point};render(&app,&state,id,p.phase,p.geometry,p.position);}}
 }
 if ACTIVE.compare_exchange(id,0,Ordering::AcqRel,Ordering::Acquire).is_ok(){hide(&app,0);}}

#[cfg(test)]
mod tests{use super::*;use serde_json::json;fn packet(b:&serde_json::Value,token:&str)->Vec<u8>{let body=b.to_string();serde_json::to_vec(&json!({"body":body,"proof":proof(token,&body)})).unwrap()}
fn valid()->serde_json::Value{json!({"sequence":4,"command":1,"phase":"applied","display":1,"point":[150.5,160.5],"bounds":[0.0,0.0,1920.0,1080.0],"scope":[100.0,100.0,400.0,300.0],"animate":true})}
#[test]fn authenticates_and_rejects_replay_unknown_out_of_scope(){let token="a".repeat(64);let b=valid();assert!(decode(&packet(&b,&token),&token,3).is_some());assert!(decode(&packet(&b,&token),&token,4).is_none());assert!(decode(&packet(&b,&token),&"b".repeat(64),0).is_none());let mut altered=b.clone();altered["point"]=json!([900.0,900.0]);assert!(decode(&packet(&altered,&token),&token,0).is_none());altered=b.clone();altered["label"]=json!("NEVER_RENDER_TEXT");assert!(decode(&packet(&altered,&token),&token,0).is_none());assert!(decode(&vec![0;1025],&token,0).is_none());assert!(decode(&packet(&json!({"sequence":5,"command":1,"phase":"clear"}),&token),&token,4).is_some());}
#[test]fn flight_stays_inside_same_attested_rectangle(){let from=[120.0,130.0];let to=[450.0,350.0];let r=[100.0,100.0,400.0,300.0];assert_eq!(flight(from,to,Duration::ZERO),from);for i in 0..180{assert!(inside(flight(from,to,Duration::from_millis(i)),r));}assert_eq!(flight(from,to,Duration::from_millis(180)),to);}
#[test]fn client_proof_domain_known_vector(){assert_eq!(proof(&"a".repeat(64),"fixture"),"953384e38922e0ef70f21926a1abc43ecaebb0c14816e2c05c4edd2514d3dcc5");}}
