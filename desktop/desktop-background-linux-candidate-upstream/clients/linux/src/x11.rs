//! X11 backends (Linux only): the window list, full-screen capture from the
//! root window, Private-mode capture from the target's own window pixmaps
//! (Composite), XTest input for drive mode and the XInput2 monitor.
//!
//! Never run on real Linux by its author: built and cross-checked from macOS
//! (`cargo check --target x86_64-unknown-linux-gnu`); the Xvfb end-to-end test
//! (`clients/linux/scripts/e2e.sh`) exercises it on a Linux runner.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::Sender;
use std::time::Instant;

use freefall_client_core::backend::{Capture, DesktopCapturedFrame, Frame, Input};
use freefall_client_core::desktop_scope::{DesktopRect,DesktopSnapshot,DesktopTarget};
use crate::atspi_dbus::DbusSource;
use crate::desktop_scope::{X11Surface,WindowPixels,snapshot_from_root_stack,compose_visible_app_pixels,contains,intersects};
use x11rb::protocol::res::{self,ConnectionExt as _};
use x11rb::protocol::shape::{self,ConnectionExt as _};
use freefall_client_core::plan::PlannedEvent;
use freefall_client_core::privacy::{CapturePlan, ProcessProbe, TargetBinding, WindowInfo, black_out};
use freefall_client_core::protocol::{DisplayInfo, Mode};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::composite::{self, ConnectionExt as _};
use x11rb::protocol::damage::{self, ConnectionExt as _};
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xinput::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{
    self, AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, EventMask, ImageFormat, ImageOrder, MapState, Window,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::input::{self, Op};
use crate::keysyms;
use crate::monitor;
use crate::pixels::{self, Canvas, PixelFormat};
use crate::proc::ProcProbe;
use crate::target::Candidate;
use crate::windows::{self, Owned, PaintTracker, X11Window};

fn e<E: std::fmt::Display>(err: E) -> String {
    format!("x11: {err}")
}

fn ordinary_uid(pid:u32)->Option<u32>{let s=std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;let ids=s.lines().find(|l|l.starts_with("Uid:"))?.split_whitespace().skip(1).map(str::parse::<u32>).collect::<Result<Vec<_>,_>>().ok()?;if ids.len()==4&&ids.iter().all(|v|*v==ids[0]){Some(ids[0])}else{None}}
fn desktop_protected(name:&str,title:&str)->bool{let n=name.to_ascii_lowercase();let t=title.to_ascii_lowercase();freefall_client_core::privacy::is_password_manager(&n,&t)||["freefall","polkit","keyring","pinentry","gcr-prompter","screenlocker","screensaver","lockscreen","gdm","sddm","lightdm","sudo","pkexec"].iter().any(|v|n.contains(v))||["authentication required","unlock keyring","screen locked","password manager"].iter().any(|v|t.contains(v))}

#[derive(Clone,Debug,PartialEq,Eq)]
struct FrameChain {
    masks: Vec<(Window,DesktopRect)>,
    backing: Option<Window>,
}

#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct AxWindowProof{
    pub(crate) outer: DesktopTarget,
    frame: Window,
    chain: FrameChain,
    wm: Option<TargetBinding>,
}

impl AxWindowProof{
    pub(crate) fn direct(target:DesktopTarget)->Result<Self,String>{
        let frame=u32::try_from(target.window_id).map_err(|_|"desktop_target_stale")?;
        Ok(Self{outer:target,frame,chain:FrameChain{masks:Vec::new(),backing:None},wm:None})
    }
}

fn backing_matches(client:DesktopRect,sibling:DesktopRect,position:usize,child_position:usize,owner:Option<TargetBinding>,wm:TargetBinding,opaque:bool,existing:Option<Window>)->bool{
    existing.is_none()&&position<child_position&&sibling==client&&owner==Some(wm)&&opaque
}

struct Atoms {
    client_list_stacking: u32,
    client_list: u32,
    wm_pid: u32,
    wm_state: u32,
    wm_state_hidden: u32,
}

/// One X connection with what every backend needs from it.
pub struct X11 {
    conn: RustConnection,
    screen: usize,
    root: Window,
    atoms: Atoms,
}

impl X11 {
    pub fn connect() -> Result<X11, String> {
        let (conn, screen) = RustConnection::connect(None).map_err(e)?;
        let root = conn.setup().roots[screen].root;
        let atom = |name: &[u8]| -> Result<u32, String> {
            Ok(conn.intern_atom(false, name).map_err(e)?.reply().map_err(e)?.atom)
        };
        let atoms = Atoms {
            client_list_stacking: atom(b"_NET_CLIENT_LIST_STACKING")?,
            client_list: atom(b"_NET_CLIENT_LIST")?,
            wm_pid: atom(b"_NET_WM_PID")?,
            wm_state: atom(b"_NET_WM_STATE")?,
            wm_state_hidden: atom(b"_NET_WM_STATE_HIDDEN")?,
        };
        Ok(X11 {
            conn,
            screen,
            root,
            atoms,
        })
    }

