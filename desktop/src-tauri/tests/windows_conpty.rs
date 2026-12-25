#![cfg(windows)]
#[path = "../src/windows_terminal.rs"]
mod windows_terminal;
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use std::io::{IsTerminal, Read, Write};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

const FIXTURE_CAPTURE_LIMIT: usize = 16 * 1024;
static CONPTY_CASES: Mutex<()> = Mutex::new(());

const VERIFIED: &str = "brain verified: it is the brain this launch started";
const CACHED: &str = "consent: accepted on an earlier run for these recipients";
const PROMPT: &str = "Freefall sends your screen, the text you type and the text of the app you use to the brain on this computer; it names no hosted service, while this run lasts. No screen is sent before you accept. Press Enter to accept, or type n and Enter to stop: ";

#[test]
fn fixture() {
    let mode = std::env::var("FREEFALL_CONPTY_FIXTURE").unwrap_or_default();
    if !matches!(mode.as_str(), "deny" | "cached") { return; }
    let stdin_terminal = std::io::stdin().is_terminal();
    println!();
    println!("fixture mode={mode}; stdin_terminal={stdin_terminal}; stdout_terminal={}; stderr_terminal={}", std::io::stdout().is_terminal(), std::io::stderr().is_terminal());
    std::io::stdout().flush().unwrap();
    assert!(stdin_terminal);
    println!("{VERIFIED}");
    std::io::stdout().flush().unwrap();
    if mode == "cached" {
        println!("{CACHED}");
        std::io::stdout().flush().unwrap();
        return;
    }
    eprint!("{PROMPT}");
    std::io::stderr().flush().unwrap();
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    assert_eq!(line.trim(), "n");
    println!("fixture denied");
}

fn exact_disclosure(data: &[u8], cached: bool) -> (bool, bool) {
    let mut verified = false;
    let mut lines = data.split(|b| *b == b'\n').peekable();
    while let Some(bytes) = lines.next() {
        let complete = lines.peek().is_some();
        let line: String = String::from_utf8_lossy(bytes).chars()
            .filter(|c| !c.is_control() || *c == '\t')
            .collect();
        if complete && line == VERIFIED { verified = true; continue; }
        let exact_prompt = bytes == PROMPT.as_bytes() || bytes.strip_suffix(b"\r") == Some(PROMPT.as_bytes());
        if verified && ((!cached && exact_prompt) || (cached && complete && line == CACHED)) {
            return (true, true);
        }
    }
    (verified, false)
}

#[test]
fn disclosure_requires_exact_logical_line_after_owner() {
    assert_eq!(exact_disclosure(format!("{VERIFIED}\r\n{PROMPT}").as_bytes(), false), (true, true));
    assert_eq!(exact_disclosure(format!("{VERIFIED}\r\nextra {PROMPT}").as_bytes(), false), (true, false));
    assert_eq!(exact_disclosure(format!("{VERIFIED}\r\n\r{PROMPT}").as_bytes(), false), (true, false));
    assert_eq!(exact_disclosure(format!("{PROMPT}\r\n{VERIFIED}\r\n").as_bytes(), false), (true, false));
    assert_eq!(exact_disclosure(format!("{VERIFIED}\r\n{CACHED}\r\n").as_bytes(), true), (true, true));
}

enum FixtureRead {
    Data { raw: Vec<u8>, filtered: Vec<u8>, cursor_report: bool },
    Eof,
    Error { kind: std::io::ErrorKind, os: Option<i32> },
}

fn append_bounded(dst: &mut Vec<u8>, data: &[u8]) {
    let remaining = FIXTURE_CAPTURE_LIMIT.saturating_sub(dst.len());
    dst.extend_from_slice(&data[..remaining.min(data.len())]);
}

fn run_fixture(cached: bool) {
    let _serial = CONPTY_CASES.lock().unwrap_or_else(|e| e.into_inner());
    let pair = native_pty_system().openpty(PtySize {rows: 28, cols: 8192, pixel_width: 0, pixel_height: 0}).unwrap();
    let mut reader = pair.master.try_clone_reader().unwrap();
    let mut writer = pair.master.take_writer().unwrap();
    let mut command = CommandBuilder::new(std::env::current_exe().unwrap());
    command.args(["--exact", "fixture", "--nocapture"]);
    command.env("FREEFALL_CONPTY_FIXTURE", if cached { "cached" } else { "deny" });
    let mut child = pair.slave.spawn_command(command).unwrap();
    drop(pair.slave);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut filter = windows_terminal::VtFilter::default();
        let mut buf = [0u8; 8192];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => { let _ = tx.send(FixtureRead::Eof); break; }
                Ok(n) => {
                    let raw = buf[..n].to_vec();
                    let filtered = filter.clean(&raw);
                    let cursor_report = filter.take_startup_cursor_report();
                    if tx.send(FixtureRead::Data { raw, filtered, cursor_report }).is_err() { break; }
                }
                Err(e) => {
                    let _ = tx.send(FixtureRead::Error { kind: e.kind(), os: e.raw_os_error() });
                    break;
                }
            }
        }
    });
    let started = Instant::now();
    let mut raw_data = Vec::new();
    let mut data = Vec::new();
    let mut verified = false;
    let mut prompt = false;
    let mut read_end = String::from("still open");
    let mut observed_exit = None;
    let mut cursor_reported = false;
    while started.elapsed() < Duration::from_secs(15) {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(FixtureRead::Data { raw, filtered, cursor_report }) => {
                append_bounded(&mut raw_data, &raw);
                append_bounded(&mut data, &filtered);
                if cursor_report {
                    assert!(!cursor_reported, "duplicate startup cursor request");
                    windows_terminal::reply_startup_cursor(&mut *writer).unwrap();
                    cursor_reported = true;
                }
                (verified, prompt) = exact_disclosure(&data, cached);
                if prompt { break; }
            }
            Ok(FixtureRead::Eof) => { read_end = "EOF".into(); break; }
            Ok(FixtureRead::Error { kind, os }) => {
                read_end = format!("read error {kind:?}, OS code {os:?}");
                break;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                read_end = "reader disconnected".into();
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if observed_exit.is_none() {
            if let Some(status) = child.try_wait().unwrap() {
                observed_exit = Some(status.exit_code());
            }
        }
    }
    if !verified || !prompt {
        let before_stop = child.try_wait().ok().flatten().map(|status| status.exit_code()).or(observed_exit);
        if before_stop.is_none() {
            let _ = child.kill();
            let _ = child.wait();
        }
        panic!("Windows ConPTY did not expose the exact ownership and disclosure text; cached={cached}, cursor_reported={cursor_reported}, owner={verified}, disclosure={prompt}, reader={read_end}, child_exit_before_stop={before_stop:?}, raw_len={}, filtered_len={}, raw={:?}, filtered={:?}", raw_data.len(), data.len(), String::from_utf8_lossy(&raw_data), String::from_utf8_lossy(&data));
    }
    if !cached {
        writer.write_all(b"n\r").unwrap();
        writer.flush().unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert_eq!(status.exit_code(), 0);
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("Windows ConPTY fixture did not finish");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn conpty_denial_without_engine() {
    run_fixture(false);
}

#[test]
fn conpty_cached_consent_without_engine() {
    run_fixture(true);
}
