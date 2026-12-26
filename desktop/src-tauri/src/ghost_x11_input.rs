use std::{cell::{Cell,RefCell},time::{Duration,Instant}};
use gtk::prelude::*;
use x11rb::{connection::Connection,protocol::{shape::{ConnectionExt as ShapeExt,SK,SO},xproto::{ClipOrdering,ConnectionExt as XprotoExt,Rectangle}},rust_connection::RustConnection};

struct DisplayConnection{display:String,connection:RustConnection,screen:usize}
thread_local!{static X11:RefCell<Option<DisplayConnection>>=const{RefCell::new(None)};static SIZE_ACK:Cell<Option<(u32,Instant)>>=const{Cell::new(None)};}

fn owned_xid(xid:u64)->Option<u32>{u32::try_from(xid).ok().filter(|id|*id!=0)}
fn is_entirely_empty(rectangles:&[Rectangle])->bool{rectangles.is_empty()}

fn input_rectangles(native:&gtk::gdk::Window)->Option<Vec<Rectangle>>{
    if native.is_destroyed()||!native.has_native()||native.window_type()!=gtk::gdk::WindowType::Toplevel{return None;}
    let x11=native.clone().downcast::<gdkx11::X11Window>().ok()?;
    let xid=owned_xid(x11.xid() as u64)?;
    let display=native.display();
    let name=display.name().to_string();
    if !display.supports_input_shapes(){return None;}
    display.sync();
    X11.with(|slot|{
        let mut slot=slot.borrow_mut();
        if slot.as_ref().is_none_or(|existing|existing.display!=name){
            let (connection,screen)=x11rb::connect(Some(&name)).ok()?;
            *slot=Some(DisplayConnection{display:name,connection,screen});
        }
        let result=slot.as_ref().and_then(|own|{
            let root=own.connection.setup().roots.get(own.screen)?.root;
            let geometry=own.connection.get_geometry(xid).ok()?.reply().ok()?;
            if geometry.root!=root||geometry.width==0||geometry.height==0{return None;}
            Some(own.connection.shape_get_rectangles(xid,SK::INPUT).ok()?.reply().ok()?.rectangles)
        });
        if result.is_none(){*slot=None;}
        result
    })
}

fn empty_native_input(window:&gtk::Window)->bool{
    window.set_accept_focus(false);
    window.set_focus_on_map(false);
    if window.is_active(){return false;}
    if !window.is_realized(){window.realize();}
    let Some(native)=window.window()else{return false;};
    if native.is_destroyed()||!native.has_native()||native.window_type()!=gtk::gdk::WindowType::Toplevel||!native.display().supports_input_shapes()||native.clone().downcast::<gdkx11::X11Window>().is_err(){return false;}
    let empty=gtk::cairo::Region::create();
    if !empty.is_empty(){return false;}
    window.input_shape_combine_region(Some(&empty));
    native.input_shape_combine_region(&empty,0,0);
    input_rectangles(&native).is_some_and(|rects|is_entirely_empty(&rects))
}

pub(crate) fn ensure(window:&tauri::WebviewWindow)->bool{
    if window.label()!="ghost-cursor"||window.is_focused().unwrap_or(true){return false;}
    let Ok(native)=window.gtk_window()else{return false;};
    empty_native_input(native.upcast_ref::<gtk::Window>())
}

struct NativeSnapshot{mapped:bool,rect:(i32,i32,u32,u32),empty_input:bool,bounding:Vec<Rectangle>}
impl NativeSnapshot{
    fn at(&self,x:i32,y:i32,n:u32)->bool{self.mapped&&self.rect.0.abs_diff(x)<=1&&self.rect.1.abs_diff(y)<=1&&self.rect.2==n&&self.rect.3==n}
    fn full(&self,n:u32)->bool{matches!(self.bounding.as_slice(),[r] if r.x==0&&r.y==0&&u32::from(r.width)==n&&u32::from(r.height)==n)}
}
fn native_snapshot(native:&gtk::gdk::Window)->Option<NativeSnapshot>{
    use x11rb::protocol::xproto::MapState;
    if native.is_destroyed()||!native.has_native()||native.window_type()!=gtk::gdk::WindowType::Toplevel{return None;}
    let xid=owned_xid(native.clone().downcast::<gdkx11::X11Window>().ok()?.xid() as u64)?;
    let display=native.display();let name=display.name().to_string();
    if !display.supports_input_shapes()||!display.supports_shapes(){return None;}
    display.sync();
    X11.with(|slot|{
        let mut slot=slot.borrow_mut();
        if slot.as_ref().is_none_or(|existing|existing.display!=name){let (connection,screen)=x11rb::connect(Some(&name)).ok()?;*slot=Some(DisplayConnection{display:name,connection,screen});}
        let result=slot.as_ref().and_then(|own|{
            let root=own.connection.setup().roots.get(own.screen)?.root;
            let geo=own.connection.get_geometry(xid).ok()?.reply().ok()?;
            let pos=own.connection.translate_coordinates(xid,root,0,0).ok()?.reply().ok()?;
            let attr=own.connection.get_window_attributes(xid).ok()?.reply().ok()?;
            if geo.root!=root||!pos.same_screen||geo.border_width!=0||geo.width==0||geo.height==0{return None;}
            let input=own.connection.shape_get_rectangles(xid,SK::INPUT).ok()?.reply().ok()?.rectangles;
            let bounding=own.connection.shape_get_rectangles(xid,SK::BOUNDING).ok()?.reply().ok()?.rectangles;
            Some(NativeSnapshot{mapped:attr.map_state==MapState::VIEWABLE,rect:(i32::from(pos.dst_x),i32::from(pos.dst_y),u32::from(geo.width),u32::from(geo.height)),empty_input:input.is_empty(),bounding})
        });
        if result.is_none(){*slot=None;}
        result
    })
}

