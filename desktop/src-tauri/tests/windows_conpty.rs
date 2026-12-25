#![cfg(windows)]
#[path = "../src/windows_terminal.rs"]
mod windows_terminal;
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use std::io::{IsTerminal, Read, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const VERIFIED: &str = "brain verified: it is the brain this launch started";
const PROMPT: &str = "Freefall sends your screen, the text you type and the text of the app you use to the brain on this computer; it names no hosted service, while this run lasts. No screen is sent before you accept. Press Enter to accept, or type n and Enter to stop: ";

#[test]
fn fixture() {
    if std::env::var("FREEFALL_CONPTY_FIXTURE").as_deref() != Ok("1") { return; }
    assert!(std::io::stdin().is_terminal());
    println!();
    println!("{VERIFIED}");
    eprint!("{PROMPT}");
    std::io::stderr().flush().unwrap();
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    assert_eq!(line.trim(), "n");
    println!("fixture denied");
}

#[test]
fn conpty_denial_without_engine() {
    let pair = native_pty_system().openpty(PtySize {rows: 28, cols: 8192, pixel_width: 0, pixel_height: 0}).unwrap();
    let mut reader = pair.master.try_clone_reader().unwrap();
    let mut writer = pair.master.take_writer().unwrap();
    let mut command = CommandBuilder::new(std::env::current_exe().unwrap());
    command.args(["--exact", "fixture", "--nocapture"]);
    command.env("FREEFALL_CONPTY_FIXTURE", "1");
    let mut child = pair.slave.spawn_command(command).unwrap();
    drop(pair.slave);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut filter = windows_terminal::VtFilter::default();
        let mut buf = [0u8; 8192];
        loop {
            let Ok(n) = reader.read(&mut buf) else { break; };
            if n == 0 { break; }
            if tx.send(filter.clean(&buf[..n])).is_err() { break; }
        }
    });
    let started = Instant::now();
    let mut data = Vec::new();
    let mut verified = false;
    let mut prompt = false;
    while started.elapsed() < Duration::from_secs(15) {
        let Ok(line) = rx.recv_timeout(Duration::from_millis(100)) else { continue; };
        data.extend(line);
        let text = String::from_utf8_lossy(&data);
        verified = text.lines().any(|line| line.trim_end_matches('\r') == VERIFIED);
        prompt = verified && text.contains(PROMPT);
        if prompt { break; }
    }
    if !verified || !prompt {
        let _ = child.kill();
        let _ = child.wait();
        panic!("Windows ConPTY did not expose the exact ownership and disclosure text");
    }
    writer.write_all(b"n\r").unwrap();
    writer.flush().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert_eq!(status.exit_code(), 0);
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("Windows ConPTY did not deliver the explicit denial");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