    pub fn desktop_supported(&self)->bool{
        let local=std::env::var("DISPLAY").ok().is_some_and(|s|{let v=s.strip_prefix("unix:").or_else(||s.strip_prefix(':'));v.is_some_and(|n|!n.is_empty()&&n.bytes().all(|b|b.is_ascii_digit()||b==b'.'))});
        let wayland=std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v|!v.is_empty())||std::env::var("XDG_SESSION_TYPE").ok().is_some_and(|v|v.eq_ignore_ascii_case("wayland"));
        local&&!wayland&&ordinary_uid(std::process::id()).is_some_and(|u|u!=0)&&self.monitors().len()==1&&self.conn.res_query_version(1,2).ok().and_then(|c|c.reply().ok()).is_some_and(|r|r.server_major>=1&&(r.server_major>1||r.server_minor>=2))&&self.conn.shape_query_version().ok().and_then(|c|c.reply().ok()).is_some()
    }
    fn local_pid(&self,id:Window)->Option<u32>{let reply=self.conn.res_query_client_ids(&[res::ClientIdSpec{client:id,mask:res::ClientIdMask::LOCAL_CLIENT_PID}]).ok()?.reply().ok()?;let mut values=reply.ids.iter().filter(|v|v.spec.mask==res::ClientIdMask::LOCAL_CLIENT_PID&&v.value.len()==1);let pid=*values.next()?.value.first()?;if pid==0||values.next().is_some(){None}else{Some(pid)}}
    fn no_foreign_children(&self,id:Window,pid:u32,strict:bool)->bool{
        let mut todo=vec![id];let mut seen=HashSet::new();while let Some(w)=todo.pop(){if !seen.insert(w)||seen.len()>512{return false}let Some(tree)=self.conn.query_tree(w).ok().and_then(|c|c.reply().ok())else{return false};for child in tree.children{let Some(attrs)=self.conn.get_window_attributes(child).ok().and_then(|c|c.reply().ok())else{return false};if attrs.map_state==MapState::VIEWABLE&&(strict||attrs.class==xproto::WindowClass::INPUT_OUTPUT)&&self.local_pid(child)!=Some(pid){return false}todo.push(child)}}true
    }
    fn exact_prop32(&self,w:Window,prop:u32,kind:AtomEnum,max:u32)->Option<Vec<u32>>{
        let r=self.conn.get_property(false,w,prop,kind,0,max).ok()?.reply().ok()?;
        if r.type_!=u32::from(kind)||r.format!=32||r.bytes_after!=0{return None}
        Some(r.value32()?.collect())
    }

    fn surface_geometry(&self,id:Window)->Result<(xproto::GetWindowAttributesReply,xproto::GetGeometryReply,DesktopRect),String>{
        let attrs=self.conn.get_window_attributes(id).map_err(e)?.reply().map_err(e)?;
        let geo=self.conn.get_geometry(id).map_err(e)?.reply().map_err(e)?;
        let at=self.conn.translate_coordinates(id,self.root,0,0).map_err(e)?.reply().map_err(e)?;
        if geo.width==0||geo.height==0||geo.root!=self.root||!at.same_screen{return Err("desktop_capture_unverified".into())}
        let border=i64::from(geo.border_width);
        let rect=DesktopRect{x:i64::from(at.dst_x)-border,y:i64::from(at.dst_y)-border,w:u32::from(geo.width)+2*u32::from(geo.border_width),h:u32::from(geo.height)+2*u32::from(geo.border_width)};
        Ok((attrs,geo,rect))
    }

    fn rectangular_opaque(&self,id:Window,geo:&xproto::GetGeometryReply,opacity:u32)->Result<bool,String>{
        if geo.depth!=24||geo.border_width!=0{return Ok(false)}
        let shape=self.conn.shape_get_rectangles(id,shape::SK::BOUNDING).map_err(e)?.reply().map_err(e)?;
        let opaque=if opacity==0{true}else{
            let r=self.conn.get_property(false,id,opacity,AtomEnum::CARDINAL,0,2).map_err(e)?.reply().map_err(e)?;
            r.type_==0||r.type_==u32::from(AtomEnum::CARDINAL)&&r.format==32&&r.bytes_after==0&&r.value32().is_some_and(|mut v|v.next()==Some(u32::MAX)&&v.next().is_none())
        };
        Ok(opaque&&matches!(shape.rectangles.as_slice(),[r] if r.x==0&&r.y==0&&r.width==geo.width&&r.height==geo.height))
    }

    fn managed_frames(&self,roots:&[Window],uid:u32)->Option<(TargetBinding,HashMap<Window,Vec<Window>>)>{
        let check=self.conn.intern_atom(true,b"_NET_SUPPORTING_WM_CHECK").ok()?.reply().ok()?.atom;
        if check==0{return None}
        let wm=self.exact_prop32(self.root,check,AtomEnum::WINDOW,2)?;
        let [wm]=wm.as_slice()else{return None};
        if !roots.contains(wm)||self.exact_prop32(*wm,check,AtomEnum::WINDOW,2)?.as_slice()!=[*wm]{return None}
        let pid=self.local_pid(*wm)?;
        let start=ProcProbe.start_time(pid)?;
        if pid==std::process::id()||ordinary_uid(pid)!=Some(uid){return None}
        let clients=self.exact_prop32(self.root,self.atoms.client_list,AtomEnum::WINDOW,513)?;
        let stacking=self.exact_prop32(self.root,self.atoms.client_list_stacking,AtomEnum::WINDOW,513)?;
        let a:HashSet<_>=clients.iter().copied().collect();
        let b:HashSet<_>=stacking.iter().copied().collect();
        if clients.len()>512||stacking.len()>512||a.len()!=clients.len()||b.len()!=stacking.len()||a!=b||a.contains(&0){return None}
        let mut frames:HashMap<Window,Vec<Window>>=HashMap::new();
        for id in stacking{
            let frame=self.frame_of(id)?;
            if !roots.contains(&frame){return None}
            frames.entry(frame).or_default().push(id);
        }
        if ProcProbe.start_time(pid)!=Some(start){return None}
        Some((TargetBinding{pid,start_time:start},frames))
    }

    fn verified_frame_chain(&self,client:Window,frame:Window,client_rect:DesktopRect,wm:TargetBinding,opacity:u32,uid:u32)->Result<Option<FrameChain>,String>{
        let mut path=Vec::new();
        let mut backing=None;
        let mut child=client;
        for _ in 0..32{
            let tree=self.conn.query_tree(child).map_err(e)?.reply().map_err(e)?;
            let parent=tree.parent;
            if tree.root!=self.root||parent==self.root||parent==0||parent==child||path.iter().any(|(id,_)|*id==parent){return Ok(None)}
            let (attrs,geo,rect)=self.surface_geometry(parent)?;
            if attrs.map_state!=MapState::VIEWABLE||attrs.class!=xproto::WindowClass::INPUT_OUTPUT||self.local_pid(parent)!=Some(wm.pid)||ordinary_uid(wm.pid)!=Some(uid)||ProcProbe.start_time(wm.pid)!=Some(wm.start_time)||!contains(rect,client_rect)||!self.rectangular_opaque(parent,&geo,opacity)?{return Ok(None)}
            let siblings=self.conn.query_tree(parent).map_err(e)?.reply().map_err(e)?;
            if siblings.root!=self.root||siblings.children.len()>512||siblings.children.iter().filter(|id|**id==child).count()!=1{return Ok(None)}
            let child_position=siblings.children.iter().position(|id|*id==child).ok_or("desktop_capture_unverified")?;
            for (position,sibling) in siblings.children.into_iter().enumerate().filter(|(_,id)|*id!=child){
                let (sattrs,sgeo,srect)=self.surface_geometry(sibling)?;
                if sattrs.map_state!=MapState::VIEWABLE||!intersects(srect,client_rect){continue}
                let owner=self.local_pid(sibling).filter(|pid|ordinary_uid(*pid)==Some(uid)).and_then(|pid|Some(TargetBinding{pid,start_time:ProcProbe.start_time(pid)?}));
                let opaque=sattrs.class==xproto::WindowClass::INPUT_OUTPUT&&!sattrs.override_redirect&&self.rectangular_opaque(sibling,&sgeo,opacity)?;
                if child!=client||parent!=frame||!backing_matches(client_rect,srect,position,child_position,owner,wm,opaque,backing){return Ok(None)}
                backing=Some(sibling);
            }
            if parent==frame{
                if siblings.parent!=self.root{return Ok(None)}
                return Ok(Some(FrameChain{masks:path,backing}))
            }
            path.push((parent,rect));
            child=parent;
        }
        Ok(None)
    }

    fn desktop_client(&self,id:Window,ax_rect:DesktopRect,attrs:&xproto::GetWindowAttributesReply,geo:&xproto::GetGeometryReply,uid:u32,opacity:u32,strict:bool,src:&mut DbusSource)->Result<Option<TargetBinding>,String>{
        if attrs.map_state!=MapState::VIEWABLE||attrs.class!=xproto::WindowClass::INPUT_OUTPUT||attrs.override_redirect||!self.rectangular_opaque(id,geo,opacity)?{return Ok(None)}
        let claimed=self.exact_prop32(id,self.atoms.wm_pid,AtomEnum::CARDINAL,2);
        let Some(pid)=self.local_pid(id)else{return Ok(None)};
        if claimed.as_deref()!=Some(&[pid])||pid==std::process::id()||ordinary_uid(pid)!=Some(uid){return Ok(None)}
        let Some(start)=ProcProbe.start_time(pid)else{return Ok(None)};
        let binding=TargetBinding{pid,start_time:start};
        let target=DesktopTarget{window_id:u64::from(id),binding,rect:ax_rect};
        let names=crate::proc::names(pid);let title=self.title(id);
        if self.prop32(id,self.atoms.wm_state,AtomEnum::ATOM,64).contains(&self.atoms.wm_state_hidden)||names.is_empty()||names.iter().any(|n|desktop_protected(n,&title))||crate::atspi::exact_window_root_at(src,target,&ProcProbe,strict).is_err()||!self.no_foreign_children(id,pid,strict)||self.local_pid(id)!=Some(pid)||ordinary_uid(pid)!=Some(uid)||ProcProbe.start_time(pid)!=Some(start){return Ok(None)}
        Ok(Some(binding))
    }

    pub fn desktop_snapshot(&self,display:u32,region:[f64;4],src:&mut DbusSource)->Result<DesktopSnapshot,String>{
        if !self.desktop_supported()||display!=1||self.monitors().first().copied()!=Some(region)||region.iter().any(|v|!v.is_finite()||v.fract()!=0.0){return Err("desktop_capture_unverified".into())}
        let screen=DesktopRect{x:region[0]as i64,y:region[1]as i64,w:region[2]as u32,h:region[3]as u32};
        let uid=ordinary_uid(std::process::id()).ok_or("desktop_capture_unverified")?;
        let root_stack=self.conn.query_tree(self.root).map_err(e)?.reply().map_err(e)?.children;
        if root_stack.len()>512{return Err("desktop_capture_unverified".into())}
        let opacity=self.conn.intern_atom(true,b"_NET_WM_WINDOW_OPACITY").map_err(e)?.reply().map_err(e)?.atom;
        let managed=self.managed_frames(&root_stack,uid);
        let mut surfaces=Vec::new();
        let mut chains=HashMap::new();
        for &id in &root_stack{
            let (attrs,geo,rect)=self.surface_geometry(id)?;
            let mut item=X11Surface{root_child:id,client:None,client_rect:None,frame_masks:Vec::new(),xres_pid:None,claimed_pid:None,atspi_pid:None,start_time:None,rect,viewable:attrs.map_state==MapState::VIEWABLE,owner_verified:false,opaque_rectangular:false,protected:true};
            if item.viewable{
                let candidates=managed.as_ref().and_then(|(_,frames)|frames.get(&id));
                let candidate=match candidates{Some(v) if v.len()!=1=>None,Some(v)=>v.first().copied(),None=>Some(id)};
                if let Some(client)=candidate{
                    let (cattrs,cgeo,crect)=if client==id{(attrs,geo,rect)}else{self.surface_geometry(client)?};
                    let chain=if client==id{Some(FrameChain{masks:Vec::new(),backing:None})}else if let Some((wm,_))=managed.as_ref(){self.verified_frame_chain(client,id,crect,*wm,opacity,uid)?}else{None};
                    if let Some(chain)=chain{
                        if let Some(owner)=self.desktop_client(client,rect,&cattrs,&cgeo,uid,opacity,client!=id,src)?{
                            let (fresh_attrs,fresh_geo,fresh_rect)=self.surface_geometry(client)?;
                            if fresh_attrs.map_state!=MapState::VIEWABLE||fresh_rect!=crect||fresh_geo.width!=cgeo.width||fresh_geo.height!=cgeo.height||fresh_geo.depth!=cgeo.depth||fresh_geo.border_width!=cgeo.border_width||fresh_attrs.visual!=cattrs.visual||!self.rectangular_opaque(client,&fresh_geo,opacity)?{return Err("desktop_capture_unverified".into())}
                            if client!=id{
                                let (wm,_)=managed.as_ref().ok_or("desktop_capture_unverified")?;
                                if self.verified_frame_chain(client,id,crect,*wm,opacity,uid)?.as_ref()!=Some(&chain){return Err("desktop_capture_unverified".into())}
                            }
                            item.client=Some(client);item.client_rect=Some(crect);item.frame_masks=chain.masks.clone();chains.insert(client,chain);
                            item.xres_pid=Some(owner.pid);item.claimed_pid=Some(owner.pid);item.atspi_pid=Some(owner.pid);item.start_time=Some(owner.start_time);
                            item.owner_verified=true;item.opaque_rectangular=true;item.protected=false;
                        }
                    }
                }
            }
            surfaces.push(item);
        }
        if self.conn.query_tree(self.root).map_err(e)?.reply().map_err(e)?.children!=root_stack||self.managed_frames(&root_stack,uid)!=managed{return Err("desktop_capture_unverified".into())}
        for item in &surfaces{
            let (attrs,_,rect)=self.surface_geometry(item.root_child)?;
            if rect!=item.rect||(attrs.map_state==MapState::VIEWABLE)!=item.viewable{return Err("desktop_capture_unverified".into())}
            if let Some(client)=item.client{
                let (attrs,geo,rect)=self.surface_geometry(client)?;
                let pid=item.xres_pid.ok_or("desktop_capture_unverified")?;
                if Some(rect)!=item.client_rect||attrs.map_state!=MapState::VIEWABLE||attrs.class!=xproto::WindowClass::INPUT_OUTPUT||attrs.override_redirect||!self.rectangular_opaque(client,&geo,opacity)?||self.local_pid(client)!=Some(pid)||self.exact_prop32(client,self.atoms.wm_pid,AtomEnum::CARDINAL,2).as_deref()!=Some(&[pid])||ordinary_uid(pid)!=Some(uid)||ProcProbe.start_time(pid)!=item.start_time{return Err("desktop_capture_unverified".into())}
                if client!=item.root_child{
                    let (wm,_)=managed.as_ref().ok_or("desktop_capture_unverified")?;
                    if self.verified_frame_chain(client,item.root_child,rect,*wm,opacity,uid)?.as_ref()!=chains.get(&client){return Err("desktop_capture_unverified".into())}
                }
            }
        }
        if self.conn.query_tree(self.root).map_err(e)?.reply().map_err(e)?.children!=root_stack||self.managed_frames(&root_stack,uid)!=managed{return Err("desktop_capture_unverified".into())}
        snapshot_from_root_stack(display,screen,&surfaces,true,&ProcProbe)
    }

    pub(crate) fn ax_window_proof(&self,target:DesktopTarget,snapshot:&DesktopSnapshot)->Result<AxWindowProof,String>{
        let id=u32::try_from(target.window_id).map_err(|_|"desktop_target_stale")?;
        let index=snapshot.windows.iter().position(|w|w.id==target.window_id&&w.eligible&&w.owner==Some(target.binding)&&w.rect==target.rect).ok_or("desktop_target_stale")?;
        let frame=self.frame_of(id).ok_or("desktop_target_stale")?;
        let (_,_,client_rect)=self.surface_geometry(id)?;
        if client_rect!=target.rect||self.local_pid(id)!=Some(target.binding.pid)||ProcProbe.start_time(target.binding.pid)!=Some(target.binding.start_time){return Err("desktop_target_stale".into())}
        if frame==id{return AxWindowProof::direct(target)}
        let uid=ordinary_uid(std::process::id()).ok_or("desktop_target_stale")?;
        let roots=self.conn.query_tree(self.root).map_err(e)?.reply().map_err(e)?.children;
        let (wm,frames)=self.managed_frames(&roots,uid).ok_or("desktop_target_stale")?;
        if frames.get(&frame).map(Vec::as_slice)!=Some(&[id]){return Err("desktop_target_stale".into())}
        let opacity=self.conn.intern_atom(true,b"_NET_WM_WINDOW_OPACITY").map_err(e)?.reply().map_err(e)?.atom;
        let chain=self.verified_frame_chain(id,frame,target.rect,wm,opacity,uid)?.ok_or("desktop_target_stale")?;
        let (_,_,outer_rect)=self.surface_geometry(frame)?;
        for (offset,(mask,rect)) in chain.masks.iter().copied().chain(std::iter::once((frame,outer_rect))).enumerate(){
            let w=snapshot.windows.get(index+1+offset).ok_or("desktop_target_stale")?;
            if w.id!=u64::from(mask)||w.rect!=rect||w.owner.is_some()||w.eligible{return Err("desktop_target_stale".into())}
        }
        Ok(AxWindowProof{outer:DesktopTarget{rect:outer_rect,..target},frame,chain,wm:Some(wm)})
    }

    fn prop32(&self, w: Window, prop: u32, kind: impl Into<u32>, max: u32) -> Vec<u32> {
        self.conn
            .get_property(false, w, prop, kind.into(), 0, max)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().map(|v| v.collect()))
            .unwrap_or_default()
    }

    /// Top-level ancestor (child of the root) of `w`.
    fn frame_of(&self, mut w: Window) -> Option<Window> {
        for _ in 0..32 {
            let tree = self.conn.query_tree(w).ok()?.reply().ok()?;
            if tree.parent == self.root || tree.parent == x11rb::NONE {
                return Some(w);
            }
            w = tree.parent;
        }
        None
    }

    fn describe(&self, id: Window) -> Option<X11Window> {
        let attrs = self.conn.get_window_attributes(id).ok()?.reply().ok()?;
        let geo = self.conn.get_geometry(id).ok()?.reply().ok()?;
        let at = self
            .conn
            .translate_coordinates(id, self.root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        let frame = self.frame_of(id)?;
        let offset = if frame == id {
            [0, 0]
        } else {
            let o = self.conn.translate_coordinates(id, frame, 0, 0).ok()?.reply().ok()?;
            [o.dst_x as i32, o.dst_y as i32]
        };
        let pid = self
            .prop32(id, self.atoms.wm_pid, AtomEnum::CARDINAL, 1)
            .first()
            .copied();
        let hidden = self
            .prop32(id, self.atoms.wm_state, AtomEnum::ATOM, 64)
            .contains(&self.atoms.wm_state_hidden);
        Some(X11Window {
            id,
            frame,
            pid,
            rect: [at.dst_x as i32, at.dst_y as i32, geo.width as i32, geo.height as i32],
            offset,
            viewable: attrs.map_state == MapState::VIEWABLE,
            hidden,
        })
    }

    /// Managed windows bottom to top (`_NET_CLIENT_LIST_STACKING`, else
    /// `_NET_CLIENT_LIST`), plus override-redirect top-levels (menus,
    /// tooltips) that carry a pid. Without a window manager: the root's
    /// mapped children that carry a pid.
    pub fn list(&self) -> Vec<X11Window> {
        let mut ids = self.prop32(self.root, self.atoms.client_list_stacking, AtomEnum::WINDOW, 4096);
        if ids.is_empty() {
            ids = self.prop32(self.root, self.atoms.client_list, AtomEnum::WINDOW, 4096);
        }
        let managed = !ids.is_empty();
        let children = self
            .conn
            .query_tree(self.root)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|t| t.children)
            .unwrap_or_default();
        let mut seen: HashSet<Window> = ids.iter().copied().collect();
        for c in children {
            if seen.contains(&c) {
                continue;
            }
            let extra = if managed {
                self.conn
                    .get_window_attributes(c)
                    .ok()
                    .and_then(|a| a.reply().ok())
                    .is_some_and(|a| a.override_redirect)
            } else {
                true
            };
            if extra {
                ids.push(c);
                seen.insert(c);
            }
        }
        ids.into_iter()
            .filter_map(|id| self.describe(id))
            .filter(|w| w.pid.is_some())
            .collect()
    }

    /// Monitors from RandR, primary first; the whole screen without RandR.
    pub fn monitors(&self) -> Vec<[f64; 4]> {
        let mut out: Vec<(bool, [f64; 4])> = self
            .conn
            .randr_get_monitors(self.root, true)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| {
                r.monitors
                    .iter()
                    .map(|m| (m.primary, [m.x as f64, m.y as f64, m.width as f64, m.height as f64]))
                    .collect()
            })
            .unwrap_or_default();
        out.sort_by_key(|(primary, _)| !*primary);
        if out.is_empty() {
            let s = &self.conn.setup().roots[self.screen];
            out.push((true, [0.0, 0.0, s.width_in_pixels as f64, s.height_in_pixels as f64]));
        }
        out.into_iter().map(|(_, r)| r).collect()
    }

    fn format(&self, depth: u8, visual: u32) -> Result<PixelFormat, String> {
        let setup = self.conn.setup();
        let pf = setup
            .pixmap_formats
            .iter()
            .find(|f| f.depth == depth)
            .ok_or("no pixmap format for the depth")?;
        let v = setup
            .roots
            .iter()
            .flat_map(|s| s.allowed_depths.iter())
            .flat_map(|d| d.visuals.iter())
            .find(|v| v.visual_id == visual)
            .ok_or("unknown visual")?;
        Ok(PixelFormat {
            bits_per_pixel: pf.bits_per_pixel,
            red_mask: v.red_mask,
            green_mask: v.green_mask,
            blue_mask: v.blue_mask,
            lsb_first: setup.image_byte_order == ImageOrder::LSB_FIRST,
        })
    }

    fn scanline_pad(&self, depth: u8) -> u8 {
        self.conn
            .setup()
            .pixmap_formats
            .iter()
            .find(|f| f.depth == depth)
            .map(|f| f.scanline_pad)
            .unwrap_or(32)
    }

    /// One rectangle of a drawable as RGB.
    fn image(&self, drawable: u32, visual: u32, x: i16, y: i16, w: u16, h: u16) -> Result<Vec<u8>, String> {
        let r = self
            .conn
            .get_image(ImageFormat::Z_PIXMAP, drawable, x, y, w, h, !0)
            .map_err(e)?
            .reply()
            .map_err(e)?;
        let visual = if r.visual != x11rb::NONE { r.visual } else { visual };
        let f = self.format(r.depth, visual)?;
        let stride = pixels::x11_stride(w as u32, f.bits_per_pixel, self.scanline_pad(r.depth));
        pixels::to_rgb(&r.data, w as u32, h as u32, stride, f)
    }

    fn keyboard_map(&self) -> Result<(u8, u8, Vec<u32>), String> {
        let s = self.conn.setup();
        let (min, max) = (s.min_keycode, s.max_keycode);
        let r = self
            .conn
            .get_keyboard_mapping(min, max - min + 1)
            .map_err(e)?
            .reply()
            .map_err(e)?;
        Ok((min, r.keysyms_per_keycode, r.keysyms))
    }

    /// Keycodes whose first two columns hold `keysym`, with whether Shift is needed.
    fn keycodes_for(&self, keysym: u32) -> Result<Vec<(u8, bool)>, String> {
        let (min, per, syms) = self.keyboard_map()?;
        let per = per.max(1) as usize;
        let mut out = Vec::new();
        for (i, chunk) in syms.chunks(per).enumerate() {
            if chunk.first() == Some(&keysym) {
                out.push((min + i as u8, false));
            } else if chunk.get(1) == Some(&keysym) {
                out.push((min + i as u8, true));
            }
        }
        Ok(out)
    }

    /// The pointer position in root coordinates.
    pub fn pointer(&self) -> Result<(i16, i16), String> {
        let p = self.conn.query_pointer(self.root).map_err(e)?.reply().map_err(e)?;
        Ok((p.root_x, p.root_y))
    }

    /// Candidates for `--private`: every process that owns a window, by
    /// /proc name, executable and WM_CLASS.
    pub fn candidates(&self, probe: &dyn ProcessProbe) -> Vec<Candidate> {
        let mut out = Vec::new();
        for w in self.list() {
            let Some(pid) = w.pid else { continue };
            let Some(start_time) = probe.start_time(pid) else {
                continue;
            };
            out.push(Candidate {
                binding: TargetBinding { pid, start_time },
                names: self.app_names(&w),
            });
        }
        out
    }

    /// The names a window's app goes by: /proc name, executable, WM_CLASS.
    fn app_names(&self, w: &X11Window) -> Vec<String> {
        let mut names = w.pid.map(crate::proc::names).unwrap_or_default();
        let class = self
            .conn
            .get_property(false, w.id, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| r.value)
            .unwrap_or_default();
        names.extend(
            class
                .split(|b| *b == 0)
                .filter(|s| !s.is_empty())
                .map(|s| String::from_utf8_lossy(s).into_owned()),
        );
        names
    }

    /// WM_NAME, the title most toolkits also set (any type, read as text).
    fn title(&self, id: Window) -> String {
        self.conn
            .get_property(false, id, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 256)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| String::from_utf8_lossy(&r.value).into_owned())
            .unwrap_or_default()
    }

    /// The visible parts of password manager windows
    /// (windows::password_manager_rects). A window above covers one only
    /// when the window manager manages it (not a popup or an overlay) and
    /// its depth is not 32 bits (a 32-bit window may be translucent).
    pub fn password_manager_windows(&self) -> Vec<[f64; 4]> {
        let managed: HashSet<Window> = self
            .prop32(self.root, self.atoms.client_list_stacking, AtomEnum::WINDOW, 4096)
            .into_iter()
            .collect();
        let covers = |w: &X11Window| {
            let depth = self
                .conn
                .get_geometry(w.frame)
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|g| g.depth);
            (managed.is_empty() || managed.contains(&w.id)) && depth.is_some_and(|d| d < 32)
        };
        windows::password_manager_rects(&self.list(), &|w| self.app_names(w), &|id| self.title(id), &covers)
    }
}

