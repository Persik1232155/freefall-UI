use std::cell::RefCell;
use gtk::prelude::*;
use x11rb::{connection::Connection,protocol::{shape::{ConnectionExt as ShapeExt,SK},xproto::{ConnectionExt as XprotoExt,Rectangle}},rust_connection::RustConnection};

struct DisplayConnection{display:String,connection:RustConnection,screen:usize}
thread_local!{static X11:RefCell<Option<DisplayConnection>>=const{RefCell::new(None)};}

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
pub(crate) struct FixtureSnapshot{pub mapped:bool,pub rect:(i16,i16,u16,u16),pub empty_input:bool,pub pointer:(i16,i16)}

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
    let pointer=connection.query_pointer(root).ok()?.reply().ok()?;
    if geo.root!=root||!loc.same_screen||!pointer.same_screen{return None;}
    Some(FixtureSnapshot{mapped:attr.map_state==MapState::VIEWABLE,rect:(loc.dst_x,loc.dst_y,geo.width,geo.height),empty_input:shape.rectangles.is_empty(),pointer:(pointer.root_x,pointer.root_y)})
}
