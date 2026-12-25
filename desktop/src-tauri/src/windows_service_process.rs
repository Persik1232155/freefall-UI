use crate::windows_platform::{self,Job};
use serde::{Deserialize,Serialize};
use std::{collections::HashSet,io::{BufRead,BufReader,Read,Write},os::windows::{io::AsRawHandle,process::CommandExt},path::{Path,PathBuf},process::{Child,ChildStdin,Command,Stdio},sync::mpsc,thread,time::{Duration,Instant}};

const FLAG:&str="--windows-opencode-service-supervisor";
const MAX_CONTROL:usize=16384;
const CREATE_NO_WINDOW:u32=0x08000000;

#[derive(Deserialize,Serialize)]
#[serde(deny_unknown_fields)]
struct Start {
    binary:PathBuf,
    home:PathBuf,
    directory:PathBuf,
    port:u16,
    password:String,
}

#[derive(Deserialize,Serialize)]
#[serde(deny_unknown_fields)]
struct Ready { pid:u32 }

pub fn is_supervisor()->bool {
    std::env::args_os().skip(1).eq([std::ffi::OsString::from(FLAG)])
}

fn read_line(reader:impl Read)->Result<Vec<u8>,String>{
    let mut line=Vec::new();
    BufReader::new(reader.take(MAX_CONTROL as u64+1)).read_until(b'\n',&mut line)
        .map_err(|_|"Could not read Windows service supervisor control.")?;
    if line.len()>MAX_CONTROL||!line.ends_with(b"\n"){return Err("Windows service supervisor control was not bounded.".into());}
    Ok(line)
}

fn validate(request:&Start)->Result<PathBuf,String>{
    if request.port==0||request.password.len()!=64||!request.password.bytes().all(|b|b.is_ascii_hexdigit()){
        return Err("Invalid private OpenCode service identity.".into());
    }
    let binary=windows_platform::trusted_opencode_exe(&request.binary,&request.home)
        .ok_or("The installed OpenCode executable changed or is not trusted.")?;
    if binary!=request.binary || !windows_platform::private_directory_verified(&request.directory)
        || windows_platform::canonical_local_path(&request.directory).ok().as_ref()!=Some(&request.directory){
        return Err("Windows service path or private workspace changed.".into());
    }
    if std::env::var_os("OPENCODE_CONFIG_CONTENT").is_some(){
        return Err("OpenCode uses inline environment configuration.".into());
    }
    Ok(binary)
}

fn service_command(request:&Start,binary:&Path)->Result<Command,String>{
    let mut command=Command::new(binary);
    command.args(["serve","--hostname","127.0.0.1","--port",&request.port.to_string(),"--log-level","none"])
        .current_dir(&request.directory).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    for key in ["LD_PRELOAD","LD_LIBRARY_PATH","NODE_OPTIONS","NODE_PATH","BUN_OPTIONS","PYTHONPATH","DYLD_INSERT_LIBRARIES","OPENCODE_SERVER_PASSWORD","OPENCODE_SERVER_USERNAME"]{
        command.env_remove(key);
    }
    let mut dirs=vec![binary.parent().ok_or("Invalid OpenCode directory.")?.to_owned()];
    dirs.extend(std::env::var_os("PATH").into_iter().flat_map(|p|std::env::split_paths(&p).collect::<Vec<_>>()));
    let mut seen=HashSet::new();
    dirs=dirs.into_iter().filter_map(|p|windows_platform::canonical_local_path(&p).ok())
        .filter(|p|windows_platform::trusted_directory(p)&&seen.insert(p.clone())).collect();
    command.env("PATH",std::env::join_paths(dirs).map_err(|_|"Could not set trusted OpenCode path.")?)
        .env("HOME",&request.home).env("USERPROFILE",&request.home)
        .env("OPENCODE_SERVER_PASSWORD",&request.password).env("OPENCODE_SERVER_USERNAME","opencode")
        .env("OPENCODE_DISABLE_AUTOUPDATE","1").env("OPENCODE_CONFIG_CONTENT","{\"automations\":false,\"snapshots\":false}")
        .env("NO_COLOR","1").env("TERM","dumb");
    Ok(command)
}

fn verify_version(request:&Start,binary:&Path)->Result<(),String>{
    let mut command=Command::new(binary);
    command.arg("--version").current_dir(&request.home).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW);
    for key in ["LD_PRELOAD","LD_LIBRARY_PATH","NODE_OPTIONS","NODE_PATH","BUN_OPTIONS","PYTHONPATH","DYLD_INSERT_LIBRARIES"]{command.env_remove(key);}
    let mut child=command.spawn().map_err(|_|"Could not inspect installed OpenCode version.")?;
    let Some(output)=child.stdout.take() else{let _=child.kill();let _=child.wait();return Err("OpenCode version output unavailable.".into());};
    let (tx,rx)=mpsc::sync_channel(1);
    thread::spawn(move||{let mut b=Vec::new();let result=output.take(4097).read_to_end(&mut b).map(|_|b);let _=tx.send(result);});
    let result=(||->Result<(),String>{
        let bytes=rx.recv_timeout(Duration::from_secs(5)).map_err(|_|"OpenCode version check timed out.")?.map_err(|_|"OpenCode version read failed.")?;
        if bytes.len()>4096{return Err("OpenCode version output exceeded its limit.".into());}
        let until=Instant::now()+Duration::from_secs(1);
        let status=loop{if let Some(status)=child.try_wait().map_err(|_|"Could not monitor OpenCode version.")?{break status;}if Instant::now()>=until{return Err("OpenCode version process did not exit.".into());}thread::sleep(Duration::from_millis(20));};
        let version=String::from_utf8(bytes).map_err(|_|"OpenCode version output invalid.")?;
        if !status.success()||!matches!(version.trim(),"2.6.7"|"v2.6.7"|"opencode v2.6.7"){return Err("OpenCode service bridge requires exactly version 2.6.7.".into());}
        Ok(())
    })();
    if result.is_err(){let _=child.kill();let _=child.wait();}
    result
}

