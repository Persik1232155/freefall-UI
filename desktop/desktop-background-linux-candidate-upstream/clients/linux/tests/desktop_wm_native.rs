#![cfg(target_os="linux")]
use freefall_client_core::{backend::{Backends,AxAction},desktop_observation,desktop_scope::{DesktopRect,DesktopScope,request_desktop_approval},privacy::{CaptureScope,plan_capture}};
use freefall_linux::{ax::X11DesktopAx,atspi_dbus::DbusSource,input::DesktopElementsOnly,proc::ProcProbe,x11::{X11,X11Capture}};
use x11rb::{connection::Connection,protocol::xproto::{AtomEnum,ConnectionExt as _,CreateWindowAux,ConfigureWindowAux,StackMode,WindowClass,ImageFormat,ImageOrder},wrapper::ConnectionExt as _};
use serde_json::json;
use std::{time::Duration,path::Path};
fn contains(r:DesktopRect,x:i64,y:i64)->bool{x>=r.x&&y>=r.y&&x<r.x+i64::from(r.w)&&y<r.y+i64::from(r.h)}
fn count(path:&str)->u64{serde_json::from_slice::<serde_json::Value>(&std::fs::read(path).unwrap()).unwrap()["count"].as_u64().unwrap()}
fn rect(conn:&x11rb::rust_connection::RustConnection,id:u32,root:u32)->DesktopRect{
    let g=conn.get_geometry(id).unwrap().reply().unwrap();
    let t=conn.translate_coordinates(id,root,0,0).unwrap().reply().unwrap();
    let b=i64::from(g.border_width);
    DesktopRect{x:i64::from(t.dst_x)-b,y:i64::from(t.dst_y)-b,w:u32::from(g.width)+2*u32::from(g.border_width),h:u32::from(g.height)+2*u32::from(g.border_width)}
}
fn raw_x11_patch(conn:&x11rb::rust_connection::RustConnection,root:u32,window:u32,center:(i64,i64))->Vec<[u8;3]>{
    let setup=conn.setup();
    assert_eq!(setup.image_byte_order,ImageOrder::LSB_FIRST);
    let format=setup.pixmap_formats.iter().filter(|f|f.depth==24).collect::<Vec<_>>();
    assert_eq!(format.len(),1);
    assert_eq!((format[0].bits_per_pixel,format[0].scanline_pad),(32,32));
    let screen=setup.roots.iter().find(|s|s.root==root).unwrap();
    let g=conn.get_geometry(window).unwrap().reply().unwrap();
    assert_eq!((g.root,g.depth),(root,24));
    let visual_id=conn.get_window_attributes(window).unwrap().reply().unwrap().visual;
    let visual=screen.allowed_depths.iter().filter(|d|d.depth==24).flat_map(|d|d.visuals.iter()).find(|v|v.visual_id==visual_id).unwrap();
    assert_eq!((visual.red_mask,visual.green_mask,visual.blue_mask),(0xff0000,0x00ff00,0x0000ff));
    let image=conn.get_image(ImageFormat::Z_PIXMAP,window,(center.0-3).try_into().unwrap(),(center.1-3).try_into().unwrap(),7,7,u32::MAX).unwrap().reply().unwrap();
    assert_eq!((image.depth,image.visual),(24,visual_id));
    assert_eq!(image.data.len(),7*7*4);
    image.data.chunks_exact(4).map(|p|[p[2],p[1],p[0]]).collect()
}
fn local_pid(conn:&x11rb::rust_connection::RustConnection,id:u32)->Option<u32>{
    use x11rb::protocol::res::{self,ConnectionExt as _};
    let r=conn.res_query_client_ids(&[res::ClientIdSpec{client:id,mask:res::ClientIdMask::LOCAL_CLIENT_PID}]).ok()?.reply().ok()?;
    let mut ids=r.ids.iter().filter(|v|v.spec.mask==res::ClientIdMask::LOCAL_CLIENT_PID&&v.value.len()==1);
    let p=*ids.next()?.value.first()?;
    (p!=0&&ids.next().is_none()).then_some(p)
}
fn overlap(a:DesktopRect,b:DesktopRect)->bool{a.x<b.x+i64::from(b.w)&&b.x<a.x+i64::from(a.w)&&a.y<b.y+i64::from(b.h)&&b.y<a.y+i64::from(a.h)}
fn probe_window(conn:&x11rb::rust_connection::RustConnection,id:u32,root:u32)->serde_json::Value{
    use x11rb::protocol::shape::{self,ConnectionExt as _};
    let a=conn.get_window_attributes(id).unwrap().reply().unwrap();
    let g=conn.get_geometry(id).unwrap().reply().unwrap();
    let r=rect(conn,id,root);
    let opacity=conn.intern_atom(true,b"_NET_WM_WINDOW_OPACITY").unwrap().reply().unwrap().atom;
    let op=if opacity==0{None}else{conn.get_property(false,id,opacity,AtomEnum::CARDINAL,0,2).ok().and_then(|q|q.reply().ok()).map(|r|json!({"type":r.type_,"format":r.format,"remaining":r.bytes_after,"values":r.value32().map(|v|v.collect::<Vec<_>>())}))};
    let shape=|kind|conn.shape_get_rectangles(id,kind).ok().and_then(|q|q.reply().ok()).map(|r|r.rectangles.iter().map(|r|[i64::from(r.x),i64::from(r.y),i64::from(r.width),i64::from(r.height)]).collect::<Vec<_>>());
    json!({"id":id,"pid":local_pid(conn,id),"rect":[r.x,r.y,i64::from(r.w),i64::from(r.h)],"map":format!("{:?}",a.map_state),"class":format!("{:?}",a.class),"override_redirect":a.override_redirect,"depth":g.depth,"border":g.border_width,"bounding_shape":shape(shape::SK::BOUNDING),"input_shape":shape(shape::SK::INPUT),"opacity":op})
}
fn diagnose(conn:&x11rb::rust_connection::RustConnection,root:u32,ids:[u32;2],frames:[u32;2],pids:[u32;2],src:&mut DbusSource){
    use freefall_client_core::{privacy::{ProcessProbe,TargetBinding},desktop_scope::DesktopTarget};
    use freefall_linux::atspi::{self,Source};
    let check=conn.intern_atom(true,b"_NET_SUPPORTING_WM_CHECK").unwrap().reply().unwrap().atom;
    let wm=conn.get_property(false,root,check,AtomEnum::WINDOW,0,2).unwrap().reply().unwrap().value32().unwrap().next().unwrap();
    println!("NATIVE_WM_OWNER {}",json!({"check":probe_window(conn,wm,root),"self_check":conn.get_property(false,wm,check,AtomEnum::WINDOW,0,2).unwrap().reply().unwrap().value32().unwrap().collect::<Vec<_>>()}));
    for i in 0..2{
        let id=ids[i];let frame=frames[i];let pid=pids[i];let client_rect=rect(conn,id,root);
        let mut child=id;
        println!("NATIVE_WM_CLIENT_NATIVE {}",probe_window(conn,id,root));
        while child!=frame{
            let parent=conn.query_tree(child).unwrap().reply().unwrap().parent;
            let order=conn.query_tree(parent).unwrap().reply().unwrap().children;
            let position=order.iter().position(|v|*v==child).unwrap();
            let siblings=order.iter().enumerate().filter(|(_,s)|**s!=child).filter_map(|(index,s)|{
                let a=conn.get_window_attributes(*s).ok()?.reply().ok()?;
                if a.map_state!=x11rb::protocol::xproto::MapState::VIEWABLE||!overlap(rect(conn,*s,root),client_rect){return None}
                Some(json!({"position":index,"strictly_below_client":index<position,"window":probe_window(conn,*s,root)}))
            }).collect::<Vec<_>>();
            println!("NATIVE_WM_PARENT_STACK {}",json!({"client":id,"parent":probe_window(conn,parent,root),"child_position_bottom_to_top":position,"child_count":order.len(),"overlapping_viewable_siblings":siblings}));
            child=parent;
        }
        let mut pending=vec![id];let mut descendants=Vec::new();
        while let Some(d)=pending.pop(){for c in conn.query_tree(d).unwrap().reply().unwrap().children{
            let a=conn.get_window_attributes(c).unwrap().reply().unwrap();
            if a.map_state==x11rb::protocol::xproto::MapState::VIEWABLE{descendants.push(probe_window(conn,c,root))}
            pending.push(c);
        }}
        let binding=TargetBinding{pid,start_time:ProcProbe.start_time(pid).unwrap()};
        let target=DesktopTarget{window_id:u64::from(id),binding,rect:client_rect};
        let apps=atspi::target_apps(src,binding,&ProcProbe).unwrap();let mut ax=Vec::new();
        for app in apps{for obj in src.children(&app).unwrap(){if let Ok(info)=src.window_info(&obj){ax.push(json!({"pid":src.pid(&obj.bus),"role":info.role_name,"extents":info.extents,"showing":atspi::has_state(&info.states,atspi::state::SHOWING),"secure":info.secure()}))}}}
        let exact=atspi::exact_window_root(src,target,&ProcProbe).is_ok();
        println!("NATIVE_WM_CLIENT_ATTEST {}",json!({"window":id,"expected_pid":pid,"xres_pid":local_pid(conn,id),"start_time_verified":ProcProbe.start_time(pid)==Some(binding.start_time),"viewable_descendants":descendants,"ax_windows":ax,"exact_atspi_root":exact}));
    }
}
#[test]
#[ignore]
fn genuine_reparented_wm_pixels_actions_focus(){
    assert_eq!(std::env::var("FREEFALL_NATIVE_WM_FIXTURE").as_deref(),Ok("1"));
    let paths=[std::env::var("FREEFALL_WM_A").unwrap(),std::env::var("FREEFALL_WM_B").unwrap()];
    let pids=paths.each_ref().map(|p|serde_json::from_slice::<serde_json::Value>(&std::fs::read(p).unwrap()).unwrap()["pid"].as_u64().unwrap() as u32);
    let output=std::env::var("FREEFALL_WM_PROOF").unwrap();
    let (conn,screen_index)=x11rb::rust_connection::RustConnection::connect(None).unwrap();
    let screen=&conn.setup().roots[screen_index];let root=screen.root;
    let stacking=conn.intern_atom(true,b"_NET_CLIENT_LIST_STACKING").unwrap().reply().unwrap().atom;
    let wm_pid=conn.intern_atom(true,b"_NET_WM_PID").unwrap().reply().unwrap().atom;
    let list=conn.get_property(false,root,stacking,AtomEnum::WINDOW,0,512).unwrap().reply().unwrap();
    assert_eq!(list.bytes_after,0);
    let clients:Vec<_>=list.value32().unwrap().collect();
    let mut ids=[0,0];let mut frames=[0,0];
    for (i,pid) in pids.iter().copied().enumerate(){
        let own:Vec<_>=clients.iter().copied().filter(|id|conn.get_property(false,*id,wm_pid,AtomEnum::CARDINAL,0,2).ok().and_then(|q|q.reply().ok()).and_then(|r|r.value32().and_then(|mut v|v.next()))==Some(pid)).collect();
        assert_eq!(own.len(),1,"fixture client ambiguity");ids[i]=own[0];
        let first=conn.query_tree(ids[i]).unwrap().reply().unwrap().parent;
        assert_ne!(first,root,"fixture must actually be reparented");
        let mut f=ids[i];
        for _ in 0..32{let p=conn.query_tree(f).unwrap().reply().unwrap().parent;if p==root{break}f=p}
        assert_ne!(f,ids[i]);assert_eq!(conn.query_tree(f).unwrap().reply().unwrap().parent,root);frames[i]=f;
    }
    assert_ne!(frames[0],frames[1]);
    let r=[rect(&conn,ids[0],root),rect(&conn,ids[1],root)];
    let f=[rect(&conn,frames[0],root),rect(&conn,frames[1],root)];
    println!("NATIVE_WM_REPARENT_PROOF {}",json!({"clients":ids,"frames":frames,"client_rects":r.map(|r|[r.x,r.y,r.w as i64,r.h as i64]),"frame_rects":f.map(|r|[r.x,r.y,r.w as i64,r.h as i64])}));
    assert!(r[0]!=f[0]&&r[1]!=f[1],"decorated frame must differ from client");
    let unknown=conn.generate_id().unwrap();
    let ux=r[0].x+12;let uy=r[0].y+i64::from(r[0].h)-58;
    conn.create_window(x11rb::COPY_DEPTH_FROM_PARENT,unknown,root,ux.try_into().unwrap(),uy.try_into().unwrap(),48,42,0,WindowClass::INPUT_OUTPUT,screen.root_visual,&CreateWindowAux::new().override_redirect(1).background_pixel(0xff0000)).unwrap().check().unwrap();
    conn.map_window(unknown).unwrap().check().unwrap();conn.sync().unwrap();std::thread::sleep(Duration::from_millis(100));
    let ptr=X11::connect().unwrap();let physical=ptr.pointer().unwrap();
    let focus=conn.get_input_focus().unwrap().reply().unwrap().focus;
    assert_ne!(focus,0,"actual X input focus required");
    let x=X11::connect().unwrap();let mut src=DbusSource::connect_read_only().unwrap();
    diagnose(&conn,root,ids,frames,pids,&mut src);
    let mut backends=Backends{capture:Box::new(X11Capture::new_desktop(X11::connect().unwrap(),DbusSource::connect_read_only().unwrap()).unwrap()),ax:Box::new(X11DesktopAx::new(DbusSource::connect_read_only().unwrap(),X11::connect().unwrap())),input:Box::new(DesktopElementsOnly),probe:Box::new(ProcProbe)};
    let bounds=backends.capture.display_bounds(1).unwrap();
    let first=x.desktop_snapshot(1,bounds,&mut src).unwrap();
    println!("NATIVE_WM_SNAPSHOT {first:?}");
    assert!(frames.iter().all(|id|first.windows.iter().any(|w|w.id==u64::from(*id)&&!w.eligible&&w.owner.is_none())));
    assert!(first.windows.iter().any(|w|w.id==u64::from(unknown)&&!w.eligible&&w.owner.is_none()));
    println!("NATIVE_WM_FRAME_MASKS_CONFIRMED {}",json!({"frames":frames,"unknown":unknown,"eligible_client_count":first.windows.iter().filter(|w|w.eligible).count()}));
    assert_eq!(first.windows.iter().filter(|w|w.eligible).map(|w|w.id).collect::<std::collections::BTreeSet<_>>(),ids.map(u64::from).into_iter().collect(),"only actual two clients may be eligible");
    let foreign=conn.generate_id().unwrap();
    let offset=(r[1].x-f[1].x,r[1].y-f[1].y);
    conn.create_window(x11rb::COPY_DEPTH_FROM_PARENT,foreign,frames[1],offset.0.try_into().unwrap(),offset.1.try_into().unwrap(),r[1].w.try_into().unwrap(),r[1].h.try_into().unwrap(),0,WindowClass::INPUT_OUTPUT,screen.root_visual,&CreateWindowAux::new().override_redirect(1).background_pixel(0xff00ff)).unwrap().check().unwrap();
    conn.map_window(foreign).unwrap().check().unwrap();
    conn.sync().unwrap();
    assert_eq!(rect(&conn,foreign,root),r[1]);
    assert_eq!(local_pid(&conn,foreign),Some(std::process::id()));
    for (mode,above) in [(StackMode::ABOVE,true),(StackMode::BELOW,false)]{
        assert_eq!(conn.query_tree(foreign).unwrap().reply().unwrap().parent,frames[1]);
        assert_eq!(conn.query_tree(ids[1]).unwrap().reply().unwrap().parent,frames[1]);
        conn.configure_window(foreign,&ConfigureWindowAux::new().stack_mode(mode)).unwrap().check().unwrap();
        conn.sync().unwrap();
        assert_eq!(conn.query_tree(foreign).unwrap().reply().unwrap().parent,frames[1]);
        assert_eq!(conn.query_tree(ids[1]).unwrap().reply().unwrap().parent,frames[1]);
        let order=conn.query_tree(frames[1]).unwrap().reply().unwrap().children;
        assert_eq!(order.iter().filter(|id|**id==foreign).count(),1);
        assert_eq!(order.iter().filter(|id|**id==ids[1]).count(),1);
        let foreign_position=order.iter().position(|id|*id==foreign).unwrap();
        let client_position=order.iter().position(|id|*id==ids[1]).unwrap();
        assert_eq!(foreign_position>client_position,above);
        println!("NATIVE_WM_FOREIGN_STACK_PROOF {}",json!({"parent":frames[1],"foreign":foreign,"client":ids[1],"foreign_position":foreign_position,"client_position":client_position,"above":above}));
        let refused=x.desktop_snapshot(1,bounds,&mut src).unwrap();
        assert!(!refused.windows.iter().any(|w|w.id==u64::from(ids[1])&&w.eligible),"foreign overlapping sibling must refuse at either position");
    }
    conn.destroy_window(foreign).unwrap().check().unwrap();conn.sync().unwrap();
    assert_eq!(x.desktop_snapshot(1,bounds,&mut src).unwrap(),first);
    println!("NATIVE_WM_FOREIGN_SIBLING_ABOVE_BELOW_REFUSED");

    let mut decoration=None;
    'outer: for y in f[1].y+5..f[1].y+i64::from(f[1].h)-5{
        for x in f[1].x+5..f[1].x+i64::from(f[1].w)-5{
            let points=(-3..=3).flat_map(|dy|(-3..=3).map(move|dx|(x+dx,y+dy)));
            if points.clone().all(|(px,py)|contains(r[0],px,py)&&!contains(r[1],px,py)&&first.windows.iter().find(|w|contains(w.rect,px,py)).is_some_and(|w|w.id==u64::from(frames[1])&&!w.eligible))&&raw_x11_patch(&conn,root,root,(x,y))[24].iter().any(|v|*v>32){
                decoration=Some((x,y));break 'outer
            }
        }
    }
    let decoration=decoration.expect("B decoration must occlude A client");
    let unknown_point=(ux+24,uy+21);
    for (x,y) in [decoration,unknown_point]{
        assert!(first.target_at_points(&[(x as f64,y as f64)],backends.probe.as_ref()).is_err());
    }
    let points=[(r[0].x+108,r[0].y+i64::from(r[0].h)-20),(r[1].x+i64::from(r[1].w)-20,r[1].y+i64::from(r[1].h)-20)];
    let known=[[32u8,96,192],[32u8,192,96]];
    for i in 0..2{
        let receipt:serde_json::Value=serde_json::from_slice(&std::fs::read(&paths[i]).unwrap()).unwrap();
        assert_eq!(receipt["color"].as_str(),Some(["2060c0","20c060"][i]));
        let patch=receipt["patch"].as_array().unwrap();
        assert_eq!(patch.len(),4);
        let [px,py,pw,ph]:[i64;4]=std::array::from_fn(|j|patch[j].as_i64().unwrap());
        assert!(px>=0&&py>=0&&pw>=7&&ph>=7&&px+pw<=i64::from(r[i].w)&&py+ph<=i64::from(r[i].h));
        let local=(points[i].0-r[i].x,points[i].1-r[i].y);
        assert!(local.0-3>=px&&local.1-3>=py&&local.0+3<px+pw&&local.1+3<py+ph);
        let samples=(-3..=3).flat_map(|dy|(-3..=3).map(move|dx|((points[i].0+dx)as f64,(points[i].1+dy)as f64))).collect::<Vec<_>>();
        assert_eq!(first.target_at_points(&samples,backends.probe.as_ref()).unwrap().window_id,u64::from(ids[i]));
        println!("NATIVE_WM_SOURCE_PATCH {}",json!({"client":ids[i],"patch":[px,py,pw,ph],"local":local,"global":points[i],"color":known[i]}));
    }
    let source_oracle=|stage:&str|{
        for i in 0..2{
            let local=(points[i].0-r[i].x,points[i].1-r[i].y);
            let actual_client=raw_x11_patch(&conn,root,ids[i],local);
            let actual_root=raw_x11_patch(&conn,root,root,points[i]);
            assert!(actual_client.iter().all(|rgb|*rgb==known[i]),"fixture client paint not exact at {stage}: {:?}",actual_client[24]);
            assert!(actual_root.iter().all(|rgb|*rgb==known[i]),"fixture root paint not exact at {stage}: {:?}",actual_root[24]);
            println!("NATIVE_WM_SOURCE_ORACLE {}",json!({"stage":stage,"client":ids[i],"client_rgb":actual_client[24],"root_rgb":actual_root[24],"pixels_each":49}));
        }
        let masked_decoration=raw_x11_patch(&conn,root,root,decoration);
        let masked_unknown=raw_x11_patch(&conn,root,root,unknown_point);
        assert!(masked_decoration[24].iter().any(|v|*v>32));
        assert!(masked_unknown.iter().all(|rgb|*rgb==[255,0,0]));
        println!("NATIVE_WM_SOURCE_MASK_ORACLE {}",json!({"stage":stage,"decoration":masked_decoration[24],"unknown":masked_unknown[24]}));
    };
    source_oracle("before");
    let plan=plan_capture(&CaptureScope::FullScreen{display:1},bounds,&[]).unwrap();
    let approval=request_desktop_approval(1,&[1],&mut |_|Some("ALLOW DESKTOP".into())).unwrap();
    let mut scope=DesktopScope::new(approval);
    for (i,pid) in pids.into_iter().enumerate(){
        let obs=desktop_observation::observe(&mut backends,1,&plan).expect("actual client-only capture and AX table");
        assert_eq!(obs.after,first,"live stack changed");
        assert!(!obs.truncated);
        if i==0{
            source_oracle("after");
            std::fs::write(Path::new(&output).join("frame.jpg"),&obs.frame.jpeg).unwrap();
            let scale=|p:(i64,i64)| [(((p.0 as f64-bounds[0])/bounds[2])*f64::from(obs.frame.width)).round() as u32,(((p.1 as f64-bounds[1])/bounds[3])*f64::from(obs.frame.height)).round() as u32];
            let [a,b]=points;
            assert_eq!(first.target_at_points(&[(a.0 as f64,a.1 as f64)],backends.probe.as_ref()).unwrap().window_id,u64::from(ids[0]));
            assert_eq!(first.target_at_points(&[(b.0 as f64,b.1 as f64)],backends.probe.as_ref()).unwrap().window_id,u64::from(ids[1]));
            std::fs::write(Path::new(&output).join("samples.json"),json!({"decoration":scale(decoration),"unknown":scale(unknown_point),"a":scale(a),"b":scale(b)}).to_string()).unwrap();
        }
        let label=if i==0{"Fixture action A"}else{"Fixture action B"};
        let matches:Vec<_>=obs.elements.iter().filter(|e|e.target.binding.pid==pid&&e.native.title.as_deref()==Some(label)&&e.native.role=="button").collect();
        assert_eq!(matches.len(),1,"actual owner-qualified button absent: {label}");
        let e=matches[0];
        let x=e.native.x+e.native.w/2;let y=e.native.y+e.native.h/2;
        let entry=desktop_observation::coordinate_button(&obs,x,y,backends.probe.as_ref()).unwrap();
        assert_eq!(entry.target,e.target);
        let seq=i as u32+1;let time=i as u64*1000;let m=obs.mapping;let point=m.to_global(x,y).unwrap();
        scope.record_frame(seq,obs.before,obs.after.clone(),time).unwrap();
        let live=backends.capture.desktop_snapshot(1,plan.region).unwrap();
        let ticket=scope.resolve_element(seq,entry.target,point,&live,backends.probe.as_ref(),time+1).unwrap();
        scope.validate_dispatch(&ticket,&live,backends.probe.as_ref(),time+2,None).unwrap();
        let mut stale=live.clone();stale.windows.iter_mut().find(|w|w.id==u64::from(frames[i])).unwrap().rect.x-=1;
        assert!(backends.ax.act_desktop(&ticket,&entry.native,&AxAction::Press,m,&stale).is_err());
        assert_eq!(count(&paths[i]),0);
        assert_eq!(backends.ax.act_desktop(&ticket,&entry.native,&AxAction::Press,m,&live).unwrap(),"ax-press");
        scope.finish_dispatch(ticket,true).unwrap();
        for _ in 0..50{if count(&paths[i])==1{break}std::thread::sleep(Duration::from_millis(20));}
        assert_eq!(count(&paths[0]),1);assert_eq!(count(&paths[1]),i as u64);
        assert_eq!(ptr.pointer().unwrap(),physical);
        assert_eq!(conn.get_input_focus().unwrap().reply().unwrap().focus,focus);
    }
    let obs=desktop_observation::observe(&mut backends,1,&plan).unwrap();
    let entry=obs.elements.iter().find(|e|e.native.title.as_deref()==Some("Fixture action B")).unwrap();
    let point=obs.mapping.to_global(entry.native.x+entry.native.w/2,entry.native.y+entry.native.h/2).unwrap();
    scope.record_frame(3,obs.before,obs.after.clone(),3000).unwrap();
    let held=scope.resolve_element(3,entry.target,point,&obs.after,backends.probe.as_ref(),3001).unwrap();
    scope.stop();
    assert!(!scope.allows_display(1));
    assert!(scope.validate_dispatch(&held,&obs.after,backends.probe.as_ref(),3002,None).is_err());
    assert_eq!([count(&paths[0]),count(&paths[1])],[1,1]);

    conn.destroy_window(unknown).unwrap().check().unwrap();
    println!("NATIVE_REPARENTED_WM_ACTIONS_PASS {}",json!({"counts":[count(&paths[0]),count(&paths[1])],"pointer_unchanged":true,"focus_unchanged":true,"unknown_refused":true,"decoration_refused":true}));
}
