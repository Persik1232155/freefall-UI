#![cfg(windows)]
#[path = "../../src-tauri/src/windows_platform.rs"]
mod windows_platform;
#[path = "../../src-tauri/src/windows_service_process.rs"]
mod windows_service_process;

use serde::Deserialize;
use std::{io::{BufRead,BufReader,Read,Write},os::windows::io::{AsRawHandle,FromRawHandle,OwnedHandle,RawHandle},path::PathBuf};
use windows_sys::Win32::System::Threading::{OpenProcess,WaitForSingleObject};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FixtureStart{
    binary:PathBuf,home:PathBuf,directory:PathBuf,port:u16,password:String,
    #[serde(default="default_version")] version:String,
    #[serde(default)] managed:bool,
    #[serde(default)] env_key:Option<(String,String)>,
}

fn default_version()->String{"2.6.7".into()}

fn print_json(value:serde_json::Value)->Result<(),String>{
    let mut line=serde_json::to_vec(&value).map_err(|_|"Could not encode fixture event.")?;
    line.push(b'\n');std::io::stdout().write_all(&line).and_then(|_|std::io::stdout().flush()).map_err(|_|"Fixture output closed.".into())
}

fn fixture_root()->Result<(),String>{
    let root=windows_platform::private_workspace("freefall-opencode-service-").map_err(|_|"Could not create fixture workspace.")?;
    let result=(||->Result<(),String>{
        let home=windows_platform::create_private_dir(&root.join("home")).map_err(|_|"Could not create fixture home.")?;
        let project=windows_platform::create_private_dir(&root.join("project")).map_err(|_|"Could not create fixture project.")?;
        let task=windows_platform::create_private_dir(&project.join("task")).map_err(|_|"Could not create fixture task location.")?;
        let managed=windows_platform::create_private_dir(&root.join("managed")).map_err(|_|"Could not create fixture private profile.")?;
        let runtime=windows_platform::create_private_dir(&root.join("runtime")).map_err(|_|"Could not create fixture runtime.")?;
        print_json(serde_json::json!({"root":root,"home":home,"project":project,"task":task,"managed":managed,"runtime":runtime}))
    })();
    if result.is_err(){let _=std::fs::remove_dir_all(&root);}
    result
}

fn fixture_service()->Result<(),String>{
    let mut line=Vec::new();
    BufReader::new(std::io::stdin().lock().take(16385)).read_until(b'\n',&mut line).map_err(|_|"Fixture identity unavailable.")?;
    if line.len()>16384||!line.ends_with(b"\n"){return Err("Fixture identity was not bounded.".into());}
    let start:FixtureStart=serde_json::from_slice(&line).map_err(|_|"Fixture identity invalid.")?;
    line.fill(0);
    let mut service=windows_service_process::spawn_owned_version(&start.binary,&start.home,&start.directory,start.port,&start.password,&start.version,start.managed,start.env_key)?;
    let pid=service.pid();
    if !service.alive(){return Err("The owned OpenCode service exited early.".into());}
    let handle=unsafe{OpenProcess(0x00100000,0,pid)};
    if handle.is_null(){return Err("Could not observe the owned OpenCode service process.".into());}
    let handle=unsafe{OwnedHandle::from_raw_handle(handle as RawHandle)};
    print_json(serde_json::json!({"type":"ready","pid":pid}))?;
    let mut stop=[0u8;1];let _=std::io::stdin().read(&mut stop);
    service.stop();
    let exited=unsafe{WaitForSingleObject(handle.as_raw_handle() as _,5000)}==0;
    if !exited{return Err("The owned OpenCode service PID did not exit.".into());}
    print_json(serde_json::json!({"type":"stopped","pid":pid,"exited":true}))
}


fn fixture_prepare()->Result<(),String>{
    let mut bytes=Vec::new();std::io::stdin().lock().take(1024*1024+1).read_to_end(&mut bytes).map_err(|_|"Private fixture control unavailable.")?;
    if bytes.len()>1024*1024{return Err("Private fixture control too large.".into());}
    let mut value:serde_json::Value=serde_json::from_slice(&bytes).map_err(|_|"Private fixture control invalid.")?;bytes.fill(0);
    let node=PathBuf::from(value.get("node").and_then(|v|v.as_str()).ok_or("Fixture Node missing.")?);
    let helper=PathBuf::from(value.get("helper").and_then(|v|v.as_str()).ok_or("Fixture helper missing.")?);
    let home=PathBuf::from(value.get("home").and_then(|v|v.as_str()).ok_or("Fixture home missing.")?);
    let source_home=PathBuf::from(value.get("sourceHome").and_then(|v|v.as_str()).ok_or("Fixture source home missing.")?);
    let control=serde_json::to_vec(&value["control"].take()).map_err(|_|"Private fixture control invalid.")?;
    windows_service_process::run_private_profile_helper(&node,&helper,&home,Some(&source_home),control)?;
    print_json(serde_json::json!({"type":"prepared"}))
}
const SESSION_FIXTURE: &[u8]=b"log_sessions = false\napp_notes = false\nconfirmations = true\ndrive_allowed = false\nmax_tokens = 512\n";

#[repr(C)]
struct KnownFolderId { a:u32,b:u16,c:u16,d:[u8;8] }

