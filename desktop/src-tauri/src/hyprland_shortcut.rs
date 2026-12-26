use std::{
    io::{Read, Write},
    os::{fd::AsRawFd, unix::{fs::{FileTypeExt, MetadataExt}, net::UnixStream}},
    path::PathBuf,
    sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use serde::Deserialize;
use wayland_client::{Connection, Dispatch, QueueHandle, globals::{GlobalListContents, registry_queue_init}, protocol::wl_registry};

mod protocol {
    use wayland_client;
    pub mod __interfaces {
        use wayland_client::backend as wayland_backend;
        wayland_scanner::generate_interfaces!("protocols/hyprland-global-shortcuts-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("protocols/hyprland-global-shortcuts-v1.xml");
}
use protocol::{hyprland_global_shortcuts_manager_v1::HyprlandGlobalShortcutsManagerV1, hyprland_global_shortcut_v1::{HyprlandGlobalShortcutV1, Event}};

const APP_ID: &str = "run.freefall.desktop.community";
const ACTION: &str = "toggle";
const TARGET: &str = "run.freefall.desktop.community:toggle";
const DESCRIPTION: &str = "Freefall Desktop open or stop";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Binding { Ctrl, CtrlShift }
impl Binding {
    fn parse(value: &str) -> Option<Self> {
        match value { "ctrl-space" => Some(Self::Ctrl), "ctrl-shift-space" => Some(Self::CtrlShift), _ => None }
    }
    fn mask(self) -> u64 { match self { Self::Ctrl => 4, Self::CtrlShift => 5 } }
    fn modifiers(self) -> &'static str { match self { Self::Ctrl => "CTRL", Self::CtrlShift => "CTRL SHIFT" } }
    fn lua(self) -> &'static str { match self { Self::Ctrl => "CTRL + SPACE", Self::CtrlShift => "CTRL + SHIFT + SPACE" } }
}

#[derive(Deserialize, Debug)]
struct Bind {
    modmask: u64,
    key: String,
    #[serde(default)]
    keycode: i64,
    #[serde(default)]
    submap: String,
    #[serde(default)]
    dispatcher: String,
    #[serde(default)]
    arg: String,
    #[serde(default)]
    description: String,
}
fn matches_key(row: &Bind, binding: Binding) -> bool {
    row.modmask == binding.mask() && (row.key.eq_ignore_ascii_case("space") || row.keycode == 65)
}
fn owned(row: &Bind) -> bool {
    (row.submap.is_empty() || row.submap == "reset") && ((row.dispatcher == "global" && row.arg == TARGET) || (row.dispatcher == "__lua" && row.description == DESCRIPTION))
}
#[derive(Debug, PartialEq, Eq)]
enum Existing { Vacant, Ours, Conflict }
fn existing(rows: &[Bind], binding: Binding) -> Existing {
    let matching: Vec<_> = rows.iter().filter(|row| matches_key(row, binding)).collect();
    if matching.is_empty() { Existing::Vacant }
    else if matching.len() == 1 && owned(matching[0]) { Existing::Ours }
    else { Existing::Conflict }
}

pub fn available() -> bool { std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() && std::env::var_os("WAYLAND_DISPLAY").is_some() }
fn socket_path() -> Result<PathBuf, String> {
    let sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").map_err(|_| "Hyprland is not running.")?;
    if sig.is_empty() || sig.len() > 200 || !sig.bytes().all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c)) || sig == "." || sig == ".." {
        return Err("The Hyprland session identifier is invalid.".into());
    }
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_absolute()).ok_or("Hyprland runtime directory is unavailable.")?;
    let path = runtime.join("hypr").join(sig).join(".socket.sock");
    let meta = std::fs::symlink_metadata(&path).map_err(|_| "Hyprland control socket is unavailable.")?;
    if !meta.file_type().is_socket() || meta.uid() != unsafe { libc::geteuid() } { return Err("Hyprland control socket is not owned by this user.".into()); }
    Ok(path)
}
fn ipc(command: &str) -> Result<String, String> {
    let mut stream = UnixStream::connect(socket_path()?).map_err(|_| "Could not reach Hyprland.")?;
    let timeout = Some(Duration::from_secs(2));
    stream.set_read_timeout(timeout).map_err(|_| "Could not configure the Hyprland connection.")?;
    stream.set_write_timeout(timeout).map_err(|_| "Could not configure the Hyprland connection.")?;
    stream.write_all(command.as_bytes()).map_err(|_| "Could not send the Hyprland request.")?;
    let mut bytes = Vec::new();
    stream.take(1024 * 1024 + 1).read_to_end(&mut bytes).map_err(|_| "Hyprland did not respond.")?;
    if bytes.len() > 1024 * 1024 { return Err("The Hyprland response is too large.".into()); }
    String::from_utf8(bytes).map_err(|_| "Hyprland returned invalid text.".into())
}
fn binds(send: &mut impl FnMut(&str) -> Result<String, String>) -> Result<Vec<Bind>, String> {
    serde_json::from_str(&send("j/binds")?).map_err(|_| "Could not verify existing Hyprland shortcuts. No binding was changed.".into())
}
fn bind_with(binding: Binding, send: &mut impl FnMut(&str) -> Result<String, String>) -> Result<bool, String> {
    match existing(&binds(send)?, binding) {
        Existing::Ours => return Ok(false),
        Existing::Conflict => return Err("That Hyprland shortcut is already in use. Choose another shortcut.".into()),
        Existing::Vacant => {}
    }
    let first = send(&format!("/keyword bindd {},space,{},global,{}", binding.modifiers(), DESCRIPTION, TARGET));
    if matches!(first.as_ref(), Ok(value) if value.trim().eq_ignore_ascii_case("ok")) {
        return if existing(&binds(send)?, binding) == Existing::Ours { Ok(true) } else { Err("Hyprland did not verify the new shortcut.".into()) };
    }
    if existing(&binds(send)?, binding) != Existing::Vacant { return Err("Hyprland shortcut state changed. No additional binding was added.".into()); }
    let lua = format!("/eval hl.bind(\"{}\", hl.dsp.global(\"{}\"), {{ description = \"{}\" }})", binding.lua(), TARGET, DESCRIPTION);
    let response = send(&lua)?;
    if !response.trim().eq_ignore_ascii_case("ok") || existing(&binds(send)?, binding) != Existing::Ours { return Err("Hyprland did not accept the shortcut. Use the tray or configure it in Hyprland.".into()); }
    Ok(true)
}
fn bind(binding: Binding) -> Result<bool, String> { bind_with(binding, &mut ipc) }
fn unbind_with(binding: Binding, send: &mut impl FnMut(&str) -> Result<String,String>) {
    if matches!(binds(send), Ok(rows) if existing(&rows, binding) == Existing::Ours) {
        let first = send(&format!("/keyword unbind {},space", binding.modifiers()));
        if !matches!(first.as_ref(), Ok(value) if value.trim().eq_ignore_ascii_case("ok"))
            && matches!(binds(send), Ok(rows) if existing(&rows, binding) == Existing::Ours) {
            let _ = send(&format!("/eval hl.unbind(\"{}\")", binding.lua()));
        }
    }
}
fn unbind(binding: Binding) { unbind_with(binding, &mut ipc); }

