//! The core's `Accessibility` over AT-SPI: read the bound target's tree, and
//! act on its elements without the pointer (Action, Component.GrabFocus,
//! EditableText). Generic over the D-Bus seam so it is tested on any OS.

use freefall_client_core::backend::{Accessibility, AxAction};
use freefall_client_core::privacy::{AxNode, ProcessProbe, SECURE_ROLE, TargetBinding};
use freefall_client_core::protocol::AxElement;

use crate::atspi::{self, Listed, PRESS_ACTIONS, Source};

pub struct AtspiAx<S: Source> {
    pub src: S,
    probe: Box<dyn ProcessProbe>,
    /// Objects behind the last tree read (the session re-reads right before acting).
    listed: Vec<Listed>,
    last_target: Option<TargetBinding>,
}

impl<S: Source> AtspiAx<S> {
    pub fn new(src: S, probe: Box<dyn ProcessProbe>) -> Self {
        AtspiAx {
            src,
            probe,
            listed: Vec::new(),
            last_target: None,
        }
    }
}

impl<S: Source> Accessibility for AtspiAx<S> {
    fn tree(&mut self, target: TargetBinding, region: [f64; 4], frame: [u32; 2]) -> Result<Vec<AxNode>, String> {
        let (roots, listed) = atspi::read_tree(&mut self.src, target, self.probe.as_ref(), region, frame)?;
        self.listed = listed;
        self.last_target = Some(target);
        Ok(roots)
    }

    fn act(&mut self, target: TargetBinding, element: &AxElement, action: &AxAction) -> Result<&'static str, String> {
        if self.last_target != Some(target) || self.probe.start_time(target.pid) != Some(target.start_time) {
            return Err("stale_target".into());
        }
        let rect = [element.x, element.y, element.w, element.h];
        let found = atspi::find(
            &self.listed,
            &element.role,
            element.title.as_ref(),
            element.label.as_ref(),
            rect,
        )
        .ok_or("stale_target")?
        .obj
        .clone();
        if element.role == SECURE_ROLE {
            // A password field: focus only. Its text is never read or set
            // through AT-SPI; the session types keys after the user's yes.
            return match action {
                AxAction::Press | AxAction::Focus => self.src.grab_focus(&found).map(|_| "ax-focus"),
                AxAction::Insert(_) => Err("bad_command: a password field is never typed into by element".into()),
            };
        }
        match action {
            AxAction::Press => self.src.do_action(&found, &PRESS_ACTIONS).map(|_| "ax-press"),
            AxAction::Focus => self.src.grab_focus(&found).map(|_| "ax-focus"),
            AxAction::Insert(text) => self.src.insert_text(&found, text).map(|_| "ax-insert"),
        }
    }
}

#[cfg(target_os="linux")]
use freefall_client_core::desktop_scope::{DesktopTarget,DesktopSnapshot};
#[cfg(target_os="linux")]
use crate::x11::AxWindowProof;

