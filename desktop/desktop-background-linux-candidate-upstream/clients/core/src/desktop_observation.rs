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
fn contains_pixel(rect:[i64;4],x:i64,y:i64)->bool{let [a,b,w,h]=rect;w>0&&h>0&&x>=a&&y>=b&&a.checked_add(w).is_some_and(|r|x<r)&&b.checked_add(h).is_some_and(|r|y<r)}
fn unique_button<'a>(elements:impl Iterator<Item=&'a AxElement>,x:i64,y:i64)->Result<&'a AxElement,String>{
    let mut hits=elements.filter(|e|contains_pixel([e.x,e.y,e.w,e.h],x,y)&&!matches!(e.role.as_str(),"text"|"image"));
    let e=hits.next().ok_or("desktop_coordinate_button_unverified")?;
    if hits.next().is_some()||e.role!="button"||e.enabled==Some(false){return Err("desktop_coordinate_button_unverified".into())}Ok(e)
}
pub fn coordinate_button(observation:&DesktopObservation,x:i64,y:i64,probe:&dyn ProcessProbe)->Result<ScopedElement,String>{
    let mapping=observation.mapping;
    if observation.truncated||x<0||y<0||x>=i64::from(mapping.frame[0])||y>=i64::from(mapping.frame[1]){return Err("desktop_coordinate_button_unverified".into())}
    let point=mapping.to_global(x,y)?;
    let owner=observation.after.target_at_points(&[point],probe)?;
    let chosen=unique_button(observation.elements.iter().map(|e|&e.native),x,y)?;
    let entry=observation.elements.iter().find(|e|&e.native==chosen).ok_or("desktop_coordinate_button_unverified")?;
    if entry.target!=owner||exact_element_target(&entry.native,mapping,&observation.after,owner.binding,probe)?!=owner{return Err("desktop_coordinate_button_unverified".into())}
    Ok(entry.clone())
}
pub fn revalidate_coordinate_button(tree:&[privacy::AxNode],binding:TargetBinding,frame:[u32;2],expected:&AxElement,x:i64,y:i64)->Result<AxElement,String>{
    fn blocked(nodes:&[privacy::AxNode],binding:TargetBinding,x:i64,y:i64)->bool{nodes.iter().any(|n|((n.secure||n.owner!=Some(binding))&&contains_pixel(n.rect,x,y))||blocked(&n.children,binding,x,y))}
    if blocked(tree,binding,x,y){return Err("desktop_coordinate_button_unverified".into())}
    let (table,truncated)=privacy::element_table(tree,binding,frame);if truncated{return Err("desktop_coordinate_button_unverified".into())}
    let current=unique_button(table.iter(),x,y)?;if current!=expected{return Err("stale_target".into())}Ok(current.clone())
}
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

#[cfg(test)]
mod coordinate_tests{
    use super::*;
    use crate::desktop_scope::{DesktopRect,DesktopWindow,DesktopScope,request_desktop_approval};
    struct Probe(bool);impl ProcessProbe for Probe{fn start_time(&self,pid:u32)->Option<u64>{(pid==7).then_some(if self.0{11}else{12})}}
    fn sample()->DesktopObservation{
        let owner=TargetBinding{pid:7,start_time:11};let region=DesktopRect{x:0,y:0,w:800,h:600};let rect=DesktopRect{x:100,y:100,w:400,h:300};let target=DesktopTarget{window_id:8,binding:owner,rect};let snapshot=DesktopSnapshot{display:1,region,complete:true,windows:vec![DesktopWindow{id:8,owner:Some(owner),rect,eligible:true}]};let element=AxElement{n:Some(1),role:"button".into(),x:180,y:180,w:40,h:40,..Default::default()};
        DesktopObservation{display:1,mapping:Mapping{region:[0.0,0.0,800.0,600.0],frame:[800,600]},frame:Frame{jpeg:vec![1],width:800,height:600,owner:None},before:snapshot.clone(),after:snapshot,elements:vec![ScopedElement{wire:element.clone(),native:element,target}],truncated:false}
    }
    #[test]fn unique_button_click_is_owner_pinned_and_stop_revokes_ticket(){
        let o=sample();let e=coordinate_button(&o,200,200,&Probe(true)).unwrap();assert_eq!(e,o.elements[0]);
        let mut scope=DesktopScope::new(request_desktop_approval(1,&[1],&mut |_|Some("ALLOW DESKTOP".into())).unwrap());scope.record_frame(7,o.before.clone(),o.after.clone(),100).unwrap();let center=o.mapping.to_global(e.native.x+e.native.w/2,e.native.y+e.native.h/2).unwrap();let ticket=scope.resolve_element(7,e.target,center,&o.after,&Probe(true),101).unwrap();scope.stop();assert!(scope.validate_dispatch(&ticket,&o.after,&Probe(true),102,None).is_err());
    }
    #[test]fn ambiguous_covered_secure_disabled_and_stale_points_are_refused(){
        let mut o=sample();assert!(coordinate_button(&o,230,200,&Probe(true)).is_err());assert!(coordinate_button(&o,200,200,&Probe(false)).is_err());
        o.truncated=true;assert!(coordinate_button(&o,200,200,&Probe(true)).is_err());o.truncated=false;
        let mut other=o.elements[0].clone();other.native.n=Some(2);other.wire.n=Some(2);o.elements.push(other);assert!(coordinate_button(&o,200,200,&Probe(true)).is_err());o.elements[1].native.role=privacy::SECURE_ROLE.into();assert!(coordinate_button(&o,200,200,&Probe(true)).is_err());o.elements.pop();o.elements[0].native.enabled=Some(false);assert!(coordinate_button(&o,200,200,&Probe(true)).is_err());o.elements[0].native.enabled=None;
        o.after.windows.insert(0,DesktopWindow{id:9,owner:None,rect:DesktopRect{x:190,y:190,w:20,h:20},eligible:false});assert!(coordinate_button(&o,200,200,&Probe(true)).is_err());
    }
    #[test]fn live_tree_must_still_have_the_same_unique_button_and_no_hidden_secure_overlap(){
        let o=sample();let e=&o.elements[0];let owner=e.target.binding;let button=privacy::AxNode{role:"button".into(),enabled:true,owner:Some(owner),rect:[180,180,40,40],..Default::default()};
        assert_eq!(revalidate_coordinate_button(&[button.clone()],owner,[800,600],&e.native,200,200).unwrap(),e.native);
        let mut changed=button.clone();changed.title=Some("Changed".into());assert!(revalidate_coordinate_button(&[changed],owner,[800,600],&e.native,200,200).is_err());
        let secure=privacy::AxNode{secure:true,owner:Some(owner),rect:[-1000,190,1300,20],..Default::default()};assert!(revalidate_coordinate_button(&[button.clone(),secure],owner,[800,600],&e.native,200,200).is_err());
        assert!(revalidate_coordinate_button(&[button.clone(),button],owner,[800,600],&e.native,200,200).is_err());
    }

}
