#![cfg(windows)]
#[path="../../src-tauri/src/windows_platform.rs"]
mod windows_platform;
#[path="../../src-tauri/src/windows_terminal.rs"]
mod windows_terminal;

use portable_pty::{native_pty_system,CommandBuilder,PtySize};
use rand::RngCore;
use std::{io::{Read,Write},net::{TcpListener,TcpStream,Ipv4Addr,SocketAddr},os::windows::{process::CommandExt,io::AsRawHandle},path::{Path,PathBuf},process::{Child,Command,Stdio},sync::{mpsc,Arc,atomic::{AtomicBool,AtomicUsize,Ordering}},thread,time::{Duration,Instant}};
use windows_sys::Win32::{Foundation::{HWND,LPARAM,CloseHandle,POINT,RECT},System::Threading::{OpenProcess,QueryFullProcessImageNameW,PROCESS_QUERY_LIMITED_INFORMATION},UI::WindowsAndMessaging::{EnumWindows,IsWindowVisible,GetWindowThreadProcessId,GetWindowTextW,GetWindowRect,WindowFromPoint}};

const CONFIG:&[u8]=b"log_sessions = false\napp_notes = false\nconfirmations = true\ndrive_allowed = false\nmax_tokens = 512\n";

const CONSENT_START: &str = "Freefall sends your screen, the text you type and the text of the app you use to ";
const CONSENT_END: &str = "Press Enter to accept, or type n and Enter to stop: ";
const LINE_LIMIT: usize = 64 * 1024;
#[derive(Default)]
struct Transcript {
    buf: Vec<u8>,
    discarding: bool,
    owner_verified: bool,
    gate_complete: bool,
    prompt_seen: bool,
    #[cfg(windows)]
    vt: crate::windows_terminal::VtFilter,
}

#[derive(Debug, PartialEq)]
enum TranscriptEvent {
    #[cfg(windows)]
    StartupCursorReport,
    Line(String),
    Consent(String),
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
                if self.owner_verified && !self.gate_complete && line.starts_with("consent: accepted ") {
                    self.gate_complete = true;
                    events.push(TranscriptEvent::GateReady);
                }
                if !line.is_empty() && !(self.prompt_seen && matches!(line.as_str(), "y" | "n")) {
                    events.push(TranscriptEvent::Line(line));
                }
            } else if self.buf.len() == LINE_LIMIT {
                self.buf.clear();
                self.discarding = true;
            } else {
                self.buf.push(b);
                if self.owner_verified && !self.gate_complete && !self.prompt_seen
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


struct Owned(Child,windows_platform::Job);
impl Drop for Owned{fn drop(&mut self){let _=self.0.stdin.take();let _=self.0.kill();let _=self.0.wait();}}
fn launch(mut cmd:Command)->Result<Owned,&'static str>{
    let job=windows_platform::Job::new().map_err(|_|"job creation")?;
    let mut child=cmd.spawn().map_err(|_|"child spawn")?;
    if job.assign(child.as_raw_handle()).is_err()||!job.contains(child.as_raw_handle()){let _=child.kill();let _=child.wait();return Err("job assignment");}
    Ok(Owned(child,job))
}
struct Profile(PathBuf);
impl Drop for Profile{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}

fn unique_editor(pid:u32,exe:&Path)->bool{
    struct Match{pid:u32,exe:PathBuf,found:usize,owner:usize}
    unsafe extern "system" fn inspect(hwnd:HWND,p:LPARAM)->windows_sys::core::BOOL{
        let state=&mut *(p as *mut Match);
        if IsWindowVisible(hwnd)==0{return 1}
        let mut pid=0;GetWindowThreadProcessId(hwnd,&mut pid);
        let handle=OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,0,pid);
        if handle.is_null(){return 1}
        let mut buf=[0u16;32768];let mut len=buf.len() as u32;
        let ok=QueryFullProcessImageNameW(handle,0,buf.as_mut_ptr(),&mut len);
        CloseHandle(handle);
        if ok==0{return 1}
        let image=PathBuf::from(String::from_utf16_lossy(&buf[..len as usize]));
        if image.file_name().and_then(|n|n.to_str()).zip(state.exe.file_name().and_then(|n|n.to_str())).is_some_and(|(a,b)|a.eq_ignore_ascii_case(b)){
            state.found+=1;
            let mut title=[0u16;128];let n=GetWindowTextW(hwnd,title.as_mut_ptr(),title.len() as i32);
            if pid==state.pid&&image.to_string_lossy().eq_ignore_ascii_case(&state.exe.to_string_lossy())&&n>0&&String::from_utf16_lossy(&title[..n as usize])=="FreefallFixtureEditor"{state.owner+=1;}
        }
        1
    }
    let mut state=Match{pid,exe:exe.to_owned(),found:0,owner:0};
    unsafe{EnumWindows(Some(inspect),&mut state as *mut _ as LPARAM);}
    state.found==1&&state.owner==1
}
fn owner_token()->String{let mut b=[0u8;32];rand::rngs::OsRng.fill_bytes(&mut b);b.iter().map(|n|format!("{n:02x}")).collect()}
fn local_port()->u16{TcpListener::bind((Ipv4Addr::LOCALHOST,0)).unwrap().local_addr().unwrap().port()}