// ------------------------------------------------------------------ capture

pub struct X11Capture {
    x: X11,
    probe: ProcProbe,
    /// Private mode: the only app instance frames may be built from.
    target: Option<TargetBinding>,
    /// Frames this capture redirected (Automatic) with their Damage object;
    /// unredirected and destroyed on drop.
    redirected: RefCell<HashMap<Window, u32>>,
    /// Which redirected frames hold only their app's own pixels.
    paint: RefCell<PaintTracker>,
    private_ok: bool,
    desktop_src: Option<DbusSource>,
}

impl X11Capture {
    pub fn new(x: X11, target: Option<TargetBinding>) -> Result<X11Capture, String> {
        let has = |name: &'static str| x.conn.extension_information(name).ok().flatten().is_some();
        let private_ok = has(composite::X11_EXTENSION_NAME)
            && has(damage::X11_EXTENSION_NAME)
            && x.conn
                .composite_query_version(0, 4)
                .ok()
                .and_then(|c| c.reply().ok())
                .is_some()
            && x.conn
                .damage_query_version(1, 1)
                .ok()
                .and_then(|c| c.reply().ok())
                .is_some();
        if target.is_some() && !private_ok {
            return Err("Private mode needs the X Composite and Damage extensions, which this X server lacks".into());
        }
        Ok(X11Capture {
            x,
            probe: ProcProbe,
            target,
            redirected: RefCell::new(HashMap::new()),
            paint: RefCell::new(PaintTracker::default()),
            private_ok,
            desktop_src:None,
        })
    }

