#![cfg(windows)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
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
fn fixture_private_root()->Result<(),String>{
    let root=windows_platform::private_workspace("freefall-opencode-service-").map_err(|_|"Diagnostic: private workspace creation failed.")?;
    print_json(serde_json::json!({"root":root}))
}
fn fixture_private_child()->Result<(),String>{
    let root=PathBuf::from(std::env::args_os().nth(2).ok_or("Diagnostic: root missing.")?);
    if !windows_platform::private_directory_verified(&root){return Err("Diagnostic: parent private workspace not verified.".into());}
    let child=windows_platform::create_private_dir(&root.join(format!("task-{}","a".repeat(64)))).map_err(|_|"Diagnostic: private task child creation failed.")?;
    print_json(serde_json::json!({"child":child}))
}
fn main(){
    let result=if windows_service_process::is_supervisor(){windows_service_process::supervisor()}
    else {match std::env::args().nth(1).as_deref(){Some("--fixture-root")=>fixture_root(),Some("--fixture-private-root")=>fixture_private_root(),Some("--fixture-private-child")=>fixture_private_child(),Some("--fixture-service")=>fixture_service(),Some("--fixture-prepare")=>fixture_prepare(),_=>Err("Unknown verification fixture command.".into())}};
    if let Err(message)=result{eprintln!("{message}");std::process::exit(1);}
}
