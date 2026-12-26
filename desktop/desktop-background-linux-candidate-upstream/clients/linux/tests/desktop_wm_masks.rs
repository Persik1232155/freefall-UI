use freefall_client_core::desktop_scope::DesktopRect;
use freefall_client_core::privacy::{ProcessProbe,TargetBinding};
use freefall_linux::desktop_scope::{X11Surface,WindowPixels,snapshot_from_root_stack,compose_visible_app_pixels};

struct Probe;
impl ProcessProbe for Probe{
    fn start_time(&self,pid:u32)->Option<u64>{matches!(pid,11|22).then_some(u64::from(pid)+10)}
}
fn rect(x:i64,y:i64,w:u32,h:u32)->DesktopRect{DesktopRect{x,y,w,h}}
fn direct(id:u32,pid:u32,r:DesktopRect)->X11Surface{
    X11Surface{root_child:id,client:Some(id),client_rect:Some(r),frame_masks:Vec::new(),xres_pid:Some(pid),claimed_pid:Some(pid),atspi_pid:Some(pid),start_time:Probe.start_time(pid),rect:r,viewable:true,owner_verified:true,opaque_rectangular:true,protected:false}
}
fn fixtures()->(DesktopRect,X11Surface,X11Surface){
    let screen=rect(0,0,100,100);
    let a=direct(1,11,screen);
    let mut b=direct(2,22,rect(20,20,60,60));
    b.client=Some(3);
    b.client_rect=Some(rect(25,35,50,40));
    b.frame_masks=vec![(4,rect(22,28,56,48))];
    (screen,a,b)
}
fn pixel(id:u64,pid:u32,r:DesktopRect,v:u8)->WindowPixels{
    WindowPixels{window_id:id,owner:TargetBinding{pid,start_time:Probe.start_time(pid).unwrap()},rect:r,rgb:vec![v;r.w as usize*r.h as usize*3]}
}
fn rgb_at(rgb:&[u8],x:usize,y:usize)->[u8;3]{rgb[(y*100+x)*3..(y*100+x)*3+3].try_into().unwrap()}

#[test]
fn decorated_frame_masks_only_client_and_cannot_receive_actions(){
    let (screen,a,b)=fixtures();
    let snap=snapshot_from_root_stack(1,screen,&[a.clone(),b.clone()],true,&Probe).unwrap();
    assert_eq!(snap.windows.iter().map(|w|(w.id,w.eligible)).collect::<Vec<_>>(),vec![(3,true),(4,false),(2,false),(1,true)]);
    assert_eq!(snap.target_at_points(&[(30.0,40.0)],&Probe).unwrap().window_id,3);
    assert_eq!(snap.target_at_points(&[(10.0,10.0)],&Probe).unwrap().window_id,1);
    assert!(snap.target_at_points(&[(24.0,30.0)],&Probe).is_err());
    assert!(snap.target_at_points(&[(10.0,10.0),(85.0,85.0)],&Probe).is_err());
    let data=[pixel(1,11,screen,17),pixel(3,22,b.client_rect.unwrap(),92)];
    let rgb=compose_visible_app_pixels(&snap,&snap,&data,&Probe).unwrap();
    assert_eq!(rgb_at(&rgb,10,10),[17;3]);
    assert_eq!(rgb_at(&rgb,30,40),[92;3]);
    assert_eq!(rgb_at(&rgb,24,30),[0;3]);
    assert_eq!(rgb_at(&rgb,79,79),[0;3]);
}

#[test]
fn ambiguous_protected_or_wrong_owner_blocks_entire_frame(){
    let (screen,a,b)=fixtures();
    let mut bad=b.clone();bad.claimed_pid=Some(11);
    for f in [bad,{let mut f=b.clone();f.protected=true;f},{let mut f=b.clone();f.opaque_rectangular=false;f}]{
        let snap=snapshot_from_root_stack(1,screen,&[a.clone(),f],true,&Probe).unwrap();
        assert_eq!(snap.windows.iter().map(|w|(w.id,w.eligible)).collect::<Vec<_>>(),vec![(2,false),(1,true)]);
        assert!(snap.target_at_points(&[(30.0,40.0)],&Probe).is_err());
        let rgb=compose_visible_app_pixels(&snap,&snap,&[pixel(1,11,screen,17)],&Probe).unwrap();
        assert_eq!(rgb_at(&rgb,30,40),[0;3]);
    }
}

#[test]
fn stale_reparent_clipped_chain_and_incomplete_stack_refuse(){
    let (screen,a,b)=fixtures();
    let snap=snapshot_from_root_stack(1,screen,&[a.clone(),b.clone()],true,&Probe).unwrap();
    let mut changed=b.clone();changed.frame_masks[0].0=9;
    let other=snapshot_from_root_stack(1,screen,&[a.clone(),changed],true,&Probe).unwrap();
    assert_ne!(snap,other);
    assert!(compose_visible_app_pixels(&snap,&other,&[pixel(1,11,screen,17),pixel(3,22,b.client_rect.unwrap(),92)],&Probe).is_err());
    let mut clipped=b.clone();clipped.client_rect=Some(rect(10,10,50,40));
    assert!(snapshot_from_root_stack(1,screen,&[a.clone(),clipped],true,&Probe).is_err());
    let mut duplicate=b.clone();duplicate.frame_masks[0].0=1;
    assert!(snapshot_from_root_stack(1,screen,&[a.clone(),duplicate],true,&Probe).is_err());
    assert!(snapshot_from_root_stack(1,screen,&[a,b],false,&Probe).is_err());
}