    pub fn new_desktop(x:X11,src:DbusSource)->Result<Self,String>{let mut c=Self::new(x,None)?;if !c.private_ok||!c.x.desktop_supported(){return Err("desktop_background_unavailable".into())}c.desktop_src=Some(src);Ok(c)}
    fn desktop_snapshot_live(&mut self,display:u32,region:[f64;4])->Result<DesktopSnapshot,String>{self.x.desktop_snapshot(display,region,self.desktop_src.as_mut().ok_or("desktop_background_unavailable")?)}
    fn desktop_canvas(&mut self,display:u32,plan:&CapturePlan)->Result<DesktopCapturedFrame,String>{
        let before=self.desktop_snapshot_live(display,plan.region)?;let mut windows=Vec::new();
        for (index,w) in before.windows.iter().enumerate().filter(|(_,w)|w.eligible){
            let owner=w.owner.ok_or("desktop_capture_unverified")?;
            let id=u32::try_from(w.id).map_err(|_|"desktop_capture_unverified")?;
            let win=self.x.describe(id).ok_or("desktop_target_stale")?;
            if self.x.local_pid(id)!=Some(owner.pid)||win.pid!=Some(owner.pid)||!win.viewable||win.hidden||win.rect!=[w.rect.x as i32,w.rect.y as i32,w.rect.w as i32,w.rect.h as i32]{return Err("desktop_target_stale".into())}
            let mut child=id;
            let mut at=index+1;
            for _ in 0..32{
                let tree=self.x.conn.query_tree(child).map_err(e)?.reply().map_err(e)?;
                if tree.parent==self.x.root{break}
                let mask=before.windows.get(at).ok_or("desktop_target_stale")?;
                let (_,_,rect)=self.x.surface_geometry(tree.parent)?;
                if mask.id!=u64::from(tree.parent)||mask.eligible||mask.owner.is_some()||mask.rect!=rect{return Err("desktop_target_stale".into())}
                child=tree.parent;at+=1;
            }
            if child!=win.frame||self.x.conn.query_tree(child).map_err(e)?.reply().map_err(e)?.parent!=self.x.root{return Err("desktop_target_stale".into())}
            windows.push(Owned{win,owner});
        }
        if windows.is_empty(){return Err("no compatible visible X11 application".into())}
        self.pump()?;for w in &windows{self.track_drawable(w.win.id,w.win.id,[0,0,w.win.rect[2],w.win.rect[3]])?;}
        let deadline=Instant::now()+std::time::Duration::from_millis(800);loop{self.pump()?;if windows.iter().all(|w|self.paint.borrow().painted(w.win.id)){break}if Instant::now()>=deadline{return Err("desktop_capture_unverified".into())}std::thread::sleep(std::time::Duration::from_millis(20));}
        if self.desktop_snapshot_live(display,plan.region)?!=before{return Err("desktop_target_stale".into())}
        let mut pixels=Vec::new();let c=&self.x.conn;let mut total=0usize;
        for w in &windows{let win=&w.win;let width=u16::try_from(win.rect[2]).map_err(|_|"desktop_capture_unverified")?;let height=u16::try_from(win.rect[3]).map_err(|_|"desktop_capture_unverified")?;total=total.checked_add(usize::from(width)*usize::from(height)*3).ok_or("desktop_capture_too_large")?;if total>96*1024*1024{return Err("desktop_capture_too_large".into())}
            let visual=c.get_window_attributes(win.id).map_err(e)?.reply().map_err(e)?.visual;let pixmap=c.generate_id().map_err(e)?;c.composite_name_window_pixmap(win.id,pixmap).map_err(e)?.check().map_err(e)?;let rgb=self.x.image(pixmap,visual,0,0,width,height);let _=c.free_pixmap(pixmap);let rgb=rgb?;
            pixels.push(WindowPixels{window_id:u64::from(win.id),owner:w.owner,rect:DesktopRect{x:i64::from(win.rect[0]),y:i64::from(win.rect[1]),w:u32::from(width),h:u32::from(height)},rgb});
        }
        self.pump()?;if !windows.iter().all(|w|self.paint.borrow().painted(w.win.id)){return Err("desktop_capture_unverified".into())}
        let after=self.desktop_snapshot_live(display,plan.region)?;let rgb=compose_visible_app_pixels(&before,&after,&pixels,&self.probe)?;let mut canvas=Canvas{width:before.region.w,height:before.region.h,rgb};let hide=plan.hidden_after_grab(||self.x.password_manager_windows());black_out(&mut canvas.rgb,canvas.width,canvas.height,3,plan.region,&hide);let canvas=canvas.fit_width(pixels::frame_width());let frame=Frame{jpeg:canvas.jpeg(pixels::JPEG_QUALITY)?,width:canvas.width,height:canvas.height,owner:None};Ok(DesktopCapturedFrame{frame,before,after})
    }

