use crate::privacy::{ProcessProbe,TargetBinding};
use std::collections::BTreeSet;

pub const DESKTOP_SCOPE_CHALLENGE:&str="desktop-background-v1";
pub const MAX_FRAME_AGE_MS:u64=3_000;
const MAX_WINDOWS:usize=512;
const MAX_POINTS:usize=64;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct DesktopRect{pub x:i64,pub y:i64,pub w:u32,pub h:u32}
impl DesktopRect{
    fn bounds(self)->Option<(i64,i64,i64,i64)>{
        if self.w==0||self.h==0||self.w>100_000||self.h>100_000||self.x.abs_diff(0)>1_000_000_000||self.y.abs_diff(0)>1_000_000_000{return None}
        Some((self.x,self.y,self.x.checked_add(i64::from(self.w))?,self.y.checked_add(i64::from(self.h))?))
    }
    fn contains(self,p:(f64,f64))->bool{self.bounds().is_some_and(|(x,y,r,b)|p.0.is_finite()&&p.1.is_finite()&&p.0>=x as f64&&p.0<r as f64&&p.1>=y as f64&&p.1<b as f64)}
    fn overlaps(self,other:Self)->bool{match(self.bounds(),other.bounds()){(Some((x,y,r,b)),Some((a,c,d,e)))=>x<d&&a<r&&y<e&&c<b,_=>false}}
    fn overlaps_envelope(self,points:&[(f64,f64)])->bool{
        let Some((x,y,r,b))=self.bounds() else{return true};
        let minx=points.iter().map(|p|p.0).fold(f64::INFINITY,f64::min);
        let miny=points.iter().map(|p|p.1).fold(f64::INFINITY,f64::min);
        let maxx=points.iter().map(|p|p.0).fold(f64::NEG_INFINITY,f64::max);
        let maxy=points.iter().map(|p|p.1).fold(f64::NEG_INFINITY,f64::max);
        minx<r as f64&&maxx>=x as f64&&miny<b as f64&&maxy>=y as f64
    }
}

