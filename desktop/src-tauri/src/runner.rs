use crate::{bridge_consent::{RemoteConsent, RemotePermit, CORE_CHALLENGE, REMOTE_CHALLENGE,SERVICE_CHALLENGE}, opencode_bridge::{self, BackendSelection}};
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{mpsc, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, State};

const VERSION: &str = "0.3.1+desktop-timer.1";
#[cfg(not(windows))]
const ENGINE: &str = "resources/core/Freefall-linux-x86_64.AppImage";
#[cfg(not(windows))]
const CORE_SUMS: &str = include_str!("../resources/core/SHA256SUMS");
const DESKTOP_CHALLENGE: &str = "desktop-background-v1";
const DESKTOP_PROMPT: &str = "Freefall Desktop: allow background actions across the visible compatible applications on 1 selected display(s) for this task only. The app will not take over your physical pointer or keyboard focus; unknown, protected or stale targets are refused. Screen and recipient sharing still requires separate consent. Stop revokes this permission. Type ALLOW DESKTOP to approve, or n to cancel: ";
const DESKTOP_READY: &str = "desktop background consent verified: this owned session";
const CONSENT_START: &str = "Freefall sends your screen, the text you type and the text of the app you use to ";
const CONSENT_END: &str = "Press Enter to accept, or type n and Enter to stop: ";
const LINE_LIMIT: usize = 64 * 1024;
type PtyWriter = Arc<Mutex<Box<dyn Write + Send>>>;

#[derive(Default, Clone)]
pub struct RunnerState(Arc<Mutex<Inner>>);