fn set_server_bounding(native:&gtk::gdk::Window,hidden:bool)->bool{
    if native.is_destroyed()||!native.has_native()||native.window_type()!=gtk::gdk::WindowType::Toplevel{return false;}
    let Some(xid)=native.clone().downcast::<gdkx11::X11Window>().ok().and_then(|w|owned_xid(w.xid() as u64))else{return false;};
    let display=native.display();let name=display.name().to_string();
    if !display.supports_shapes()||!display.supports_input_shapes(){return false;}
    display.sync();
    X11.with(|slot|{
        let mut slot=slot.borrow_mut();
        if slot.as_ref().is_none_or(|existing|existing.display!=name){
            let Ok((connection,screen))=x11rb::connect(Some(&name))else{return false;};
            *slot=Some(DisplayConnection{display:name,connection,screen});
        }
        let result=slot.as_ref().and_then(|own|{
            let root=own.connection.setup().roots.get(own.screen)?.root;
            let geo=own.connection.get_geometry(xid).ok()?.reply().ok()?;
            if geo.root!=root||geo.border_width!=0||geo.width==0||geo.height==0{return None;}
            if hidden{own.connection.shape_rectangles(SO::SET,SK::BOUNDING,ClipOrdering::UNSORTED,xid,0,0,&[]).ok()?.check().ok()?;}
            else{own.connection.shape_mask(SO::SET,SK::BOUNDING,xid,0,0,x11rb::NONE).ok()?.check().ok()?;}
            let bounds=own.connection.shape_get_rectangles(xid,SK::BOUNDING).ok()?.reply().ok()?.rectangles;
            let input=own.connection.shape_get_rectangles(xid,SK::INPUT).ok()?.reply().ok()?.rectangles;
            Some(input.is_empty()&&if hidden{bounds.is_empty()}else{matches!(bounds.as_slice(),[r] if r.x==0&&r.y==0&&r.width==geo.width&&r.height==geo.height)})
        });
        if result.is_none(){*slot=None;}
        result==Some(true)
    })
}
fn mask(window:&gtk::Window,native:&gtk::gdk::Window)->bool{
    let empty=gtk::cairo::Region::create();if !empty.is_empty(){return false;}
    window.set_opacity(0.0);window.shape_combine_region(Some(&empty));native.shape_combine_region(Some(&empty),0,0);
    if !set_server_bounding(native,true){return false;}
    native_snapshot(native).is_some_and(|s|s.bounding.is_empty()&&s.empty_input)
}

