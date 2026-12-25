use crate::windows_platform::{self,Job};
use serde::{Deserialize,Serialize};
use sha2::{Digest,Sha256};
use std::{collections::HashSet,io::{BufRead,BufReader,Read,Write},os::windows::{io::AsRawHandle,process::CommandExt},path::{Path,PathBuf},process::{Child,ChildStdin,Command,Stdio},sync::mpsc,thread,time::{Duration,Instant}};

const FLAG:&str="--windows-opencode-service-supervisor";
const MAX_CONTROL:usize=65536;
const CREATE_NO_WINDOW:u32=0x08000000;
pub const PORTABLE_CLI_SHA_WINDOWS:&str="0cdf1fac4df2697fee155a193063796b4c5fa95ab52afa68599c948c88f3482e";

#[derive(Deserialize,Serialize)]
#[serde(deny_unknown_fields)]
struct Start {
    binary:PathBuf,
    home:PathBuf,
    directory:PathBuf,
    port:u16,
    password:String,
    version:String,
    managed:bool,
    env_key:Option<(String,String)>,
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


fn hash_verified_cli(path:&Path)->bool{
 if !windows_platform::trusted_resource(path){return false;}
 let Ok(mut f)=std::fs::File::open(path) else{return false;};
 if f.metadata().map_or(true,|m|!m.is_file()||m.len()!=273401224){return false;}
 let mut digest=Sha256::new();let mut b=[0u8;65536];
 loop{match f.read(&mut b){Ok(0)=>break,Ok(n)=>digest.update(&b[..n]),Err(_)=>return false}}
 format!("{:x}",digest.finalize())==PORTABLE_CLI_SHA_WINDOWS
}
fn approved_environment(pair:&(String,String))->bool{
 let (name,value)=pair;let bytes=name.as_bytes();
 !bytes.is_empty()&&bytes.len()<=128&&(bytes[0].is_ascii_uppercase()||bytes[0]==b'_')&&bytes.iter().all(|b|b.is_ascii_uppercase()||b.is_ascii_digit()||*b==b'_')&&["_API_KEY","_KEY","_TOKEN","_SECRET"].iter().any(|suffix|name.ends_with(suffix))&&!value.is_empty()&&value.len()<=16384&&!value.chars().any(char::is_control)
}
fn validate(request:&Start)->Result<PathBuf,String>{
    if request.port==0||request.password.len()!=64||!request.password.bytes().all(|b|b.is_ascii_hexdigit())||!matches!(request.version.as_str(),"2.6.7"|"2.3.0")||request.env_key.as_ref().is_some_and(|p|!request.managed||!approved_environment(p)){
        return Err("Invalid private OpenCode service identity.".into());
    }
    let binary=if request.managed{
        if request.version!="2.6.7"||request.binary.file_name().and_then(|n|n.to_str())!=Some("opencode.exe")||!windows_platform::private_directory_verified(&request.home)||!hash_verified_cli(&request.binary){return Err("Bundled Windows portable OpenCode runtime is not verified.".into());}
        windows_platform::canonical_local_path(&request.binary).map_err(|_|"Invalid portable executable path.")?
    }else{
        if std::env::var_os("OPENCODE_CONFIG_CONTENT").is_some(){return Err("OpenCode uses inline environment configuration.".into());}
        windows_platform::trusted_opencode_exe(&request.binary,&request.home).ok_or("The installed OpenCode executable changed or is not trusted.")?
    };
    if binary!=request.binary || !windows_platform::private_directory_verified(&request.directory)||windows_platform::canonical_local_path(&request.directory).ok().as_ref()!=Some(&request.directory){return Err("Windows service path or private workspace changed.".into());}
    Ok(binary)
}

fn managed_environment(command:&mut Command,request:&Start,binary:&Path)->Result<(),String>{
    let system=std::env::var_os("SystemRoot").map(PathBuf::from).and_then(|p|windows_platform::canonical_local_path(&p).ok()).ok_or("Windows system directory unavailable.")?;
    let dirs=vec![binary.parent().ok_or("Invalid OpenCode directory.")?.to_owned(),system.join("System32")];
    command.env_clear().env("SystemRoot",&system).env("WINDIR",&system).env("PATH",std::env::join_paths(dirs).map_err(|_|"Invalid managed Windows runtime path.")?)
      .env("HOME",&request.home).env("USERPROFILE",&request.home).env("APPDATA",request.home.join("config")).env("LOCALAPPDATA",request.home.join("data"))
      .env("TEMP",request.home.join("tmp")).env("TMP",request.home.join("tmp")).env("TMPDIR",request.home.join("tmp"))
      .env("XDG_CONFIG_HOME",request.home.join("config")).env("XDG_DATA_HOME",request.home.join("data")).env("XDG_CACHE_HOME",request.home.join("cache")).env("XDG_STATE_HOME",request.home.join("state")).env("XDG_RUNTIME_DIR",request.home.join("runtime"))
      .env("OPENCODE_CONFIG",request.home.join("config/opencode/opencode.json")).env("OPENCODE_DISABLE_MODELS_FETCH","1").env("OPENCODE_DISABLE_EXTERNAL_PLUGINS","1");
    if let Some((name,value))=&request.env_key{command.env(name,value);}
    Ok(())
}
fn service_command(request:&Start,binary:&Path)->Result<Command,String>{
    let mut command=Command::new(binary);
    command.args(["serve","--hostname","127.0.0.1","--port",&request.port.to_string(),"--log-level","none"])
        .current_dir(&request.directory).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW);
    if request.managed{managed_environment(&mut command,request,binary)?;}else{
        for key in ["LD_PRELOAD","LD_LIBRARY_PATH","NODE_OPTIONS","NODE_PATH","BUN_OPTIONS","PYTHONPATH","DYLD_INSERT_LIBRARIES","OPENCODE_SERVER_PASSWORD","OPENCODE_SERVER_USERNAME"]{command.env_remove(key);}
        let mut dirs=vec![binary.parent().ok_or("Invalid OpenCode directory.")?.to_owned()];
        dirs.extend(std::env::var_os("PATH").into_iter().flat_map(|p|std::env::split_paths(&p).collect::<Vec<_>>()));
        let mut seen=HashSet::new();
        dirs=dirs.into_iter().filter_map(|p|windows_platform::canonical_local_path(&p).ok()).filter(|p|windows_platform::trusted_directory(p)&&seen.insert(p.clone())).collect();
        command.env("PATH",std::env::join_paths(dirs).map_err(|_|"Could not set trusted OpenCode path.")?).env("HOME",&request.home).env("USERPROFILE",&request.home);
    }
    command.env("OPENCODE_SERVER_PASSWORD",&request.password).env("OPENCODE_SERVER_USERNAME","opencode").env("OPENCODE_DISABLE_AUTOUPDATE","1").env("OPENCODE_CONFIG_CONTENT","{\"automations\":false,\"snapshots\":false}").env("NO_COLOR","1").env("TERM","dumb");
    Ok(command)
}