#[link(name="shell32")]
extern "system" {
    fn SHGetKnownFolderPath(folder:*const KnownFolderId,flags:u32,token:*mut core::ffi::c_void,path:*mut *mut u16)->i32;
}
#[link(name="ole32")]
extern "system" {
    fn CoTaskMemFree(ptr:*mut core::ffi::c_void);
}

fn local_app_data_status()->i32 {
    let guid=KnownFolderId{a:0xf1b32785,b:0x6fba,c:0x4fcf,d:[0x9d,0x55,0x7b,0x8e,0x7f,0x15,0x70,0x91]};
    let mut buffer=std::ptr::null_mut();
    let result=unsafe{SHGetKnownFolderPath(&guid,0,std::ptr::null_mut(),&mut buffer)};
    if !buffer.is_null(){unsafe{CoTaskMemFree(buffer.cast());}}
    result
}

fn session_config_reader()->Result<(),String>{
    let path=PathBuf::from(std::env::args_os().nth(2).ok_or("Missing synthetic config path.")?);
    if !windows_platform::private_directory_verified(path.parent().ok_or("Fixture parent missing.")?) || std::fs::read(&path).map_err(|_|"Synthetic config unavailable.")?!=SESSION_FIXTURE{return Err("Fixture config identity mismatch.".into());}
    print_json(serde_json::json!({"type":"ready"}))?;
    let mut command=[0u8;1];std::io::stdin().read_exact(&mut command).map_err(|_|"Synthetic config reader control closed.")?;
    if command!=[1]||std::fs::read(&path).map_err(|_|"Config disappeared while child was live.")?!=SESSION_FIXTURE{return Err("Synthetic config changed during child lifetime.".into());}
    print_json(serde_json::json!({"type":"finished"}))
}

fn session_config_proof()->Result<(),String>{
    use std::process::{Command,Stdio};
    let status=local_app_data_status();
    let guard=windows_platform::PrivateSessionConfig::create(SESSION_FIXTURE)?;
    let path=guard.path().to_owned();
    let root=path.parent().ok_or("Fixture parent missing.")?.to_owned();
    let len=root.to_string_lossy().encode_utf16().count();
    if len>180||!windows_platform::private_directory_verified(&root)||!windows_platform::trusted_resource(&path)||std::fs::read(&path).map_err(|_|"Synthetic config unavailable.")?!=SESSION_FIXTURE{return Err("Private config verification failed.".into());}
    let exe=std::env::current_exe().map_err(|_|"Cannot locate synthetic reader.")?;
    let mut child=Command::new(exe).arg("--session-config-reader").arg(&path).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_|"Could not launch synthetic config reader.")?;
    let result=(||->Result<(),String>{
        let mut reader=BufReader::new(child.stdout.take().ok_or("Reader output unavailable.")?);
        let mut line=String::new();reader.read_line(&mut line).map_err(|_|"Reader readiness unavailable.")?;
        if serde_json::from_str::<serde_json::Value>(&line).ok()!=Some(serde_json::json!({"type":"ready"})){return Err("Synthetic config reader did not attest first read.".into());}
        if child.try_wait().map_err(|_|"Reader status unavailable.")?.is_some()||std::fs::read(&path).map_err(|_|"Config disappeared while child was live.")?!=SESSION_FIXTURE{return Err("Config lifetime mismatch.".into());}
        let mut input=child.stdin.take().ok_or("Reader input unavailable.")?;input.write_all(&[1]).map_err(|_|"Reader control failed.")?;drop(input);
        line.clear();reader.read_line(&mut line).map_err(|_|"Reader finish unavailable.")?;
        if serde_json::from_str::<serde_json::Value>(&line).ok()!=Some(serde_json::json!({"type":"finished"})){return Err("Synthetic config reader did not attest final read.".into());}
        if !child.wait().map_err(|_|"Reader could not be reaped.")?.success()||!path.is_file(){return Err("Config lifetime ended before child exit.".into());}
        Ok(())
    })();
    if result.is_err(){let _=child.kill();let _=child.wait();}
    result?;
    drop(guard);
    if path.exists()||root.exists(){return Err("Owned session config cleanup failed.".into());}
    print_json(serde_json::json!({"type":"session-config-proof","knownFolderStatus":format!("{:08X}",status as u32),"rootLength":len,"exactBytes":true,"private":true,"childLifetime":true,"cleanup":true}))
}

fn session_config_rejection()->Result<(),String>{
    match windows_platform::PrivateSessionConfig::create(SESSION_FIXTURE){
        Ok(guard)=>{drop(guard);Err("Unsafe synthetic temp accepted a session config.".into())},
        Err(_)=>print_json(serde_json::json!({"type":"session-config-rejection","rejected":true}))
    }
}

fn main(){
    let result=if windows_service_process::is_supervisor(){windows_service_process::supervisor()}
    else {match std::env::args().nth(1).as_deref(){Some("--session-config-proof")=>session_config_proof(),Some("--session-config-rejection")=>session_config_rejection(),Some("--session-config-reader")=>session_config_reader(),Some("--fixture-root")=>fixture_root(),Some("--fixture-service")=>fixture_service(),Some("--fixture-prepare")=>fixture_prepare(),_=>Err("Unknown verification fixture command.".into())}};
    if let Err(message)=result{eprintln!("{message}");std::process::exit(1);}
}
