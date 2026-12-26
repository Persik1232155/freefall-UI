use crate::consent::FreshDesktopRecipients;
use crate::desktop_observation::DesktopObservation;
use crate::desktop_scope::{DesktopScope,DesktopSnapshot,DesktopDispatch,DesktopActionKind,DesktopTarget,FocusIdentity};
use crate::privacy::ProcessProbe;
use crate::protocol::{DesktopConsent,DesktopScopeVersion};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Phase{LocalApproval,OwnedPending,AwaitingAck,Approved,Revoked}
pub struct DesktopSession{scope:DesktopScope,phase:Phase,session:Option<String>,snapshot:Option<DesktopSnapshot>,observation:Option<(u32,DesktopObservation)>}
impl DesktopSession{
    pub fn new(scope:DesktopScope)->Self{Self{scope,phase:Phase::LocalApproval,session:None,snapshot:None,observation:None}}
    pub fn bind_created(&mut self,session:&str,owner_verified:bool,scope:Option<DesktopScopeVersion>)->Result<(),String>{
        if self.phase!=Phase::LocalApproval||!owner_verified||scope!=Some(DesktopScopeVersion::V1)||session.is_empty()||session.len()>128||session.chars().any(char::is_control){self.revoke();return Err("desktop_scope_not_negotiated".into())}
        self.session=Some(session.to_owned());self.phase=Phase::OwnedPending;Ok(())
    }
    pub fn request_ack(&mut self,recipients:FreshDesktopRecipients)->Result<DesktopConsent,String>{
        if self.phase!=Phase::OwnedPending||recipients.run_id!=self.scope.run_id()||self.session.as_deref()!=Some(recipients.session.as_str()){self.revoke();return Err("desktop_recipient_consent_mismatch".into())}
        self.phase=Phase::AwaitingAck;Ok(DesktopConsent::approved())
    }
    pub fn accept_ack(&mut self,session:&str,_consent:DesktopConsent)->Result<(),String>{
        if self.phase!=Phase::AwaitingAck||self.session.as_deref()!=Some(session){self.revoke();return Err("desktop_consent_ack_mismatch".into())}
        self.phase=Phase::Approved;Ok(())
    }
    pub fn run_id(&self)->u64{self.scope.run_id()}
    pub fn allows_display(&self,display:u32)->bool{self.scope.allows_display(display)}
    pub fn permitted(&self)->bool{self.phase==Phase::Approved}
    fn require(&self)->Result<(),String>{if self.permitted(){Ok(())}else{Err("desktop_consent_required".into())}}
    pub fn revoke(&mut self){self.phase=Phase::Revoked;self.snapshot=None;self.observation=None;self.scope.stop()}
    pub fn record_frame(&mut self,sequence:u32,before:DesktopSnapshot,after:DesktopSnapshot,now_ms:u64)->Result<(),String>{
        self.require()?;
        if let Err(e)=self.scope.record_frame(sequence,before,after.clone(),now_ms){self.snapshot=None;self.observation=None;return Err(e)}
        self.snapshot=Some(after);Ok(())
    }
    pub fn record_observation(&mut self,sequence:u32,observation:DesktopObservation,now_ms:u64)->Result<(),String>{
        self.record_frame(sequence,observation.before.clone(),observation.after.clone(),now_ms)?;self.observation=Some((sequence,observation));Ok(())
    }
    pub fn reattest_observation(&mut self,observation:&DesktopObservation,now_ms:u64)->Result<bool,String>{
        self.require()?;
        let Some((seq,previous))=self.observation.as_ref() else{return Ok(false)};
        if !previous.identical(observation){return Ok(false)}
        self.scope.reattest_frame(*seq,observation.before.clone(),observation.after.clone(),now_ms)?;Ok(true)
    }
    pub fn observation(&self)->Option<(u32,&DesktopObservation)>{if self.permitted(){self.observation.as_ref().map(|(seq,o)|(*seq,o))}else{None}}
    pub fn keyboard_target(&self)->Option<DesktopTarget>{if self.permitted(){self.scope.keyboard_target()}else{None}}
    pub fn snapshot(&self)->Option<&DesktopSnapshot>{if self.permitted(){self.snapshot.as_ref()}else{None}}
    pub fn resolve_points(&mut self,sequence:u32,points:&[(f64,f64)],live:&DesktopSnapshot,probe:&dyn ProcessProbe,now_ms:u64,kind:DesktopActionKind)->Result<DesktopDispatch,String>{self.require()?;self.scope.resolve_points(sequence,points,live,probe,now_ms,kind)}
    pub fn resolve_element(&mut self,sequence:u32,owner:DesktopTarget,point:(f64,f64),live:&DesktopSnapshot,probe:&dyn ProcessProbe,now_ms:u64)->Result<DesktopDispatch,String>{self.require()?;self.scope.resolve_element(sequence,owner,point,live,probe,now_ms)}
    pub fn attest_keyboard_focus(&mut self,sequence:u32,focus:FocusIdentity,live:&DesktopSnapshot,probe:&dyn ProcessProbe,now_ms:u64)->Result<(),String>{self.require()?;self.scope.attest_keyboard_focus(sequence,focus,live,probe,now_ms)}
    pub fn resolve_keyboard(&mut self,sequence:u32,focus:FocusIdentity,live:&DesktopSnapshot,probe:&dyn ProcessProbe,now_ms:u64)->Result<DesktopDispatch,String>{self.require()?;self.scope.resolve_keyboard(sequence,focus,live,probe,now_ms)}
    pub fn validate_dispatch(&mut self,ticket:&DesktopDispatch,live:&DesktopSnapshot,probe:&dyn ProcessProbe,now_ms:u64,focus:Option<FocusIdentity>)->Result<DesktopTarget,String>{self.require()?;self.scope.validate_dispatch(ticket,live,probe,now_ms,focus)}
    pub fn finish_dispatch(&mut self,ticket:DesktopDispatch,delivered:bool)->Result<(),String>{self.require()?;self.scope.finish_dispatch(ticket,delivered)}
}