fn verify_version(request:&Start,binary:&Path)->Result<(),String>{
    let mut command=Command::new(binary);
    command.arg("--version").current_dir(&request.home).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW);
    if request.managed{managed_environment(&mut command,request,binary)?;}else{for key in ["LD_PRELOAD","LD_LIBRARY_PATH","NODE_OPTIONS","NODE_PATH","BUN_OPTIONS","PYTHONPATH","DYLD_INSERT_LIBRARIES"]{command.env_remove(key);}}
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
        if !status.success()||!(version.trim()==request.version||version.trim()==format!("v{}",request.version)||version.trim()==format!("opencode v{}",request.version)){return Err("OpenCode service bridge version did not match the approved runtime.".into());}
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
    spawn_owned_version(binary,home,directory,port,password,"2.6.7",false,None)
}
pub fn spawn_owned_version(binary:&Path,home:&Path,directory:&Path,port:u16,password:&str,version:&str,managed:bool,env_key:Option<(String,String)>)->Result<OwnedService,String>{
    windows_platform::ensure_parent_job()?;
    let request=Start{binary:binary.to_owned(),home:home.to_owned(),directory:directory.to_owned(),port,password:password.to_owned(),version:version.into(),managed,env_key};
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
        let line=rx.recv_timeout(Duration::from_secs(20)).map_err(|_|"Windows service supervisor readiness timed out.")??;
        let ready:Ready=serde_json::from_slice(&line).map_err(|_|"Invalid Windows service readiness.")?;
        if ready.pid==0||!job.contains_pid(ready.pid){return Err("Windows service process is outside its owned job.".into());}
        Ok((input,ready))
    })();
    match result{
        Ok((control,ready))=>Ok(OwnedService{supervisor:child,control:Some(control),job:Some(job),pid:ready.pid}),
        Err(e)=>{drop(job);let _=child.kill();let _=child.wait();Err(e)}
    }
}

