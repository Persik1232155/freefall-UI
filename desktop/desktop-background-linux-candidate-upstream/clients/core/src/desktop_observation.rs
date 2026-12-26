use crate::backend::{Backends,DesktopCapturedFrame,Frame};
use crate::desktop_scope::{DesktopSnapshot,DesktopTarget};
use crate::plan::Mapping;
use crate::privacy::{self,CapturePlan,ProcessProbe,TargetBinding};
use crate::protocol::AxElement;

const MAX_FRAME_BYTES:usize=32*1024*1024;
const MAX_AX:usize=150;

#[derive(Clone,Debug,PartialEq)]
pub struct ScopedElement{pub wire:AxElement,pub native:AxElement,pub target:DesktopTarget}
#[derive(Clone,Debug)]
pub struct DesktopObservation{pub display:u32,pub mapping:Mapping,pub frame:Frame,pub before:DesktopSnapshot,pub after:DesktopSnapshot,pub elements:Vec<ScopedElement>,pub truncated:bool}
impl DesktopObservation{
    pub fn identical(&self,other:&Self)->bool{self.display==other.display&&self.mapping==other.mapping&&self.frame.width==other.frame.width&&self.frame.height==other.frame.height&&self.frame.owner.is_none()&&other.frame.owner.is_none()&&self.frame.jpeg==other.frame.jpeg&&self.before==other.before&&self.after==other.after&&self.elements==other.elements&&self.truncated==other.truncated}
}
fn element_points(e:&AxElement,m:Mapping)->Result<[(f64,f64);5],String>{
    let x=e.x;let y=e.y;let r=x.checked_add(e.w).and_then(|n|n.checked_sub(1)).ok_or("desktop_target_ambiguous")?;let b=y.checked_add(e.h).and_then(|n|n.checked_sub(1)).ok_or("desktop_target_ambiguous")?;
    if e.w<=0||e.h<=0{return Err("desktop_target_ambiguous".into())}
    Ok([m.to_global(x,y)?,m.to_global(r,y)?,m.to_global(x,b)?,m.to_global(r,b)?,m.to_global(x+(r-x)/2,y+(b-y)/2)?])
}
pub fn exact_element_target(e:&AxElement,m:Mapping,s:&DesktopSnapshot,owner:TargetBinding,probe:&dyn ProcessProbe)->Result<DesktopTarget,String>{let target=s.target_at_points(&element_points(e,m)?,probe)?;if target.binding!=owner{return Err("desktop_target_ambiguous".into())}Ok(target)}
pub fn observe(backends:&mut Backends,display:u32,plan:&CapturePlan)->Result<DesktopObservation,String>{
    let DesktopCapturedFrame{frame,before,after}=backends.capture.grab_desktop(display,plan)?;
    if frame.owner.is_some()||frame.width==0||frame.height==0||frame.jpeg.is_empty()||frame.jpeg.len()>MAX_FRAME_BYTES||before!=after||!after.complete||after.display!=display{return Err("desktop_capture_unverified".into())}
    after.validate()?;before.validate()?;
    let rect=after.region;let region=[rect.x as f64,rect.y as f64,rect.w as f64,rect.h as f64];if region!=plan.region{return Err("desktop_capture_unverified".into())}
    let mapping=Mapping{region,frame:[frame.width,frame.height]};let mut elements=Vec::new();let mut truncated=false;
    for w in &after.windows{
        let Some(owner)=w.owner.filter(|_|w.eligible) else{continue};
        if backends.probe.start_time(owner.pid)!=Some(owner.start_time){return Err("desktop_target_stale".into())}
        let wanted=DesktopTarget{window_id:w.id,binding:owner,rect:w.rect};
        let tree=backends.ax.tree_desktop(wanted,region,mapping.frame)?;
        let (list,cut)=privacy::element_table(&tree,owner,mapping.frame);truncated|=cut;
        for native in list{let Ok(target)=exact_element_target(&native,mapping,&after,owner,backends.probe.as_ref()) else{continue};if target!=wanted{continue}if elements.len()>=MAX_AX{truncated=true;break}let mut wire=native.clone();wire.n=Some((elements.len()+1)as u32);elements.push(ScopedElement{wire,native,target});}
    }
    let live=backends.capture.desktop_snapshot(display,region)?;if live!=after{return Err("desktop_capture_unverified".into())}
    Ok(DesktopObservation{display,mapping,frame,before,after,elements,truncated})
}
