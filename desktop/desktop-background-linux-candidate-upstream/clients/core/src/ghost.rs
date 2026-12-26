use std::{net::{Ipv4Addr, SocketAddrV4, UdpSocket}, time::{Duration, Instant}};
use serde::Serialize;
use serde_json::Value;
use crate::{desktop_scope::{DesktopSnapshot,DesktopTarget},owner, plan::{Mapping, PlannedEvent}, privacy::{CapturePlan,ProcessProbe}, protocol::{AxElement, Mode, WireCommand}};
const MAX_DATAGRAM:usize=1024;
const MAX_RECTS:usize=256;

#[derive(Clone,Copy,Debug,Serialize,PartialEq,Eq)]
#[serde(rename_all="lowercase")]
enum Phase{Preview,Planned,Applied,Clear}
#[derive(Serialize)]
struct Body{sequence:u64,command:u64,phase:Phase,#[serde(skip_serializing_if="Option::is_none")]display:Option<u32>,#[serde(skip_serializing_if="Option::is_none")]point:Option<[f64;2]>,#[serde(skip_serializing_if="Option::is_none")]bounds:Option<[f64;4]>,#[serde(skip_serializing_if="Option::is_none")]scope:Option<[f64;4]>,#[serde(skip_serializing_if="Option::is_none")]animate:Option<bool>}
#[derive(Serialize)]
struct Packet<'a>{body:&'a str,proof:String}
struct Captured{seq:u32,display:u32,bounds:[f64;4],mapping:Mapping,keep:Option<Vec<[f64;4]>>,hide:Vec<[f64;4]>,at:Instant}

fn rect(r:[f64;4])->bool{r.iter().all(|n|n.is_finite()&&n.abs()<=131072.0)&&r[2]>0.0&&r[3]>0.0&&r[0]+r[2]<=131072.0&&r[1]+r[3]<=131072.0}
fn inside(p:[f64;2],r:[f64;4])->bool{p[0]>=r[0]&&p[1]>=r[1]&&p[0]<r[0]+r[2]&&p[1]<r[1]+r[3]}
fn overlap(a:[f64;4],b:[f64;4])->bool{a[0]<b[0]+b[2]&&b[0]<a[0]+a[2]&&a[1]<b[1]+b[3]&&b[1]<a[1]+a[3]}
fn intersection(a:[f64;4],b:[f64;4])->Option<[f64;4]>{let x=a[0].max(b[0]);let y=a[1].max(b[1]);let w=(a[0]+a[2]).min(b[0]+b[2])-x;let h=(a[1]+a[3]).min(b[1]+b[3])-y;let r=[x,y,w,h];rect(r).then_some(r)}
fn command(id:&str)->Option<u64>{let raw=id.strip_prefix("c_")?;if raw.len()!=12||!raw.bytes().all(|b|b.is_ascii_digit()){return None;}raw.parse().ok().filter(|n|*n>0)}
fn pixel(value:f64)->Option<i64>{(value.is_finite()&&value>=0.0&&value<=32768.0&&value.fract()==0.0).then_some(value as i64)}
fn global_platform(platform:Option<&str>)->bool{match platform{Some("windows")=>true,Some("linux")=>{
 let wayland=std::env::var_os("WAYLAND_DISPLAY").is_some_and(|x|!x.is_empty())||std::env::var("XDG_SESSION_TYPE").is_ok_and(|s|s.eq_ignore_ascii_case("wayland"));
 !wayland&&std::env::var_os("DISPLAY").is_some_and(|x|!x.is_empty())},_=>false}}
impl Captured{
 fn valid_point(&self,p:[f64;2])->bool{p.iter().all(|n|n.is_finite())&&inside(p,self.bounds)&&inside(p,self.mapping.region)&&self.keep.as_ref().is_none_or(|rs|rs.iter().any(|r|inside(p,*r)))&&!self.hide.iter().any(|r|inside(p,*r))}
 fn scope_for(&self,p:[f64;2])->Option<([f64;4],bool)>{let scope=self.keep.as_ref()?.iter().filter_map(|r|intersection(*r,self.bounds)).filter_map(|r|intersection(r,self.mapping.region)).find(|r|inside(p,*r))?;Some((scope,!self.hide.iter().any(|r|overlap(*r,scope))))}
 fn fresh(&self)->bool{self.at.elapsed()<=Duration::from_secs(2)}
 fn pixel(&self,x:f64,y:f64)->Option<[f64;2]>{let (x,y)=self.mapping.to_global(pixel(x)?,pixel(y)?).ok()?;let p=[x,y];self.valid_point(p).then_some(p)}
}