    fn owned(&self) -> Vec<Owned> {
        windows::owned(&self.x.list(), &self.probe)
    }

    /// Redirect each of the target's frames once, watch it for drawing
    /// (Damage) and for map and size changes (StructureNotify), and ask the
    /// app to repaint it all. Frames seen before keep their state.
    fn track_target(&self, owned: &[Owned], target: TargetBinding) -> Result<(), String> {
        for o in owned
            .iter()
            .filter(|o| o.owner == target && o.win.viewable && !o.win.hidden)
        {
            let w = &o.win;
            let client = [w.offset[0], w.offset[1], w.rect[2], w.rect[3]];
            self.track_drawable(w.frame,w.id,client)?;
        }
        Ok(())
    }

    fn track_drawable(&self,drawable:Window,client:Window,rect:[i32;4])->Result<(),String>{
        if self.paint.borrow().tracked(drawable){
            self.paint.borrow_mut().update_client(drawable,rect);
            return Ok(())
        }
        let c=&self.x.conn;
        let geo=c.get_geometry(drawable).map_err(e)?.reply().map_err(e)?;
        c.composite_redirect_window(drawable,composite::Redirect::AUTOMATIC).map_err(e)?.check().map_err(e)?;
        c.change_window_attributes(drawable,&ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY)).map_err(e)?;
        let damage=c.generate_id().map_err(e)?;
        c.damage_create(damage,drawable,damage::ReportLevel::BOUNDING_BOX).map_err(e)?;
        c.clear_area(true,client,0,0,0,0).map_err(e)?;
        self.redirected.borrow_mut().insert(drawable,damage);
        self.paint.borrow_mut().track(drawable,rect,[geo.width as i32,geo.height as i32]);
        Ok(())
    }

    /// Apply every pending Damage, map and configure event.
    fn pump(&self) -> Result<(), String> {
        self.x.conn.sync().map_err(e)?;
        while let Some(event) = self.x.conn.poll_for_event().map_err(e)? {
            let mut paint = self.paint.borrow_mut();
            match event {
                Event::DamageNotify(d) => {
                    paint.on_damage(
                        d.drawable,
                        [
                            d.area.x as i32,
                            d.area.y as i32,
                            d.area.width as i32,
                            d.area.height as i32,
                        ],
                    );
                    // Re-arm: with a bounding-box level the next report comes only after a subtract.
                    let _ = self.x.conn.damage_subtract(d.damage, x11rb::NONE, x11rb::NONE);
                }
                Event::MapNotify(m) => paint.on_map_change(m.window),
                Event::UnmapNotify(u) => paint.on_map_change(u.window),
                Event::ConfigureNotify(c) => paint.on_configure(c.window, c.width as i32, c.height as i32),
                Event::DestroyNotify(d) => {
                    paint.forget(d.window);
                    self.redirected.borrow_mut().remove(&d.window);
                }
                _ => {}
            }
        }
        self.x.conn.flush().map_err(e)
    }

    fn full(&self, plan: &CapturePlan) -> Result<Canvas, String> {
        let [x, y, w, h] = plan.region.map(|v| v.round() as i64);
        let root_visual = self.x.conn.setup().roots[self.x.screen].root_visual;
        let rgb = self
            .x
            .image(self.x.root, root_visual, x as i16, y as i16, w as u16, h as u16)?;
        Ok(Canvas {
            width: w as u32,
            height: h as u32,
            rgb,
        })
    }

    /// Paste only the target's own window pixmaps onto a black canvas.
    fn private(&mut self, target: TargetBinding, plan: &CapturePlan, display: [f64; 4]) -> Result<Canvas, String> {
        if !self.private_ok {
            return Err("no Composite or Damage".into());
        }
        let keep = plan.keep.as_deref().ok_or("Private mode without a window list")?;
        let owned = self.owned();
        self.track_target(&owned, target)?;
        self.pump()?;
        let sources = windows::private_sources(&owned, target, keep, display)?;
        let size = [plan.region[2].round() as u32, plan.region[3].round() as u32];
        let mut canvas = Canvas::black(size[0], size[1]);
        let mut reads = Vec::new();
        for w in &sources {
            // Not yet repainted since its pixmap was (re)made: its pixels may
            // be another window's. Leave it black.
            if !self.paint.borrow().painted(w.frame) {
                continue;
            }
            let visual = self
                .x
                .conn
                .get_window_attributes(w.frame)
                .map_err(e)?
                .reply()
                .map_err(e)?
                .visual;
            let pixmap = self.x.conn.generate_id().map_err(e)?;
            self.x
                .conn
                .composite_name_window_pixmap(w.frame, pixmap)
                .map_err(e)?
                .check()
                .map_err(e)?;
            let (cw, ch) = (
                w.rect[2].clamp(1, u16::MAX as i32) as u16,
                w.rect[3].clamp(1, u16::MAX as i32) as u16,
            );
            let rgb = self
                .x
                .image(pixmap, visual, w.offset[0] as i16, w.offset[1] as i16, cw, ch);
            let _ = self.x.conn.free_pixmap(pixmap);
            let rgb = rgb?;
            let clip = keep
                .iter()
                .map(|k| pixels::to_canvas(*k, plan.region, size))
                .find(|c| {
                    let r = pixels::to_canvas(w.rect.map(|v| v as f64), plan.region, size);
                    c[0] >= r[0] && c[1] >= r[1] && c[0] + c[2] <= r[0] + r[2] && c[1] + c[3] <= r[1] + r[3]
                })
                .ok_or("window outside the plan")?;
            let dx = (w.rect[0] as f64 - plan.region[0]).round() as i64;
            let dy = (w.rect[1] as f64 - plan.region[1]).round() as i64;
            reads.push((w.frame, (rgb, cw, ch, dx, dy, clip)));
        }
        // A resize or remap between the pump above and a read makes that read
        // a seed copy. Apply what arrived meanwhile; drop those windows.
        self.pump()?;
        let mut written = 0;
        for (rgb, cw, ch, dx, dy, clip) in self.paint.borrow().keep_painted(reads) {
            written += canvas.paste(&rgb, cw as u32, ch as u32, dx, dy, clip);
        }
        if written == 0 {
            return Err("no target pixels".into());
        }
        Ok(canvas)
    }
}

