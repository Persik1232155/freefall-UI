use global_hotkey::{hotkey::{Code, HotKey, Modifiers}, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use gtk::{glib, prelude::*};
use std::{cell::{Cell, RefCell}, io::{self, BufRead}, rc::Rc, time::{Duration, Instant}};
use tao::{dpi::{LogicalPosition, LogicalSize}, event::Event, event_loop::{ControlFlow, EventLoopBuilder}, platform::unix::WindowExtUnix, window::{Window, WindowBuilder}};

#[derive(Clone, Copy)]
enum FixtureEvent { Toggle, Hide, Passive, CancelPassive, Replace }

#[derive(Default)]
struct State { generation: Cell<u64>, current: Cell<Option<u64>> }

fn ready(w: &gtk::ApplicationWindow) -> bool {
    w.is_mapped() && w.is_visible() && w.accepts_focus()
        && w.window().is_some_and(|native| native.is_viewable())
}

fn arm(w: &Rc<Window>, state: &Rc<State>, g: u64) {
    let delay = Duration::from_millis(500);
    let deadline = Instant::now() + delay;
    let native = w.gtk_window().clone();
    let pending = Rc::new(RefCell::new(None::<glib::SignalHandlerId>));
    let draw = pending.clone();
    let web = w.clone();
    let state_draw = state.clone();
    let id = native.connect_draw(move |window, _| {
        let valid = Instant::now() < deadline && state_draw.current.get() == Some(g);
        if !valid || ready(window) {
            let handler = draw.borrow_mut().take();
            if let Some(handler) = handler {
                window.disconnect(handler);
                if valid {
                    let web = web.clone();
                    let state = state_draw.clone();
                    glib::source::idle_add_local_once(move || {
                        if Instant::now() >= deadline || state.current.get() != Some(g)
                            || !ready(web.gtk_window()) {
                            println!("DISCARD {g}");
                            return;
                        }
                        if web.gtk_window().is_active() {
                            println!("ALREADY {g}");
                        } else {
                            println!("REQUEST {g}");
                            web.set_focus();
                        }
                    });
                } else {
                    println!("DISCARD {g}");
                }
            }
        }
        glib::Propagation::Proceed
    });
    pending.replace(Some(id));
    let cleanup = native.clone();
    glib::source::timeout_add_local_once(delay, move || {
        let handler = pending.borrow_mut().take();
        if let Some(handler) = handler {
            cleanup.disconnect(handler);
            println!("EXPIRE {g}");
        }
    });
    native.queue_draw();
}

fn open(w: &Rc<Window>, state: &Rc<State>, entry: &gtk::Entry) -> u64 {
    assert!(state.current.get().is_none());
    let g = state.generation.get() + 1;
    state.generation.set(g);
    state.current.set(Some(g));
    entry.set_text("");
    entry.grab_focus(); // widget focus only; never activates the toplevel
    arm(w, state, g);
    w.set_visible(true);
    println!("OPEN {g}");
    g
}

fn close(w: &Window, state: &State) {
    if let Some(g) = state.current.replace(None) { println!("CLOSE {g}"); }
    w.set_visible(false);
}

fn main() {
    let event_loop = EventLoopBuilder::<FixtureEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let control = proxy.clone();
    let w = Rc::new(WindowBuilder::new()
        .with_title("Freefall focus preflight")
        .with_inner_size(LogicalSize::new(540, 118))
        .with_position(LogicalPosition::new(370, 12))
        .with_visible(false).with_focused(false).with_focusable(true)
        .with_decorations(false).with_always_on_top(true)
        .build(&event_loop).expect("native window"));
    w.set_skip_taskbar(true).expect("taskbar hint");
    let entry = gtk::Entry::new();
    w.default_vbox().expect("native vbox").pack_start(&entry, true, true, 0);
    entry.show();
    entry.connect_changed(|e| println!("ENTRY {}", e.text()));

    let state = Rc::new(State::default());
    let manager = GlobalHotKeyManager::new().expect("global hotkey manager");
    let mods = Some(Modifiers::CONTROL | Modifiers::SHIFT);
    let normal = HotKey::new(mods, Code::Space);
    manager.register(normal).expect("actual user hotkey register");
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if event.state == HotKeyState::Pressed && event.id == normal.id() {
            let _ = proxy.send_event(FixtureEvent::Toggle);
        }
    }));
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            let event = match line.as_deref() {
                Ok("HIDE") => FixtureEvent::Hide,
                Ok("PASSIVE") => FixtureEvent::Passive,
                Ok("CANCEL_PASSIVE") => FixtureEvent::CancelPassive,
                Ok("REPLACE") => FixtureEvent::Replace,
                _ => { eprintln!("INVALID_FIXTURE_CONTROL"); break; }
            };
            if control.send_event(event).is_err() { break; }
        }
    });
    println!("READY");
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        let _keep_manager = &manager;
        match event {
            Event::UserEvent(FixtureEvent::Toggle) => {
                if state.current.get().is_some() { close(&w, &state); }
                else { open(&w, &state, &entry); }
            }
            Event::UserEvent(FixtureEvent::Hide) => {
                close(&w, &state); println!("HIDE");
            }
            Event::UserEvent(FixtureEvent::Passive) => {
                assert!(state.current.get().is_none());
                w.set_visible(true); println!("PASSIVE");
            }
            Event::UserEvent(FixtureEvent::CancelPassive) => {
                let old = open(&w, &state, &entry);
                close(&w, &state);
                w.set_visible(true);
                println!("CANCEL_PASSIVE {old}");
            }
            Event::UserEvent(FixtureEvent::Replace) => {
                let old = open(&w, &state, &entry);
                close(&w, &state);
                let new = open(&w, &state, &entry);
                println!("REPLACED {old} {new}");
            }
            _ => {}
        }
    });
}