fn safe_portable_diagnostic(code:&str)->bool{
 let parts:Vec<&str>=code.split('.').collect();
 parts.len()==4&&parts[0]=="portable_profile_failed"&&matches!(parts[1],"input"|"owner_path"|"runtime_path"|"runtime_stat"|"projection"|"profile_dirs"|"config_dir"|"config_write"|"init_cli"|"db_stat"|"source_path"|"source_stat"|"target_db_open"|"source_attach"|"schema"|"counts"|"begin"|"select"|"insert"|"commit"|"detach"|"source_recheck")&&matches!(parts[2],"ENAMETOOLONG"|"ENOENT"|"EINVAL"|"EACCES"|"EPERM"|"EEXIST"|"ENOTDIR"|"EBUSY"|"ERR_SQLITE_ERROR"|"SQLITE_BUSY"|"SQLITE_CANTOPEN"|"SQLITE_IOERR"|"SQLITE_READONLY"|"SQLITE_LOCKED"|"UNKNOWN")&&parts[3].len()<=5&&parts[3].parse::<u16>().is_ok()
}
pub fn run_private_profile_helper(node:&Path,helper:&Path,home:&Path,source_home:Option<&Path>,mut input:Vec<u8>)->Result<(),String>{
    let checked=(||->Result<Option<(PathBuf,PathBuf)>,String>{
        if input.len()>1024*1024||!windows_platform::private_directory_verified(home)||!windows_platform::trusted_resource(node)||!windows_platform::trusted_resource(helper)||node.file_name().and_then(|n|n.to_str())!=Some("node.exe")||helper.file_name().and_then(|n|n.to_str())!=Some("portable-profile.mjs"){return Err("Private Windows portable helper paths are not verified.".into());}
        let value:serde_json::Value=serde_json::from_slice(&input).map_err(|_|"Invalid private selected connection.")?;
        if value.get("consent").and_then(|v|v.as_bool())!=Some(true)||value.get("nativeWindows").and_then(|v|v.as_bool())!=Some(true)||value.get("home").and_then(|v|v.as_str()).map(Path::new)!=Some(home){return Err("Private Windows selected connection was not approved.".into());}
        let cli=value.get("cli").and_then(|v|v.as_str()).map(Path::new).ok_or("Portable runtime path missing.")?;
        if !hash_verified_cli(cli){return Err("Bundled Windows portable runtime failed integrity verification.".into());}
        if let Some(db)=value.get("sourceDB"){
            let source=source_home.ok_or("Selected credential source home is unavailable.")?;
            let db=db.as_str().map(Path::new).ok_or("Selected credential path is invalid.")?;
            let db=windows_platform::private_credential_source(db,source).ok_or("Selected Windows credential store permissions are not private.")?;
            Ok(Some((db,source.to_owned())))
        }else{Ok(None)}
    })();
    let source=match checked{Ok(v)=>v,Err(e)=>{input.fill(0);return Err(e);}};
    windows_platform::ensure_parent_job()?;
    let job=Job::new().map_err(|_|"Could not contain private Windows portable helper.")?;
    let system=std::env::var_os("SystemRoot").map(PathBuf::from).and_then(|p|windows_platform::canonical_local_path(&p).ok()).ok_or("Windows system directory unavailable.")?;
    let mut cmd=Command::new(node);cmd.arg(helper).current_dir(home).env_clear().env("SystemRoot",&system).env("WINDIR",&system).env("HOME",home).env("USERPROFILE",home).env("APPDATA",home).env("LOCALAPPDATA",home).env("TEMP",home).env("TMP",home).env("PATH",system.join("System32")).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW);
    let mut child=cmd.spawn().map_err(|_|"Could not open private portable OpenCode profile helper.")?;
    if job.assign(child.as_raw_handle()).is_err()||!job.contains(child.as_raw_handle()){input.fill(0);let _=child.kill();let _=child.wait();return Err("Windows refused the portable profile helper job.".into());}
    let result=(||->Result<(),String>{
        let mut stdin=child.stdin.take().ok_or("Private portable profile control unavailable.")?;
        let written=stdin.write_all(&input).and_then(|_|stdin.flush());drop(stdin);input.fill(0);
        written.map_err(|_|"Could not prepare private selected connection.")?;
        let output=child.stdout.take().ok_or("Private portable profile output unavailable.")?;
        let (tx,rx)=mpsc::sync_channel(1);
        thread::spawn(move||{let mut b=Vec::new();let out=output.take(4097).read_to_end(&mut b).map(|_|b);let _=tx.send(out);});
        let bytes=rx.recv_timeout(Duration::from_secs(25)).map_err(|_|"Private portable profile preparation timed out.")?.map_err(|_|"Private portable profile output unreadable.")?;
        if bytes.len()>4096{return Err("Private portable profile output exceeds its limit.".into());}
        let until=Instant::now()+Duration::from_secs(2);
        let status=loop{if let Some(status)=child.try_wait().map_err(|_|"Could not monitor portable profile helper.")?{break status;}if Instant::now()>=until{return Err("Private portable profile helper did not exit.".into());}thread::sleep(Duration::from_millis(20));};
        let reply=serde_json::from_slice::<serde_json::Value>(&bytes).ok();
        if !status.success()||reply.as_ref().and_then(|r|r.get("type")).and_then(|v|v.as_str())!=Some("prepared"){let code=reply.as_ref().and_then(|r|r.get("code")).and_then(|v|v.as_str()).unwrap_or("");if safe_portable_diagnostic(code){return Err(format!("Portable helper diagnostic: {code}."));}let message=match code{"unsupported_connection_options"=>"Selected OpenCode model requires connection options not verified for portable compatibility.","unsupported_connection_key"|"invalid_connection"=>"Selected OpenCode authentication cannot be safely reused by the portable runtime.","credential_store_unavailable"|"credential_schema_unsupported"|"active_connection_changed"|"credential_store_changed"=>"Selected saved OpenCode key changed or uses an unsupported private store.","model_changed"|"recipient_changed"=>"Exact selected model or declared recipient changed. No task started.","unsafe_private_profile"=>"Portable helper category: unsafe_private_profile.", "native_permissions_unverified"=>"Portable helper category: native_permissions_unverified.", "portable_runtime_unverified"=>"Portable helper category: portable_runtime_unverified.", "portable_initialization_timeout"=>"Portable helper category: portable_initialization_timeout.", "portable_initialization_failed"=>"Portable helper category: portable_initialization_failed.", "private_profile_invalid"=>"Portable helper category: private_profile_invalid.", "private_profile_not_empty"=>"Portable helper category: private_profile_not_empty.", "invalid_request"=>"Portable helper category: invalid_request.", "invalid_recipient"=>"Portable helper category: invalid_recipient.", "invalid_model"=>"Portable helper category: invalid_model.", "consent_required"=>"Portable helper category: consent_required.", "portable_profile_failed"=>"Portable helper category: portable_profile_failed.",_=>"Portable helper category: unclassified."};return Err(message.into());}
        if !windows_platform::private_profile_verified(home){return Err("Windows temporary portable profile permissions changed.".into());}
        if let Some((db,source_home))=&source{if windows_platform::private_credential_source(db,source_home).as_ref()!=Some(db){return Err("Selected Windows credential store permissions changed.".into());}}
        Ok(())
    })();
    input.fill(0);drop(job);let _=child.kill();let _=child.wait();result
}