pub(crate) struct Observer{socket:UdpSocket,token:String,next:u64,shown:Option<u64>,capture:Option<Captured>}
impl Observer{
 pub(crate) fn from_env(platform:Option<&str>)->Option<Self>{if !global_platform(platform){return None;}let port=std::env::var("FREEFALL_GHOST_PORT").ok()?.parse::<u16>().ok().filter(|p|*p>=1024)?;let token=std::env::var("FREEFALL_GHOST_TOKEN").ok()?;Self::connect(port,token)}
 fn connect(port:u16,token:String)->Option<Self>{if token.len()!=64||!token.bytes().all(|b|b.is_ascii_digit()||matches!(b,b'a'..=b'f')){return None;}let socket=UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST,0)).ok()?;socket.connect(SocketAddrV4::new(Ipv4Addr::LOCALHOST,port)).ok()?;socket.set_nonblocking(true).ok()?;Some(Self{socket,token,next:0,shown:None,capture:None})}
 fn emit(&mut self,phase:Phase,command:u64,geometry:Option<(u32,[f64;2],[f64;4],[f64;4],bool)>)->bool{let Some(sequence)=self.next.checked_add(1)else{return false};self.next=sequence;let (display,point,bounds,scope,animate)=geometry.map_or((None,None,None,None,None),|(d,p,b,s,a)|(Some(d),Some(p),Some(b),Some(s),Some(a)));let body=Body{sequence,command,phase,display,point,bounds,scope,animate};let Ok(body)=serde_json::to_string(&body)else{return false};let proof=owner::proof(&self.token,owner::Role::App,&body);let Ok(packet)=serde_json::to_vec(&Packet{body:&body,proof})else{return false};packet.len()<=MAX_DATAGRAM&&self.socket.send(&packet).ok()==Some(packet.len())}
 fn display(&mut self,phase:Phase,id:u64,point:[f64;2]){let Some(f)=self.capture.as_ref()else{return};if !f.fresh()||!f.valid_point(point){self.clear(Some(id));return;}let Some((scope,animate))=f.scope_for(point)else{self.clear(Some(id));return};let geom=(f.display,point,f.bounds,scope,animate);self.shown=Some(id);self.emit(phase,id,Some(geom));}
 pub(crate) fn clear(&mut self,id:Option<u64>){if let Some(id)=id{if self.shown!=Some(id){return;}}if self.shown.take().is_some(){self.emit(Phase::Clear,id.unwrap_or(0),None);}}
 pub(crate) fn invalidate(&mut self){self.clear(None);self.capture=None;}
 pub(crate) fn frame(&mut self,seq:u32,display:u32,bounds:[f64;4],plan:&CapturePlan,size:[u32;2]){
  let mapping=Mapping{region:plan.region,frame:size};if display==0||!rect(bounds)||!rect(plan.region)||size.iter().any(|n|*n==0||*n>32768)||plan.keep.as_ref().is_some_and(|r|r.is_empty()||r.len()>MAX_RECTS||r.iter().any(|p|!rect(*p)))||plan.hide.len()>MAX_RECTS||plan.hide.iter().any(|p|!rect(*p)){self.invalidate();return;}
  if self.capture.as_ref().is_some_and(|c|c.display!=display||c.bounds!=bounds||c.mapping!=mapping||c.keep!=plan.keep||c.hide!=plan.hide){self.clear(None);}
  self.capture=Some(Captured{seq,display,bounds,mapping,keep:plan.keep.clone(),hide:plan.hide.clone(),at:Instant::now()});
 }
 fn exact_pixel(&self,seq:u32,display:u32,x:f64,y:f64)->Option<[f64;2]>{let f=self.capture.as_ref()?;if f.seq!=seq||f.display!=display||!f.fresh(){return None;}f.pixel(x,y)}
 pub(crate) fn envelope(&mut self,text:&str,session:Option<&str>){if text.len()>8192{return;}let Ok(env)=serde_json::from_str::<Value>(text)else{return};if session.is_none()||env.get("session").and_then(Value::as_str)!=session{return;}let Some(data)=env.get("data")else{return};let Some(id)=data.get("cmd_id").and_then(Value::as_str).and_then(command)else{return};match env.get("type").and_then(Value::as_str){Some("computer.safety.started")=>{let Some(seq)=data.get("frame_seq").and_then(Value::as_u64).and_then(|n|u32::try_from(n).ok())else{self.clear(None);return};let Some(display)=data.pointer("/target/display").and_then(Value::as_u64).and_then(|n|u32::try_from(n).ok())else{self.clear(None);return};let (Some(x),Some(y))=(data.pointer("/target/x").and_then(Value::as_f64),data.pointer("/target/y").and_then(Value::as_f64))else{self.clear(None);return};if let Some(p)=self.exact_pixel(seq,display,x,y){self.display(Phase::Preview,id,p);}else{self.clear(None);}},Some("computer.safety.finished") if data.get("withdrawn").and_then(Value::as_bool)==Some(true)||data.get("outcome").and_then(Value::as_str)==Some("block")=>self.clear(Some(id)),_=>{}}}
 pub(crate) fn planned_point(&mut self,c:&WireCommand){let (Some(id),Some(seq),Some(t))=(command(&c.cmd_id),c.frame_seq.or(c.seq),c.target)else{return};let Some(d)=t.display else{return};if let Some(p)=self.exact_pixel(seq,d,t.x,t.y){self.display(Phase::Planned,id,p);}}
 pub(crate) fn events(&mut self,c:&WireCommand,mode:Mode,mapping:Mapping,events:&[PlannedEvent]){let Some(id)=command(&c.cmd_id)else{return};let Some(f)=self.capture.as_ref()else{return};if f.mapping!=mapping||!f.fresh(){self.clear(Some(id));return;}let Some(p)=events.iter().rev().find_map(|e|if let PlannedEvent::MouseMove{x,y}=e{Some([*x,*y])}else{None})else{return};match mode{Mode::DryRun=>self.display(Phase::Planned,id,p),Mode::Background=>self.display(Phase::Applied,id,p),_=>{}}}
 pub(crate) fn element(&mut self,c:&WireCommand,mode:Mode,mapping:Mapping,current:&AxElement){let Some(id)=command(&c.cmd_id)else{return};if current.role==crate::privacy::SECURE_ROLE||current.w<=0||current.h<=0{return;}let Some(f)=self.capture.as_ref()else{return};if f.mapping!=mapping||!f.fresh(){self.clear(Some(id));return;}let (Some(x),Some(y))=(current.x.checked_add(current.w/2),current.y.checked_add(current.h/2))else{return};let Some(p)=f.pixel(x as f64,y as f64)else{return};match mode{Mode::DryRun=>self.display(Phase::Planned,id,p),Mode::Background=>self.display(Phase::Applied,id,p),_=>{}}}
 pub(crate) fn desktop_applied(&mut self,c:&WireCommand,seq:u32,display:u32,mapping:Mapping,snapshot:&DesktopSnapshot,target:DesktopTarget,point:(f64,f64),probe:&dyn ProcessProbe)->bool{
  let Some(id)=command(&c.cmd_id)else{return false};if c.frame_seq!=Some(seq)||snapshot.display!=display||snapshot.target_at_points(&[point],probe).ok()!=Some(target){return false}
  let rect=|r:crate::desktop_scope::DesktopRect|[r.x as f64,r.y as f64,r.w as f64,r.h as f64];let bounds=rect(snapshot.region);if mapping.region!=bounds{return false}
  let Some(index)=snapshot.windows.iter().position(|w|w.id==target.window_id&&w.owner==Some(target.binding)&&w.eligible&&w.rect==target.rect)else{return false};
  let hide=snapshot.windows[..index].iter().map(|w|rect(w.rect)).collect();let plan=CapturePlan{region:bounds,keep:Some(vec![rect(target.rect)]),windows:None,hide,hide_password_managers:true};
  self.frame(seq,display,bounds,&plan,mapping.frame);let Some(f)=self.capture.as_ref()else{return false};let p=[point.0,point.1];if !f.fresh()||!f.valid_point(p){return false}let Some((scope,animate))=f.scope_for(p)else{return false};
  if !self.emit(Phase::Applied,id,Some((display,p,bounds,scope,animate))){return false}self.shown=Some(id);true
 }
 pub(crate) fn desktop_clear(&mut self)->Option<u64>{self.shown=None;self.capture=None;self.emit(Phase::Clear,0,None).then_some(self.next)}
 pub(crate) fn desktop_hidden(&self,sequence:u64)->bool{
  let mut raw=[0u8;MAX_DATAGRAM+1];let Ok(n)=self.socket.recv(&mut raw)else{return false};if n>MAX_DATAGRAM{return false}let Ok(packet)=serde_json::from_slice::<Value>(&raw[..n])else{return false};let Some(obj)=packet.as_object().filter(|o|o.len()==2)else{return false};let Some(body)=obj.get("body").and_then(Value::as_str)else{return false};let Some(proof)=obj.get("proof").and_then(Value::as_str)else{return false};if {let expected=owner::proof(&self.token,owner::Role::App,body);proof.len()!=expected.len()||proof.bytes().zip(expected.bytes()).fold(0u8,|a,(x,y)|a|(x^y))!=0}{return false}let Ok(ack)=serde_json::from_str::<Value>(body)else{return false};ack.as_object().is_some_and(|o|o.len()==2&&o.get("sequence").and_then(Value::as_u64)==Some(sequence)&&o.get("hidden").and_then(Value::as_bool)==Some(true))
 }
 pub(crate) fn rejected(&mut self,c:&WireCommand){if let Some(id)=command(&c.cmd_id){self.clear(Some(id));}}
}
impl Drop for Observer{fn drop(&mut self){self.clear(None);}}

