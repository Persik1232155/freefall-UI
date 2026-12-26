use freefall_client_core::backend::Capture;
use freefall_client_core::privacy::{CaptureScope,ProcessProbe,TargetBinding,plan_capture};
use freefall_linux::{proc::ProcProbe,x11::{X11,X11Capture}};
use std::{io::{self,Write},thread,time::{Duration,SystemTime,UNIX_EPOCH}};
fn millis()->u128{SystemTime::now().duration_since(UNIX_EPOCH).expect("clock").as_millis()}
fn main(){
    assert!(std::env::var("FREEFALL_VERIFY_GHOST").as_deref()==Ok("1"));
    assert!(std::env::var("DISPLAY").is_ok_and(|s|s.starts_with(':')));
    let root=std::env::var_os("FREEFALL_VERIFY_ROOT").expect("fixture root");assert!(std::path::Path::new(&root).is_dir());
    let pid:u32=std::env::args().nth(1).expect("fixture pid").parse().expect("pid");
    let cmd=std::fs::read(format!("/proc/{pid}/cmdline")).expect("fixture process");assert!(cmd.split(|b|*b==0).any(|v|v.ends_with(b"/verify-background-controls.py")));
    let binding=TargetBinding{pid,start_time:ProcProbe.start_time(pid).expect("fixture process")};
    let mut capture=X11Capture::new(X11::connect().expect("Xvfb"),Some(binding)).expect("private capture");
    let scope=CaptureScope::Private{display:1,binding,name:"synthetic fixture only".into()};
    let bounds=capture.display_bounds(1).expect("display");assert_eq!(bounds,[0.,0.,1280.,1024.]);
    let colors=[[133u8,173,205],[181,213,234]];
    for _ in 0..1800 {
        if ProcProbe.start_time(pid)!=Some(binding.start_time){return;}
        let begin=millis();
        if let Ok(plan)=plan_capture(&scope,bounds,&capture.windows()){
            if let Ok((canvas,owner))=capture.grab_canvas(1,&plan){
                assert_eq!(owner,Some(binding));
                let matches=canvas.rgb.chunks_exact(3).filter(|pixel|colors.iter().any(|c|pixel.iter().zip(c).all(|(a,b)|a.abs_diff(*b)<=8))).count();
                println!("{{\"begin\":{},\"end\":{},\"matches\":{}}}",begin,millis(),matches);io::stdout().flush().expect("flush");
            }
        }
        thread::sleep(Duration::from_millis(20));
    }
}