fn reset_size_ack(){SIZE_ACK.with(|s|s.set(None));}
fn constrain_size(window:&gtk::Window,logical:i32){
    let none:Option<&gtk::Window>=None;
    window.set_size_request(logical,logical);
    window.set_default_size(logical,logical);
    window.set_geometry_hints(none,Some(&gtk::gdk::Geometry::new(logical,logical,logical,logical,0,0,0,0,0.0,0.0,gtk::gdk::Gravity::NorthWest)),gtk::gdk::WindowHints::MIN_SIZE|gtk::gdk::WindowHints::MAX_SIZE);
    window.resize(logical,logical);
}
fn size_ack(window:&tauri::WebviewWindow,gtk:&gtk::Window,snap:&NativeSnapshot,n:u32,logical:i32)->bool{
    let alloc=gtk.allocation();
    if !snap.mapped||!gtk.is_mapped()||snap.rect.2!=n||snap.rect.3!=n||alloc.width()!=logical||alloc.height()!=logical||window.inner_size().ok().is_none_or(|s|s.width!=n||s.height!=n){reset_size_ack();return false;}
    SIZE_ACK.with(|slot|{let now=Instant::now();match slot.get(){Some((size,at)) if size==n=>now.duration_since(at)>=Duration::from_millis(75),_=>{slot.set(Some((n,now)));false}}})
}
pub(crate) fn prepare(window:&tauri::WebviewWindow,logical:i32)->bool{
    if !ensure(window){return false;}
    let Ok(gtk)=window.gtk_window()else{return false;};let Some(native)=gtk.window()else{return false;};
    reset_size_ack();constrain_size(gtk.upcast_ref::<gtk::Window>(),logical);
    mask(gtk.upcast_ref::<gtk::Window>(),&native)&&native_snapshot(&native).is_some_and(|s|!s.mapped)
}
pub(crate) fn conceal(window:&tauri::WebviewWindow){
    if window.label()!="ghost-cursor"{return;}
    reset_size_ack();
    if let Ok(gtk)=window.gtk_window(){if let Some(native)=gtk.window(){let _=mask(gtk.upcast_ref::<gtk::Window>(),&native);gtk.hide();native.display().sync();}else{gtk.hide();}}else{let _=window.hide();}
    let _=tauri::Emitter::emit(window,"freefall:ghost-phase","hidden");
}
pub(crate) fn conceal_verified(window:&tauri::WebviewWindow)->bool{
    if window.label()!="ghost-cursor"{return false;}
    conceal(window);
    let Ok(gtk)=window.gtk_window()else{return false;};let Some(native)=gtk.window()else{return false;};
    native_snapshot(&native).is_some_and(|s|!s.mapped&&s.empty_input&&s.bounding.is_empty())
}
pub(crate) fn present(window:&tauri::WebviewWindow,x:i32,y:i32,n:u32,scale:f64,phase:&'static str,allowed:impl Fn()->bool)->Option<bool>{
    use tauri::Emitter;
    if !allowed()||!ensure(window){return None;}
    let gtk=window.gtk_window().ok()?;let gtk=gtk.upcast_ref::<gtk::Window>();let native=gtk.window()?;
    if (f64::from(gtk.scale_factor())-scale).abs()>0.01{return None;}
    let logical_size=(f64::from(n)/scale).round() as i32;
    if gtk.size_request()!=(logical_size,logical_size){if !mask(gtk,&native){return None;}reset_size_ack();constrain_size(gtk,logical_size);}
    let mut snap=native_snapshot(&native)?;
    let acknowledged=size_ack(window,gtk,&snap,n,logical_size);
    if !snap.at(x,y,n)||!acknowledged{
        if !mask(gtk,&native)||window.emit("freefall:ghost-phase","hidden").is_err()||!allowed(){return None;}
        if !gtk.is_visible(){reset_size_ack();constrain_size(gtk,logical_size);gtk.show_all();}
        if !empty_native_input(gtk)||!mask(gtk,&native){return None;}
        if snap.rect.2!=n||snap.rect.3!=n{gtk.resize(logical_size,logical_size);}
        if snap.rect.0.abs_diff(x)>1||snap.rect.1.abs_diff(y)>1{gtk.move_((f64::from(x)/scale).round() as i32,(f64::from(y)/scale).round() as i32);}
        snap=native_snapshot(&native)?;
        if !snap.bounding.is_empty()||!snap.empty_input{return None;}
        let acknowledged=size_ack(window,gtk,&snap,n,logical_size);
        if !snap.at(x,y,n)||!acknowledged{return Some(false);}
    }
    if !snap.empty_input||gtk.is_active()||!allowed()||window.emit("freefall:ghost-phase",phase).is_err(){return None;}
    if !snap.full(n){gtk.shape_combine_region(None);native.shape_combine_region(None,0,0);if !set_server_bounding(&native,false){return None;}}
    if !allowed(){return None;}
    gtk.set_opacity(1.0);
    let verified=native_snapshot(&native)?;
    if !verified.at(x,y,n)||!size_ack(window,gtk,&verified,n,logical_size)||!verified.full(n)||!verified.empty_input||gtk.is_active()||!allowed(){return None;}
    Some(true)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn full_input_region_must_be_empty_not_one_pixel(){
        assert!(is_entirely_empty(&[]));
        assert!(!is_entirely_empty(&[Rectangle{x:0,y:0,width:1,height:1}]));
        assert!(!is_entirely_empty(&[Rectangle{x:7,y:8,width:1,height:1}]));
        assert_eq!(owned_xid(0),None);
        assert_eq!(owned_xid(u64::from(u32::MAX)+1),None);
        assert_eq!(owned_xid(17),Some(17));
    }
    #[test]
    #[ignore="requires explicit isolated X11 native test display"]
    fn actual_owned_empty_input_preserves_other_window_and_hidden_state(){
        assert_eq!(std::env::var("FREEFALL_ISOLATED_X11_INPUT_TEST").as_deref(),Ok("1"));
        assert!(std::env::var("DISPLAY").is_ok_and(|v|v.starts_with(':')));
        assert!(std::env::var_os("WAYLAND_DISPLAY").is_none());
        gtk::init().unwrap();
        let own=gtk::Window::new(gtk::WindowType::Toplevel);
        let other=gtk::Window::new(gtk::WindowType::Toplevel);
        own.set_default_size(48,48);other.set_default_size(80,80);
        own.realize();other.realize();
        let another=other.window().unwrap();
        let before=input_rectangles(&another).expect("synthetic other shape");
        assert!(!before.is_empty());
        assert!(!own.is_visible());assert!(!other.is_visible());
        assert!(empty_native_input(&own));
        let native=own.window().unwrap();
        assert!(input_rectangles(&native).is_some_and(|rects|rects.is_empty()));
        let fields=|rs:&[Rectangle]|rs.iter().map(|r|(r.x,r.y,r.width,r.height)).collect::<Vec<_>>();
        assert_eq!(fields(&input_rectangles(&another).unwrap()),fields(&before));
        assert!(!own.is_visible());assert!(!other.is_visible());assert!(!own.is_active());
        own.close();other.close();
    }
}