#[cfg(test)]
mod tests{
 use super::*;
 use serde_json::json;
 fn fixture()->(UdpSocket,Observer,CapturePlan){let socket=UdpSocket::bind("127.0.0.1:0").unwrap();socket.set_read_timeout(Some(Duration::from_millis(150))).unwrap();let observer=Observer::connect(socket.local_addr().unwrap().port(),"a".repeat(64)).unwrap();let plan=CapturePlan{region:[100.0,200.0,400.0,300.0],keep:Some(vec![[100.0,200.0,200.0,300.0]]),windows:Some(1),hide:vec![[120.0,220.0,20.0,20.0]],hide_password_managers:true};(socket,observer,plan)}
 fn read(socket:&UdpSocket)->Option<Value>{let mut b=[0u8;MAX_DATAGRAM];let n=socket.recv(&mut b).ok()?;let packet:Value=serde_json::from_slice(&b[..n]).unwrap();let body=packet["body"].as_str().unwrap();assert_eq!(packet["proof"].as_str().unwrap(),owner::proof(&"a".repeat(64),owner::Role::App,body));assert!(!String::from_utf8_lossy(&b[..n]).contains(&"a".repeat(64)));Some(serde_json::from_str(body).unwrap())}
 fn safety(kind:&str,id:&str,session:&str,data:Value)->String{let mut data=data;data["cmd_id"]=json!(id);json!({"type":kind,"session":session,"data":data}).to_string()}
 fn cmd()->WireCommand{serde_json::from_value(json!({"cmd_id":"c_000000000001","line":"press #1","frame_seq":7,"mode":"background"})).unwrap()}
 #[test]fn verified_current_frame_target_and_withdraw_only(){let (s,mut o,plan)=fixture();o.frame(7,1,[0.0,0.0,1920.0,1080.0],&plan,[400,300]);let p=json!({"target":{"x":100,"y":100,"display":1},"frame_seq":7});o.envelope(&safety("computer.safety.started","c_000000000001","other",p.clone()),Some("ours"));assert!(read(&s).is_none());o.envelope(&safety("computer.safety.started","c_000000000001","ours",p.clone()),Some("ours"));let b=read(&s).unwrap();assert_eq!(b["phase"],"preview");assert_eq!(b["point"],json!([200.5,300.5]));o.envelope(&safety("computer.safety.finished","c_000000000002","ours",json!({"withdrawn":true})),Some("ours"));assert!(read(&s).is_none());o.envelope(&safety("computer.safety.finished","c_000000000001","ours",json!({"withdrawn":true})),Some("ours"));assert_eq!(read(&s).unwrap()["phase"],"clear");}
 #[test]fn no_unknown_stale_hidden_or_outside_scope_geometry(){let(s,mut o,plan)=fixture();o.frame(7,1,[0.0,0.0,1920.0,1080.0],&plan,[400,300]);for (x,y,d,seq) in [(25,25,1,7),(250,100,1,7),(400,20,1,7),(100,100,2,7),(100,100,1,6)]{o.envelope(&safety("computer.safety.started","c_000000000001","ours",json!({"target":{"x":x,"y":y,"display":d},"frame_seq":seq})),Some("ours"));assert!(read(&s).is_none());}o.invalidate();assert!(o.capture.is_none());}
 #[test]fn element_result_contains_real_center_only_not_private_text(){let(s,mut o,plan)=fixture();o.frame(7,1,[0.0,0.0,1920.0,1080.0],&plan,[400,300]);let mut e=AxElement{role:"button".into(),title:Some("DO_NOT_EXPORT".into()),x:80,y:90,w:40,h:20,..Default::default()};let m=Mapping{region:plan.region,frame:[400,300]};o.element(&cmd(),Mode::DryRun,m,&e);let b=read(&s).unwrap();assert_eq!(b["phase"],"planned");assert!(!b.to_string().contains("DO_NOT_EXPORT"));o.element(&cmd(),Mode::Background,m,&e);assert_eq!(read(&s).unwrap()["phase"],"applied");e.role=crate::privacy::SECURE_ROLE.into();o.element(&cmd(),Mode::Background,m,&e);assert!(read(&s).is_none());o.rejected(&cmd());assert_eq!(read(&s).unwrap()["phase"],"clear");}
 #[test]fn desktop_applied_requires_exact_owner_frame_and_clear_ack(){
  use crate::desktop_scope::{DesktopRect,DesktopWindow};use crate::privacy::TargetBinding;
  struct Probe;impl ProcessProbe for Probe{fn start_time(&self,pid:u32)->Option<u64>{(pid==7).then_some(11)}}
  let(s,mut o,_)=fixture();let binding=TargetBinding{pid:7,start_time:11};let region=DesktopRect{x:0,y:0,w:800,h:600};let rect=DesktopRect{x:100,y:100,w:400,h:300};let block=DesktopRect{x:150,y:150,w:20,h:20};let target=DesktopTarget{window_id:8,binding,rect};let snapshot=DesktopSnapshot{display:1,region,complete:true,windows:vec![DesktopWindow{id:9,owner:None,rect:block,eligible:false},DesktopWindow{id:8,owner:Some(binding),rect,eligible:true}]};let mapping=Mapping{region:[0.0,0.0,800.0,600.0],frame:[800,600]};
  assert!(!o.desktop_applied(&cmd(),6,1,mapping,&snapshot,target,(200.0,200.0),&Probe));assert!(!o.desktop_applied(&cmd(),7,1,mapping,&snapshot,target,(155.0,155.0),&Probe));assert!(read(&s).is_none());
  assert!(o.desktop_applied(&cmd(),7,1,mapping,&snapshot,target,(200.0,200.0),&Probe));let p=read(&s).unwrap();assert_eq!(p["phase"],"applied");assert_eq!(p["point"],json!([200.0,200.0]));assert_eq!(p["scope"],json!([100.0,100.0,400.0,300.0]));assert_eq!(p["animate"],false);
  let seq=o.desktop_clear().unwrap();let clear=read(&s).unwrap();assert_eq!(clear["phase"],"clear");assert_eq!(clear["sequence"],seq);assert_eq!(clear["command"],0);assert!(!o.desktop_hidden(seq));
  let peer=o.socket.local_addr().unwrap();for (n,token,hidden,expected) in [(seq-1,"a",true,false),(seq,"b",true,false),(seq,"a",false,false),(seq,"a",true,true)]{let body=json!({"sequence":n,"hidden":hidden}).to_string();let bytes=serde_json::to_vec(&json!({"body":body,"proof":owner::proof(&token.repeat(64),owner::Role::App,&body)})).unwrap();s.send_to(&bytes,peer).unwrap();assert_eq!(o.desktop_hidden(seq),expected);}
 }

}