pub fn supervisor()->Result<(),String>{
    let mut line=read_line(std::io::stdin().lock())?;
    let request:Start=serde_json::from_slice(&line).map_err(|_|"Invalid private Windows service supervisor message.")?;
    line.fill(0);
    let binary=validate(&request)?;
    verify_version(&request,&binary)?;
    let mut local=service_command(&request,&binary)?;
    let mut child=local.spawn().map_err(|_|"Could not launch approved installed OpenCode runtime.")?;
    let pid=child.id();
    let mut ready=serde_json::to_vec(&Ready{pid}).map_err(|_|"Could not report service identity.")?;
    ready.push(b'\n');
    if std::io::stdout().write_all(&ready).and_then(|_|std::io::stdout().flush()).is_err(){
        let _=child.kill();let _=child.wait();
        return Err("Windows service supervisor readiness pipe closed.".into());
    }
    let (tx,rx)=mpsc::sync_channel(1);
    thread::spawn(move||{let mut b=[0u8;1];let _=std::io::stdin().read(&mut b);let _=tx.send(());});
    loop{
        match child.try_wait(){Ok(Some(status))=>return if status.success(){Ok(())}else{Err("Owned OpenCode runtime exited.".into())},Err(_)=>{let _=child.kill();let _=child.wait();return Err("Could not monitor OpenCode runtime.".into());},Ok(None)=>{}}
        if rx.recv_timeout(Duration::from_millis(50)).is_ok(){let _=child.kill();let _=child.wait();return Ok(());}
    }
}

pub struct OwnedService{supervisor:Child,control:Option<ChildStdin>,job:Option<Job>,pid:u32}

impl OwnedService{
    pub fn pid(&self)->u32{self.pid}
    pub fn owns_pid(&self,pid:u32)->bool{self.job.as_ref().is_some_and(|job|job.contains_pid(pid))}
    pub fn alive(&mut self)->bool{matches!(self.supervisor.try_wait(),Ok(None))&&self.owns_pid(self.pid)}
    pub fn stop(&mut self){
        drop(self.control.take());
        let until=Instant::now()+Duration::from_secs(2);
        while Instant::now()<until&&matches!(self.supervisor.try_wait(),Ok(None)){thread::sleep(Duration::from_millis(25));}
        drop(self.job.take());
        let _=self.supervisor.kill();
        let _=self.supervisor.wait();
    }
}

impl Drop for OwnedService{fn drop(&mut self){self.stop();}}

pub fn spawn_owned(binary:&Path,home:&Path,directory:&Path,port:u16,password:&str)->Result<OwnedService,String>{
    windows_platform::ensure_parent_job()?;
    let request=Start{binary:binary.to_owned(),home:home.to_owned(),directory:directory.to_owned(),port,password:password.to_owned()};
    validate(&request)?;
    let job=Job::new().map_err(|_|"Could not create an owned Windows service job.")?;
    let exe=std::env::current_exe().map_err(|_|"Could not locate the verified desktop service supervisor.")?;
    let mut child=Command::new(exe).arg(FLAG).current_dir(directory)
        .creation_flags(CREATE_NO_WINDOW).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
        .spawn().map_err(|_|"Could not start the Windows service supervisor.")?;
    if job.assign(child.as_raw_handle()).is_err()||!job.contains(child.as_raw_handle()){
        let _=child.kill();let _=child.wait();
        return Err("Windows refused the owned OpenCode service job.".into());
    }
    let result=(||->Result<(ChildStdin,Ready),String>{
        let mut input=child.stdin.take().ok_or("Windows service control pipe missing.")?;
        let output=child.stdout.take().ok_or("Windows service readiness pipe missing.")?;
        let mut message=serde_json::to_vec(&request).map_err(|_|"Could not serialize private service identity.")?;
        message.push(b'\n');
        if message.len()>MAX_CONTROL{return Err("Windows service identity is too large.".into());}
        input.write_all(&message).and_then(|_|input.flush()).map_err(|_|"Could not send Windows service identity.")?;
        message.fill(0);
        let (tx,rx)=mpsc::sync_channel(1);
        thread::spawn(move||{let _=tx.send(read_line(output));});
        let line=rx.recv_timeout(Duration::from_secs(12)).map_err(|_|"Windows service supervisor readiness timed out.")??;
        let ready:Ready=serde_json::from_slice(&line).map_err(|_|"Invalid Windows service readiness.")?;
        if ready.pid==0||!job.contains_pid(ready.pid){return Err("Windows service process is outside its owned job.".into());}
        Ok((input,ready))
    })();
    match result{
        Ok((control,ready))=>Ok(OwnedService{supervisor:child,control:Some(control),job:Some(job),pid:ready.pid}),
        Err(e)=>{drop(job);let _=child.kill();let _=child.wait();Err(e)}
    }
}