#[derive(Default)]
struct Inner {
    next: u64,
    active: Option<Active>,
    last_diagnostic: Option<Diagnostic>,
    last_terminal: Option<TerminalOutcome>,
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct TerminalOutcome { run_id: u64, status: &'static str }

struct Active {
    id: u64,
    phase: &'static str,
    stop: bool,
    awaiting_consent: bool,
    #[cfg(windows)]
    disclosure_seen: bool,
    fresh_core_approved: bool,
    desktop_requested: bool,
    desktop_scope_seen: bool,
    desktop_scope_approved: bool,
    desktop_scope_approved_at: Option<Instant>,
    desktop_ack_verified: bool,
    pending_native: Option<&'static str>,
    remote_challenge: Option<&'static str>,
    remote_consent: RemoteConsent,
    writer: Option<PtyWriter>,
    brain_port: Option<u16>,
    brain_connection: &'static str,
    expense: Option<ExpenseSnapshot>,
    expense_stdout_drained: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRequest {
    text: String,
    mode: String,
    #[serde(default)]
    desktop_background: bool,
    private_target: Option<String>,
    seconds: Option<u64>,
    max_width: Option<u32>,
    api_key: Option<String>,
    #[serde(default)]
    use_open_code_key: bool,
    #[serde(default)]
    open_code_service_selection_id: Option<String>,
    #[serde(default)]
    launcher_generation: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    available: bool,
    desktop_background_available: bool,
    desktop_background_reason: String,
    running: bool,
    awaiting_consent: bool,
    run_id: Option<u64>,
    version: &'static str,
    platform: &'static str,
    message: String,
    phase: &'static str,
    display_session: &'static str,
    display_available: bool,
    brain_port: Option<u16>,
    brain_connection: &'static str,
    diagnostic: Option<&'static str>,
    last_terminal_run_id: Option<u64>,
    last_terminal_status: Option<&'static str>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StateEvent {
    run_id: u64,
    status: &'static str,
    message: Option<String>,
    exit_code: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expense: Option<ExpenseTerminal>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct OutputEvent {
    run_id: u64,
    text: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ConsentEvent {
    run_id: u64,
    challenge_id: &'static str,
    question: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartResult {
    run_id: u64,
}

#[cfg(not(windows))]
fn engine_path(app: &AppHandle) -> Result<PathBuf, String> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("This build needs the upstream Linux x86-64 engine.".into());
    }
    app.path()
        .resolve(ENGINE, tauri::path::BaseDirectory::Resource)
        .map_err(|_| "The bundled Freefall engine could not be located.".into())
}

#[cfg(windows)]
fn engine_path(app: &AppHandle) -> Result<PathBuf, String> {
    if !cfg!(target_arch = "x86_64") { return Err("This build needs the Windows x64 runtime.".into()); }
    app.path().resolve(crate::windows_core::resource_relative()?, tauri::path::BaseDirectory::Resource)
        .map_err(|_| "The bundled Windows runtime could not be located.".into())
}

#[cfg(windows)]
fn verify_engine(path: &Path) -> Result<(), String> {
    crate::windows_core::verify(path)
}

#[cfg(not(windows))]
fn verify_engine(path: &Path) -> Result<(), String> {
    let file = File::open(path).map_err(|_| "The bundled Freefall engine is missing.")?;
    if !file.metadata().map_err(|_| "Cannot inspect Freefall engine.")?.is_file() {
        return Err("Freefall engine is not a regular file.".into());
    }
    let mut rdr = std::io::BufReader::new(file);
    let mut hasher = Sha256::new();
    let mut block = [0u8; 64 * 1024];
    loop {
        let n = rdr.read(&mut block).map_err(|_| "Cannot verify Freefall engine.")?;
        if n == 0 {
            break;
        }
        hasher.update(&block[..n]);
    }
    let expected = CORE_SUMS.split_whitespace().next().unwrap_or_default();
    if format!("{:x}", hasher.finalize()) != expected {
        return Err("Freefall engine integrity check failed. Reinstall this desktop build.".into());
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrityResult {
    ok: bool,
    message: String,
    code: String,
}

fn integrity_failure_code(message:&str)->&'static str{
    #[cfg(windows)]
    { crate::windows_core::integrity_reason(message) }
    #[cfg(not(windows))]
    { let _=message; "runtime_integrity" }
}

#[tauri::command]
pub async fn verify_engine_integrity(app: AppHandle) -> IntegrityResult {
    let path = match engine_path(&app) {
        Ok(path) => path,
        Err(message) => return IntegrityResult { ok: false, message, code:"runtime_inaccessible".into() },
    };
    match tauri::async_runtime::spawn_blocking(move || verify_engine(&path)).await {
        Ok(Ok(())) => IntegrityResult { ok: true, message: format!("Bundled Freefall {} matches its expected SHA-256.", VERSION), code:"ready".into() },
        Ok(Err(message)) => IntegrityResult { ok: false, code:integrity_failure_code(&message).into(), message },
        Err(_) => IntegrityResult { ok: false, message: "The engine integrity check did not complete.".into(), code:"runtime_inaccessible".into() },
    }
}

fn desktop_probe_reply(success:bool,code:Option<i32>,bytes:&[u8])->&'static str{
    if bytes.len()>256{return "probe_invalid"}
    let Ok(raw)=std::str::from_utf8(bytes)else{return "probe_invalid"};
    let raw=raw.trim_end_matches(['\r','\n']);
    if success&&raw=="desktop-background-v1 available"{return "ready"}
    if success||code!=Some(2){return "probe_invalid"}
    match raw.strip_prefix("desktop-background-v1 unavailable "){
        Some("unsupported_build")=>"unsupported_build",
        Some("windows_initialization_failed")=>"windows_initialization_failed",
        Some("desktop_station_unavailable")=>"desktop_station_unavailable",
        Some("desktop_locked_or_secure")=>"desktop_locked_or_secure",
        Some("token_unverified")=>"token_unverified",
        Some("elevated_token")=>"elevated_token",
        Some("uiaccess_token")=>"uiaccess_token",
        Some("session_unavailable")=>"session_unavailable",
        Some("integrity_unsupported")=>"integrity_unsupported",
        Some("capture_initialization_failed")=>"capture_initialization_failed",
        Some("display_count_unsupported")=>"display_count_unsupported",
        Some("capture_geometry_unavailable")=>"capture_geometry_unavailable",
        _=>"probe_invalid",
    }
}

#[cfg(windows)]
fn desktop_background_probe(path:&Path)->&'static str{
    use std::os::windows::process::CommandExt;
    if option_env!("FREEFALL_DESKTOP_BACKGROUND_CANDIDATE")!=Some("1"){return "unsupported_build"}
    if !path.is_dir(){return "runtime_missing"}
    if let Err(message)=verify_engine(path){return crate::windows_core::integrity_reason(&message)}
    let client=path.join(crate::windows_core::CLIENT);
    let mut command=Command::new(&client);command.arg("--desktop-status").env_clear().stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(0x08000000);
    if let Some(parent)=client.parent(){command.current_dir(parent);}
    for (k,v) in process_env(){command.env(k,v);}
    let Ok(mut child)=command.spawn()else{return "probe_launch_failed"};
    let deadline=Instant::now()+Duration::from_secs(8);
    loop{
        match child.try_wait(){
            Ok(Some(status))=>{
                let mut bytes=Vec::new();let ok=child.stdout.take().is_some_and(|o|o.take(257).read_to_end(&mut bytes).is_ok());
                return if ok{desktop_probe_reply(status.success(),status.code(),&bytes)}else{"probe_invalid"};
            },
            Ok(None) if Instant::now()<deadline=>thread::sleep(Duration::from_millis(25)),
            Ok(None)=>{let _=child.kill();let _=child.wait();return "probe_timeout";},
            Err(_)=>{let _=child.kill();let _=child.wait();return "probe_launch_failed";}
        }
    }
}
#[cfg(not(windows))]
fn desktop_background_probe(_: &Path)->&'static str{"unsupported_build"}

fn desktop_background_status(app:&AppHandle,fresh:bool)->&'static str{
    if option_env!("FREEFALL_DESKTOP_BACKGROUND_CANDIDATE")!=Some("1"){return "unsupported_build"}
    static CACHE:std::sync::OnceLock<Mutex<Option<(Instant,&'static str)>>> = std::sync::OnceLock::new();
    let mut cache=CACHE.get_or_init(||Mutex::new(None)).lock().unwrap_or_else(|e|e.into_inner());
    if !fresh{if let Some((at,value))=*cache{if at.elapsed()<Duration::from_secs(3){return value}}}
    let value=engine_path(app).map_or("runtime_missing",|p|desktop_background_probe(&p));*cache=Some((Instant::now(),value));value
}

#[tauri::command]
pub fn engine_status(app: AppHandle, state: State<'_, RunnerState>) -> EngineStatus {
    let available = engine_path(&app).is_ok_and(|p| if cfg!(windows) { p.is_dir() } else { p.is_file() });
    let desktop_background_reason=if available{desktop_background_status(&app,false)}else{"runtime_missing"};
    let desktop_background_available=desktop_background_reason=="ready";
    let guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
    let active = guard.active.as_ref();
    let (display_session, display_available) = display_session();
    EngineStatus {
        available,
        desktop_background_available,
        desktop_background_reason:desktop_background_reason.into(),
        running: active.is_some(),
        awaiting_consent: active.is_some_and(|a| a.awaiting_consent),
        run_id: active.map(|a| a.id),
        version: VERSION,
        platform: std::env::consts::OS,
        phase: active.map_or("idle", |a| a.phase),
        display_session,
        display_available,
        brain_port: active.and_then(|a| a.brain_port),
        brain_connection: active.map_or("idle", |a| a.brain_connection),
        diagnostic: guard.last_diagnostic.map(|d| d.message),
        last_terminal_run_id: guard.last_terminal.map(|t| t.run_id),
        last_terminal_status: guard.last_terminal.map(|t| t.status),
        message: if !available {
            "The upstream engine is not bundled for this platform."
        } else if active.is_some() {
            "A Freefall session is active."
        } else {
            "Freefall is installed. Screen access is off until you start a task."
        }.into(),
    }
}

#[cfg(not(windows))]
fn display_session() -> (&'static str, bool) {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let x11 = std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty());
    let kind = match std::env::var("XDG_SESSION_TYPE").ok().as_deref() {
        Some("wayland") => "wayland",
        Some("x11") => "x11",
        _ if wayland => "wayland",
        _ if x11 => "x11",
        _ => "unknown",
    };
    (kind, if kind == "wayland" { wayland } else { x11 })
}

#[cfg(windows)]
fn display_session() -> (&'static str, bool) {
    ("windows", std::env::var_os("SESSIONNAME").is_some_and(|s| !s.is_empty()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Diagnostic {
    code: &'static str,
    message: &'static str,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DiagnosticEvent {
    run_id: u64,
    code: &'static str,
    message: &'static str,
}

fn classify_failure(line: &str) -> Option<Diagnostic> {
    let l = line.to_ascii_lowercase();
    let any = |needles: &[&str]| needles.iter().any(|n| l.contains(n));
    let exact = l.trim().strip_prefix("error:").or_else(||l.trim().strip_prefix("capture:")).or_else(||l.trim().strip_prefix("log:")).unwrap_or("").trim();
    let (code, message) = if exact=="desktop_no_eligible_windows" {
        ("desktop-no-eligible-windows", "No eligible ordinary app window is visible. Open the intended app on the active desktop and retry.")
    } else if matches!(exact,"desktop_capture_unverified"|"desktop_capture_target_changed"|"desktop_display_unverified"|"desktop_capture_scope_unverified"|"unknown display") {
        ("desktop-capture-unverified", "Freefall could not verify a stable desktop frame. Keep the intended windows visible and retry.")
    } else if any(&["already in use", "eaddrinuse"]) && any(&["address", "port", "eaddrinuse"]) {
        ("port-busy", "The local brain reported a port collision. Stop the current session and retry.")
    } else if any(&["libpipewire-0.3.so", "needs pipewire's library"]) {
        ("pipewire-library", "Freefall cannot load the host PipeWire library. Install your distribution’s PipeWire library and restart Freefall.")
    } else if any(&["pipewire:", "pipewire thread", "pipewire stream"]) {
        ("pipewire-stream", "Freefall reported a PipeWire capture problem. Check the system’s screen-sharing services and retry in the desktop session.")
    } else if any(&["screencast", "remote desktop portal", "org.freedesktop.portal", "portal:"]) {
        ("screen-portal", "Freefall reported a desktop screen-sharing portal problem. Check the desktop’s XDG portal backend and screen-share permission.")
    } else if any(&["private mode needs the at-spi bus", "org.a11y.bus", "at-spi2-core"]) {
        ("accessibility-bus", "Private app control requires the Linux accessibility service (at-spi2-core). Check that it is installed and available in your desktop session before retrying.")
    } else if any(&["no display", "no visible window", "x11 connect", "failed to open display", "display is not set", "display unavailable"]) {
        ("display", "Freefall reported an unavailable display or target window. Open the intended app in the active graphical session and retry.")
    } else if any(&["owner proof", "owner handshake", "owner token", "brain did not prove", "brain identity"]) {
        ("brain-ownership", "Freefall could not establish the local brain’s identity. No new session should be trusted; stop and retry.")
    } else if any(&["api key", "access token", "authentication_error", "invalid_api_key", "http 401", "status 401", "unauthenticated"]) {
        ("provider-auth", "The provider reported a credential or authentication problem. Review the selected provider’s connection settings.")
    } else if any(&["rate limit", "rate_limit", "resource_exhausted", "quota", "http 429", "status 429"]) {
        ("provider-quota", "The provider reported a rate limit or quota problem. Check its usage limits before retrying.")
    } else if any(&["model not found", "model unavailable", "model_not_found", "not available in this build", "unsupported model"]) {
        ("provider-model", "The requested provider or model may not be available in this engine. Review provider and model selection.")
    } else if any(&["connection refused", "connecterror", "connection reset", "failed to connect", "network unreachable", "connection closed"]) {
        ("connection", "Freefall reported a connection failure. Check the local brain and selected provider connection.")
    } else if any(&["timed out", "timeout", "deadline exceeded"]) {
        ("timeout", "Freefall reported a timeout. Check provider connectivity and the configured task duration.")
    } else if any(&["permission denied", "access denied", "permissionerror", "permission_denied", "http 403", "status 403"]) {
        ("permission", "Freefall reported denied access. Review application permissions or the provider’s authorization.")
    } else if any(&["error while loading shared libraries", "modulenotfounderror", "cannot execute binary", "exec format error"]) {
        ("engine-dependency", "A required engine runtime component could not be loaded. Check the supported Linux build and package dependencies.")
    } else {
        return None;
    };
    Some(Diagnostic { code, message })
}

fn note_diagnostic(app: &AppHandle, state: &RunnerState, id: u64, diagnostic: Diagnostic) {
    let mut guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
    if !guard.active.as_ref().is_some_and(|a| a.id == id && !a.stop)
        || guard.last_diagnostic == Some(diagnostic) { return; }
    guard.last_diagnostic = Some(diagnostic);
    drop(guard);
    let _ = app.emit("freefall:diagnostic", DiagnosticEvent { run_id: id, code: diagnostic.code, message: diagnostic.message });
}

fn update_connection(state: &RunnerState, id: u64, port: Option<u16>, connection: &'static str) {
    let mut guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(active) = guard.active.as_mut().filter(|a| a.id == id && !a.stop) {
        if let Some(port) = port { active.brain_port = Some(port); }
        active.brain_connection = connection;
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ExpenseSnapshot {
    seq: u64,
    reported: u64,
    estimated: u64,
    unknown: u64,
    pending: u64,
    reported_nano: u64,
    estimated_nano: u64,
}

fn parse_expense(line: &str, nonce: &str) -> Option<ExpenseSnapshot> {
    let json = line.strip_prefix("FREEFALL_COST_V1 ")?.strip_prefix(nonce)?.strip_prefix(' ')?;
    if nonce.len() != 64 || json.len() > 512 { return None; }
    let value: ExpenseSnapshot = serde_json::from_str(json.trim_end()).ok()?;
    if value.seq == 0 || value.seq > 2_000_000 || [value.reported,value.estimated,value.unknown,value.pending].iter().any(|n|*n>1_000_000)
        || value.reported_nano > 100_000_000_000_000 || value.estimated_nano > 100_000_000_000_000
        || value.reported==0&&value.reported_nano!=0 || value.estimated==0&&value.estimated_nano!=0
        || value.seq != 2*(value.reported+value.estimated+value.unknown)+value.pending {
        return None;
    }
    Some(value)
}

fn expense_progress(old: &ExpenseSnapshot, next: &ExpenseSnapshot) -> bool {
    if next.seq <= old.seq || next.reported < old.reported || next.estimated < old.estimated
        || next.unknown < old.unknown || next.reported_nano < old.reported_nano || next.estimated_nano < old.estimated_nano
        || next.reported == old.reported && next.reported_nano != old.reported_nano
        || next.estimated == old.estimated && next.estimated_nano != old.estimated_nano {
        return false;
    }
    (next.reported-old.reported)+(next.estimated-old.estimated)+(next.unknown-old.unknown) <= next.seq-old.seq
}

fn record_expense(state: &RunnerState, id: u64, snapshot: &ExpenseSnapshot) -> bool {
    let mut guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
    let Some(active) = guard.active.as_mut().filter(|a| a.id == id && a.fresh_core_approved
        && (!a.desktop_requested || a.desktop_scope_approved && a.desktop_ack_verified)) else { return false; };
    if active.expense.as_ref().is_some_and(|old| !expense_progress(old, snapshot)) { return false; }
    active.expense = Some(snapshot.clone());
    true
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExpenseEvent { run_id: u64, snapshot: ExpenseSnapshot }

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExpenseTerminal { snapshot: Option<ExpenseSnapshot>, stdout_drained: bool }

struct ExpenseDrain { receiver: Option<mpsc::Receiver<bool>>, state: RunnerState, id: u64 }
impl ExpenseDrain {
    fn finish(&mut self, timeout: Duration) {
        let drained = self.receiver.take().is_some_and(|r| r.recv_timeout(timeout).unwrap_or(false));
        if drained {
            if let Ok(mut guard) = self.state.0.try_lock() {
                if let Some(active) = guard.active.as_mut().filter(|a| a.id == self.id) { active.expense_stdout_drained = true; }
            }
        }
    }
}
impl Drop for ExpenseDrain {
    fn drop(&mut self) { if self.receiver.is_some() { self.finish(Duration::from_millis(500)); } }
}

fn drain_brain(mut reader: impl Read, app: AppHandle, state: RunnerState, id: u64, expense_nonce: Option<String>) -> bool {
    let mut line = Vec::new();
    let mut overflow = false;
    let mut buf = [0u8; 4096];
    let mut clean_eof = false;
    loop {
        let n = match reader.read(&mut buf) { Ok(n) => n, Err(_) => break };
        if n == 0 { clean_eof = true; break; }
        for &byte in &buf[..n] {
            if byte == b'\n' {
                if !overflow {
                    let text = String::from_utf8_lossy(&line);
                    if text.starts_with("FREEFALL_COST_V1 ") {
                        if let Some(snapshot) = expense_nonce.as_deref().and_then(|nonce|parse_expense(&text,nonce)) {
                            if record_expense(&state,id,&snapshot) { let _=app.emit("freefall:cost",ExpenseEvent{run_id:id,snapshot}); }
                        }
                    } else if let Some(d) = classify_failure(&text) { note_diagnostic(&app, &state, id, d); }
                }
                line.clear();
                overflow = false;
            } else if !overflow {
                if line.len() == LINE_LIMIT { line.clear(); overflow = true; }
                else { line.push(byte); }
            }
        }
    }
    if !overflow && !line.is_empty() {
        let text=String::from_utf8_lossy(&line);
        if text.starts_with("FREEFALL_COST_V1 ") { return false; }
        if let Some(d) = classify_failure(&text) { note_diagnostic(&app, &state, id, d); }
    }
    clean_eof && !overflow
}

fn emit_state(app: &AppHandle, id: u64, status: &'static str, message: Option<String>, code: Option<u32>) {
    let _ = app.emit("freefall:state", StateEvent { run_id: id, status, message, exit_code: code, expense: None });
}

fn emit_line(app: &AppHandle, id: u64, line: String) {
    let _ = app.emit("freefall:output", OutputEvent { run_id: id, text: line });
}

fn update_phase(state: &RunnerState, id: u64, phase: &'static str, consent: bool) -> bool {
    let mut s = state.0.lock().unwrap_or_else(|e| e.into_inner());
    let Some(active) = s.active.as_mut().filter(|a| a.id == id && !a.stop) else {
        return false;
    };
    if phase == "running" && (!active.fresh_core_approved || active.desktop_requested&&(!active.desktop_scope_approved||!active.desktop_ack_verified)) { return false; }
    active.phase = phase;
    active.awaiting_consent = consent;
    #[cfg(windows)]
    if consent { active.disclosure_seen = true; active.pending_native=Some(CORE_CHALLENGE); }
    true
}

fn stopped(state: &RunnerState, id: u64) -> bool {
    !state.0.lock().unwrap_or_else(|e| e.into_inner()).active.as_ref()
        .is_some_and(|a| a.id == id && !a.stop)
}

fn finish_state(guard: &mut Inner, id: u64, result: Result<u32, String>) -> Option<StateEvent> {
    let active = guard.active.as_ref().filter(|a| a.id == id)?;
    let was_stopped = active.stop;
    let expense = ExpenseTerminal { snapshot: active.expense.clone(), stdout_drained: active.expense_stdout_drained };
    let diagnostic = guard.last_diagnostic.map(|d| d.message);
    let (status, message, exit_code) = match result {
        Ok(code) if was_stopped => ("stopped", "Stopped.".into(), Some(code)),
        Ok(0) => ("exited", "Session finished.".into(), Some(0)),
        Ok(code) => ("error", diagnostic.unwrap_or("Freefall ended with an error. See session details.").into(), Some(code)),
        Err(err) => ("error", err, None),
    };
    guard.active = None;
    guard.last_terminal = Some(TerminalOutcome { run_id: id, status });
    Some(StateEvent { run_id: id, status, message: Some(message), exit_code, expense: Some(expense) })
}

fn finish(app: &AppHandle, state: &RunnerState, id: u64, result: Result<u32, String>) {
    let event = {
        let mut guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
        finish_state(&mut guard, id, result)
    };
    if let Some(event) = event { let _ = app.emit("freefall:state", event); }
}

fn valid_request(r: &TaskRequest) -> Result<(), String> {
    if r.text.trim().is_empty() || r.text.len() > 65_536 || r.text.contains('\0') {
        return Err("Enter a non-empty task up to 64 KiB.".into());
    }
    if !matches!(r.mode.as_str(), "dry-run" | "guide" | "background") {
        return Err("Choose Dry run, Guide or Background.".into());
    }
    let target = r.private_target.as_deref().unwrap_or_default().trim();
    if target.len() > 256 || target.chars().any(char::is_control) {
        return Err((if cfg!(windows) { "Choose a valid private app name." } else { "Choose a valid private app name or pid:N." }).into());
    }
    #[cfg(windows)]
    if target.to_ascii_lowercase().starts_with("pid:") {
        return Err("Use the app executable name on Windows, not a PID (for example notepad.exe).".into());
    }
    if r.desktop_background&&(r.mode!="background"||r.private_target.is_some()){return Err("Desktop background cannot be combined with a private target or another mode.".into());}
    if r.mode == "background" && target.is_empty() && !r.desktop_background {
        return Err("Background mode requires an explicit private app.".into());
    }
    let seconds = r.seconds.unwrap_or(60);
    if seconds != 0 && !(5..=600).contains(&seconds) {
        return Err("Task timeout must be between 5 and 600 seconds, or unlimited.".into());
    }
    #[cfg(windows)]
    if r.max_width.is_some() {
        return Err("Screenshot width is managed by the original Windows engine.".into());
    }
    #[cfg(not(windows))]
    if !(320..=7680).contains(&r.max_width.unwrap_or(1280)) {
        return Err("Capture width must be between 320 and 7680 pixels.".into());
    }
    if r.api_key.as_ref().is_some_and(|k| k.len() > 16_384 || k.chars().any(char::is_control)) {
        return Err("Enter a valid API credential.".into());
    }
    Ok(())
}

fn client_args(r: &TaskRequest, brain: &str) -> Vec<String> {
    let mut args = vec![
        "--brain".into(), brain.into(),
        "--mode".into(), r.mode.clone(),
    ];
    #[cfg(not(windows))]
    args.extend(["--max-width".into(), r.max_width.unwrap_or(1280).to_string()]);
    args.extend(["--text".into(), r.text.clone()]);
    #[cfg(not(windows))]
    args.insert(0, "client".into());
    if r.seconds == Some(0) {
        args.push("--no-time-limit".into());
    } else {
        args.extend(["--seconds".into(), r.seconds.unwrap_or(60).to_string()]);
    }
    if let Some(name) = r.private_target.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        args.extend(["--private".into(), name.into()]);
    }
    args
}

#[cfg(not(windows))]
fn process_env() -> Vec<(String, String)> {
    const NAMES: &[&str] = &[
        "HOME", "USER", "LOGNAME", "PATH", "SHELL", "TMPDIR", "CODEX_HOME",
        "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_RUNTIME_DIR",
        "XDG_SESSION_TYPE", "XDG_CURRENT_DESKTOP", "DISPLAY", "XAUTHORITY",
        "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS", "LANG", "LC_ALL", "LC_CTYPE",
        "SSL_CERT_FILE", "SSL_CERT_DIR",
    ];
    NAMES.iter().filter_map(|name| std::env::var(name).ok().map(|v| ((*name).into(), v)))
        .chain([("APPIMAGE_EXTRACT_AND_RUN".into(), "1".into()), ("TERM".into(), "dumb".into())])
        .collect()
}

#[cfg(windows)]
fn process_env() -> Vec<(String, String)> {
    const NAMES: &[&str] = &["USERPROFILE", "USERNAME", "USERDOMAIN", "HOMEDRIVE", "HOMEPATH", "APPDATA", "LOCALAPPDATA", "PROGRAMDATA", "SYSTEMROOT", "WINDIR", "TEMP", "TMP", "LANG", "SSL_CERT_FILE", "SSL_CERT_DIR"];
    NAMES.iter().filter_map(|name| std::env::var(name).ok().map(|v| ((*name).into(), v))).collect()
}

fn owned_brain_env(r: &TaskRequest, provider_env: Vec<(String, String)>, token: String) -> Vec<(String, String)> {
    let mut env = process_env();
    env.extend(provider_env);
    env.retain(|(name, _)| !matches!(name.as_str(), "FREEFALL_MAX_SECONDS" | "FREEFALL_NO_TIME_LIMIT"));
    let seconds = r.seconds.unwrap_or(60);
    if seconds == 0 {
        env.push(("FREEFALL_NO_TIME_LIMIT".into(), "1".into()));
    } else {
        env.push(("FREEFALL_MAX_SECONDS".into(), seconds.to_string()));
    }
    env.push(("FREEFALL_OWNER_TOKEN".into(), token));
    env
}

struct BridgePlan { root: PathBuf, database: PathBuf, selection: BackendSelection }
enum BackendPlan{SavedKey(BridgePlan),Service(crate::providers::opencode_service::ServicePlan)}
impl BackendPlan{fn challenge(&self)->&'static str{match self{Self::SavedKey(_)=>REMOTE_CHALLENGE,Self::Service(_)=>SERVICE_CHALLENGE}}fn disclosure(&self)->String{match self{Self::SavedKey(p)=>p.selection.disclosure(),Self::Service(p)=>p.disclosure()}}}
enum OwnedCompanion{SavedKey(opencode_bridge::Companion),Service(opencode_bridge::ServiceCompanion)}
impl OwnedCompanion{fn provider_env(&self)->Vec<(String,String)>{match self{Self::SavedKey(c)=>c.provider_env(),Self::Service(c)=>c.provider_env()}}fn local_token(&self)->String{match self{Self::SavedKey(c)=>c.local_token(),Self::Service(c)=>c.local_token()}}fn exited(&mut self)->bool{match self{Self::SavedKey(c)=>c.exited(),Self::Service(c)=>c.exited()}}fn stop(&mut self)->bool{match self{Self::SavedKey(c)=>{c.stop();true},Self::Service(c)=>c.stop()}}}

fn bridge_candidate(app:&AppHandle, settings:&crate::providers::ProviderSettings)->Result<(PathBuf,PathBuf,crate::providers::opencode_inventory::BridgeSnapshot),String>{
    let root=app.path().resolve("resources/opencode-companion",tauri::path::BaseDirectory::Resource).map_err(|_|"Cannot locate the OpenCode companion.")?;
    if !opencode_bridge::saved_key_packaging_declared()||!opencode_bridge::packaged_available(&root){return Err("OpenCode saved-key reuse is not verified for this build.".into());}
    let snapshot=crate::providers::opencode_inventory::bridge_selection(settings)?;
    let home=app.path().home_dir().map_err(|_|"Could not locate OpenCode data.")?;
    let data=std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p|p.is_absolute()).unwrap_or_else(||home.join(".local/share"));
    let database=data.join("opencode/opencode.db");
    Ok((root,database,snapshot))
}

async fn bridge_plan(app:&AppHandle,settings:&crate::providers::ProviderSettings)->Result<BridgePlan,String>{
    let (root,database,snapshot)=bridge_candidate(app,settings)?;
    let selection=crate::providers::opencode_inventory::reverify_bridge_selection(&snapshot).await?;
    if crate::providers::provider_settings(app.clone())?!=*settings{return Err("Model selection changed during OpenCode verification. No task started.".into());}
    Ok(BridgePlan{root,database,selection})
}

#[derive(Serialize)]
#[serde(rename_all="camelCase")]
pub struct BridgeStatus { available: bool, packaged:bool, message: String }

#[tauri::command]
pub fn opencode_bridge_status(app:AppHandle)->BridgeStatus{
    match crate::providers::provider_settings(app.clone()).and_then(|settings|bridge_candidate(&app,&settings)){
        Ok(_)=>BridgeStatus{available:true,packaged:true,message:"Saved API key availability is checked after approval.".into()},
        Err(message)=>BridgeStatus{available:false,packaged:opencode_bridge::saved_key_packaging_declared(),message},
    }
}

fn await_remote_consent(app:&AppHandle,state:&RunnerState,id:u64,challenge:&'static str,question:String)->Result<Option<RemotePermit>,String>{
    {
        let mut guard=state.0.lock().unwrap_or_else(|e|e.into_inner());
        let Some(active)=guard.active.as_mut().filter(|a|a.id==id&&!a.stop) else{return Ok(None)};
        if active.remote_challenge!=Some(challenge){return Err("OpenCode sharing challenge changed.".into());}
        active.remote_consent.begin_for(challenge,Instant::now())?;
        active.awaiting_consent=true;active.phase="awaiting-consent";
    }
    emit_state(app,id,"awaiting-consent",Some("Review the actual OpenCode recipient before starting Freefall.".into()),None);
    app.emit("freefall:consent",ConsentEvent{run_id:id,challenge_id:challenge,question}).map_err(|_|"Could not display the OpenCode sharing consent.")?;
    loop{
        {
            let mut guard=state.0.lock().unwrap_or_else(|e|e.into_inner());
            let Some(active)=guard.active.as_mut().filter(|a|a.id==id&&!a.stop) else{return Ok(None)};
            match active.remote_consent.poll(Instant::now()){
                RemoteConsent::Pending(_,_)=>{},
                RemoteConsent::Accepted(_)=>{active.awaiting_consent=false;active.phase="starting";return active.remote_consent.consume().map(Some).map_err(str::to_owned);},
                RemoteConsent::Declined|RemoteConsent::Cancelled=>return Ok(None),
                RemoteConsent::Expired=>return Err("OpenCode sharing consent expired. No task started.".into()),
                _=>return Err("OpenCode sharing consent was not accepted.".into()),
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
}

#[tauri::command]
pub async fn start_task(app: AppHandle, window:tauri::WebviewWindow, state: State<'_, RunnerState>, request: TaskRequest) -> Result<StartResult, String> {
    if window.label()!="main"{return Err("Unsupported task window.".into())}
    valid_request(&request)?;
    let path = engine_path(&app)?;
    if request.desktop_background{let reason=desktop_background_status(&app,true);if reason!="ready"{return Err(format!("Desktop background unavailable: {reason}."));}}
    let (bridge,provider_env)=if let Some(selection)=request.open_code_service_selection_id.as_deref(){
        if request.use_open_code_key||request.api_key.is_some(){return Err("Choose one credential method for this task.".into());}
        (Some(BackendPlan::Service(crate::providers::opencode_service::plan(&app,selection).await?)),Vec::new())
    }else{
        let settings=crate::providers::provider_settings(app.clone())?;
        if request.use_open_code_key{
            if request.api_key.as_ref().is_some_and(|k|!k.trim().is_empty()){return Err("Choose one credential method for this task.".into());}
            (Some(BackendPlan::SavedKey(bridge_plan(&app,&settings).await?)),Vec::new())
        }else{(None,crate::providers::provider_launch_env(&settings,request.api_key.as_deref())?)}
    };
    let mut launcher=crate::desktop_shell::launcher_guard(&app);
    let mut guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
    if guard.active.is_some() {
        return Err("A Freefall task is already running; stop it before starting another.".into());
    }
    let id=guard.next.checked_add(1).ok_or("Session counter exhausted; restart Freefall.")?;
    if !launcher.commit_start(request.launcher_generation,id){return Err("The command strip closed or the previous task is still finishing.".into())}
    guard.next=id;
    guard.last_diagnostic = None;
    guard.last_terminal = None;
    guard.active = Some(Active { id, phase: "starting", stop: false, awaiting_consent: false, #[cfg(windows)] disclosure_seen: false, fresh_core_approved: false, desktop_requested:request.desktop_background, desktop_scope_seen:false, desktop_scope_approved:false, desktop_scope_approved_at:None, desktop_ack_verified:false, pending_native:None, remote_challenge:bridge.as_ref().map(BackendPlan::challenge), remote_consent:RemoteConsent::default(), writer: None, brain_port: None, brain_connection: "starting", expense: None, expense_stdout_drained: false });
    drop(guard);
    drop(launcher);
    let shared = state.inner().clone();
    emit_state(&app, id, "starting", Some(if bridge.is_some(){"Preparing the OpenCode recipient disclosure."}else{"Starting the bundled local engine."}.into()), None);
    thread::spawn(move || {
        let result = run(&app, &shared, id, &path, request, provider_env, bridge);
        finish(&app, &shared, id, result);
    });
    Ok(StartResult { run_id: id })
}

#[tauri::command]
pub fn answer_consent(state: State<'_, RunnerState>, run_id: u64, accepted: bool, challenge_id:Option<String>) -> Result<(), String> {
    let mut guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
    let active = guard.active.as_mut()
        .filter(|a| a.id == run_id && a.awaiting_consent && !a.stop)
        .ok_or("No pending Freefall disclosure for this session.")?;
    if let Some(challenge)=challenge_id.as_deref().filter(|s|matches!(*s,REMOTE_CHALLENGE|SERVICE_CHALLENGE)){
        if active.remote_challenge!=Some(challenge){return Err("No matching OpenCode sharing consent for this session.".into());}
        active.remote_consent.answer(challenge,accepted,Instant::now())?;
        active.awaiting_consent=false;
        active.phase=if accepted{"starting"}else{"stopping"};
        if !accepted{active.stop=true;}
        return Ok(());
    }
    if challenge_id.as_deref()==Some(DESKTOP_CHALLENGE){
        if !active.desktop_requested||!active.desktop_scope_seen||active.desktop_scope_approved||active.pending_native!=Some(DESKTOP_CHALLENGE){return Err("No matching desktop scope disclosure.".into());}
        let writer=active.writer.as_ref().ok_or("Freefall input is not available.")?.clone();let mut input=writer.lock().unwrap_or_else(|e|e.into_inner());
        input.write_all(if accepted{b"ALLOW DESKTOP\r"}else{b"n\r"}).and_then(|_|input.flush()).map_err(|_|"Could not send desktop approval.")?;
        active.desktop_scope_approved=accepted;active.desktop_scope_approved_at=accepted.then(Instant::now);active.pending_native=None;active.awaiting_consent=false;active.phase=if accepted{"starting"}else{"stopping"};if !accepted{active.stop=true;}return Ok(());
    }
    if challenge_id.as_deref()!=Some(CORE_CHALLENGE)||active.pending_native!=Some(CORE_CHALLENGE)||active.desktop_requested&&!active.desktop_scope_approved{return Err("No matching Freefall core disclosure.".into());}
    let writer = active.writer.as_ref().ok_or("Freefall input is not available.")?.clone();
    let mut input = writer.lock().unwrap_or_else(|e| e.into_inner());
    let response: &[u8] = if cfg!(windows) { if accepted { b"y\r" } else { b"n\r" } } else if accepted { b"y\n" } else { b"n\n" };
    input.write_all(response)
        .and_then(|_| input.flush())
        .map_err(|_| "Could not send the consent response.".to_string())?;
    record_core_response(active,accepted);
    Ok(())
}

fn record_core_response(active:&mut Active,accepted:bool){
    active.awaiting_consent=false;
    active.fresh_core_approved=accepted;
    active.pending_native=None;
    active.phase=if accepted{"starting"}else{"stopping"};
    if !accepted{active.stop=true;}
}

pub(crate) fn set_stop(state: &RunnerState, id: Option<u64>) -> Result<u64, String> {
    let mut guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
    let active = guard.active.as_mut().filter(|a| id.is_none_or(|n| n == a.id))
        .ok_or("No matching running Freefall session.")?;
    active.stop = true;
    active.remote_consent.cancel();
    active.phase = "stopping";
    active.awaiting_consent = false;
    if let Some(writer) = &active.writer {
        let mut input = writer.lock().unwrap_or_else(|e| e.into_inner());
        let _ = input.write_all(&[3]).and_then(|_| input.flush());
    }
    Ok(active.id)
}

#[tauri::command]
pub fn stop_task(app: AppHandle, state: State<'_, RunnerState>, run_id: u64) -> Result<(), String> {
    let id = set_stop(state.inner(), Some(run_id))?;
    emit_stopping(&app,id);
    Ok(())
}

pub(crate) fn emit_stopping(app:&AppHandle,id:u64){emit_state(app,id,"stopping",Some("Stopping Freefall…".into()),None);}

pub(crate) fn ghost_permitted(state:&RunnerState,id:u64)->bool{state.0.lock().unwrap_or_else(|e|e.into_inner()).active.as_ref().is_some_and(|a|a.id==id&&a.phase=="running"&&!a.stop&&!a.awaiting_consent&&(!a.desktop_requested||a.desktop_scope_approved&&a.fresh_core_approved&&a.desktop_ack_verified))}

pub fn is_running(state: &RunnerState) -> bool {
    state.0.lock().unwrap_or_else(|e| e.into_inner()).active.is_some()
}

pub fn stop_active(app: &AppHandle, state: &RunnerState) -> Result<(), String> {
    let id = set_stop(state, None)?;
    emit_stopping(app,id);
    Ok(())
}

pub fn shutdown(state: &RunnerState) {
    let _ = set_stop(state, None);
}

fn local_address() -> Result<SocketAddrV4, String> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .and_then(|listener| listener.local_addr())
        .ok().and_then(|a| match a { std::net::SocketAddr::V4(v4) => Some(v4), _ => None })
        .ok_or_else(|| "Could not reserve a local brain address.".into())
}

#[cfg(not(windows))]
fn owner_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|_| "Could not create a private brain handshake.")?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(windows)]
fn owner_token() -> Result<String, String> {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.try_fill_bytes(&mut bytes).map_err(|_| "Could not create a private brain handshake.")?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn task_config(service_limit: Option<u32>) -> Result<String, String> {
    let mut config = "log_sessions = false\napp_notes = false\nconfirmations = true\ndrive_allowed = false\n".to_string();
    if let Some(limit) = service_limit {
        if limit == 0 { return Err("The selected OpenCode model has an invalid output limit.".into()); }
        config.push_str(&format!("max_tokens = {}\n", limit.min(600)));
    }
    Ok(config)
}

#[cfg(not(windows))]
fn fresh_config(app: &AppHandle, id: u64, service_limit: Option<u32>) -> Result<ConfigGuard, String> {
    let config = task_config(service_limit)?;
    let dir = app.path().app_cache_dir().map_err(|_| "Cannot locate desktop cache.")?;
    fs::create_dir_all(&dir).map_err(|_| "Cannot create desktop cache.")?;
    let path = dir.join(format!("session-{}-{id}.toml", std::process::id()));
    let mut options = { let mut o = OpenOptions::new(); o.write(true).create_new(true); o };
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&path).map_err(|_| "Could not create a private session config.")?;
    file.write_all(config.as_bytes())
        .map_err(|_| "Could not write private session config.")?;
    Ok(ConfigGuard(path))
}

#[cfg(windows)]
fn fresh_config(_app: &AppHandle, _id: u64, service_limit: Option<u32>) -> Result<ConfigGuard, String> {
    let config = task_config(service_limit)?;
    ConfigGuard::create(config.as_bytes())
}

#[cfg(windows)]
type ConfigGuard = crate::windows_platform::PrivateSessionConfig;

#[cfg(not(windows))]
struct ConfigGuard(PathBuf);
#[cfg(not(windows))]
impl ConfigGuard {
    fn path(&self) -> &Path { &self.0 }
}
#[cfg(not(windows))]
impl Drop for ConfigGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}


struct Brain(Child, #[cfg(windows)] crate::windows_platform::Job);
impl Drop for Brain {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        for _ in 0..30 {
            if self.0.try_wait().ok().flatten().is_some() {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
        signal_owned_group(self.0.id(), false);
        thread::sleep(Duration::from_millis(200));
        if self.0.try_wait().ok().flatten().is_none() {
            signal_owned_group(self.0.id(), true);
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}

fn start_brain(path: &Path, addr: SocketAddrV4, config: &Path, env: &[(String, String)]) -> Result<Brain, String> {
    #[cfg(not(windows))]
    let mut cmd = Command::new(path);
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let python = path.join(crate::windows_core::PYTHON);
        let mut command = Command::new(&python);
        command.current_dir(python.parent().ok_or("Invalid brain runtime path.")?)
            .args(["-I", "-B", "-m", "freefall.cli", "serve", "--host", "127.0.0.1"])
            .creation_flags(0x08000000);
        command
    };
    #[cfg(not(windows))]
    cmd.arg("brain");
    cmd.arg("--port").arg(addr.port().to_string())
        .arg("--only-named-hosted").arg("--config").arg(config)
        .env_clear().envs(env.iter().map(|(k, v)| (k, v)))
        .env("FREEFALL_EXIT_WITH_APP", "1")
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(not(windows))]
    {
        let child = cmd.spawn().map_err(|_| "Could not launch the local Freefall brain. Check AppImage permissions and PipeWire.")?;
        Ok(Brain(child))
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        let job = crate::windows_platform::Job::new().map_err(|_| "Could not create an owned Windows brain job.")?;
        let mut child = cmd.spawn().map_err(|_| "Could not launch the bundled Windows brain.")?;
        if job.assign(child.as_raw_handle()).is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Windows refused the owned brain job.".into());
        }
        Ok(Brain(child, job))
    }
}

#[cfg(unix)]
fn signal_owned_group(pid: u32, force: bool) {
    let signal = if force { libc::SIGKILL } else { libc::SIGTERM };
    let Ok(pid) = libc::pid_t::try_from(pid) else { return };
    if pid <= 1 { return; }
    unsafe {
        if libc::getpgid(pid) == pid {
            let _ = libc::kill(-pid, signal);
        }
    }
}
#[cfg(not(unix))]
fn signal_owned_group(_: u32, _: bool) {}

#[derive(Default)]
struct Transcript {
    buf: Vec<u8>,
    discarding: bool,
    owner_verified: bool,
    gate_complete: bool,
    prompt_seen: bool,
    desktop_requested: bool,
    desktop_prompt_seen: bool,
    desktop_ready_seen: bool,
    #[cfg(windows)]
    vt: crate::windows_terminal::VtFilter,
}

#[derive(Debug, PartialEq)]
enum TranscriptEvent {
    #[cfg(windows)]
    StartupCursorReport,
    Line(String),
    Consent(String),
    DesktopConsent,
    DesktopReady,
    GateReady,
    OwnerVerified,
}

fn safe_text(bytes: &[u8], credential: Option<&str>) -> String {
    let decoded = String::from_utf8_lossy(bytes);
    let redacted = if let Some(key) = credential.filter(|s| !s.is_empty()) {
        decoded.replace(key, "[credential hidden]")
    } else {
        decoded.into_owned()
    };
    redacted.chars().filter(|c| !c.is_control() || *c == '\t').collect()
}

impl Transcript {
    fn push(&mut self, bytes: &[u8], key: Option<&str>) -> Vec<TranscriptEvent> {
        let mut events = Vec::new();
        #[cfg(windows)]
        let filtered = self.vt.clean(bytes);
        #[cfg(windows)]
        if self.vt.take_startup_cursor_report() && !self.owner_verified && !self.gate_complete && !self.prompt_seen {
            events.push(TranscriptEvent::StartupCursorReport);
        }
        #[cfg(windows)]
        let bytes = filtered.as_slice();
        for &b in bytes {
            if self.discarding {
                if b == b'\n' {
                    self.discarding = false;
                    events.push(TranscriptEvent::Line("[Long output line omitted]".into()));
                }
                continue;
            }
            if b == b'\n' {
                let line = safe_text(&self.buf, key);
                self.buf.clear();
                if line == "brain verified: it is the brain this launch started" {
                    self.owner_verified = true;
                    events.push(TranscriptEvent::OwnerVerified);
                }
                if self.owner_verified && self.prompt_seen && !self.gate_complete && line.starts_with("consent: accepted for ") {
                    self.gate_complete = true;
                    if !self.desktop_requested{events.push(TranscriptEvent::GateReady);}
                }
                if self.desktop_requested&&self.owner_verified&&self.gate_complete&&self.desktop_prompt_seen&&!self.desktop_ready_seen&&line==DESKTOP_READY{self.desktop_ready_seen=true;events.push(TranscriptEvent::DesktopReady);}
                if !line.is_empty() && !(self.prompt_seen && matches!(line.as_str(), "y" | "n")) && !(self.desktop_prompt_seen&&matches!(line.as_str(),"ALLOW DESKTOP"|"n")) {
                    events.push(TranscriptEvent::Line(line));
                }
            } else if self.buf.len() == LINE_LIMIT {
                self.buf.clear();
                self.discarding = true;
            } else {
                self.buf.push(b);
                if self.desktop_requested&&!self.desktop_prompt_seen&&!self.owner_verified&&self.buf==DESKTOP_PROMPT.as_bytes(){self.desktop_prompt_seen=true;events.push(TranscriptEvent::DesktopConsent);self.buf.clear();}
                else if self.owner_verified && !self.gate_complete && !self.prompt_seen
                    && self.buf.starts_with(CONSENT_START.as_bytes())
                    && self.buf.ends_with(CONSENT_END.as_bytes())
                {
                    self.prompt_seen = true;
                    events.push(TranscriptEvent::Consent(safe_text(&self.buf, key)));
                    self.buf.clear();
                }
            }
        }
        events
    }
}

fn display_transcript_line(mut line: String) -> String {
    line.push('\n');
    line
}

fn read_client(
    app: AppHandle, state: RunnerState, id: u64,
    mut reader: Box<dyn Read + Send>, key: Option<String>,
) {
    let desktop_requested=state.0.lock().unwrap_or_else(|e|e.into_inner()).active.as_ref().is_some_and(|a|a.id==id&&a.desktop_requested);
    let mut parser = Transcript{desktop_requested,..Transcript::default()};
    let mut buf = [0u8; 8192];
    loop {
        let n = match reader.read(&mut buf) { Ok(n) => n, Err(_) => break };
        if n == 0 {
            break;
        }
        for event in parser.push(&buf[..n], key.as_deref()) {
            match event {
                #[cfg(windows)]
                TranscriptEvent::StartupCursorReport => {
                    let result = {
                        let guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
                        guard.active.as_ref().filter(|a| a.id == id && !a.stop && a.phase == "starting" && !a.disclosure_seen && !a.awaiting_consent)
                            .and_then(|a| a.writer.as_ref())
                            .map(|writer| {
                                let mut input = writer.lock().unwrap_or_else(|e| e.into_inner());
                                crate::windows_terminal::reply_startup_cursor(&mut **input)
                            })
                    };
                    if result.is_some_and(|r| r.is_err()) {
                        note_diagnostic(&app, &state, id, Diagnostic { code: "terminal-initialization", message: "The Windows terminal could not finish initialization." });
                    }
                }
                TranscriptEvent::Line(line) => {
                    if line.starts_with("error:") || line.starts_with("log:") || line.starts_with("capture:") {
                        if let Some(d) = classify_failure(&line) { note_diagnostic(&app, &state, id, d); }
                    }
                    emit_line(&app, id, display_transcript_line(line));
                }
                TranscriptEvent::OwnerVerified => update_connection(&state, id, None, "verified"),
                TranscriptEvent::DesktopConsent=>{
                    let begin={let mut guard=state.0.lock().unwrap_or_else(|e|e.into_inner());if let Some(a)=guard.active.as_mut().filter(|a|a.id==id&&!a.stop&&a.desktop_requested&&!a.desktop_scope_seen&&!a.awaiting_consent&&a.phase=="starting"){a.desktop_scope_seen=true;a.pending_native=Some(DESKTOP_CHALLENGE);a.awaiting_consent=true;a.phase="awaiting-consent";true}else{false}};
                    if begin{emit_state(&app,id,"awaiting-consent",Some("Review desktop background scope before screen sharing.".into()),None);let _=app.emit("freefall:consent",ConsentEvent{run_id:id,challenge_id:DESKTOP_CHALLENGE,question:DESKTOP_PROMPT.into()});}
                }
                TranscriptEvent::DesktopReady=>{
                    {let mut guard=state.0.lock().unwrap_or_else(|e|e.into_inner());if let Some(a)=guard.active.as_mut().filter(|a|a.id==id&&!a.stop&&a.desktop_requested&&a.desktop_scope_approved&&a.fresh_core_approved&&a.brain_connection=="verified"){a.desktop_ack_verified=true;}}
                    if update_phase(&state,id,"running",false){emit_state(&app,id,"running",Some("Desktop background scope and screen sharing were accepted for this session.".into()),None);}
                }
                TranscriptEvent::GateReady => {
                    if update_phase(&state, id, "running", false) {
                        emit_state(&app, id, "running", Some("Screen sharing was accepted for this session.".into()), None);
                    }
                }
                TranscriptEvent::Consent(question) => {
                    if update_phase(&state, id, "awaiting-consent", true) {
                        emit_state(&app, id, "awaiting-consent", Some("Review recipients before allowing screen sharing.".into()), None);
                        let _ = app.emit("freefall:consent", ConsentEvent { run_id: id, challenge_id:CORE_CHALLENGE, question });
                    }
                }
            }
        }
    }
    if !parser.buf.is_empty() && !parser.discarding {
        emit_line(&app, id, display_transcript_line(safe_text(&parser.buf, key.as_deref())));
    }
}

fn run(
    app: &AppHandle, state: &RunnerState, id: u64, path: &Path,
    request: TaskRequest, mut provider_env: Vec<(String, String)>, bridge:Option<BackendPlan>,
) -> Result<u32, String> {
    verify_engine(path)?;
    if stopped(state, id) { return Ok(130); }
    if request.desktop_background{let reason=desktop_background_probe(path);if reason!="ready"{return Err(format!("Desktop background unavailable: {reason}."));}}
    #[cfg(windows)]
    crate::windows_platform::ensure_parent_job()?;
    let service_limit=match bridge.as_ref(){Some(BackendPlan::Service(plan))=>Some(plan.profile.max_output_tokens),_=>None};
    let mut companion=if let Some(plan)=bridge{
        let Some(permit)=await_remote_consent(app,state,id,plan.challenge(),plan.disclosure())? else{return Ok(130)};
        if stopped(state,id){return Ok(130);}
        let owned=match plan{BackendPlan::SavedKey(plan)=>OwnedCompanion::SavedKey(opencode_bridge::start_packaged(&plan.root,&plan.database,&plan.selection,permit,||stopped(state,id))?),BackendPlan::Service(plan)=>OwnedCompanion::Service(opencode_bridge::start_service_packaged(plan,permit,||stopped(state,id))?)};
        provider_env=owned.provider_env();Some(owned)
    }else{None};
    let redaction_key=companion.as_ref().map(|c|c.local_token()).or(request.api_key.clone());
    if stopped(state,id){return Ok(130);}
    let addr = local_address()?;
    update_connection(state, id, Some(addr.port()), "starting");
    let brain_url = format!("ws://{addr}/v1/session");
    let token = owner_token()?;
    let config = fresh_config(app, id, service_limit)?;

    let mut client_env = process_env();
    client_env.extend(provider_env.iter().filter(|(k, _)| k == "FREEFALL_PROVIDER" || k.ends_with("_BASE_URL"))
        .map(|(k, v)| (k.clone(), v.clone())));
    client_env.extend([
        ("FREEFALL_OWNER_TOKEN".into(), token.clone()),
        ("FREEFALL_OWNER_BRAIN".into(), brain_url.clone()),
        ("FREEFALL_DESKTOP_FRESH_CONSENT".into(), "1".into()),
    ]);
    let _ghost=crate::ghost_cursor::GhostRun::start(app,state,id,request.private_target.as_deref().is_some_and(|s|!s.trim().is_empty())).map(|(guard,env)|{client_env.extend(env);guard});
    let expense_nonce=owner_token().ok();
    let mut brain_env = owned_brain_env(&request, provider_env, token);
    if let Some(nonce)=expense_nonce.as_ref(){brain_env.push(("FREEFALL_COST_NONCE".into(),nonce.clone()));}
    if matches!(companion.as_ref(),Some(OwnedCompanion::Service(_))){if let Some((_,url))=brain_env.iter().find(|(name,_)|name=="FREEFALL_OPENAI_COMPATIBLE_BASE_URL").cloned(){brain_env.push(("FREEFALL_COST_OPENCODE_SERVICE_URL".into(),url));}}
    let mut expense_drain = ExpenseDrain { receiver: None, state: state.clone(), id };
    let mut brain = start_brain(path, addr, config.path(), &brain_env)?;
    drop(brain_env);
    if let Some(reader) = brain.0.stdout.take() {
        let a = app.clone(); let s = state.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        expense_drain.receiver = Some(receiver);
        thread::spawn(move || { let drained = drain_brain(reader, a, s, id, expense_nonce); let _ = sender.send(drained); });
    }
    if let Some(reader) = brain.0.stderr.take() {
        let a = app.clone(); let s = state.clone();
        thread::spawn(move || { let _ = drain_brain(reader, a, s, id, None); });
    }
    let startup_seconds = if cfg!(windows) { 60 } else { 45 };
    let ready_by = Instant::now() + Duration::from_secs(startup_seconds);
    loop {
        if stopped(state, id) { return Ok(130); }
        if companion.as_mut().is_some_and(|c|c.exited()){return Err("The OpenCode companion exited before Freefall started.".into());}
        if brain.0.try_wait().map_err(|_| "Could not check the local engine.")?.is_some() {
            thread::sleep(Duration::from_millis(100));
            let diagnostic = state.0.lock().unwrap_or_else(|e| e.into_inner()).last_diagnostic;
            return Err(diagnostic.map(|d| d.message).unwrap_or("The local brain exited during startup. Check engine dependencies and provider settings.").into());
        }
        if TcpStream::connect_timeout(&addr.into(), Duration::from_millis(150)).is_ok() { break; }
        if Instant::now() >= ready_by {
            return Err(format!("The local brain did not start within {startup_seconds} seconds."));
        }
        thread::sleep(Duration::from_millis(100));
    }
    update_connection(state, id, None, "reachable");
    let pair = native_pty_system().openpty(PtySize { rows: 28, cols: if cfg!(windows) { 8192 } else { 160 }, pixel_width: 0, pixel_height: 0 })
        .map_err(|_| "Could not create the GUI's private Freefall session.")?;
    let reader = pair.master.try_clone_reader().map_err(|_| "Cannot read Freefall session output.")?;
    let writer = Arc::new(Mutex::new(pair.master.take_writer().map_err(|_| "Cannot open Freefall session input.")?));
    #[cfg(not(windows))]
    let mut command = CommandBuilder::new(path);
    #[cfg(windows)]
    let mut command = {
        let client = path.join(crate::windows_core::CLIENT);
        let mut command = CommandBuilder::new(&client);
        command.cwd(client.parent().ok_or("Invalid Windows client path.")?);
        command
    };
    command.env_clear();
    for (k, v) in client_env { command.env(k, v); }
    let mut args=client_args(&request,&brain_url);if request.desktop_background{args.extend(["--desktop-background".into(),id.to_string()]);}command.args(args);
    #[cfg(windows)]
    let client_job = crate::windows_platform::Job::new().map_err(|_| "Could not create an owned Windows client job.")?;
    let mut child = pair.slave.spawn_command(command).map_err(|_| "Could not start the bundled Freefall client.")?;
    #[cfg(windows)]
    if !child.as_raw_handle().is_some_and(|handle| client_job.assign(handle).is_ok()) {
        let _ = child.kill(); let _ = child.wait();
        return Err("Windows refused the owned client job.".into());
    }
    drop(pair.slave);
    {
        let mut guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(active) = guard.active.as_mut().filter(|a| a.id == id) {
            active.writer = Some(writer.clone());
            if active.stop {
                let mut input = writer.lock().unwrap_or_else(|e| e.into_inner());
                let _ = input.write_all(&[3]).and_then(|_| input.flush());
            }
        }
    }
    emit_state(app, id, "starting", Some("Waiting for the Freefall session and screen-sharing disclosure.".into()), None);
    let a = app.clone();
    let s = state.clone();
    let (output_done, output_finished) = mpsc::channel();
    let output = thread::spawn(move || {
        read_client(a, s, id, reader, redaction_key);
        let _ = output_done.send(());
    });
    let mut stopping_at = None;
    let mut brain_failed = false;
    #[cfg(windows)]
    let client_started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|_| "Could not check Freefall client status.")? {
            break status;
        }
        if !brain_failed && !stopped(state, id) &&
            brain.0.try_wait().ok().flatten().is_some() {
            brain_failed = true;
            update_connection(state, id, None, "disconnected");
            let diagnostic = state.0.lock().unwrap_or_else(|e| e.into_inner()).last_diagnostic;
            if diagnostic.is_none() {
                note_diagnostic(app, state, id, Diagnostic { code: "brain-exit", message: "The local brain exited unexpectedly. Freefall is ending this session." });
            }
            let mut input = writer.lock().unwrap_or_else(|e| e.into_inner());
            let _ = input.write_all(&[3]).and_then(|_| input.flush());
        }
        if !brain_failed&&!stopped(state,id)&&companion.as_mut().is_some_and(|c|c.exited()){
            brain_failed=true;
            note_diagnostic(app,state,id,Diagnostic{code:"opencode-companion-exit",message:"The OpenCode companion exited. Freefall is ending this session."});
            let mut input=writer.lock().unwrap_or_else(|e|e.into_inner());let _=input.write_all(&[3]).and_then(|_|input.flush());
        }
        #[cfg(windows)]
        if !brain_failed && !stopped(state, id) && client_started.elapsed() > Duration::from_secs(30) {
            let waiting = state.0.lock().unwrap_or_else(|e| e.into_inner()).active.as_ref().is_some_and(|a| a.id == id && a.phase == "starting" && !a.disclosure_seen && a.desktop_scope_approved_at.is_none_or(|at|at.elapsed()>Duration::from_secs(30)));
            if waiting {
                brain_failed = true;
                note_diagnostic(app, state, id, Diagnostic { code: "consent-unavailable", message: "The Windows terminal did not expose a verifiable Freefall disclosure. The session was stopped." });
                let mut input = writer.lock().unwrap_or_else(|e| e.into_inner());
                let _ = input.write_all(&[3]).and_then(|_| input.flush());
            }
        }
        if stopped(state, id) || brain_failed {
            if let Some(c)=companion.as_mut(){let _=c.stop();}
            let since = stopping_at.get_or_insert_with(Instant::now);
            if since.elapsed() >= Duration::from_secs(5) {
                if let Some(pid) = child.process_id() {
                    signal_owned_group(pid, false);
                }
                thread::sleep(Duration::from_millis(200));
                if let Some(status) = child.try_wait().map_err(|_| "Could not check stopping client.")? {
                    break status;
                }
                if let Some(pid) = child.process_id() {
                    signal_owned_group(pid, true);
                }
                let _ = child.kill();
                break child.wait().map_err(|_| "Could not reap Freefall client.")?;
            }
        }
        thread::sleep(Duration::from_millis(80));
    };
    {
        let mut guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(active) = guard.active.as_mut().filter(|a| a.id == id) {
            active.writer = None;
        }
    }
    drop(writer);
    drop(pair.master);
    if output_finished.recv_timeout(Duration::from_secs(2)).is_ok() {
        let _ = output.join();
    }
    if let Some(c)=companion.as_mut(){if !c.stop(){return Err("The dedicated OpenCode session cleanup was not confirmed; the owned runtime was stopped.".into());}}
    if brain_failed && !stopped(state, id) {
        let diagnostic = state.0.lock().unwrap_or_else(|e| e.into_inner()).last_diagnostic;
        return Err(diagnostic.map(|d| d.message).unwrap_or("The local brain exited unexpectedly.").into());
    }
    Ok(status.exit_code())
}

#[cfg(test)]
mod tests {
    #[test]
    fn desktop_probe_reports_fixed_reasons_without_untrusted_output(){
        if std::env::var("FREEFALL_DESKTOP_BACKGROUND_CANDIDATE").as_deref()==Ok("1"){assert_eq!(option_env!("FREEFALL_DESKTOP_BACKGROUND_CANDIDATE"),Some("1"));}
        assert_eq!(super::desktop_probe_reply(true,Some(0),b"desktop-background-v1 available\r\n"),"ready");
        assert_eq!(super::desktop_probe_reply(false,Some(2),b"desktop-background-v1 unavailable elevated_token\r\n"),"elevated_token");
        assert_eq!(super::desktop_probe_reply(false,Some(2),b"desktop-background-v1 unavailable display_count_unsupported\n"),"display_count_unsupported");
        assert_eq!(super::desktop_probe_reply(false,Some(2),b"desktop-background-v1 unavailable arbitrary details\n"),"probe_invalid");
        assert_eq!(super::desktop_probe_reply(true,Some(0),b"desktop-background-v1 unavailable elevated_token\n"),"probe_invalid");
        assert_eq!(super::desktop_probe_reply(false,Some(1),b"desktop-background-v1 unavailable elevated_token\n"),"probe_invalid");
        assert_eq!(super::desktop_probe_reply(true,Some(0),b"desktop-background-v1 available\nextra"),"probe_invalid");
    }

    use super::*;
    fn request(mode: &str) -> TaskRequest {
        TaskRequest { text: "--yes; bad".into(), mode: mode.into(), desktop_background:false, private_target: None, seconds: None, max_width: None, api_key: None, use_open_code_key:false,open_code_service_selection_id:None,launcher_generation:None }
    }
    #[test]
    #[cfg(not(windows))]
    fn bundled_engine_passes_integrity_without_launch() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(ENGINE);
        assert!(verify_engine(&path).is_ok());
    }
    fn terminal_fixture_state(id: u64) -> RunnerState {
        let state = RunnerState::default();
        state.0.lock().unwrap().active = Some(Active { id, phase: "running", stop: false, awaiting_consent: false, #[cfg(windows)] disclosure_seen: true, fresh_core_approved: true, desktop_requested:false, desktop_scope_seen:false, desktop_scope_approved:false, desktop_scope_approved_at:None, desktop_ack_verified:false, pending_native:None, remote_challenge: None, remote_consent: RemoteConsent::default(), writer: None, brain_port: None, brain_connection: "reachable", expense: None, expense_stdout_drained: false });
        state
    }

    #[test]
    fn expense_receipts_require_owned_consent_and_monotonic_progress() {
        let state = terminal_fixture_state(7);
        let nonce = "1".repeat(64);
        let line = format!("FREEFALL_COST_V1 {nonce} {}", r#"{"seq":2,"reported":1,"estimated":0,"unknown":0,"pending":0,"reportedNano":20,"estimatedNano":0}"#);
        assert!(parse_expense(&line, &"2".repeat(64)).is_none());
        let snapshot = parse_expense(&line, &nonce).unwrap();
        assert!(!record_expense(&state, 8, &snapshot));
        {
            let mut guard = state.0.lock().unwrap();
            let active = guard.active.as_mut().unwrap();
            active.desktop_requested = true;
            active.fresh_core_approved = false;
        }
        assert!(!record_expense(&state, 7, &snapshot));
        {
            let mut guard = state.0.lock().unwrap();
            let active = guard.active.as_mut().unwrap();
            active.fresh_core_approved = true;
            active.desktop_scope_approved = true;
        }
        assert!(!record_expense(&state, 7, &snapshot));
        state.0.lock().unwrap().active.as_mut().unwrap().desktop_ack_verified = true;
        assert!(record_expense(&state, 7, &snapshot));
        assert!(!record_expense(&state, 7, &snapshot));
        let mut changed = snapshot.clone();
        changed.seq = 3; changed.pending = 1; changed.reported_nano = 21;
        assert!(!record_expense(&state, 7, &changed));
        changed.reported_nano = 20;
        assert!(record_expense(&state, 7, &changed));
        state.0.lock().unwrap().active.as_mut().unwrap().stop = true;
        changed.seq = 4; changed.pending = 0; changed.unknown = 1;
        assert!(record_expense(&state, 7, &changed));
        let mut guard = state.0.lock().unwrap();
        let event = finish_state(&mut guard, 7, Ok(130)).unwrap();
        let terminal = event.expense.unwrap();
        assert_eq!(terminal.snapshot, Some(changed));
        assert!(!terminal.stdout_drained);
    }

    #[test]
    fn expense_drain_completion_is_bounded_and_run_specific() {
        let state = terminal_fixture_state(7);
        let (sender, receiver) = mpsc::sync_channel(1);
        sender.send(true).unwrap();
        let mut wait = ExpenseDrain { receiver: Some(receiver), state: state.clone(), id: 8 };
        wait.finish(Duration::ZERO);
        assert!(!state.0.lock().unwrap().active.as_ref().unwrap().expense_stdout_drained);
        let (_sender, receiver) = mpsc::sync_channel(1);
        let mut wait = ExpenseDrain { receiver: Some(receiver), state: state.clone(), id: 7 };
        wait.finish(Duration::ZERO);
        assert!(!state.0.lock().unwrap().active.as_ref().unwrap().expense_stdout_drained);
        let (sender, receiver) = mpsc::sync_channel(1);
        sender.send(true).unwrap();
        let mut wait = ExpenseDrain { receiver: Some(receiver), state: state.clone(), id: 7 };
        wait.finish(Duration::ZERO);
        let terminal = finish_state(&mut state.0.lock().unwrap(), 7, Ok(0)).unwrap().expense.unwrap();
        assert!(terminal.stdout_drained);
        assert!(terminal.snapshot.is_none());
    }

    #[test]
    fn expense_drain_wait_does_not_hold_runner_mutex() {
        let state = terminal_fixture_state(7);
        let receipt = ExpenseSnapshot { seq: 2, reported: 1, estimated: 0, unknown: 0, pending: 0, reported_nano: 20, estimated_nano: 0 };
        let shared = state.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        let worker = thread::spawn(move || {
            assert!(record_expense(&shared, 7, &receipt));
            sender.send(true).unwrap();
        });
        let mut wait = ExpenseDrain { receiver: Some(receiver), state: state.clone(), id: 7 };
        wait.finish(Duration::from_secs(1));
        worker.join().unwrap();
        let terminal = finish_state(&mut state.0.lock().unwrap(), 7, Ok(0)).unwrap().expense.unwrap();
        assert!(terminal.stdout_drained);
        assert_eq!(terminal.snapshot.unwrap().reported_nano, 20);
    }

    #[test]
    fn actual_core_decline_is_stopped_only_after_clean_cleanup(){
        for (result,expected) in [(Ok(1),"stopped"),(Err("Actual cleanup failed".into()),"error")]{
            let state=terminal_fixture_state(17);
            let mut inner=state.0.lock().unwrap();
            let active=inner.active.as_mut().unwrap();
            active.awaiting_consent=true;
            active.pending_native=Some(CORE_CHALLENGE);
            active.fresh_core_approved=false;
            record_core_response(active,false);
            assert!(active.stop&&!active.fresh_core_approved&&!active.awaiting_consent);
            assert_eq!(active.phase,"stopping");
            assert_eq!(active.pending_native,None);
            let event=finish_state(&mut inner,17,result).unwrap();
            assert_eq!(event.status,expected);
            assert!(inner.active.is_none());
        }
        let state=terminal_fixture_state(18);
        let mut inner=state.0.lock().unwrap();
        let active=inner.active.as_mut().unwrap();
        record_core_response(active,true);
        assert!(!active.stop&&active.fresh_core_approved);
        assert_eq!(active.phase,"starting");
    }

    #[test]
    fn desktop_ghost_stays_denied_until_all_native_approvals(){
        let state=terminal_fixture_state(19);
        {let mut inner=state.0.lock().unwrap();let active=inner.active.as_mut().unwrap();active.desktop_requested=true;active.desktop_scope_approved=false;active.desktop_ack_verified=false;}
        assert!(!ghost_permitted(&state,19));
        {let mut inner=state.0.lock().unwrap();let active=inner.active.as_mut().unwrap();active.desktop_scope_approved=true;}
        assert!(!ghost_permitted(&state,19));
        {let mut inner=state.0.lock().unwrap();let active=inner.active.as_mut().unwrap();active.desktop_ack_verified=true;}
        assert!(ghost_permitted(&state,19));
        assert!(!ghost_permitted(&state,18));
    }

    #[test]
    fn terminal_outcomes_require_matching_active_run_and_clean_stop() {
        let state = terminal_fixture_state(7);
        assert!(set_stop(&state, Some(6)).is_err());
        assert_eq!(set_stop(&state, Some(7)).unwrap(), 7);
        let mut guard = state.0.lock().unwrap();
        assert!(finish_state(&mut guard, 6, Ok(0)).is_none());
        assert_eq!(guard.active.as_ref().map(|a| a.id), Some(7));
        assert!(guard.last_terminal.is_none());
        let event = finish_state(&mut guard, 7, Ok(130)).unwrap();
        assert_eq!(event.status, "stopped");
        assert_eq!(event.exit_code, Some(130));
        assert_eq!(guard.last_terminal, Some(TerminalOutcome { run_id: 7, status: "stopped" }));
        assert!(guard.active.is_none());
        assert!(finish_state(&mut guard, 7, Ok(0)).is_none());
        let next = terminal_fixture_state(8);
        let mut next = next.0.lock().unwrap();
        next.active.as_mut().unwrap().stop = true;
        let event = finish_state(&mut next, 8, Err("cleanup failed".into())).unwrap();
        assert_eq!(event.status, "error");
        assert_eq!(event.message.as_deref(), Some("cleanup failed"));
        assert_eq!(next.last_terminal, Some(TerminalOutcome { run_id: 8, status: "error" }));
        for (code, expected) in [(0, "exited"), (130, "error"), (1, "error")] {
            let state = terminal_fixture_state(9);
            let mut active = state.0.lock().unwrap();
            let event = finish_state(&mut active, 9, Ok(code)).unwrap();
            assert_eq!(event.status, expected);
        }
    }

    #[test]
    fn modes_and_arguments_never_bypass_consent() {
        assert!(valid_request(&request("drive")).is_err());
        assert!(valid_request(&request("background")).is_err());
        let mut background = request("background");
        background.private_target = Some("pid:1234".into());
        #[cfg(windows)]
        {
            assert_eq!(valid_request(&background).unwrap_err(),"Use the app executable name on Windows, not a PID (for example notepad.exe).");
            background.private_target = Some("notepad.exe".into());
        }
        assert!(valid_request(&background).is_ok());
        let args = client_args(&background, "ws://127.0.0.1:1234/v1/session");
        assert!(!args.contains(&"--yes".into()));
        #[cfg(windows)]
        {
            assert!(!args.contains(&"--max-width".into()));
            assert_eq!(args[args.iter().position(|a| a == "--private").unwrap()+1],"notepad.exe");
            let mut width=request("dry-run");
            width.max_width=Some(1280);
            assert_eq!(valid_request(&width).unwrap_err(),"Screenshot width is managed by the original Windows engine.");
        }
        #[cfg(not(windows))]
        assert!(args.contains(&"--max-width".into()));
        assert_eq!(args[args.iter().position(|a| a == "--text").unwrap()+1], "--yes; bad");
    }
    #[test]
    fn service_task_config_respects_attested_model_output_limit() {
        let base = task_config(None).unwrap();
        assert_eq!(base, "log_sessions = false\napp_notes = false\nconfirmations = true\ndrive_allowed = false\n");
        assert_eq!(task_config(Some(512)).unwrap(), format!("{base}max_tokens = 512\n"));
        assert_eq!(task_config(Some(2048)).unwrap(), format!("{base}max_tokens = 600\n"));
        assert!(task_config(Some(0)).is_err());
    }
    #[test]
    fn selected_duration_matches_owned_brain_and_client() {
        assert!(!process_env().iter().any(|(name, _)| matches!(name.as_str(), "FREEFALL_MAX_SECONDS" | "FREEFALL_NO_TIME_LIMIT")));
        for (seconds, expected) in [(None, 60), (Some(30), 30), (Some(60), 60), (Some(120), 120), (Some(300), 300), (Some(0), 0)] {
            let mut r = request("dry-run");
            r.seconds = seconds;
            assert!(valid_request(&r).is_ok());
            let env = owned_brain_env(&r, vec![("FREEFALL_MAX_SECONDS".into(), "999".into()), ("FREEFALL_NO_TIME_LIMIT".into(), "1".into())], "test-token".into());
            let limits: Vec<_> = env.iter().filter(|(name, _)| matches!(name.as_str(), "FREEFALL_MAX_SECONDS" | "FREEFALL_NO_TIME_LIMIT")).collect();
            assert_eq!(limits.len(), 1);
            let args = client_args(&r, "ws://127.0.0.1:1234/v1/session");
            if expected == 0 {
                assert_eq!(limits[0], &("FREEFALL_NO_TIME_LIMIT".into(), "1".into()));
                assert!(args.contains(&"--no-time-limit".into()));
                assert!(!args.contains(&"--seconds".into()));
            } else {
                assert_eq!(limits[0], &("FREEFALL_MAX_SECONDS".into(), expected.to_string()));
                assert!(!args.contains(&"--no-time-limit".into()));
                assert_eq!(args[args.iter().position(|a| a == "--seconds").unwrap() + 1], expected.to_string());
            }
            assert!(env.contains(&("FREEFALL_OWNER_TOKEN".into(), "test-token".into())));
            assert!(!args.iter().any(|a| a == "--yes"));
        }
        for seconds in [1, 4, 601, u64::MAX] {
            let mut r = request("dry-run");
            r.seconds = Some(seconds);
            assert!(valid_request(&r).is_err());
        }
    }
    #[test]
    fn consent_is_verified_and_consumed_once_despite_chunking() {
        let prompt = format!("{CONSENT_START}Anthropic, while this run lasts. {CONSENT_END}");
        let mut parser = Transcript::default();
        assert!(!parser.push(prompt.as_bytes(), None).iter().any(|e| matches!(e, TranscriptEvent::Consent(_))));
        parser.push(b"\nbrain verified: it is the brain this launch started\r\n", None);
        let first = parser.push(&prompt.as_bytes()[..37], None);
        assert!(first.is_empty());
        let rest = parser.push(&prompt.as_bytes()[37..], None);
        assert_eq!(rest, vec![TranscriptEvent::Consent(prompt.clone())]);
        assert!(parser.push(b"y\r\nconsent: accepted for Anthropic\r\n", None).contains(&TranscriptEvent::GateReady));
        assert!(parser.push(prompt.as_bytes(), None).is_empty());
    }
    #[test]
    fn remembered_or_command_line_consent_never_unlocks_gui() {
        let prompt = format!("{CONSENT_START}Anthropic, while this run lasts. {CONSENT_END}");
        let mut parser = Transcript::default();
        parser.push(b"brain verified: it is the brain this launch started\n", None);
        for line in [b"consent: accepted on an earlier run for these recipients\n".as_slice(), b"consent: accepted with --yes for Anthropic\n".as_slice(), b"consent: accepted for Anthropic\n".as_slice()] {
            assert!(!parser.push(line, None).contains(&TranscriptEvent::GateReady));
        }
        assert_eq!(parser.push(prompt.as_bytes(), None), vec![TranscriptEvent::Consent(prompt)]);
        assert!(!parser.push(b"consent: accepted on an earlier run for these recipients\n", None).contains(&TranscriptEvent::GateReady));
        assert!(!parser.push(b"consent: accepted with --yes for Anthropic\n", None).contains(&TranscriptEvent::GateReady));
        assert!(parser.push(b"consent: accepted for Anthropic\n", None).contains(&TranscriptEvent::GateReady));
    }
    #[cfg(windows)]
    #[test]
    fn startup_cursor_query_neither_verifies_nor_consents() {
        let mut parser = Transcript::default();
        assert!(parser.push(b"\x1b[", None).is_empty());
        assert_eq!(parser.push(b"6n", None), vec![TranscriptEvent::StartupCursorReport]);
        assert!(!parser.owner_verified && !parser.gate_complete && !parser.prompt_seen);
        assert!(parser.push(b"\x1b[6n", None).is_empty());
        let prompt = format!("{CONSENT_START}Anthropic, while this run lasts. {CONSENT_END}");
        assert!(!parser.push(prompt.as_bytes(), None).iter().any(|e| matches!(e, TranscriptEvent::Consent(_))));
        parser.push(b"\nbrain verified: it is the brain this launch started\r\n", None);
        assert!(parser.owner_verified);
        assert_eq!(parser.push(prompt.as_bytes(), None), vec![TranscriptEvent::Consent(prompt)]);
        assert!(!parser.gate_complete);
        assert!(parser.push(b"\x1b[6n", None).is_empty());
    }
    #[test]
    fn diagnostics_are_static_and_hide_sensitive_details() {
        let d = classify_failure("error: invalid_api_key sk-secret at https://private.invalid/path").unwrap();
        assert_eq!(d.code, "provider-auth");
        assert!(!d.message.contains("sk-secret"));
        assert!(!d.message.contains("private.invalid"));
        assert_eq!(classify_failure("error: port 43210 is already in use").unwrap().code, "port-busy");
        assert_eq!(classify_failure("error: Freefall's Linux client needs PipeWire's library (libpipewire-0.3.so.0)").unwrap().code, "pipewire-library");
        assert_eq!(classify_failure("error: Private mode needs the AT-SPI bus (at-spi2-core): private details").unwrap().code, "accessibility-bus");
        assert!(classify_failure("arbitrary unrecognized trace with secret").is_none());
    }

    #[test]
    fn transcript_display_preserves_sanitized_line_boundaries() {
        let mut parser = Transcript::default();
        let first = parser.push(b"say: hello\r\nerror: sk-se", Some("sk-secret"));
        let second = parser.push(b"cret\r\n\n", Some("sk-secret"));
        let shown: String = first.into_iter().chain(second).filter_map(|event| match event {
            TranscriptEvent::Line(line) => Some(display_transcript_line(line)),
            _ => None,
        }).collect();
        assert_eq!(shown, "say: hello\nerror: [credential hidden]\n");
    }

    #[test]
    fn transcript_redacts_chunked_credentials() {
        let mut parser = Transcript::default();
        assert!(parser.push(b"error: sk-se", Some("sk-secret")).is_empty());
        assert_eq!(parser.push(b"cret\r\n", Some("sk-secret")), vec![TranscriptEvent::Line("error: [credential hidden]".into())]);
    }
}