#[cfg(target_os="linux")]
#[derive(Default)]
struct AxMappings{
    snapshot:Option<DesktopSnapshot>,
    roots:std::collections::HashMap<u64,(AxWindowProof,atspi::ObjRef)>,
}
#[cfg(target_os="linux")]
impl AxMappings{
    fn remember(&mut self,snapshot:&DesktopSnapshot,target:DesktopTarget,proof:AxWindowProof,root:atspi::ObjRef)->Result<(),String>{
        if self.snapshot.as_ref()!=Some(snapshot){self.roots.clear();self.snapshot=Some(snapshot.clone())}
        let entry=(proof,root);
        if self.roots.get(&target.window_id).is_some_and(|prior|prior!=&entry){return Err("desktop_target_stale".into())}
        self.roots.insert(target.window_id,entry);
        Ok(())
    }
    fn matches(&self,snapshot:&DesktopSnapshot,target:DesktopTarget,proof:&AxWindowProof,root:&atspi::ObjRef)->bool{
        self.snapshot.as_ref()==Some(snapshot)&&self.roots.get(&target.window_id).is_some_and(|entry|&entry.0==proof&&&entry.1==root)
    }
}
#[cfg(target_os="linux")]
pub struct X11DesktopAx{src:crate::atspi_dbus::DbusSource,x:crate::x11::X11,probe:crate::proc::ProcProbe,mappings:AxMappings}
#[cfg(target_os="linux")]
impl X11DesktopAx{
    pub fn new(src:crate::atspi_dbus::DbusSource,x:crate::x11::X11)->Self{Self{src,x,probe:crate::proc::ProcProbe,mappings:AxMappings::default()}}
    fn verified_tree(&mut self,target:DesktopTarget,expected:&DesktopSnapshot,region:[f64;4],frame:[u32;2])->Result<(Vec<AxNode>,Vec<Listed>,AxWindowProof,atspi::ObjRef),String>{
        let proof=self.x.ax_window_proof(target,expected)?;
        let (tree,listed,root)=atspi::read_window_tree_at(&mut self.src,target,proof.outer,&self.probe,region,frame)?;
        let second=self.x.desktop_snapshot(expected.display,region,&mut self.src)?;
        if &second!=expected||self.x.ax_window_proof(target,&second)?!=proof||atspi::exact_window_root_at(&mut self.src,proof.outer,&self.probe,proof.outer.rect!=target.rect)?!=root{return Err("desktop_target_stale".into())}
        Ok((tree,listed,proof,root))
    }
}
#[cfg(target_os="linux")]
impl Accessibility for X11DesktopAx{
    fn tree(&mut self,_:TargetBinding,_:[f64;4],_:[u32;2])->Result<Vec<AxNode>,String>{Err("desktop_elements_require_exact_window".into())}
    fn act(&mut self,_:TargetBinding,_:&AxElement,_:&AxAction)->Result<&'static str,String>{Err("desktop_elements_require_exact_window".into())}
    fn tree_desktop(&mut self,target:DesktopTarget,region:[f64;4],frame:[u32;2])->Result<Vec<AxNode>,String>{
        let snapshot=self.x.desktop_snapshot(1,region,&mut self.src)?;
        let (tree,_,proof,root)=self.verified_tree(target,&snapshot,region,frame)?;
        self.mappings.remember(&snapshot,target,proof,root)?;
        Ok(tree)
    }
    fn act_desktop(&mut self,ticket:&freefall_client_core::desktop_scope::DesktopDispatch,element:&AxElement,action:&AxAction,mapping:freefall_client_core::plan::Mapping,expected:&DesktopSnapshot)->Result<&'static str,String>{
        use freefall_client_core::{desktop_scope::DesktopActionKind,privacy::element_table,desktop_observation::exact_element_target};
        if ticket.kind()!=DesktopActionKind::Element||element.role==SECURE_ROLE||element.enabled==Some(false){return Err("desktop_target_not_allowed".into())}
        let target=ticket.target();let first=self.x.desktop_snapshot(expected.display,mapping.region,&mut self.src)?;if &first!=expected||first.target_at_points(ticket.points(),&self.probe)?!=target||exact_element_target(element,mapping,&first,target.binding,&self.probe)?!=target{return Err("desktop_target_stale".into())}
        let (tree,listed,proof,root)=self.verified_tree(target,expected,mapping.region,mapping.frame)?;
        if !self.mappings.matches(expected,target,&proof,&root){return Err("desktop_target_stale".into())}
        let table=element_table(&tree,target.binding,mapping.frame).0;let mut matches=table.iter().filter(|e|*e==element);if matches.next().is_none()||matches.next().is_some(){return Err("desktop_target_stale".into())}
        let rect=[element.x,element.y,element.w,element.h];let mut matches=listed.iter().filter(|l|l.role==element.role&&l.title==element.title&&l.label==element.label&&l.rect==rect);let obj=matches.next().ok_or("desktop_target_stale")?.obj.clone();if matches.next().is_some()||self.src.pid(&obj.bus)!=Some(target.binding.pid){return Err("desktop_target_stale".into())}
        let pre=self.src.window_info(&obj)?;
        if pre.secure()||!atspi::inside_client(&pre,target.rect)||!atspi::has_state(&pre.states,atspi::state::SHOWING)||!atspi::has_state(&pre.states,atspi::state::ENABLED){return Err("desktop_target_not_allowed".into())}
        let info=self.src.info(&obj)?;
        if info.extents!=pre.extents||info.extents.map(|e|atspi::to_frame(e,mapping.region,mapping.frame))!=Some(rect)||info.secure()||!atspi::has_state(&info.states,atspi::state::SHOWING)||!atspi::has_state(&info.states,atspi::state::ENABLED){return Err("desktop_target_not_allowed".into())}
        let second=self.x.desktop_snapshot(expected.display,mapping.region,&mut self.src)?;if &second!=expected||second.target_at_points(ticket.points(),&self.probe)?!=target||exact_element_target(element,mapping,&second,target.binding,&self.probe)?!=target||self.x.ax_window_proof(target,&second)?!=proof||atspi::exact_window_root_at(&mut self.src,proof.outer,&self.probe,proof.outer.rect!=target.rect)?!=root||self.probe.start_time(target.binding.pid)!=Some(target.binding.start_time){return Err("desktop_target_stale".into())}
        let final_info=self.src.window_info(&obj)?;
        if self.src.pid(&obj.bus)!=Some(target.binding.pid)||final_info.extents!=info.extents||final_info.role!=info.role||final_info.secure()||!atspi::has_state(&final_info.states,atspi::state::SHOWING)||!atspi::has_state(&final_info.states,atspi::state::ENABLED){return Err("desktop_target_stale".into())}
        match action{
            AxAction::Press if matches!(element.role.as_str(),"button"|"checkbox"|"radio"|"link"|"tab"|"menuitem"|"row"|"cell")=>self.src.do_action(&obj,&["click","press","activate","toggle"]).map(|_|"ax-press"),
            AxAction::Insert(text) if element.role=="field"&&info.has("EditableText")&&!text.is_empty()&&text.chars().count()<=128&&!text.chars().any(|c|c.is_control())=>self.src.insert_text(&obj,text).map(|_|"ax-insert"),
            _=>Err("desktop_action_unsupported".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atspi::tests::{Alive, FakeBus, obj};
    use freefall_client_core::privacy::element_table;
    use std::collections::HashMap;

    #[cfg(target_os="linux")]
    #[test]
    fn desktop_mapping_cannot_switch_root_or_frame_without_a_new_snapshot(){
        use freefall_client_core::desktop_scope::{DesktopRect,DesktopWindow};
        let rect=DesktopRect{x:0,y:0,w:300,h:200};
        let binding=TargetBinding{pid:10,start_time:7};
        let target=DesktopTarget{window_id:12,binding,rect};
        let snap=DesktopSnapshot{display:1,region:rect,complete:true,windows:vec![DesktopWindow{id:12,owner:Some(binding),rect,eligible:true}]};
        let proof=AxWindowProof::direct(target).unwrap();
        let root=obj(":1.5","/w");
        let mut m=AxMappings::default();
        m.remember(&snap,target,proof.clone(),root.clone()).unwrap();
        assert!(m.matches(&snap,target,&proof,&root));
        assert!(m.remember(&snap,target,proof.clone(),obj(":1.5","/replacement")).is_err());
        let mismatch=AxWindowProof::direct(DesktopTarget{rect:DesktopRect{x:1,..rect},..target}).unwrap();
        assert!(m.remember(&snap,target,mismatch,root.clone()).is_err());
        let mut stale=snap.clone();stale.windows[0].rect.x=1;
        assert!(!m.matches(&stale,target,&proof,&root));
    }

    #[test]
    fn acts_on_the_listed_object_and_refuses_stale_ones() {
        let target = TargetBinding { pid: 10, start_time: 7 };
        let mut ax = AtspiAx::new(FakeBus::fixture(), Box::new(Alive(HashMap::from([(10, 7)]))));
        let region = [100.0, 100.0, 400.0, 300.0];
        let roots = ax.tree(target, region, [400, 300]).unwrap();
        let (table, _) = element_table(&roots, target, [400, 300]);
        let go = table.iter().find(|e| e.title.as_deref() == Some("Go")).unwrap().clone();
        let name = table
            .iter()
            .find(|e| e.title.as_deref() == Some("Name"))
            .unwrap()
            .clone();
        assert_eq!(ax.act(target, &go, &AxAction::Press), Ok("ax-press"));
        assert_eq!(ax.act(target, &name, &AxAction::Focus), Ok("ax-focus"));
        assert_eq!(ax.act(target, &name, &AxAction::Insert("hi".into())), Ok("ax-insert"));
        assert_eq!(
            ax.src.acted,
            vec![
                ("press".into(), obj(":1.5", "/go")),
                ("focus".into(), obj(":1.5", "/name")),
                ("insert hi".into(), obj(":1.5", "/name"))
            ]
        );
        let mut moved = go.clone();
        moved.x += 5;
        assert_eq!(ax.act(target, &moved, &AxAction::Press), Err("stale_target".into()));
        let other = TargetBinding { pid: 20, start_time: 9 };
        assert_eq!(ax.act(other, &go, &AxAction::Press), Err("stale_target".into()));
        // A password field is listed by role and frame only: focus and
        // press only focus it; it is never typed into through AT-SPI (the
        // session posts keys after the user's yes).
        let pw = table.iter().find(|e| e.role == "password").unwrap().clone();
        assert_eq!((pw.title.as_ref(), pw.value.as_ref()), (None, None));
        ax.src.acted.clear();
        assert_eq!(ax.act(target, &pw, &AxAction::Focus), Ok("ax-focus"));
        assert_eq!(ax.act(target, &pw, &AxAction::Press), Ok("ax-focus"));
        assert!(ax.act(target, &pw, &AxAction::Insert("x".into())).is_err());
        assert_eq!(
            ax.src.acted,
            vec![
                ("focus".into(), obj(":1.5", "/pw")),
                ("focus".into(), obj(":1.5", "/pw"))
            ]
        );
        // The old named row is not there.
        let named = AxElement {
            role: "field".into(),
            title: Some("Password".into()),
            ..pw
        };
        assert_eq!(
            ax.act(target, &named, &AxAction::Insert("x".into())),
            Err("stale_target".into())
        );
    }
}
