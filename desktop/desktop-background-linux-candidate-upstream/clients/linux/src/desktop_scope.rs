use freefall_client_core::desktop_scope::{DesktopRect,DesktopSnapshot,DesktopWindow};
use freefall_client_core::privacy::{ProcessProbe,TargetBinding};
use std::collections::{BTreeMap,BTreeSet};

#[derive(Clone,Debug,PartialEq,Eq)]
pub struct X11Surface{pub root_child:u32,pub client:Option<u32>,pub client_rect:Option<DesktopRect>,pub frame_masks:Vec<(u32,DesktopRect)>,pub xres_pid:Option<u32>,pub claimed_pid:Option<u32>,pub atspi_pid:Option<u32>,pub start_time:Option<u64>,pub rect:DesktopRect,pub viewable:bool,pub owner_verified:bool,pub opaque_rectangular:bool,pub protected:bool}
#[derive(Clone,Debug)]
pub struct WindowPixels{pub window_id:u64,pub owner:TargetBinding,pub rect:DesktopRect,pub rgb:Vec<u8>}
fn end(r:DesktopRect)->Option<(i64,i64)>{if r.w==0||r.h==0||r.w>100_000||r.h>100_000{return None}Some((r.x.checked_add(i64::from(r.w))?,r.y.checked_add(i64::from(r.h))?))}
pub(crate) fn contains(outer:DesktopRect,inner:DesktopRect)->bool{intersect(outer,inner)==Some(inner)}
pub(crate) fn intersects(a:DesktopRect,b:DesktopRect)->bool{intersect(a,b).is_some()}
fn intersect(a:DesktopRect,b:DesktopRect)->Option<DesktopRect>{let(ar,ab)=end(a)?;let(br,bb)=end(b)?;let x=a.x.max(b.x);let y=a.y.max(b.y);let r=ar.min(br);let bot=ab.min(bb);if r<=x||bot<=y{return None}Some(DesktopRect{x,y,w:(r-x).try_into().ok()?,h:(bot-y).try_into().ok()?})}
fn piece(x:i64,y:i64,r:i64,b:i64)->Option<DesktopRect>{if r<=x||b<=y{return None}Some(DesktopRect{x,y,w:(r-x).try_into().ok()?,h:(b-y).try_into().ok()?})}
fn subtract(a:DesktopRect,b:DesktopRect)->Vec<DesktopRect>{let Some(i)=intersect(a,b) else{return vec![a]};let Some((ar,ab))=end(a)else{return vec![]};let Some((ir,ib))=end(i)else{return vec![]};[piece(a.x,a.y,ar,i.y),piece(a.x,ib,ar,ab),piece(a.x,i.y,i.x,ib),piece(ir,i.y,ar,ib)].into_iter().flatten().collect()}