impl X11Capture {
    /// The frame before scaling and JPEG, with the owner it reports.
    pub fn grab_canvas(&mut self, display: u32, plan: &CapturePlan) -> Result<(Canvas, Option<TargetBinding>), String> {
        let bounds = self.display_bounds(display).ok_or("unknown display")?;
        match (plan.keep.is_some(), self.target) {
            (false, _) => Ok((self.full(plan)?, None)),
            // Private mode: built only from the target's windows. Any failure
            // means no frame, never a fallback to the full screen.
            (true, Some(t)) => Ok((self.private(t, plan, bounds)?, Some(t))),
            (true, None) => Err("Private mode without a bound target".into()),
        }
    }
}

impl Drop for X11Capture {
    fn drop(&mut self) {
        for (w, damage) in self.redirected.borrow_mut().drain() {
            let _ = self.x.conn.damage_destroy(damage);
            let _ = self
                .x
                .conn
                .composite_unredirect_window(w, composite::Redirect::AUTOMATIC);
        }
        let _ = self.x.conn.flush();
    }
}

impl Capture for X11Capture {
    fn desktop_available(&self)->bool{self.desktop_src.is_some()&&self.private_ok&&self.x.desktop_supported()}
    fn grab_desktop(&mut self,display:u32,plan:&CapturePlan)->Result<DesktopCapturedFrame,String>{self.desktop_canvas(display,plan)}
    fn desktop_snapshot(&mut self,display:u32,region:[f64;4])->Result<DesktopSnapshot,String>{self.desktop_snapshot_live(display,region)}
    fn displays(&self) -> Vec<DisplayInfo> {
        self.x
            .monitors()
            .iter()
            .enumerate()
            .map(|(i, m)| DisplayInfo {
                id: i as u32 + 1,
                width_pt: m[2],
                height_pt: m[3],
                scale: 1.0,
                origin: [m[0], m[1]],
            })
            .collect()
    }