#[cfg(test)]
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct FixtureSnapshot{pub mapped:bool,pub rect:(i16,i16,u16,u16),pub empty_input:bool,pub empty_bounding:bool,pub pointer:(i16,i16)}

#[cfg(test)]
pub(crate) fn fixture_snapshot(window:&tauri::WebviewWindow)->Option<FixtureSnapshot>{
    use x11rb::protocol::xproto::MapState;
    if window.label()!="ghost-cursor"{return None;}
    let native=window.gtk_window().ok()?.window()?;
    let xid=owned_xid(native.clone().downcast::<gdkx11::X11Window>().ok()?.xid() as u64)?;
    native.display().sync();
    let (connection,screen)=x11rb::connect(Some(native.display().name().as_str())).ok()?;
    let root=connection.setup().roots.get(screen)?.root;
    let geo=connection.get_geometry(xid).ok()?.reply().ok()?;
    let loc=connection.translate_coordinates(xid,root,0,0).ok()?.reply().ok()?;
    let attr=connection.get_window_attributes(xid).ok()?.reply().ok()?;
    let shape=connection.shape_get_rectangles(xid,SK::INPUT).ok()?.reply().ok()?;
    let bounding=connection.shape_get_rectangles(xid,SK::BOUNDING).ok()?.reply().ok()?;
    let pointer=connection.query_pointer(root).ok()?.reply().ok()?;
    if geo.root!=root||!loc.same_screen||!pointer.same_screen{return None;}
    Some(FixtureSnapshot{mapped:attr.map_state==MapState::VIEWABLE,rect:(loc.dst_x,loc.dst_y,geo.width,geo.height),empty_input:shape.rectangles.is_empty(),empty_bounding:bounding.rectangles.is_empty(),pointer:(pointer.root_x,pointer.root_y)})
}