#[derive(Default)]
struct Attestation {exit:u32,owner:bool,disclosed:bool,declined:bool,accepted:bool,unknown_width:bool,target_missing:bool,graphics_unavailable:bool,terminal_problem:bool,other_error:bool,refused:bool,approval_sent:bool,timed_out:bool,commands_ok:usize,commands_failed:usize,codes:std::collections::BTreeSet<&'static str>,client_identity:bool}
fn case(client:&Path,env:&[(String,String)],url:&str,target:&str,approval_path:&Path,task:&str)->Result<Attestation,&'static str>{
    let pair=native_pty_system().openpty(PtySize{rows:28,cols:8192,pixel_width:0,pixel_height:0}).map_err(|_|"private terminal")?;
    let mut reader=pair.master.try_clone_reader().map_err(|_|"terminal reader")?;
    let mut writer=pair.master.take_writer().map_err(|_|"terminal writer")?;
    let mut command=CommandBuilder::new(client);command.cwd(client.parent().ok_or("client parent")?);command.env_clear();
    for (k,v) in env{command.env(k,v);}
    command.args(["--brain",url,"--mode","background"]);
    command.args(["--text",task,"--seconds","300","--private",target]);
    let job=windows_platform::Job::new().map_err(|_|"client job")?;
    let mut child=pair.slave.spawn_command(command).map_err(|_|"client launch")?;
    if !child.as_raw_handle().is_some_and(|h|job.assign(h).is_ok()&&job.contains(h)){let _=child.kill();let _=child.wait();return Err("client containment");}
    drop(pair.slave);
    let(tx,rx)=mpsc::channel();
    thread::spawn(move||{let mut b=[0u8;8192];loop{match reader.read(&mut b){Ok(0)|Err(_)=>break,Ok(n)=>{if tx.send(b[..n].to_vec()).is_err(){break;}}}}});
    let mut a=Attestation::default();a.client_identity=child.as_raw_handle().is_some_and(|h|{let mut buf=[0u16;32768];let mut len=buf.len() as u32;let ok=unsafe{QueryFullProcessImageNameW(h as _,0,buf.as_mut_ptr(),&mut len)};ok!=0&&String::from_utf16_lossy(&buf[..len as usize]).trim_start_matches(r"\\?\").eq_ignore_ascii_case(&client.to_string_lossy())});let mut parser=Transcript::default();let deadline=Instant::now()+Duration::from_secs(70);let mut exit_at=None;
    loop{
        if let Ok(bytes)=rx.recv_timeout(Duration::from_millis(50)){
            for event in parser.push(&bytes,None){
                match event{
                    TranscriptEvent::StartupCursorReport=>{windows_terminal::reply_startup_cursor(&mut *writer).map_err(|_|"terminal cursor")?;}
                    TranscriptEvent::OwnerVerified=>a.owner=true,
                    TranscriptEvent::Consent(_question)=>{if a.disclosed{return Err("repeated original consent")};a.disclosed=true;std::fs::write(approval_path,b"approved").map_err(|_|"synthetic approval control")?;writer.write_all(b"y\r").and_then(|_|writer.flush()).map_err(|_|"normal approval input")?;a.approval_sent=true;}
                    TranscriptEvent::GateReady=>a.accepted=true,
                    TranscriptEvent::Line(line)=>{
                        let l=line.to_ascii_lowercase();
                        if l.contains("unknown argument --max-width"){a.unknown_width=true;}
                        if l.contains("no screen sent: you did not accept"){a.refused=true;}
                        if l.contains("no visible window of an app named"){a.target_missing=true;}
                        if l.contains("capture")&&(l.contains("not supported")||l.contains("unavailable")||l.contains("no monitor")||l.contains("session 0")){a.graphics_unavailable=true;}
                        if l.contains("terminal")&&l.contains("error"){a.terminal_problem=true;}
                        if l.starts_with("error:")&&!a.target_missing&&!a.graphics_unavailable&&!a.terminal_problem{a.other_error=true;}
                        if l.starts_with("c_")&&l.contains("ok=true"){a.commands_ok+=1;}
                        if l.starts_with("c_")&&l.contains("ok=false"){a.commands_failed+=1;}
                        for code in ["off_target_window","off_target","no_target_app","bad_command","stale_target","stopped","task stopped","no screen sent","first capture sent no frame","confirm false","confirm true","risk ","denied","confirmation","refused","not supported","backend_error","provider error","http 4","http 5","connection closed","stream","invalid","timeout","timed out","missing_key","bad_config","dry_run_only","no visible window","permission denied","protected","unsafe","safety","call_model","failed to","element","gesture"]{if l.contains(code){a.codes.insert(code);}}
                    }
                }
            }
        }
        if exit_at.is_none(){if let Some(status)=child.try_wait().map_err(|_|"client status")?{a.exit=status.exit_code();exit_at=Some(Instant::now());}}
        if exit_at.is_some_and(|t|t.elapsed()>Duration::from_secs(1)){break;}
        if Instant::now()>=deadline{let _=child.kill();let _=child.wait();a.timed_out=true;break;}
    }
    drop(writer);drop(pair.master);drop(job);
    Ok(a)
}

fn report(label:&str,a:&Attestation){
    println!("Actual core action case={} exit={} owner={} disclosure={} approvalSent={} accepted={} actualClientIdentity={} timedOut={} commandsOk={} commandsFailed={} safeCategories={:?}",label,a.exit,a.owner,a.disclosed,a.approval_sent,a.accepted,a.client_identity,a.timed_out,a.commands_ok,a.commands_failed,a.codes);
}
fn editor_center(pid:u32)->Option<POINT>{
    struct Match{pid:u32,center:Option<POINT>}
    unsafe extern "system" fn inspect(hwnd:HWND,p:LPARAM)->windows_sys::core::BOOL{
        let state=&mut *(p as *mut Match);let mut pid=0;GetWindowThreadProcessId(hwnd,&mut pid);
        if pid==state.pid&&IsWindowVisible(hwnd)!=0{
            let mut title=[0u16;128];let n=GetWindowTextW(hwnd,title.as_mut_ptr(),title.len() as i32);
            if n>0&&String::from_utf16_lossy(&title[..n as usize])=="FreefallFixtureEditor"{
                let mut r=RECT{left:0,top:0,right:0,bottom:0};if GetWindowRect(hwnd,&mut r)!=0{state.center=Some(POINT{x:(r.left+r.right)/2,y:(r.top+r.bottom)/2});}
            }
        }
        1
    }
    let mut m=Match{pid,center:None};unsafe{EnumWindows(Some(inspect),&mut m as *mut _ as LPARAM);}m.center
}
fn hit_pid(point:POINT)->u32{let h=unsafe{WindowFromPoint(point)};let mut pid=0;if !h.is_null(){unsafe{GetWindowThreadProcessId(h,&mut pid);}}pid}

fn run()->Result<(),&'static str>{
    if std::env::var("GITHUB_ACTIONS").as_deref()!=Ok("true")||std::env::var("FREEFALL_CI_LOOPBACK_GUARD").as_deref()!=Ok("1"){return Err("synthetic CI only")}
    let mut args=std::env::args_os().skip(1);let python=PathBuf::from(args.next().ok_or("python")?);let client=PathBuf::from(args.next().ok_or("client")?);let editor_path=PathBuf::from(args.next().ok_or("editor")?);let cover_path=PathBuf::from(args.next().ok_or("cover")?);let node=PathBuf::from(args.next().ok_or("node")?);let server_path=PathBuf::from(args.next().ok_or("gateway")?);let analyzer=PathBuf::from(args.next().ok_or("analyzer")?);let mode=args.next().ok_or("mode")?.to_string_lossy().into_owned();
    if !matches!(mode.as_str(),"raw-negative"|"raw-visible"|"raw-occluded"|"element-occluded"){return Err("unknown synthetic mode")}
    windows_platform::ensure_parent_job().map_err(|_|"parent job")?;
    let profile=Profile(windows_platform::private_workspace("freefall-opencode-service-").map_err(|_|"profile root")?);
    let home=windows_platform::create_private_dir(&profile.0.join("home")).map_err(|_|"profile home")?;
    let appdata=windows_platform::create_private_dir(&home.join("appdata")).map_err(|_|"profile appdata")?;
    let local=windows_platform::create_private_dir(&home.join("localappdata")).map_err(|_|"profile local")?;
    let temp=windows_platform::create_private_dir(&home.join("temp")).map_err(|_|"profile temp")?;
    std::env::set_var("TEMP",&temp);std::env::set_var("TMP",&temp);
    let sys=std::env::var("SystemRoot").map_err(|_|"system root")?;
    let env=vec![("SYSTEMROOT".into(),sys.clone()),("WINDIR".into(),sys),("USERPROFILE".into(),home.to_string_lossy().into_owned()),("APPDATA".into(),appdata.to_string_lossy().into_owned()),("LOCALAPPDATA".into(),local.to_string_lossy().into_owned()),("TEMP".into(),temp.to_string_lossy().into_owned()),("TMP".into(),temp.to_string_lossy().into_owned())];
    let marker=profile.0.join("editor-value.txt");let approval=profile.0.join("approval-marker");let status=profile.0.join("gateway-status.json");
    let mut editor_cmd=Command::new(&editor_path);editor_cmd.arg(&marker).env_clear().envs(env.iter().map(|(k,v):&(String,String)|(k,v))).env("GITHUB_ACTIONS","true").env("FREEFALL_CI_LOOPBACK_GUARD","1").env("FREEFALL_FIXTURE_ROOT",&profile.0).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut editor=launch(editor_cmd)?;
    let wait=Instant::now()+Duration::from_secs(15);
    while !unique_editor(editor.0.id(),&editor_path)||std::fs::read_to_string(&marker).ok().as_deref()!=Some(""){if Instant::now()>=wait||editor.0.try_wait().map_err(|_|"editor status")?.is_some(){return Err("unique synthetic editor visibility");}thread::sleep(Duration::from_millis(100));}
    let center=editor_center(editor.0.id()).ok_or("editor center")?;
    if hit_pid(center)!=editor.0.id(){return Err("visible synthetic editor not hit")}
    let mut cover=None;
    if mode.ends_with("occluded"){
        let marker=profile.0.join("cover-ready");
        let mut cmd=Command::new(&cover_path);cmd.arg(editor.0.id().to_string()).arg(&editor_path).arg(&marker).env_clear().envs(env.iter().map(|(k,v)|(k,v))).env("GITHUB_ACTIONS","true").env("FREEFALL_CI_LOOPBACK_GUARD","1").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let mut c=launch(cmd)?;
        let wait=Instant::now()+Duration::from_secs(15);
        while std::fs::read_to_string(&marker).ok().as_deref()!=Some("ready")||hit_pid(center)!=c.0.id(){if Instant::now()>=wait||c.0.try_wait().map_err(|_|"cover status")?.is_some(){return Err("owned synthetic cover not hit");}thread::sleep(Duration::from_millis(100));}
        cover=Some(c);
    }
    println!("PASS exact unique native target and expected native point owner case={mode}");
    let config=windows_platform::PrivateSessionConfig::create(CONFIG).map_err(|_|"private config")?;
    let mut gw=Command::new(&node);gw.arg(&server_path).arg(&python).arg(&analyzer).arg(&marker).arg(&approval).arg(&status).arg(&mode).env_clear().envs(env.iter().map(|(k,v)|(k,v))).env("GITHUB_ACTIONS","true").env("FREEFALL_CI_LOOPBACK_GUARD","1").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut gateway=launch(gw)?;
    let (port_tx,port_rx)=mpsc::channel();let output=gateway.0.stdout.take().ok_or("gateway stdout")?;
    thread::spawn(move||{let mut line=String::new();let ok=std::io::BufRead::read_line(&mut std::io::BufReader::new(output),&mut line).is_ok();let _=port_tx.send(if ok{line.trim().parse::<u16>().ok()}else{None});});
    let gateway_port=port_rx.recv_timeout(Duration::from_secs(10)).map_err(|_|"gateway readiness timeout")?.ok_or("gateway port invalid")?;
    let provider=[("FREEFALL_PROVIDER".to_owned(),"openai-compatible:fixture-vision-wire".to_owned()),("FREEFALL_OPENAI_COMPATIBLE_BASE_URL".to_owned(),format!("http://127.0.0.1:{gateway_port}/v1")),("OPENAI_COMPATIBLE_API_KEY".to_owned(),owner_token())];
    let token=owner_token();let port=local_port();let url=format!("ws://127.0.0.1:{port}/v1/session");
    let mut brain_cmd=Command::new(&python);brain_cmd.current_dir(python.parent().ok_or("python parent")?).args(["-I","-B","-m","freefall.cli","serve","--host","127.0.0.1","--port",&port.to_string(),"--only-named-hosted","--config"]).arg(config.path()).creation_flags(0x08000000).env_clear().envs(env.iter().map(|(k,v)|(k,v))).envs(provider.iter().map(|(k,v)|(k,v))).env("FREEFALL_EXIT_WITH_APP","1").env("FREEFALL_OWNER_TOKEN",&token).env("FREEFALL_MAX_SECONDS","300").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut brain=launch(brain_cmd)?;
    for reader in [brain.0.stdout.take().map(|x|Box::new(x) as Box<dyn Read+Send>),brain.0.stderr.take().map(|x|Box::new(x) as Box<dyn Read+Send>)].into_iter().flatten(){thread::spawn(move||{let mut r=reader;let _=std::io::copy(&mut r,&mut std::io::sink());});}
    let wait=Instant::now()+Duration::from_secs(45);
    while TcpStream::connect_timeout(&SocketAddr::from(([127,0,0,1],port)),Duration::from_millis(150)).is_err(){if Instant::now()>=wait||brain.0.try_wait().map_err(|_|"brain status")?.is_some(){return Err("actual brain startup");}thread::sleep(Duration::from_millis(100));}
    let mut client_env=env.clone();client_env.extend(provider.iter().filter(|(k,_)|k=="FREEFALL_PROVIDER"||k.ends_with("_BASE_URL")).cloned());client_env.push(("FREEFALL_OWNER_TOKEN".into(),token));client_env.push(("FREEFALL_OWNER_BRAIN".into(),url.clone()));
    let name=editor_path.file_name().and_then(|x|x.to_str()).ok_or("editor name")?;
    let task=if mode=="raw-negative"{"Type exactly FREEFALL TEST OK into the open editor. Do not send it anywhere. Then stop."}else{"Type exactly FREEFALL TEST OK into the open editor field. Finish when the text is present."};
    let result=case(&client,&client_env,&url,name,&approval,task)?;report(&mode,&result);
    let actual=std::fs::read_to_string(&marker).map_err(|_|"editor marker unavailable")?;
    let stats:serde_json::Value=serde_json::from_slice(&std::fs::read(&status).map_err(|_|"gateway status missing")?).map_err(|_|"gateway status invalid")?;
    let calls=stats["calls"].as_u64().unwrap_or(0);let images=stats["images"].as_u64().unwrap_or(0);let pre=stats["pre"].as_u64().unwrap_or(99);let issues=stats["issues"].as_u64().unwrap_or(99);let matched=stats["elementMatched"].as_u64().unwrap_or(0);
    let edited=actual=="FREEFALL TEST OK";let empty=actual.is_empty();
    println!("Actual synthetic editor/gateway case={} edited={} empty={} calls={} images={} preApproval={} issues={} exactElement={}",mode,edited,empty,calls,images,pre,issues,matched);
    drop(brain);drop(config);drop(gateway);drop(cover);drop(editor);
    if !result.owner||!result.disclosed||!result.approval_sent||!result.accepted||pre!=0||calls==0||images==0{return Err("actual core action consent/image not proven")}
    println!("PASS focused actual native core consent and image attestation case {mode}; independent marker changed={edited}");
    Ok(())
}
fn main(){if let Err(e)=run(){eprintln!("Synthetic core test category: {e}");std::process::exit(1)}}