    fn display_bounds(&self, display: u32) -> Option<[f64; 4]> {
        self.x.monitors().get(display.checked_sub(1)? as usize).copied()
    }

    fn windows(&self) -> Vec<WindowInfo> {
        let owned = self.owned();
        // A target window counts as on screen only once the app has drawn
        // over its whole pixmap after the redirect (Damage). Until then
        // Private mode sends no frame of it; on any X error, none at all.
        let tracked = self.target.is_some_and(|target| {
            self.private_ok && self.track_target(&owned, target).and_then(|_| self.pump()).is_ok()
        });
        let paint = self.paint.borrow();
        windows::private_infos(&owned, self.target, |frame| tracked && paint.painted(frame))
    }

    fn password_manager_windows(&self) -> Vec<[f64; 4]> {
        self.x.password_manager_windows()
    }

    fn grab(&mut self, display: u32, plan: &CapturePlan) -> Result<Frame, String> {
        let (mut canvas, owner) = self.grab_canvas(display, plan)?;
        // Password manager windows, before scaling and JPEG.
        let hide = plan.hidden_after_grab(|| self.x.password_manager_windows());
        black_out(&mut canvas.rgb, canvas.width, canvas.height, 3, plan.region, &hide);
        let canvas = canvas.fit_width(pixels::frame_width());
        Ok(Frame {
            jpeg: canvas.jpeg(pixels::JPEG_QUALITY)?,
            width: canvas.width,
            height: canvas.height,
            owner,
        })
    }
}

// ------------------------------------------------------------------ drive-mode input

/// XTest input for drive mode only: it moves the user's pointer and goes to
/// the focused window. Refuses while the user holds a modifier.
pub struct XTestInput {
    x: X11,
}

impl XTestInput {
    pub fn new(x: X11) -> Result<XTestInput, String> {
        x.conn
            .extension_information(x11rb::protocol::xtest::X11_EXTENSION_NAME)
            .map_err(e)?
            .ok_or("the X server lacks XTest")?;
        Ok(XTestInput { x })
    }