#[cfg(test)]
#[derive(Clone,Debug)]
pub(crate) struct FixtureColors{pub matches:usize,pub neutral:usize,pub corners:[[u8;3];4],pub leading:Vec<([u8;3],usize)>}
#[cfg(test)]
#[derive(Clone,Debug)]
pub(crate) struct FixturePaint{pub root:FixtureColors,pub own:Option<FixtureColors>,pub above_target:bool,pub compositor:bool,pub opacity:Option<u32>,pub gtk_opacity:f64}
#[cfg(test)]
fn fixture_colors(connection:&RustConnection,screen:&x11rb::protocol::xproto::Screen,drawable:u32,x:i16,y:i16)->Option<FixtureColors>{
    use x11rb::protocol::xproto::{ImageFormat,ImageOrder};
    let img=connection.get_image(ImageFormat::Z_PIXMAP,drawable,x,y,48,48,u32::MAX).ok()?.reply().ok()?;
    let format=connection.setup().pixmap_formats.iter().find(|f|f.depth==img.depth)?;
    let visual=screen.allowed_depths.iter().flat_map(|d|&d.visuals).find(|v|v.visual_id==img.visual)?;
    let bpp=usize::from(format.bits_per_pixel);let pad=usize::from(format.scanline_pad);
    if bpp==0||bpp>32||bpp%8!=0||pad==0||pad%8!=0{return None;}
    let stride=(48*bpp).div_ceil(pad)*pad/8;
    if img.data.len()<stride*48{return None;}
    let channel=|value:u32,mask:u32|->Option<u8>{if mask==0{return None;}let shift=mask.trailing_zeros();let max=mask>>shift;Some(u8::try_from(u64::from((value&mask)>>shift)*255/u64::from(max)).ok()?)};
    let mut hist=std::collections::BTreeMap::<[u8;3],usize>::new();let mut matching=0;let mut neutral=0;let mut corners=[[0u8;3];4];
    for row in 0..48{for col in 0..48{
        let at=row*stride+col*(bpp/8);let bytes=img.data.get(at..at+bpp/8)?;
        let value=if connection.setup().image_byte_order==ImageOrder::LSB_FIRST{bytes.iter().enumerate().fold(0u32,|a,(i,b)|a|(u32::from(*b)<<(8*i)))}else{bytes.iter().fold(0u32,|a,b|(a<<8)|u32::from(*b))};
        let rgb=[channel(value,visual.red_mask)?,channel(value,visual.green_mask)?,channel(value,visual.blue_mask)?];
        *hist.entry(rgb).or_insert(0)+=1;
        if rgb.iter().all(|v|v.abs_diff(240)<=2){neutral+=1;}
        match (row,col){(0,0)=>corners[0]=rgb,(0,47)=>corners[1]=rgb,(47,0)=>corners[2]=rgb,(47,47)=>corners[3]=rgb,_=>{}}
        if [[133u8,173,205],[181,213,234]].iter().any(|c|c.iter().zip(rgb).all(|(a,b)|a.abs_diff(b)<=8)){matching+=1;}
    }}
    let mut leading:Vec<_>=hist.into_iter().collect();leading.sort_by_key(|(_,n)|std::cmp::Reverse(*n));leading.truncate(4);
    Some(FixtureColors{matches:matching,neutral,corners,leading})
}
#[cfg(test)]
pub(crate) fn fixture_paint(window:&tauri::WebviewWindow,target:&gtk::Window,x:i16,y:i16)->Option<FixturePaint>{
    use x11rb::protocol::xproto::AtomEnum;
    if window.label()!="ghost-cursor"{return None;}
    let gtk=window.gtk_window().ok()?;let native=gtk.window()?;
    let xid=owned_xid(native.clone().downcast::<gdkx11::X11Window>().ok()?.xid() as u64)?;
    let target_native=target.window()?;let target_xid=owned_xid(target_native.downcast::<gdkx11::X11Window>().ok()?.xid() as u64)?;
    native.display().sync();
    let (connection,screen_index)=x11rb::connect(Some(native.display().name().as_str())).ok()?;
    let screen=connection.setup().roots.get(screen_index)?;let root=screen.root;
    let tree=connection.query_tree(root).ok()?.reply().ok()?;
    let above_target=tree.children.iter().position(|v|*v==xid)? > tree.children.iter().position(|v|*v==target_xid)?;
    let target_geo=connection.get_geometry(target_xid).ok()?.reply().ok()?;
    let target_pos=connection.translate_coordinates(target_xid,root,0,0).ok()?.reply().ok()?;
    if !target_pos.same_screen||x<target_pos.dst_x||y<target_pos.dst_y||i32::from(x)+48>i32::from(target_pos.dst_x)+i32::from(target_geo.width)||i32::from(y)+48>i32::from(target_pos.dst_y)+i32::from(target_geo.height){return None;}
    let cm=connection.intern_atom(true,format!("_NET_WM_CM_S{screen_index}").as_bytes()).ok()?.reply().ok()?.atom;
    let compositor=cm!=x11rb::NONE&&connection.get_selection_owner(cm).ok()?.reply().ok()?.owner!=x11rb::NONE;
    let opacity_atom=connection.intern_atom(true,b"_NET_WM_WINDOW_OPACITY").ok()?.reply().ok()?.atom;
    let opacity=if opacity_atom==x11rb::NONE{None}else{connection.get_property(false,xid,opacity_atom,AtomEnum::CARDINAL,0,1).ok()?.reply().ok()?.value32().and_then(|mut items|items.next())};
    let root_colors=fixture_colors(&connection,screen,root,x,y)?;
    let own=fixture_colors(&connection,screen,xid,0,0);
    Some(FixturePaint{root:root_colors,own,above_target,compositor,opacity,gtk_opacity:gtk.opacity()})
}
