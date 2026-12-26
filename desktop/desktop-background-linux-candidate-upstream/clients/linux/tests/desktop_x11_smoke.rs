#![cfg(target_os="linux")]
use freefall_client_core::{backend::{Backends,AxAction},desktop_observation,desktop_scope::{DesktopScope,request_desktop_approval},privacy::{CaptureScope,plan_capture}};
use freefall_linux::{ax::X11DesktopAx,atspi_dbus::DbusSource,input::DesktopElementsOnly,proc::ProcProbe,x11::{X11,X11Capture}};
#[test]
#[ignore]
fn exact_synthetic_two_window_scope(){
    let first=std::env::var("FREEFALL_X11_FIXTURE_A_PID").unwrap().parse::<u32>().unwrap();let second=std::env::var("FREEFALL_X11_FIXTURE_B_PID").unwrap().parse::<u32>().unwrap();
    let ptr=X11::connect().unwrap();let before_pointer=ptr.pointer().unwrap();
    let mut backends=Backends{capture:Box::new(X11Capture::new_desktop(X11::connect().unwrap(),DbusSource::connect_read_only().unwrap()).unwrap()),ax:Box::new(X11DesktopAx::new(DbusSource::connect_read_only().unwrap(),X11::connect().unwrap())),input:Box::new(DesktopElementsOnly),probe:Box::new(ProcProbe)};
    assert!(backends.capture.desktop_available());let bounds=backends.capture.display_bounds(1).unwrap();let plan=plan_capture(&CaptureScope::FullScreen{display:1},bounds,&[]).unwrap();
    let approval=request_desktop_approval(1,&[1],&mut |_|Some("ALLOW DESKTOP".into())).unwrap();let mut scope=DesktopScope::new(approval);
    for (i,pid) in [first,second].into_iter().enumerate(){
        let observation=desktop_observation::observe(&mut backends,1,&plan).expect("Exact X11 protected frame and AX table");
        assert_eq!(observation.after.windows.iter().filter(|w|w.eligible).count(),2);
        assert!(observation.after.windows.iter().any(|w|!w.eligible));
        if i==0{std::fs::write(std::env::var("FREEFALL_X11_FRAME").unwrap(),&observation.frame.jpeg).unwrap();}
        let entry=observation.elements.iter().find(|e|e.target.binding.pid==pid&&e.native.title.as_deref()==Some("Fixture action")&&e.native.role=="button").expect("Owner-qualified fixture button").clone();
        let seq=i as u32+1;let time=i as u64*1000;let m=observation.mapping;let point=m.to_global(entry.native.x+entry.native.w/2,entry.native.y+entry.native.h/2).unwrap();
        scope.record_frame(seq,observation.before,observation.after.clone(),time).unwrap();let live=backends.capture.desktop_snapshot(1,plan.region).unwrap();
        let ticket=scope.resolve_element(seq,entry.target,point,&live,backends.probe.as_ref(),time+1).unwrap();scope.validate_dispatch(&ticket,&live,backends.probe.as_ref(),time+2,None).unwrap();
        assert_eq!(backends.ax.act_desktop(&ticket,&entry.native,&AxAction::Press,m,&live).unwrap(),"ax-press");scope.finish_dispatch(ticket,true).unwrap();assert_eq!(ptr.pointer().unwrap(),before_pointer);
    }
    scope.stop();assert!(!scope.allows_display(1));println!("X11_DESKTOP_TWO_ROOTS_NATIVE_PASS");
}