    fn user_holds_modifier(&self) -> Result<bool, String> {
        let keys = self.x.conn.query_keymap().map_err(e)?.reply().map_err(e)?.keys;
        for sym in keysyms::MODIFIERS {
            for (code, _) in self.x.keycodes_for(sym)? {
                if keys[(code / 8) as usize] & (1 << (code % 8)) != 0 {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn fake(&self, kind: u8, detail: u8, x: i16, y: i16) -> Result<(), String> {
        self.x
            .conn
            .xtest_fake_input(kind, detail, 0, self.x.root, x, y, 0)
            .map_err(e)?;
        Ok(())
    }

    fn key(&self, keysym: u32, press: bool) -> Result<(), String> {
        let kind = if press {
            xproto::KEY_PRESS_EVENT
        } else {
            xproto::KEY_RELEASE_EVENT
        };
        if let Some((code, shift)) = self.x.keycodes_for(keysym)?.into_iter().min_by_key(|(_, s)| *s) {
            let shift_code = if shift {
                self.x.keycodes_for(0xffe1)?.first().map(|(c, _)| *c)
            } else {
                None
            };
            if let (Some(s), true) = (shift_code, press) {
                self.fake(xproto::KEY_PRESS_EVENT, s, 0, 0)?;
            }
            self.fake(kind, code, 0, 0)?;
            if let (Some(s), false) = (shift_code, press) {
                self.fake(xproto::KEY_RELEASE_EVENT, s, 0, 0)?;
            }
            return Ok(());
        }
        // Not on the keyboard: borrow an unused keycode for this keysym, as
        // xdotool does, and give it back after the release.
        let (min, per, syms) = self.x.keyboard_map()?;
        let per_n = per.max(1) as usize;
        let spare = syms
            .chunks(per_n)
            .enumerate()
            .rev()
            .find(|(_, c)| c.iter().all(|s| *s == 0))
            .map(|(i, _)| min + i as u8)
            .ok_or("bad_command: no free keycode for this character")?;
        let set = |sym: u32| -> Result<(), String> {
            self.x
                .conn
                .change_keyboard_mapping(1, spare, per, &vec![sym; per_n])
                .map_err(e)?
                .check()
                .map_err(e)
        };
        if press {
            set(keysym)?;
            self.x.conn.sync().map_err(e)?;
            self.fake(kind, spare, 0, 0)?;
        } else {
            self.fake(kind, spare, 0, 0)?;
            self.x.conn.sync().map_err(e)?;
            set(0)?;
        }
        Ok(())
    }
}

impl Input for XTestInput {
    fn name(&self) -> &'static str {
        "xtest"
    }

    fn post(
        &mut self,
        events: &[PlannedEvent],
        mode: Mode,
        target: Option<TargetBinding>,
    ) -> Result<&'static str, String> {
        if mode != Mode::Drive {
            return input::ElementsOnly.post(events, mode, target);
        }
        if self.user_holds_modifier()? {
            return Err("bad_command: the user holds a modifier key".into());
        }
        for op in input::ops(events)? {
            match op {
                Op::Motion { x, y } => {
                    self.fake(xproto::MOTION_NOTIFY_EVENT, 0, x.floor() as i16, y.floor() as i16)?;
                }
                Op::Button { button, press } => {
                    let kind = if press {
                        xproto::BUTTON_PRESS_EVENT
                    } else {
                        xproto::BUTTON_RELEASE_EVENT
                    };
                    self.fake(kind, keysyms::x_button(button), 0, 0)?;
                }
                Op::Scroll { x_button, count } => {
                    for _ in 0..count {
                        self.fake(xproto::BUTTON_PRESS_EVENT, x_button, 0, 0)?;
                        self.fake(xproto::BUTTON_RELEASE_EVENT, x_button, 0, 0)?;
                    }
                }
                Op::Key { keysym, press } => self.key(keysym, press)?,
                Op::Sleep { ms } => {
                    self.x.conn.flush().map_err(e)?;
                    std::thread::sleep(std::time::Duration::from_millis(ms));
                }
            }
        }
        self.x.conn.sync().map_err(e)?;
        Ok("hid-events")
    }
}

// ------------------------------------------------------------------ monitor

/// Start the XInput2 raw-event monitor on its own connection and thread.
pub fn start_monitor(tx: Sender<monitor::Signal>) -> Result<(), String> {
    let x = X11::connect()?;
    let v = x.conn.xinput_xi_query_version(2, 2).map_err(e)?.reply().map_err(e)?;
    if (v.major_version, v.minor_version) < (2, 0) {
        return Err("the X server lacks XInput 2".into());
    }
    let escape: Vec<u32> = x
        .keycodes_for(keysyms::ESCAPE)?
        .into_iter()
        .map(|(c, _)| c as u32)
        .collect();
    let devices = x
        .conn
        .xinput_xi_query_device(0u16)
        .map_err(e)?
        .reply()
        .map_err(e)?
        .infos;
    let xtest: Vec<u16> = devices
        .iter()
        .filter(|d| monitor::is_xtest_device(&String::from_utf8_lossy(&d.name)))
        .map(|d| d.deviceid)
        .collect();
    let mask = xinput::XIEventMask::RAW_KEY_PRESS
        | xinput::XIEventMask::RAW_KEY_RELEASE
        | xinput::XIEventMask::RAW_BUTTON_PRESS
        | xinput::XIEventMask::RAW_BUTTON_RELEASE
        | xinput::XIEventMask::RAW_MOTION;
    // Raw events are selected on the root for all master devices (id 1).
    x.conn
        .xinput_xi_select_events(
            x.root,
            &[xinput::EventMask {
                deviceid: 1,
                mask: vec![mask],
            }],
        )
        .map_err(e)?
        .check()
        .map_err(e)?;
    std::thread::Builder::new()
        .name("freefall-xi2-monitor".into())
        .spawn(move || {
            let start = Instant::now();
            loop {
                let Ok(event) = x.conn.wait_for_event() else { return };
                let t = start.elapsed().as_secs_f64();
                let raw = match event {
                    Event::XinputRawKeyPress(r) | Event::XinputRawKeyRelease(r) => {
                        Some((r.event_type, r.detail, r.sourceid))
                    }
                    Event::XinputRawButtonPress(r) | Event::XinputRawButtonRelease(r) | Event::XinputRawMotion(r) => {
                        Some((r.event_type, r.detail, r.sourceid))
                    }
                    _ => None,
                };
                if let Some((kind, detail, source)) = raw
                    && let Some(u) = monitor::from_raw(kind, detail, source, &escape, &xtest, t)
                    && tx.send(monitor::Signal::User(u)).is_err()
                {
                    return; // the session ended
                }
            }
        })
        .map_err(|err| format!("monitor thread: {err}"))?;
    Ok(())
}


#[cfg(test)]
mod wm_proof_tests{
    use super::*;
    #[test]
    fn only_one_exact_opaque_wm_owned_sibling_strictly_below_is_accepted(){
        let r=DesktopRect{x:110,y:130,w:350,h:240};
        let wm=TargetBinding{pid:42,start_time:17};
        assert!(backing_matches(r,r,0,55,Some(wm),wm,true,None));
        assert!(!backing_matches(r,r,56,55,Some(wm),wm,true,None));
        assert!(!backing_matches(r,r,0,55,None,wm,true,None));
        assert!(!backing_matches(r,r,0,55,Some(TargetBinding{pid:42,start_time:18}),wm,true,None));
        assert!(!backing_matches(r,DesktopRect{w:349,..r},0,55,Some(wm),wm,true,None));
        assert!(!backing_matches(r,r,0,55,Some(wm),wm,false,None));
        assert!(!backing_matches(r,r,0,55,Some(wm),wm,true,Some(12)));
    }
}