struct Listener {
    pressed: bool,
    handler: Box<dyn Fn() + Send>,
}
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Listener {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
wayland_client::delegate_noop!(Listener: ignore HyprlandGlobalShortcutsManagerV1);
impl Dispatch<HyprlandGlobalShortcutV1, ()> for Listener {
    fn event(state: &mut Self, _: &HyprlandGlobalShortcutV1, event: Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            Event::Pressed { .. } if !state.pressed => { state.pressed = true; (state.handler)(); }
            Event::Released { .. } => state.pressed = false,
            _ => {}
        }
    }
}

struct Worker { stop: Arc<AtomicBool>, handle: Option<JoinHandle<()>> }
impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() { let _ = handle.join(); }
    }
}
fn start_worker(handler: impl Fn() + Send + 'static) -> Result<Worker, String> { start_worker_with(None, handler) }
fn start_worker_with(connection: Option<Connection>, handler: impl Fn() + Send + 'static) -> Result<Worker, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let stopping = stop.clone();
    let (ready, result) = mpsc::sync_channel::<Result<(), String>>(1);
    let handle = thread::spawn(move || {
        let run = || -> Result<(), String> {
            let connection = match connection { Some(connection)=>connection, None=>Connection::connect_to_env().map_err(|_| "Could not connect to Wayland.")? };
            let (globals, mut queue) = registry_queue_init::<Listener>(&connection).map_err(|_| "Could not inspect Wayland shortcuts.")?;
            let qh = queue.handle();
            let manager: HyprlandGlobalShortcutsManagerV1 = globals.bind(&qh, 1..=1, ()).map_err(|_| "This compositor does not expose Hyprland global shortcuts.")?;
            let shortcut = manager.register_shortcut(ACTION.into(), APP_ID.into(), DESCRIPTION.into(), String::new(), &qh, ());
            let mut state = Listener { pressed: false, handler: Box::new(handler) };
            queue.roundtrip(&mut state).map_err(|_| "Hyprland refused the shortcut registration.")?;
            if stopping.load(Ordering::Acquire) { return Ok(()); }
            let _ = ready.send(Ok(()));
            while !stopping.load(Ordering::Acquire) {
                queue.dispatch_pending(&mut state).map_err(|_| "Hyprland closed its shortcut connection.")?;
                queue.flush().map_err(|_| "Hyprland shortcut connection failed.")?;
                if let Some(guard) = queue.prepare_read() {
                    let mut descriptor = libc::pollfd { fd: guard.connection_fd().as_raw_fd(), events: libc::POLLIN, revents: 0 };
                    let status = unsafe { libc::poll(&mut descriptor, 1, 100) };
                    if status > 0 { guard.read().map_err(|_| "Hyprland shortcut connection closed.")?; }
                    else if status < 0 && std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted { return Err("Hyprland shortcut polling failed.".into()); }
                }
            }
            shortcut.destroy();manager.destroy();let _ = queue.flush();
            Ok(())
        };
        if let Err(message) = run() { let _ = ready.try_send(Err(message)); }
    });
    match result.recv_timeout(Duration::from_secs(3)) {
        Ok(Ok(())) => Ok(Worker { stop, handle: Some(handle) }),
        Ok(Err(message)) => { let _ = handle.join(); Err(message) }
        Err(_) => { stop.store(true, Ordering::Release); Err("Hyprland shortcut registration timed out.".into()) }
    }
}

#[derive(Default)]
pub struct Controller { worker: Option<Worker>, binding: Option<Binding>, installed: bool }
impl Controller {
    pub fn clear(&mut self) {
        if self.installed { if let Some(binding) = self.binding { unbind(binding); } }
        self.binding = None;self.installed = false;self.worker = None;
    }
    pub fn configure(&mut self, value: &str, handler: impl Fn() + Send + 'static) -> Result<(), String> {
        let binding = Binding::parse(value).ok_or("Choose a supported shortcut.")?;
        if self.worker.as_ref().and_then(|w| w.handle.as_ref()).is_some_and(JoinHandle::is_finished) { self.clear(); }
        if self.binding != Some(binding) { self.clear(); }
        if self.worker.is_none() { self.worker = Some(start_worker(handler)?); }
        match bind(binding) {
            Ok(installed) => { self.binding = Some(binding);self.installed |= installed;Ok(()) }
            Err(error) => { self.clear();Err(error) }
        }
    }
}
impl Drop for Controller { fn drop(&mut self) { self.clear(); } }

#[derive(Deserialize)]
struct Client { pid: u32, title: String, address: String }
fn own_main_window(rows:&[Client],pid:u32)->Option<&Client>{rows.iter().find(|row|row.pid==pid&&matches!(row.title.as_str(),"Freefall"|"Freefall Desktop")&&row.address.starts_with("0x")&&(3..=20).contains(&row.address.len())&&row.address[2..].bytes().all(|b|b.is_ascii_hexdigit()))}
pub fn focus_freefall() {
    let deadline = Instant::now()+Duration::from_millis(450);
    loop {
        if let Ok(rows) = ipc("j/clients").and_then(|raw| serde_json::from_str::<Vec<Client>>(&raw).map_err(|_| "Could not read Hyprland windows.".to_string())) {
            if let Some(window) = own_main_window(&rows,std::process::id()) {
                let focus = ipc(&format!("/dispatch focuswindow address:{}", window.address));
                if !matches!(focus.as_ref(), Ok(value) if value.trim().eq_ignore_ascii_case("ok")) { let _ = ipc(&format!("/eval hl.dispatch(hl.dsp.focus({{ window = \"address:{}\" }}))", window.address)); }
                return;
            }
        }
        if Instant::now() >= deadline { return; }
        thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rows(s: &str) -> Vec<Bind> { serde_json::from_str(s).unwrap() }
    #[test]
    fn focus_targets_only_own_exact_main_title_and_safe_address(){let rows:Vec<Client>=serde_json::from_str(r#"[{"pid":43,"title":"Freefall Desktop","address":"0x1"},{"pid":42,"title":"Freefall activity","address":"0x2"},{"pid":42,"title":"Freefall Desktop","address":"0x"},{"pid":42,"title":"Freefall Desktop","address":"0xabc"}]"#).unwrap();assert_eq!(own_main_window(&rows,42).unwrap().address,"0xabc");assert!(own_main_window(&rows,44).is_none());let legacy:Vec<Client>=serde_json::from_str(r#"[{"pid":42,"title":"Freefall","address":"0x123"}]"#).unwrap();assert_eq!(own_main_window(&legacy,42).unwrap().address,"0x123");}
    #[test]
    fn check_conflicts_without_overwriting_other_binds() {
        assert_eq!(existing(&rows("[]"),Binding::CtrlShift),Existing::Vacant);
        assert_eq!(existing(&rows(r#"[{"modmask":5,"key":"space","dispatcher":"exec","arg":"something"}]"#),Binding::CtrlShift),Existing::Conflict);
        assert_eq!(existing(&rows(r#"[{"modmask":5,"key":"space","dispatcher":"global","arg":"run.freefall.desktop.community:toggle"}]"#),Binding::CtrlShift),Existing::Ours);
        assert_eq!(existing(&rows(r#"[{"modmask":5,"key":"space","dispatcher":"__lua","description":"Freefall Desktop open or stop"}]"#),Binding::CtrlShift),Existing::Ours);
        assert_eq!(existing(&rows(r#"[{"modmask":5,"key":"space","dispatcher":"global","arg":"run.freefall.desktop.community:toggle"},{"modmask":5,"key":"space","dispatcher":"exec","arg":"other"}]"#),Binding::CtrlShift),Existing::Conflict);
        assert_eq!(existing(&rows(r#"[{"modmask":4,"key":"space","dispatcher":"exec","arg":"other"}]"#),Binding::CtrlShift),Existing::Vacant);
    }
    #[test]
    fn verify_binding_changes_and_never_remove_foreign_shortcuts() {
        let conflict=r#"[{"modmask":5,"key":"space","dispatcher":"exec","arg":"other"}]"#;
        let mut requests=Vec::new();
        assert!(bind_with(Binding::CtrlShift,&mut |cmd|{requests.push(cmd.to_owned());Ok(conflict.into())}).is_err());
        assert_eq!(requests,["j/binds"]);
        requests.clear();
        unbind_with(Binding::CtrlShift,&mut |cmd|{requests.push(cmd.to_owned());Ok(conflict.into())});
        assert_eq!(requests,["j/binds"]);
        let legacy_owned=r#"[{"modmask":5,"key":"space","dispatcher":"global","arg":"run.freefall.desktop.community:toggle"}]"#;
        let mut replies=vec!["[]","ok",legacy_owned].into_iter();
        assert_eq!(bind_with(Binding::CtrlShift,&mut |cmd|{requests.push(cmd.to_owned());Ok(replies.next().unwrap().into())}),Ok(true));
        assert!(requests.iter().any(|cmd|cmd=="/keyword bindd CTRL SHIFT,space,Freefall Desktop open or stop,global,run.freefall.desktop.community:toggle"));
        let lua_owned=r#"[{"modmask":5,"key":"space","dispatcher":"__lua","description":"Freefall Desktop open or stop"}]"#;
        let mut replies=vec!["[]","unknown request","[]","ok",lua_owned].into_iter();
        assert_eq!(bind_with(Binding::CtrlShift,&mut |cmd|{requests.push(cmd.to_owned());Ok(replies.next().unwrap().into())}),Ok(true));
        assert!(requests.iter().any(|cmd|cmd=="/eval hl.bind(\"CTRL + SHIFT + SPACE\", hl.dsp.global(\"run.freefall.desktop.community:toggle\"), { description = \"Freefall Desktop open or stop\" })"));
    }
    mod server_protocol {
        use wayland_server;
        pub mod __interfaces {
            use wayland_server::backend as wayland_backend;
            wayland_scanner::generate_interfaces!("protocols/hyprland-global-shortcuts-v1.xml");
        }
        use self::__interfaces::*;
        wayland_scanner::generate_server_code!("protocols/hyprland-global-shortcuts-v1.xml");
    }
    use server_protocol::{hyprland_global_shortcuts_manager_v1::{HyprlandGlobalShortcutsManagerV1 as ServerManager, Request as ManagerRequest}, hyprland_global_shortcut_v1::{HyprlandGlobalShortcutV1 as ServerShortcut, Request as ShortcutRequest}};
    use wayland_server::{Client as ServerClient, DataInit, Dispatch as ServerDispatch, Display, DisplayHandle, GlobalDispatch, New};
    struct Fixture { shortcut: Option<ServerShortcut> }
    impl GlobalDispatch<ServerManager, ()> for Fixture {
        fn bind(_: &mut Self, _: &DisplayHandle, _: &ServerClient, resource: New<ServerManager>, _: &(), init: &mut DataInit<'_, Self>) { init.init(resource, ()); }
    }
    impl ServerDispatch<ServerManager, ()> for Fixture {
        fn request(state: &mut Self, _: &ServerClient, _: &ServerManager, request: ManagerRequest, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
            if let ManagerRequest::RegisterShortcut{shortcut,id,app_id,..}=request {
                assert_eq!(id,ACTION);assert_eq!(app_id,APP_ID);state.shortcut=Some(init.init(shortcut,()));
            }
        }
    }
    impl ServerDispatch<ServerShortcut, ()> for Fixture {
        fn request(_: &mut Self, _: &ServerClient, _: &ServerShortcut, _: ShortcutRequest, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
    }
    #[test]
    fn actual_wayland_protocol_press_release_and_duplicate_suppression() {
        let (client,server)=UnixStream::pair().unwrap();
        let server_thread=thread::spawn(move || {
            let mut display=Display::<Fixture>::new().unwrap();
            let mut handle=display.handle();
            handle.create_global::<Fixture,ServerManager,_>(1,());
            handle.insert_client(server,Arc::new(())).unwrap();
            let mut fixture=Fixture{shortcut:None};
            let deadline=Instant::now()+Duration::from_secs(3);
            let mut sent=false;
            while Instant::now()<deadline {
                display.dispatch_clients(&mut fixture).unwrap();
                if let Some(shortcut)=fixture.shortcut.as_ref().filter(|_|!sent) {
                    shortcut.pressed(0,1,1);shortcut.pressed(0,1,2);shortcut.released(0,1,3);shortcut.pressed(0,1,4);shortcut.released(0,1,5);
                    sent=true;
                }
                display.flush_clients().unwrap();
                if sent { thread::sleep(Duration::from_millis(150));break; }
                thread::sleep(Duration::from_millis(2));
            }
            assert!(sent);
        });
        let (send,recv)=mpsc::channel();
        let worker=start_worker_with(Some(Connection::from_socket(client).unwrap()),move || {let _=send.send(());}).unwrap();
        assert_eq!(recv.recv_timeout(Duration::from_secs(2)),Ok(()));
        assert_eq!(recv.recv_timeout(Duration::from_secs(2)),Ok(()));
        assert!(recv.recv_timeout(Duration::from_millis(80)).is_err());
        drop(worker);server_thread.join().unwrap();
    }

}
