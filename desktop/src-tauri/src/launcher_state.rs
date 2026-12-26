#[derive(Default, Debug)]
pub struct LauncherState {
    generation: u64,
    opened: bool,
    closing: bool,
    pending: Option<u64>,
    active_id: Option<u64>,
    highest_run: u64,
}
impl LauncherState {
    pub fn open(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1).max(1);
        self.opened = true;
        self.closing = false;
        self.pending = None;
        self.active_id = None;
        self.generation
    }
    pub fn current(&self) -> Option<u64> { self.opened.then_some(self.generation) }
    pub fn close(&mut self) -> Option<u64> {
        let generation = self.current();
        self.opened = false;
        self.closing = false;
        self.pending = None;
        generation
    }
    pub fn accepts(&self, generation: u64) -> bool { self.current() == Some(generation) && !self.closing }
    pub fn can_submit(&self,generation:u64)->bool{self.accepts(generation)&&self.pending.is_none()&&self.active_id.is_none()}
    pub fn question(&mut self, generation: u64, id: u64) -> bool {
        if !self.accepts(generation) || id == 0 || self.pending.is_some() { return false; }
        self.pending = Some(id);
        true
    }
    pub fn pending(&self) -> bool { self.pending.is_some() }
    pub fn answer(&mut self, generation: u64, id: u64) -> bool {
        if !self.accepts(generation) || self.pending != Some(id) { return false; }
        self.pending = None;
        true
    }
    pub fn clear_question(&mut self,generation:u64,id:u64)->bool{
        if self.current()!=Some(generation)||self.pending!=Some(id){return false}
        self.pending=None;true
    }
    pub fn stop_and_close(&mut self) {
        self.closing = true;
        self.pending = None;
    }
    pub fn state(&mut self, id:u64,status:&str)->bool{
        if id==0{return false}
        match status {
            "starting" => {if self.active_id==Some(id){return true}if self.active_id.is_some()||id<=self.highest_run{return false}self.highest_run=id;self.active_id=Some(id);true},
            "running"|"awaiting-consent"|"stopping" => self.active_id==Some(id),
            "stopped"|"exited"|"error" => {
                if self.active_id!=Some(id){return false}
                self.active_id=None;self.pending=None;true
            },
            _=>false
        }
    }
    pub fn closing(&self)->bool{self.closing}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn generation_and_single_question(){
        let mut s=LauncherState::default();let a=s.open();
        assert!(s.can_submit(a));assert!(s.question(a,7));assert!(!s.can_submit(a));assert!(!s.question(a,8));
        assert!(!s.answer(a,8));assert!(s.answer(a,7));assert!(!s.answer(a,7));assert!(s.can_submit(a));
        assert_eq!(s.close(),Some(a));let b=s.open();assert_ne!(a,b);assert!(!s.question(a,9));assert!(s.question(b,9));assert!(!s.clear_question(a,9));assert!(s.clear_question(b,9));
    }
    #[test]fn stopped_or_stale_task_cannot_reopen_owned_question(){
        let mut s=LauncherState::default();let gen=s.open();
        assert!(s.state(4,"starting"));assert!(!s.can_submit(gen));assert!(s.state(4,"awaiting-consent"));assert!(s.question(gen,1));
        s.stop_and_close();assert!(!s.answer(gen,1));assert!(!s.accepts(gen));assert!(!s.state(3,"error"));assert!(s.state(4,"stopped"));assert!(s.closing());assert_eq!(s.close(),Some(gen));assert!(!s.state(4,"starting"));
        let next=s.open();assert!(s.can_submit(next));assert!(s.state(5,"starting"));assert!(!s.state(4,"exited"));assert!(s.state(5,"error"));assert!(!s.state(5,"starting"));assert!(s.can_submit(next));
    }
}