pub fn snapshot_from_root_stack(display:u32,region:DesktopRect,root_stack_bottom_to_top:&[X11Surface],complete:bool,probe:&dyn ProcessProbe)->Result<DesktopSnapshot,String>{
    if !complete||end(region).is_none()||root_stack_bottom_to_top.len()>512{return Err("desktop_capture_unverified".into())}
    let mut ids=BTreeSet::new();let mut root_ids=BTreeSet::new();let mut windows=Vec::new();
    for s in root_stack_bottom_to_top.iter().rev(){
        if s.root_child==0||!root_ids.insert(s.root_child)||end(s.rect).is_none(){return Err("desktop_capture_unverified".into())}
        if !s.viewable||intersect(s.rect,region).is_none(){continue}
        let owner=match(s.client,s.xres_pid,s.claimed_pid,s.atspi_pid,s.start_time){(Some(client),Some(pid),Some(claimed),Some(atspi),Some(start))if client!=0&&pid!=0&&start!=0&&pid==claimed&&pid==atspi&&s.owner_verified&&probe.start_time(pid)==Some(start)=>Some(TargetBinding{pid,start_time:start}),_=>None};
        let eligible=owner.is_some()&&s.opaque_rectangular&&!s.protected;
        if eligible{
            let client=s.client.ok_or("desktop_capture_unverified")?;
            let rect=s.client_rect.ok_or("desktop_capture_unverified")?;
            if !contains(s.rect,rect){return Err("desktop_capture_unverified".into())}
            if client==s.root_child{
                if rect!=s.rect||!s.frame_masks.is_empty(){return Err("desktop_capture_unverified".into())}
            }else{
                let mut inside=rect;
                for &(id,mask) in &s.frame_masks{
                    if id==client||id==s.root_child||!contains(mask,inside){return Err("desktop_capture_unverified".into())}
                    inside=mask;
                }
                if !contains(s.rect,inside){return Err("desktop_capture_unverified".into())}
            }
            if intersect(rect,region).is_some(){
                let id=u64::from(client);
                if !ids.insert(id){return Err("desktop_capture_unverified".into())}
                windows.push(DesktopWindow{id,owner,rect,eligible:true});
                if client==s.root_child{continue}
                for &(id,rect) in &s.frame_masks{
                    let id=u64::from(id);
                    if id==0||!ids.insert(id){return Err("desktop_capture_unverified".into())}
                    windows.push(DesktopWindow{id,owner:None,rect,eligible:false});
                }
            }
        }
        let id=u64::from(s.root_child);
        if !ids.insert(id){return Err("desktop_capture_unverified".into())}
        windows.push(DesktopWindow{id,owner:None,rect:s.rect,eligible:false});
    }
    if windows.len()>512{return Err("desktop_capture_unverified".into())}
    Ok(DesktopSnapshot{display,region,complete:true,windows})
}
fn rgb_len(w:u32,h:u32)->Option<usize>{let n=(w as usize).checked_mul(h as usize)?.checked_mul(3)?;(n<=96*1024*1024).then_some(n)}

pub fn compose_visible_app_pixels(before:&DesktopSnapshot,after:&DesktopSnapshot,captured:&[WindowPixels],probe:&dyn ProcessProbe)->Result<Vec<u8>,String>{
    if !before.complete||before!=after||before.windows.len()>512||end(before.region).is_none(){return Err("desktop_capture_unverified".into())}
    let mut seen=BTreeSet::new();let mut data=BTreeMap::new();let mut captured_bytes=0usize;for p in captured{captured_bytes=captured_bytes.checked_add(p.rgb.len()).ok_or("desktop_capture_too_large")?;if captured_bytes>96*1024*1024{return Err("desktop_capture_too_large".into())}if !seen.insert(p.window_id)||rgb_len(p.rect.w,p.rect.h)!=Some(p.rgb.len()){return Err("desktop_capture_unverified".into())}data.insert(p.window_id,p);}
    let allowed:BTreeSet<_>=before.windows.iter().filter(|w|w.eligible).map(|w|w.id).collect();if data.keys().copied().collect::<BTreeSet<_>>()!=allowed{return Err("desktop_capture_unverified".into())}
    let mut rgb=vec![0;rgb_len(before.region.w,before.region.h).ok_or("desktop_capture_too_large")?];
    for (index,w) in before.windows.iter().enumerate(){
        if !w.eligible{continue}
        let owner=w.owner.ok_or("desktop_capture_unverified")?;if probe.start_time(owner.pid)!=Some(owner.start_time){return Err("desktop_capture_unverified".into())}
        let Some(p)=data.get(&w.id)else{continue};if p.owner!=owner||p.rect!=w.rect{return Err("desktop_capture_unverified".into())}
        let Some(clip)=intersect(w.rect,before.region)else{continue};let mut visible=vec![clip];
        for above in &before.windows[..index]{visible=visible.into_iter().flat_map(|r|subtract(r,above.rect)).collect();if visible.len()>4096{return Err("desktop_capture_unverified".into())}}
        for v in visible{
            let srcx=(v.x-w.rect.x)as usize;let srcy=(v.y-w.rect.y)as usize;let dstx=(v.x-before.region.x)as usize;let dsty=(v.y-before.region.y)as usize;let n=v.w as usize*3;
            for row in 0..v.h as usize{let a=((srcy+row)*w.rect.w as usize+srcx)*3;let b=((dsty+row)*before.region.w as usize+dstx)*3;let from=p.rgb.get(a..a+n).ok_or("desktop_capture_unverified")?;let to=rgb.get_mut(b..b+n).ok_or("desktop_capture_unverified")?;to.copy_from_slice(from)}
        }
    }
    Ok(rgb)
}