#[derive(Clone,Debug,PartialEq,Eq)]
pub struct DesktopWindow{pub id:u64,pub owner:Option<TargetBinding>,pub rect:DesktopRect,pub eligible:bool}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct DesktopSnapshot{pub display:u32,pub region:DesktopRect,pub complete:bool,pub windows:Vec<DesktopWindow>}
impl DesktopSnapshot{
    pub(crate) fn validate(&self)->Result<(),String>{
        if !self.complete||self.region.bounds().is_none()||self.windows.len()>MAX_WINDOWS{return Err("desktop_capture_unverified".into())}
        let mut ids=BTreeSet::new();
        for w in &self.windows{
            if w.id==0||!ids.insert(w.id)||w.rect.bounds().is_none()||!w.rect.overlaps(self.region)||w.eligible&&w.owner.is_none(){return Err("desktop_capture_unverified".into())}
            if w.owner.is_some_and(|o|o.pid==0||o.start_time==0){return Err("desktop_capture_unverified".into())}
        }
        Ok(())
    }
    fn top(&self,p:(f64,f64))->Option<(usize,&DesktopWindow)>{if !self.region.contains(p){return None}self.windows.iter().enumerate().find(|(_,w)|w.rect.contains(p))}
    pub fn target_at_points(&self,points:&[(f64,f64)],probe:&dyn ProcessProbe)->Result<DesktopTarget,String>{
        self.validate()?;
        if points.is_empty()||points.len()>MAX_POINTS{return Err("desktop_target_ambiguous".into())}
        let(index,w)=self.top(points[0]).ok_or("desktop_target_not_allowed")?;
        let binding=w.owner.filter(|_|w.eligible).ok_or("desktop_target_not_allowed")?;
        if probe.start_time(binding.pid)!=Some(binding.start_time){return Err("desktop_target_stale".into())}
        if points.iter().any(|p|self.top(*p).is_none_or(|(_,candidate)|candidate.id!=w.id))||self.windows[..index].iter().any(|above|above.rect.overlaps_envelope(points)){return Err("desktop_target_ambiguous".into())}
        Ok(DesktopTarget{window_id:w.id,binding,rect:w.rect})
    }
    fn exact_window(&self,target:DesktopTarget)->Option<(usize,&DesktopWindow)>{self.windows.iter().enumerate().find(|(_,w)|w.eligible&&w.id==target.window_id&&w.owner==Some(target.binding)&&w.rect==target.rect)}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct DesktopTarget{pub window_id:u64,pub binding:TargetBinding,pub rect:DesktopRect}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum DesktopActionKind{Click,Move,Scroll,Element,Keyboard}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct FocusIdentity{pub window_id:u64,pub owner:TargetBinding,pub endpoint_id:u64,pub plain_editable:bool}

pub struct DesktopApproval{run_id:u64,displays:BTreeSet<u32>}
pub fn request_desktop_approval(run_id:u64,displays:&[u32],ask:&mut dyn FnMut(&str)->Option<String>)->Result<DesktopApproval,String>{
    let selected:BTreeSet<u32>=displays.iter().copied().collect();
    if run_id==0||selected.is_empty()||selected.len()!=displays.len()||selected.len()>16{return Err("desktop_scope_invalid".into())}
    let question=format!("Freefall Desktop: allow background actions across the visible compatible applications on {} selected display(s) for this task only. The app will not take over your physical pointer or keyboard focus; unknown, protected or stale targets are refused. Screen and recipient sharing still requires separate consent. Stop revokes this permission. Type ALLOW DESKTOP to approve, or n to cancel: ",selected.len());
    if ask(&question).as_deref().map(str::trim)!=Some("ALLOW DESKTOP"){return Err("desktop_scope_not_approved".into())}
    Ok(DesktopApproval{run_id,displays:selected})
}

#[derive(Clone,Debug)]
struct DesktopFrame{sequence:u32,at_ms:u64,snapshot:DesktopSnapshot}
#[derive(Clone,Debug,PartialEq)]
struct Pending{generation:u64,sequence:u32,target:DesktopTarget,kind:DesktopActionKind,focus:Option<FocusIdentity>,points:Vec<(f64,f64)>}
pub struct DesktopDispatch{run_id:u64,pending:Pending}
impl DesktopDispatch{pub fn target(&self)->DesktopTarget{self.pending.target}pub fn kind(&self)->DesktopActionKind{self.pending.kind}pub fn points(&self)->&[(f64,f64)]{&self.pending.points}pub fn focus(&self)->Option<FocusIdentity>{self.pending.focus}}

pub struct DesktopScope{approval:DesktopApproval,stopped:bool,frame:Option<DesktopFrame>,last_sequence:Option<u32>,last_clock_ms:Option<u64>,generation:u64,pending:Option<Pending>,validated_generation:Option<u64>,keyboard:Option<DesktopTarget>,keyboard_focus:Option<FocusIdentity>}
impl DesktopScope{
    pub fn new(approval:DesktopApproval)->Self{Self{approval,stopped:false,frame:None,last_sequence:None,last_clock_ms:None,generation:0,pending:None,validated_generation:None,keyboard:None,keyboard_focus:None}}
    pub fn run_id(&self)->u64{self.approval.run_id}
    pub fn allows_display(&self,display:u32)->bool{!self.stopped&&self.approval.displays.contains(&display)}
    pub fn keyboard_target(&self)->Option<DesktopTarget>{if self.stopped{None}else{self.keyboard}}
    pub fn stop(&mut self){self.stopped=true;self.frame=None;self.pending=None;self.validated_generation=None;self.keyboard=None;self.keyboard_focus=None;}
    fn active(&self)->Result<(),String>{if self.stopped{Err("desktop_scope_revoked".into())}else{Ok(())}}
    fn invalidate(&mut self){self.frame=None;self.pending=None;self.validated_generation=None;self.keyboard=None;self.keyboard_focus=None;}
    pub fn record_frame(&mut self,sequence:u32,before:DesktopSnapshot,after:DesktopSnapshot,now_ms:u64)->Result<(),String>{
        self.active()?;
        let monotonic=self.last_sequence.is_none_or(|n|sequence>n);
        let clock_forward=self.last_clock_ms.is_none_or(|t|now_ms>=t);
        if monotonic{self.last_sequence=Some(sequence);}
        if clock_forward{self.last_clock_ms=Some(now_ms);}
        if !monotonic||!clock_forward||!self.approval.displays.contains(&before.display)||before.validate().is_err()||after.validate().is_err()||before!=after{
            self.invalidate();return Err("desktop_capture_unverified".into())
        }
        self.pending=None;self.validated_generation=None;
        if self.frame.as_ref().is_some_and(|f|f.snapshot!=after){self.keyboard=None;self.keyboard_focus=None;}
        self.last_sequence=Some(sequence);self.frame=Some(DesktopFrame{sequence,at_ms:now_ms,snapshot:after});Ok(())
    }
    pub(crate) fn reattest_frame(&mut self,sequence:u32,before:DesktopSnapshot,after:DesktopSnapshot,now_ms:u64)->Result<(),String>{
        self.active()?;
        let valid=self.pending.is_none()&&before.validate().is_ok()&&before==after&&self.last_clock_ms.is_none_or(|t|now_ms>=t)&&self.frame.as_ref().is_some_and(|f|f.sequence==sequence&&f.snapshot==after);
        if !valid{self.invalidate();return Err("desktop_frame_stale".into())}
        self.last_clock_ms=Some(now_ms);self.frame.as_mut().ok_or("desktop_frame_missing")?.at_ms=now_ms;Ok(())
    }
    fn frame_for(&mut self,sequence:u32,live:&DesktopSnapshot,now_ms:u64)->Result<&DesktopFrame,String>{
        self.active()?;
        if self.frame.is_none(){return Err("desktop_frame_missing".into())}
        let valid=live.validate().is_ok()&&self.frame.as_ref().is_some_and(|frame|frame.sequence==sequence&&now_ms.checked_sub(frame.at_ms).is_some_and(|age|age<=MAX_FRAME_AGE_MS)&&frame.snapshot==*live)&&self.last_clock_ms.is_none_or(|t|now_ms>=t);
        if !valid{self.invalidate();return Err("desktop_frame_stale".into())}
        self.last_clock_ms=Some(now_ms);self.frame.as_ref().ok_or("desktop_frame_missing".into())
    }
    fn checked_target(w:&DesktopWindow,probe:&dyn ProcessProbe)->Result<DesktopTarget,String>{
        let binding=w.owner.filter(|_|w.eligible).ok_or("desktop_target_not_allowed")?;
        if probe.start_time(binding.pid)!=Some(binding.start_time){return Err("desktop_target_stale".into())}
        Ok(DesktopTarget{window_id:w.id,binding,rect:w.rect})
    }
    fn issue(&mut self,sequence:u32,target:DesktopTarget,kind:DesktopActionKind,focus:Option<FocusIdentity>,points:Vec<(f64,f64)>)->Result<DesktopDispatch,String>{
        self.active()?;
        if self.pending.is_some(){return Err("desktop_action_pending".into())}
        self.generation=self.generation.checked_add(1).ok_or("desktop_action_limit")?;
        let pending=Pending{generation:self.generation,sequence,target,kind,focus,points};self.pending=Some(pending.clone());self.validated_generation=None;
        Ok(DesktopDispatch{run_id:self.approval.run_id,pending})
    }
    pub fn resolve_points(&mut self,sequence:u32,points:&[(f64,f64)],live:&DesktopSnapshot,probe:&dyn ProcessProbe,now_ms:u64,kind:DesktopActionKind)->Result<DesktopDispatch,String>{
        if !matches!(kind,DesktopActionKind::Click|DesktopActionKind::Move|DesktopActionKind::Scroll)||points.is_empty()||points.len()>MAX_POINTS{return Err("desktop_action_unsupported".into())}
        let frame=self.frame_for(sequence,live,now_ms)?;
        let target=frame.snapshot.target_at_points(points,probe)?;
        self.issue(sequence,target,kind,None,points.to_vec())
    }
    pub fn resolve_element(&mut self,sequence:u32,owner:DesktopTarget,point:(f64,f64),live:&DesktopSnapshot,probe:&dyn ProcessProbe,now_ms:u64)->Result<DesktopDispatch,String>{
        let frame=self.frame_for(sequence,live,now_ms)?;
        let (_,w)=frame.snapshot.top(point).ok_or("desktop_target_not_allowed")?;
        let target=Self::checked_target(w,probe)?;
        if target!=owner{return Err("desktop_target_ambiguous".into())}
        self.issue(sequence,target,DesktopActionKind::Element,None,vec![point])
    }
    pub fn attest_keyboard_focus(&mut self,sequence:u32,focus:FocusIdentity,live:&DesktopSnapshot,probe:&dyn ProcessProbe,now_ms:u64)->Result<(),String>{
        let target=self.keyboard.ok_or("desktop_keyboard_unbound")?;
        let frame=self.frame_for(sequence,live,now_ms)?;
        if focus.window_id!=target.window_id||focus.owner!=target.binding||focus.endpoint_id==0||!focus.plain_editable{return Err("desktop_keyboard_unbound".into())}
        let (_,w)=frame.snapshot.exact_window(target).ok_or("desktop_target_stale")?;
        if Self::checked_target(w,probe)?!=target{return Err("desktop_target_stale".into())}
        self.keyboard_focus=Some(focus);Ok(())
    }
    pub fn resolve_keyboard(&mut self,sequence:u32,focus:FocusIdentity,live:&DesktopSnapshot,probe:&dyn ProcessProbe,now_ms:u64)->Result<DesktopDispatch,String>{
        let target=self.keyboard.ok_or("desktop_keyboard_unbound")?;
        if self.keyboard_focus!=Some(focus){return Err("desktop_keyboard_unbound".into())}
        let frame=self.frame_for(sequence,live,now_ms)?;
        if focus.window_id!=target.window_id||focus.owner!=target.binding||focus.endpoint_id==0||!focus.plain_editable{return Err("desktop_keyboard_unbound".into())}
        let (_,w)=frame.snapshot.exact_window(target).ok_or("desktop_target_stale")?;
        if Self::checked_target(w,probe)?!=target{return Err("desktop_target_stale".into())}
        self.issue(sequence,target,DesktopActionKind::Keyboard,Some(focus),vec![])
    }
    pub fn validate_dispatch(&mut self,ticket:&DesktopDispatch,live:&DesktopSnapshot,probe:&dyn ProcessProbe,now_ms:u64,focus:Option<FocusIdentity>)->Result<DesktopTarget,String>{
        if ticket.run_id!=self.approval.run_id||self.pending.as_ref()!=Some(&ticket.pending){return Err("desktop_action_stale".into())}
        let p=&ticket.pending;
        let frame=self.frame_for(p.sequence,live,now_ms)?;
        let (_,w)=frame.snapshot.exact_window(p.target).ok_or("desktop_target_stale")?;
        if Self::checked_target(w,probe).ok()!=Some(p.target)||p.focus!=focus{self.invalidate();return Err("desktop_target_stale".into())}
        self.validated_generation=Some(p.generation);Ok(p.target)
    }
    pub fn finish_dispatch(&mut self,ticket:DesktopDispatch,delivered:bool)->Result<(),String>{
        self.active()?;
        if ticket.run_id!=self.approval.run_id||self.pending.as_ref()!=Some(&ticket.pending){return Err("desktop_action_stale".into())}
        self.pending=None;
        let validated=self.validated_generation.take()==Some(ticket.pending.generation);
        if !validated||!delivered{self.keyboard=None;self.keyboard_focus=None;return Err("desktop_action_not_delivered".into())}
        if ticket.pending.kind==DesktopActionKind::Click{self.keyboard=Some(ticket.pending.target);self.keyboard_focus=None;}else if self.keyboard.is_some_and(|t|t!=ticket.pending.target){self.keyboard=None;self.keyboard_focus=None;}
        Ok(())
    }
}
