use super::*;
use crate::opencode_bridge;
use std::{collections::BTreeMap,net::{Ipv4Addr,SocketAddrV4,TcpListener},process::{Child,Command,Stdio},sync::{Arc,mpsc,atomic::AtomicBool},thread::{self,JoinHandle}};
const VERSION:&str="2.6.7";
const LEGACY:&str="2.3.0";
const MAX_JSON:usize=32*1024*1024;
#[derive(Clone,Debug,Deserialize,Serialize,PartialEq,Eq)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub struct ServiceProfile {pub reference:String,pub original_provider:String,pub original_model:String,pub id:String,pub name:String,pub model:String,pub model_name:Option<String>,pub package:String,pub base_url:Option<String>,pub available:bool,pub listed_live:bool,pub service_available:bool,pub vision:bool,pub auth:String,pub capabilities:opencode_bridge::Modality,pub max_output_tokens:u32}
#[derive(Serialize)]
#[serde(rename_all="camelCase")]
pub struct ServiceStatus{available:bool,ready:bool,version:Option<&'static str>,reason:&'static str,portable_available:bool}
#[derive(Serialize)]
#[serde(rename_all="camelCase")]
pub struct ServiceCatalog{version:&'static str,portable_required:bool,profiles:Vec<ServiceProfile>}
#[derive(Clone,Serialize)]
#[serde(rename_all="camelCase")]
pub struct ServiceSelectionView{pub reference:String,pub model_id:String,pub provider_id:String,pub package:String,pub recipient:String,pub version:&'static str,pub selection_id:String,pub managed_portable:bool}
#[derive(Default)]
struct Cache{preparing:bool,service:Option<Arc<ServiceInstance>>,profiles:BTreeMap<String,ServiceProfile>,selected:Option<Selected>}
static SERVICE:OnceLock<Mutex<Cache>>=OnceLock::new();
fn state()->&'static Mutex<Cache>{SERVICE.get_or_init(||Mutex::new(Cache::default()))}
struct PrepareGuard;
impl Drop for PrepareGuard{fn drop(&mut self){if let Ok(mut s)=state().lock(){s.preparing=false;}}}
pub struct PrivateRoot(PathBuf);
impl Drop for PrivateRoot{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
fn random_id()->Result<String,String>{use rand::RngCore;let mut b=[0u8;32];rand::rngs::OsRng.try_fill_bytes(&mut b).map_err(|_|"Could not create private OpenCode identity.")?;Ok(b.iter().map(|b|format!("{b:02x}")).collect())}
#[cfg(target_os="linux")]
fn private_root()->Result<PrivateRoot,String>{use std::os::unix::fs::{DirBuilderExt,MetadataExt};let parent=Path::new("/tmp");let m=fs::symlink_metadata(parent).map_err(|_|"Cannot inspect private OpenCode workspace parent.")?;if !m.is_dir()||![0,unsafe{libc::geteuid()}].contains(&m.uid())||(m.mode()&0o022!=0&&m.mode()&0o1000==0){return Err("OpenCode workspace parent is unsafe.".into());}let path=parent.join(format!("freefall-opencode-service-{}",random_id()?));fs::DirBuilder::new().mode(0o700).create(&path).map_err(|_|"Cannot create private OpenCode workspace.")?;Ok(PrivateRoot(path))}
#[cfg(windows)]
fn private_root()->Result<PrivateRoot,String>{crate::windows_platform::private_workspace("freefall-opencode-service-").map(PrivateRoot).map_err(crate::windows_platform::private_workspace_error)}
#[cfg(not(any(target_os="linux",windows)))]
fn private_root()->Result<PrivateRoot,String>{Err("OpenCode service bridge is not verified on this platform.".into())}
#[cfg(target_os="linux")]
fn child_dir(root:&Path)->Result<PrivateRoot,String>{use std::os::unix::fs::DirBuilderExt;let dir=root.join(format!("task-{}",random_id()?));fs::DirBuilder::new().mode(0o700).create(&dir).map_err(|_|"Could not create a dedicated empty OpenCode task location.")?;Ok(PrivateRoot(dir))}
#[cfg(windows)]
fn child_dir(root:&Path)->Result<PrivateRoot,String>{if !crate::windows_platform::private_directory_verified(root){return Err("OpenCode service workspace changed.".into());}crate::windows_platform::create_private_dir(&root.join(format!("task-{}",random_id()?))).map(PrivateRoot).map_err(|_|"Could not create a dedicated Windows OpenCode task location.".into())}
#[cfg(not(any(target_os="linux",windows)))]
fn child_dir(_: &Path)->Result<PrivateRoot,String>{Err("OpenCode task locations unavailable.".into())}
struct ServiceSupervisor{stop:Option<mpsc::Sender<()>>,thread:Option<JoinHandle<()>>,alive:Arc<AtomicBool>}
impl ServiceSupervisor{fn alive(&self)->bool{self.alive.load(Ordering::Acquire)}fn stop(&mut self){self.alive.store(false,Ordering::Release);if let Some(tx)=self.stop.take(){let _=tx.send(());}if let Some(thread)=self.thread.take(){let _=thread.join();}}}
impl Drop for ServiceSupervisor{fn drop(&mut self){self.stop();}}
fn supervise_child<T:Send+'static>(spawn:impl FnOnce()->Result<(Child,T),String>+Send+'static)->Result<(T,ServiceSupervisor),String>{
 let (ready_tx,ready_rx)=mpsc::sync_channel(1);let (stop_tx,stop_rx)=mpsc::channel();let alive=Arc::new(AtomicBool::new(false));let running=alive.clone();
 let thread=thread::Builder::new().name("freefall-opencode-owned-service".into()).spawn(move||{
  match spawn(){Ok((mut child,metadata))=>{running.store(true,Ordering::Release);if ready_tx.send(Ok(metadata)).is_err(){terminate_service(&mut child);}else{loop{match stop_rx.recv_timeout(Duration::from_millis(100)){Ok(())|Err(mpsc::RecvTimeoutError::Disconnected)=>{terminate_service(&mut child);break;},Err(mpsc::RecvTimeoutError::Timeout)=>{match child.try_wait(){Ok(None)=>{},Ok(Some(_))=>break,Err(_)=>{terminate_service(&mut child);break;}}}}}}running.store(false,Ordering::Release);},Err(e)=>{let _=ready_tx.send(Err(e));}}
 }).map_err(|_|"Could not create persistent OpenCode service supervisor.")?;
 let supervisor=ServiceSupervisor{stop:Some(stop_tx),thread:Some(thread),alive};let metadata=ready_rx.recv().map_err(|_|"OpenCode service supervisor did not report startup.")??;Ok((metadata,supervisor))
}
struct ServiceLaunch{url:String,auth:String,pid:u32,root:PrivateRoot,client:reqwest::Client,version:&'static str,source_db:Option<PathBuf>}
pub struct ServiceInstance{#[cfg(not(windows))] supervisor:Mutex<ServiceSupervisor>,#[cfg(windows)] child:Mutex<crate::windows_service_process::OwnedService>,url:String,auth:String,pid:u32,root:PrivateRoot,client:reqwest::Client,version:&'static str,source_db:Option<PathBuf>,managed_home:Option<PrivateRoot>}
impl ServiceInstance{
 #[cfg(not(windows))]
 pub fn alive(&self)->bool{self.supervisor.lock().is_ok_and(|s|s.alive())}
 #[cfg(not(windows))]
 pub fn stop(&self){if let Ok(mut supervisor)=self.supervisor.lock(){supervisor.stop();}}
 #[cfg(windows)]
 pub fn alive(&self)->bool{self.child.lock().is_ok_and(|mut c|c.alive())}
 #[cfg(windows)]
 pub fn stop(&self){if let Ok(mut child)=self.child.lock(){child.stop();}}
 async fn get(&self,route:&str,directory:Option<&Path>,limit:usize)->Result<Value,String>{if !self.alive(){return Err("Owned OpenCode service stopped. Enable the runtime again.".into());}let endpoint=location_url(&self.url,route,directory)?;let req=self.client.get(endpoint).header(reqwest::header::AUTHORIZATION,self.auth.as_str());let mut r=req.send().await.map_err(|_|"OpenCode service did not answer the verified local request.")?;if matches!(r.status().as_u16(),404|503){return Err("OpenCode service metadata is not ready.".into());}if !r.status().is_success()||r.content_length().is_some_and(|n|n>limit as u64){return Err("OpenCode service metadata unavailable or exceeds its limit.".into());}let mut bytes=Vec::new();while let Some(chunk)=r.chunk().await.map_err(|_|"Could not read OpenCode service metadata.")?{if bytes.len()+chunk.len()>limit{return Err("OpenCode service metadata exceeds its limit.".into());}bytes.extend_from_slice(&chunk);}serde_json::from_slice(&bytes).map_err(|_|"OpenCode service returned invalid metadata.".into())}
 async fn attest(&self)->Result<(),String>{if !attest_version(&self.get("/api/info",None,64*1024).await?,&self.url,self.pid,self.version){return Err("OpenCode service identity or version changed; no task started.".into());}Ok(())}
 async fn model_list(&self,d:&Path)->Result<BTreeMap<String,ServiceProfile>,String>{self.attest().await?;let mut result=project_models(&self.get("/api/model",Some(d),MAX_JSON).await?,d)?;if self.version==LEGACY{for p in result.values_mut(){p.service_available=portable_package(&p.package);}}Ok(result)}
 async fn recipient(&self,p:&ServiceProfile,d:&Path)->Result<String,String>{project_recipient(&self.get(&format!("/api/provider/{}",p.original_provider),Some(d),1024*1024).await?,p,d)}
}
impl Drop for ServiceInstance{fn drop(&mut self){self.stop();}}
#[cfg(target_os="linux")]
fn terminate_service(child:&mut Child){if matches!(child.try_wait(),Ok(None)){let pid=child.id() as i32;if pid>1&&unsafe{libc::getpgid(pid)}==pid{unsafe{libc::kill(-pid,libc::SIGTERM);}}let until=Instant::now()+Duration::from_millis(450);while Instant::now()<until{if !matches!(child.try_wait(),Ok(None)){return;}std::thread::sleep(Duration::from_millis(15));}if pid>1&&unsafe{libc::getpgid(pid)}==pid{unsafe{libc::kill(-pid,libc::SIGKILL);}}let _=child.kill();}let _=child.wait();}
#[cfg(not(target_os="linux"))]
fn terminate_service(child:&mut Child){let _=child.kill();let _=child.wait();}
fn attest_info(info:&Value,url:&str,pid:u32)->bool{attest_version(info,url,pid,VERSION)}
fn attest_version(info:&Value,url:&str,pid:u32,version:&str)->bool{info.get("version").and_then(Value::as_str)==Some(version)&&info.get("pid").and_then(Value::as_u64)==Some(pid.into())&&info.get("hostname").and_then(Value::as_str).is_some_and(|s|!s.is_empty()&&s.len()<=255&&!s.chars().any(char::is_control))&&info.get("urls").and_then(Value::as_array).is_some_and(|urls|!urls.is_empty()&&urls.iter().all(|v|v.as_str().is_some_and(|s|s.trim_end_matches('/')==url)))}
fn location_url(base:&str,route:&str,directory:Option<&Path>)->Result<Url,String>{let mut endpoint=Url::parse(&format!("{base}{route}")).map_err(|_|"OpenCode local request URL invalid.")?;if let Some(d)=directory{endpoint.query_pairs_mut().append_pair("location[directory]",d.to_str().ok_or("OpenCode task location invalid.")?);}Ok(endpoint)}
#[cfg(not(windows))]
fn exact_location(data:&Value,d:&Path)->bool{data.pointer("/location/directory").and_then(Value::as_str)==d.to_str()}
#[cfg(windows)]
fn exact_location(data:&Value,d:&Path)->bool{
 let Some(actual)=data.pointer("/location/directory").and_then(Value::as_str).map(Path::new) else{return false;};
 crate::windows_platform::private_directory_verified(d)&&crate::windows_platform::private_directory_verified(actual)&&
 matches!((crate::windows_platform::canonical_local_path(actual),crate::windows_platform::canonical_local_path(d)),(Ok(a),Ok(b)) if a==b)
}
fn native_id(s:&str)->bool{metadata_id(s)&&s.len()<=120&&!s.contains(['/',':','~'])}
fn model_id(s:&str)->bool{metadata_id(s)&&s.len()<=200&&!s.contains(['#','~'])}
fn package_id(s:&str)->bool{metadata_id(s)&&s.len()<=200&&!s.contains("://")}
fn modality(v:Option<&Value>)->Option<Vec<String>>{let a=v?.as_array()?;if a.is_empty()||a.len()>16{return None;}let values:Vec<String>=a.iter().map(|x|x.as_str().filter(|s|!s.is_empty()&&s.len()<=40&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b"-+./".contains(&b))).map(str::to_owned)).collect::<Option<_>>()?;if values.iter().collect::<HashSet<_>>().len()!=values.len(){return None;}Some(values)}
fn projected_endpoint(v:Option<&Value>)->Result<Option<String>,String>{let Some(v)=v else{return Ok(None)};if v.is_null(){return Ok(None);}let raw=v.as_str().ok_or("OpenCode declared endpoint metadata invalid.")?;if raw.contains(['%','{','}'])||looks_like_secret(raw){return Err("OpenCode declared endpoint is not a resolved safe URL.".into());}let url=checked_url(raw).map_err(|_|"OpenCode declared endpoint is not HTTPS or local HTTP.")?;if !safe_opencode_path(url.path())||url.as_str().trim_end_matches('/')!=raw.trim_end_matches('/'){return Err("OpenCode declared endpoint is not canonical or contains private path data.".into());}Ok(Some(url.as_str().trim_end_matches('/').into()))}
fn profile_from_model(v:&Value)->Option<ServiceProfile>{if v.get("enabled").and_then(Value::as_bool)!=Some(true)||!matches!(v.get("status").and_then(Value::as_str),Some("active"|"alpha"|"beta"))||v.get("type").is_some_and(|t|t.as_str()!=Some("chat")){return None;}let provider=v.get("providerID")?.as_str().filter(|s|native_id(s))?;let alias=v.get("id")?.as_str().filter(|s|model_id(s))?;let model=v.get("modelID")?.as_str().filter(|s|model_id(s))?;let package=v.get("package")?.as_str().filter(|s|package_id(s))?;let input=modality(v.pointer("/capabilities/input"))?;let output=modality(v.pointer("/capabilities/output"))?;let has=|list:&Vec<String>,kind:&str|list.iter().any(|s|s==kind||s.starts_with(&format!("{kind}/")));if !has(&input,"text")||!has(&input,"image")||!has(&output,"text"){return None;}let max_output_tokens=u32::try_from(v.pointer("/limit/output")?.as_u64()?).ok().filter(|x|(1..=1_000_000).contains(x))?;let base_url=projected_endpoint(v.pointer("/settings/baseURL")).ok()?;Some(ServiceProfile{reference:format!("{provider}/{alias}"),original_provider:provider.into(),original_model:alias.into(),id:provider.into(),name:provider.into(),model:model.into(),model_name:metadata_name(v.get("name")),package:package.into(),base_url,available:false,listed_live:true,service_available:true,vision:true,auth:"opencode-service".into(),capabilities:opencode_bridge::Modality{input,output},max_output_tokens})}
fn project_models(data:&Value,d:&Path)->Result<BTreeMap<String,ServiceProfile>,String>{if !exact_location(data,d){return Err("OpenCode model inventory location changed.".into());}let values=data.get("data").and_then(Value::as_array).ok_or("OpenCode service model inventory invalid.")?;if values.len()>30_000{return Err("OpenCode service model inventory exceeds its limit.".into());}let mut result=BTreeMap::new();let mut seen=HashSet::new();let mut ambiguous=HashSet::new();for model in values{let Some(provider)=model.get("providerID").and_then(Value::as_str).filter(|s|native_id(s))else{continue;};let Some(alias)=model.get("id").and_then(Value::as_str).filter(|s|model_id(s))else{continue;};let key=format!("{provider}/{alias}");if !seen.insert(key.clone()){ambiguous.insert(key.clone());}if let Some(p)=profile_from_model(model){result.insert(key,p);}}result.retain(|key,_|!ambiguous.contains(key));Ok(result)}
fn project_recipient(data:&Value,p:&ServiceProfile,d:&Path)->Result<String,String>{if !exact_location(data,d){return Err("OpenCode selected provider location changed.".into());}let provider=data.get("data").ok_or("OpenCode provider metadata unavailable.")?;if provider.get("id").and_then(Value::as_str)!=Some(p.original_provider.as_str())||!matches!(provider.get("activation").and_then(Value::as_str),Some("enabled"|"auto")){return Err("OpenCode selected provider changed or is disabled.".into());}let base=projected_endpoint(provider.pointer("/settings/baseURL"))?;if base.is_some()&&p.base_url.is_some()&&base!=p.base_url{return Err("OpenCode model and provider declared recipient disagree. No task started.".into());}p.base_url.clone().or(base).ok_or("OpenCode has not disclosed a resolved recipient for this exact model. No task started.".into())}
#[cfg(target_os="linux")]
fn find_opencode(home:&Path)->Option<PathBuf>{let mut dirs=vec![home.join(".opencode/bin"),home.join(".local/bin"),home.join(".nix-profile/bin")];dirs.extend(codex_dirs(home));dirs.into_iter().map(|d|d.join("opencode")).find(|p|trusted_codex(p)).and_then(|p|p.canonicalize().ok())}
#[cfg(windows)]
fn find_opencode(home:&Path)->Option<PathBuf>{crate::windows_platform::find_opencode(home)}
#[cfg(not(any(target_os="linux",windows)))]
fn find_opencode(_: &Path)->Option<PathBuf>{None}
fn portable_package(p:&str)->bool{matches!(p,"@opencode/ai/providers/deepseek"|"@opencode/ai/providers/openai-compatible"|"@opencode/ai/providers/openai/chat"|"@opencode/ai/providers/groq"|"@opencode/ai/providers/cerebras"|"@opencode/ai/providers/togetherai"|"@opencode/ai/providers/fireworks"|"@opencode/ai/providers/moonshot"|"@opencode/ai/providers/moonshot/chat"|"@opencode/ai/providers/baseten"|"@opencode/ai/providers/openrouter"|"@opencode/ai/providers/deepinfra"|"@opencode/ai/providers/digitalocean")}
#[cfg(target_os="linux")]
fn spawn_owned(binary:&Path,home:&Path,managed:bool,env_key:Option<(String,String)>)->Result<(Child,ServiceLaunch),String>{
 if !trusted_codex(binary){return Err("The trusted OpenCode executable changed.".into());}
 let version=if managed{VERSION}else{
  if env::var_os("OPENCODE_CONFIG_CONTENT").is_some(){return Err("OpenCode uses inline environment configuration. Freefall cannot safely suppress unrelated automations without replacing it.".into());}
  let raw=opencode_inventory::read_cli(binary,home,&["--version"],Duration::from_secs(5),4096)?;
  match raw.trim(){"2.6.7"|"v2.6.7"|"opencode v2.6.7"=>VERSION,"2.3.0"|"v2.3.0"|"opencode v2.3.0" if opencode_bridge::portable_packaging_declared()=>LEGACY,_=>return Err("OpenCode requires verified 2.6.7 or the explicitly approved portable 2.3.0 compatibility path. No automatic update was attempted.".into())}
 };
 let source_db=if managed{None}else{let d=env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(||home.join(".local/share"));d.is_absolute().then(||d.join("opencode/opencode.db"))};
 let root=private_root()?;let socket=TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST,0)).map_err(|_|"Could not reserve private OpenCode service port.")?;let port=socket.local_addr().map_err(|_|"Could not determine private service port.")?.port();drop(socket);let url=format!("http://127.0.0.1:{port}");let password=random_id()?;
 let client=reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).connect_timeout(Duration::from_millis(350)).timeout(Duration::from_secs(8)).build().map_err(|_|"Could not initialize private OpenCode service connection.")?;
 let auth=client.get(&url).basic_auth("opencode",Some(&password)).build().map_err(|_|"Could not create private OpenCode authentication.")?.headers().get(reqwest::header::AUTHORIZATION).and_then(|v|v.to_str().ok()).map(str::to_owned).ok_or("Could not create private OpenCode authentication.")?;
 let mut cmd=Command::new(binary);cmd.args(["serve","--hostname","127.0.0.1","--port",&port.to_string(),"--log-level","none"]).current_dir(&root.0).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
 if managed{
  cmd.env_clear().env("PATH","/usr/bin:/bin").env("XDG_CONFIG_HOME",home.join("config")).env("XDG_DATA_HOME",home.join("data")).env("XDG_CACHE_HOME",home.join("cache")).env("XDG_STATE_HOME",home.join("state")).env("XDG_RUNTIME_DIR",home.join("runtime")).env("TMPDIR",home.join("tmp")).env("OPENCODE_CONFIG",home.join("config/opencode/opencode.json")).env("OPENCODE_DISABLE_MODELS_FETCH","1").env("OPENCODE_DISABLE_EXTERNAL_PLUGINS","1");
  if let Some((name,value))=env_key{cmd.env(name,value);}
 }else{
  for key in ["LD_PRELOAD","LD_LIBRARY_PATH","NODE_OPTIONS","NODE_PATH","BUN_OPTIONS","PYTHONPATH","DYLD_INSERT_LIBRARIES","OPENCODE_SERVER_PASSWORD"]{cmd.env_remove(key);}
  let mut dirs=vec![binary.parent().ok_or("Installed OpenCode executable has no directory.")?.to_owned()];dirs.extend(codex_dirs(home));let mut seen=HashSet::new();dirs.retain(|p|p.is_dir()&&safe_owned(p)&&seen.insert(p.clone()));cmd.env("PATH",env::join_paths(dirs).map_err(|_|"Could not set trusted OpenCode runtime path.")?);
 }
 cmd.env("HOME",home).env("OPENCODE_SERVER_PASSWORD",password).env("OPENCODE_DISABLE_AUTOUPDATE","1").env("OPENCODE_CONFIG_CONTENT","{\"automations\":false,\"snapshots\":false}").env("NO_COLOR","1").env("TERM","dumb");
 configure_owned_process(&mut cmd);let child=cmd.spawn().map_err(|_|"Could not start approved OpenCode runtime.")?;let pid=child.id();Ok((child,ServiceLaunch{url,auth,pid,root,client,version,source_db}))
}
#[cfg(target_os="linux")]
fn configure_owned_process(cmd:&mut Command){use std::os::unix::process::CommandExt;cmd.process_group(0);let owner=unsafe{libc::getpid()};unsafe{cmd.pre_exec(move||{if libc::prctl(libc::PR_SET_PDEATHSIG,libc::SIGKILL)!=0{return Err(std::io::Error::last_os_error());}if libc::getppid()!=owner{return Err(std::io::Error::other("Desktop exited"));}Ok(())});}}
#[cfg(not(any(target_os="linux",windows)))]
fn spawn_owned(_: &Path,_: &Path,_:bool,_:Option<(String,String)>)->Result<(Child,ServiceLaunch),String>{Err("OpenCode service bridge not verified on this platform.".into())}
#[cfg(not(windows))]
fn start_owned(binary:&Path,home:&Path)->Result<Arc<ServiceInstance>,String>{let binary=binary.to_owned();let home=home.to_owned();let (launch,supervisor)=supervise_child(move||spawn_owned(&binary,&home,false,None))?;Ok(Arc::new(ServiceInstance{supervisor:Mutex::new(supervisor),url:launch.url,auth:launch.auth,pid:launch.pid,root:launch.root,client:launch.client,version:launch.version,source_db:launch.source_db,managed_home:None}))}
#[cfg(not(windows))]
fn start_managed(binary:PathBuf,profile:PrivateRoot,env_key:Option<(String,String)>)->Result<Arc<ServiceInstance>,String>{let home=profile.0.clone();let (launch,supervisor)=supervise_child(move||spawn_owned(&binary,&home,true,env_key))?;Ok(Arc::new(ServiceInstance{supervisor:Mutex::new(supervisor),url:launch.url,auth:launch.auth,pid:launch.pid,root:launch.root,client:launch.client,version:launch.version,source_db:None,managed_home:Some(profile)}))}

#[cfg(windows)]
fn start_windows(binary:PathBuf,home:PathBuf,managed_home:Option<PrivateRoot>,env_key:Option<(String,String)>)->Result<Arc<ServiceInstance>,String>{
 let managed=managed_home.is_some();
 let version=if managed{VERSION}else{
  if env::var_os("OPENCODE_CONFIG_CONTENT").is_some(){return Err("OpenCode uses inline environment configuration. Freefall cannot safely suppress unrelated automations without replacing it.".into());}
  let raw=crate::windows_platform::read_opencode_version(&binary,&home)?;
  match raw.trim(){"2.6.7"|"v2.6.7"|"opencode v2.6.7"=>VERSION,"2.3.0"|"v2.3.0"|"opencode v2.3.0" if opencode_bridge::portable_packaging_declared()=>LEGACY,_=>return Err("OpenCode requires verified 2.6.7 or the explicitly approved portable 2.3.0 compatibility path. No automatic update was attempted.".into())}
 };
 let source_db=if managed||env::var_os("OPENCODE_DB").is_some(){None}else{let d=env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(||home.join(".local/share"));d.is_absolute().then(||d.join("opencode/opencode.db"))};
 let root=private_root()?;let socket=TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST,0)).map_err(|_|"Could not reserve private OpenCode service port.")?;let port=socket.local_addr().map_err(|_|"Could not determine private service port.")?.port();drop(socket);let url=format!("http://127.0.0.1:{port}");let password=random_id()?;
 let client=reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).connect_timeout(Duration::from_millis(350)).timeout(Duration::from_secs(8)).build().map_err(|_|"Could not initialize private OpenCode service connection.")?;
 let auth=client.get(&url).basic_auth("opencode",Some(&password)).build().map_err(|_|"Could not create private OpenCode authentication.")?.headers().get(reqwest::header::AUTHORIZATION).and_then(|v|v.to_str().ok()).map(str::to_owned).ok_or("Could not create private OpenCode authentication.")?;
 let child=crate::windows_service_process::spawn_owned_version(&binary,&home,&root.0,port,&password,version,managed,env_key)?;let pid=child.pid();
 Ok(Arc::new(ServiceInstance{child:Mutex::new(child),url,auth,pid,root,client,version,source_db,managed_home}))
}
#[cfg(windows)]
fn start_owned(binary:&Path,home:&Path)->Result<Arc<ServiceInstance>,String>{let binary=crate::windows_platform::trusted_opencode_exe(binary,home).ok_or("The installed OpenCode executable changed.")?;let home=crate::windows_platform::canonical_local_path(home).map_err(|_|"Cannot locate trusted Windows home.")?;start_windows(binary,home,None,None)}
#[cfg(windows)]
fn start_managed(binary:PathBuf,profile:PrivateRoot,env_key:Option<(String,String)>)->Result<Arc<ServiceInstance>,String>{let home=profile.0.clone();start_windows(binary,home,Some(profile),env_key)}
async fn prepare_instance(instance:&Arc<ServiceInstance>)->Result<BTreeMap<String,ServiceProfile>,String>{let until=Instant::now()+Duration::from_secs(25);let mut last=None;let mut stable=0;loop{if !instance.alive(){return Err("Installed OpenCode service exited. Check its own setup.".into());}if let Ok(profiles)=instance.model_list(&instance.root.0).await{if !profiles.is_empty(){if last.as_ref()==Some(&profiles){stable+=1;}else{stable=0;}if stable>=2{return Ok(profiles);}last=Some(profiles);}}if Instant::now()>=until{return Err("OpenCode did not report compatible image-capable models before the timeout.".into());}tauri::async_runtime::spawn_blocking(||std::thread::sleep(Duration::from_millis(250))).await.map_err(|_|"OpenCode startup interrupted.")?;}}
fn resource_root(app:&AppHandle)->Result<PathBuf,String>{app.path().resolve("resources/opencode-companion",tauri::path::BaseDirectory::Resource).map_err(|_|"Could not locate verified OpenCode service companion.".into())}
#[tauri::command]
pub fn opencode_service_status(app:AppHandle)->ServiceStatus{let portable_available=opencode_bridge::portable_packaging_declared();if !opencode_bridge::service_packaging_declared(){return ServiceStatus{available:false,ready:false,version:None,reason:if cfg!(all(target_arch="x86_64",any(target_os="linux",windows))){"The bundled OpenCode runtime is not packaged in this build."}else{"The OpenCode service is not supported on this platform in this build."},portable_available};}if let Ok(cache)=state().lock(){if let Some(s)=cache.service.as_ref().filter(|s|s.alive()){return ServiceStatus{available:true,ready:true,version:Some(s.version),reason:if s.version==LEGACY{"Approved legacy OpenCode is available for model inventory only."}else{"Approved OpenCode service is running locally."},portable_available};}}let available=app.path().home_dir().ok().and_then(|home|find_opencode(&home)).is_some();ServiceStatus{available,ready:false,version:None,reason:if available{"Enable the installed OpenCode runtime to verify its version and model inventory."}else{"No trusted installed OpenCode executable was found."},portable_available}}
#[tauri::command]
pub async fn prepare_opencode_service(app:AppHandle,approved:bool)->Result<ServiceCatalog,String>{if !approved{return Err("OpenCode runtime use was not approved.".into());}if crate::runner::is_running(&app.state::<crate::runner::RunnerState>()){return Err("Stop the current Freefall task before enabling another runtime.".into());}let root=resource_root(&app)?;opencode_bridge::verify_service_packaged(&root)?;let _guard={let mut cache=state().lock().map_err(|_|"OpenCode service state busy.")?;if cache.preparing{return Err("OpenCode runtime verification already in progress.".into());}cache.preparing=true;PrepareGuard};let existing={state().lock().map_err(|_|"OpenCode service state busy.")?.service.clone().filter(|s|s.alive())};let instance=if let Some(service)=existing{service}else{let home=app.path().home_dir().map_err(|_|"Could not locate home directory.")?;let binary=find_opencode(&home).ok_or("No trusted installed OpenCode executable found.")?;tauri::async_runtime::spawn_blocking(move||start_owned(&binary,&home)).await.map_err(|_|"OpenCode startup interrupted.")??};let profiles=prepare_instance(&instance).await?;let mut cache=state().lock().map_err(|_|"OpenCode service state busy.")?;let version=instance.version;cache.service=Some(instance);cache.selected=None;cache.profiles=profiles.clone();Ok(ServiceCatalog{version,portable_required:version==LEGACY,profiles:profiles.into_values().collect()})}
#[derive(Clone)]
struct Selected{instance:Arc<ServiceInstance>,profile:ServiceProfile,recipient:String,id:String}
impl Selected{fn view(&self)->ServiceSelectionView{ServiceSelectionView{reference:self.profile.reference.clone(),model_id:self.profile.model.clone(),provider_id:self.profile.original_provider.clone(),package:self.profile.package.clone(),recipient:self.recipient.clone(),version:VERSION,selection_id:self.id.clone(),managed_portable:self.instance.managed_home.is_some()}}}
#[cfg(target_os="linux")]
fn run_portable_helper(node:&Path,helper:&Path,home:&Path,mut input:Vec<u8>)->Result<(),String>{let mut cmd=Command::new(node);cmd.arg(helper).current_dir(home).env_clear().env("HOME",home).env("PATH","/usr/bin:/bin").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());configure_owned_process(&mut cmd);let mut child=cmd.spawn().map_err(|_|"Could not open private portable OpenCode profile helper.")?;let Some(mut stdin)=child.stdin.take()else{terminate_service(&mut child);return Err("Private portable profile control unavailable.".into())};let written=stdin.write_all(&input).and_then(|_|stdin.flush());input.fill(0);drop(stdin);if written.is_err(){terminate_service(&mut child);return Err("Could not prepare private selected connection.".into());}let limit=Instant::now()+Duration::from_secs(25);let status=loop{match child.try_wait(){Ok(Some(status))=>break status,Ok(None)=>{},Err(_)=>{terminate_service(&mut child);return Err("Could not monitor portable profile helper.".into());}}if Instant::now()>=limit{terminate_service(&mut child);return Err("Private portable profile preparation timed out.".into());}std::thread::sleep(Duration::from_millis(40));};let mut bytes=Vec::new();if let Some(stdout)=child.stdout.take(){let _=stdout.take(4096).read_to_end(&mut bytes);}let reply=serde_json::from_slice::<Value>(&bytes).ok();if !status.success()||reply.as_ref().and_then(|r|r.get("type")).and_then(Value::as_str)!=Some("prepared"){let code=reply.as_ref().and_then(|r|r.get("code")).and_then(Value::as_str).unwrap_or("");let message=match code{"unsupported_connection_options"=>"Selected OpenCode model requires connection options not verified for portable compatibility.","unsupported_connection_key"|"invalid_connection"=>"Selected OpenCode authentication cannot be safely reused by the portable runtime.","credential_store_unavailable"|"credential_schema_unsupported"|"active_connection_changed"|"credential_store_changed"=>"Selected saved OpenCode key changed or uses an unsupported private store.","model_changed"|"recipient_changed"=>"Exact selected model or declared recipient changed. No task started.",_=>"Could not prepare the isolated compatible OpenCode runtime."};return Err(message.into());}Ok(())}
#[cfg(not(any(target_os="linux",windows)))]
fn run_portable_helper(_: &Path,_:&Path,_:&Path,_:Vec<u8>)->Result<(),String>{Err("Portable OpenCode compatibility is not verified for this platform.".into())}
async fn stage_legacy(app:&AppHandle,instance:&Arc<ServiceInstance>,profile:&ServiceProfile,recipient:&str)->Result<(Arc<ServiceInstance>,ServiceProfile),String>{
 if instance.version!=LEGACY||!profile.service_available||!portable_package(&profile.package){return Err("Selected legacy OpenCode model protocol is not verified for private compatibility.".into());}
 let root=resource_root(app)?;let (node,cli,helper)=opencode_bridge::portable_bundle_paths(&root)?;let directory=&instance.root.0;
 let models=instance.get("/api/model",Some(directory),MAX_JSON).await?;if !exact_location(&models,directory){return Err("OpenCode model location changed.".into());}
 let model=models.get("data").and_then(Value::as_array).and_then(|a|a.iter().find(|m|m.get("providerID").and_then(Value::as_str)==Some(profile.original_provider.as_str())&&m.get("id").and_then(Value::as_str)==Some(profile.original_model.as_str()))).cloned().ok_or("Selected OpenCode model disappeared.")?;
 if profile_from_model(&model).as_ref()!=Some(profile){return Err("Exact selected OpenCode model changed.".into());}
 let provider_response=instance.get(&format!("/api/provider/{}",profile.original_provider),Some(directory),1024*1024).await?;
 if project_recipient(&provider_response,profile,directory)?!=recipient{return Err("Exact selected OpenCode recipient changed.".into());}
 let provider=provider_response.get("data").cloned().ok_or("Selected provider metadata missing.")?;
 let integration_id=provider.get("integrationID").and_then(Value::as_str).unwrap_or(&profile.original_provider).to_owned();if !native_id(&integration_id){return Err("Selected OpenCode connection identity invalid.".into());}
 let integration=instance.get(&format!("/api/integration/{integration_id}"),Some(directory),1024*1024).await?;if !exact_location(&integration,directory)||integration.pointer("/data/id").and_then(Value::as_str)!=Some(integration_id.as_str()){return Err("Selected OpenCode connection changed.".into());}
 let first=integration.pointer("/data/connections").and_then(Value::as_array).ok_or("Selected OpenCode connection metadata unavailable.")?.first();
 let private=private_root()?;let mut input=serde_json::json!({"consent":true,"home":private.0,"cli":cli,"provider":provider,"model":model,"expected":{"providerID":profile.original_provider,"modelAlias":profile.original_model,"modelID":profile.model,"package":profile.package,"recipient":recipient,"maxOutputTokens":profile.max_output_tokens}});
 #[cfg(windows)] {input["nativeWindows"]=serde_json::json!(true);}
 let mut env_key=None;
 if let Some(id)=opencode_bridge::integration_credential_id(&integration,&integration_id){let db=instance.source_db.as_ref().ok_or("Selected saved OpenCode credential store is unavailable.")?;#[cfg(windows)] let db={let home=app.path().home_dir().map_err(|_|"Could not locate selected Windows credential home.")?;crate::windows_platform::private_credential_source(db,&home).ok_or("Selected Windows credential store permissions are not private.")?};input["sourceDB"]=serde_json::json!(db);input["credentialID"]=serde_json::json!(id);input["integrationID"]=serde_json::json!(integration_id);}
 else if let Some(c)=first{if c.get("type").and_then(Value::as_str)!=Some("env")||c.get("status").is_some()||c.get("experimental").is_some(){return Err("Selected OpenCode authentication cannot be safely copied. OAuth, external and shared identities require the newer installed runtime.".into());}let name=c.get("name").and_then(Value::as_str).filter(|s|!s.is_empty()&&s.len()<=128&&s.bytes().all(|b|b.is_ascii_uppercase()||b.is_ascii_digit()||b==b'_')&&(s.as_bytes()[0].is_ascii_uppercase()||s.as_bytes()[0]==b'_')&&["_API_KEY","_KEY","_TOKEN","_SECRET"].iter().any(|suffix|s.ends_with(*suffix))).ok_or("Selected environment connection is not supported.")?;let value=env::var(name).map_err(|_|"Selected OpenCode environment key is no longer available.")?;if value.is_empty()||value.len()>16384||value.chars().any(char::is_control){return Err("Selected OpenCode environment key invalid.".into());}input["envName"]=serde_json::json!(name);env_key=Some((name.into(),value));}
 else{let key=input.pointer("/model/settings/apiKey").and_then(Value::as_str).or_else(||input.pointer("/provider/settings/apiKey").and_then(Value::as_str)).filter(|s|!s.is_empty()&&s.len()<=16384&&!s.contains(['{','}'])&&!s.chars().any(char::is_control)).ok_or("Selected OpenCode authentication has no verified saved or inline key.")?;let key=key.to_owned();input["inlineKey"]=serde_json::json!(key);}
 let bytes=serde_json::to_vec(&input).map_err(|_|"Could not prepare selected connection.")?;drop(input);if bytes.len()>1024*1024{return Err("Selected connection settings exceed private limits.".into());}
 #[cfg(windows)]
 let managed={let source_home=app.path().home_dir().map_err(|_|"Could not locate selected Windows credential home.")?;tauri::async_runtime::spawn_blocking(move||{crate::windows_service_process::run_private_profile_helper(&node,&helper,&private.0,Some(&source_home),bytes)?;start_managed(cli,private,env_key)}).await.map_err(|_|"Private OpenCode runtime preparation interrupted.")??};
 #[cfg(not(windows))]
 let managed=tauri::async_runtime::spawn_blocking(move||{run_portable_helper(&node,&helper,&private.0,bytes)?;start_managed(cli,private,env_key)}).await.map_err(|_|"Private OpenCode runtime preparation interrupted.")??;
 let models=prepare_instance(&managed).await?;let resolved=models.get(&profile.reference).ok_or("Managed runtime could not resolve the exact selected model.")?;
 if resolved.original_provider!=profile.original_provider||resolved.original_model!=profile.original_model||resolved.model!=profile.model||resolved.package!=profile.package||resolved.capabilities!=profile.capabilities||resolved.max_output_tokens!=profile.max_output_tokens||managed.recipient(resolved,&managed.root.0).await?!=recipient{return Err("Managed OpenCode resolved a different model, driver, capabilities or recipient. No task started.".into());}
 Ok((managed,resolved.clone()))
}
#[tauri::command]
pub async fn select_opencode_service_profile(app:AppHandle,profile:ServiceProfile,portable_approved:Option<bool>)->Result<ServiceSelectionView,String>{
 if crate::runner::is_running(&app.state::<crate::runner::RunnerState>()){return Err("Stop the current Freefall task before changing models.".into());}
 let (instance,_guard)={let mut cache=state().lock().map_err(|_|"OpenCode service state busy.")?;if cache.preparing||cache.profiles.get(&profile.reference)!=Some(&profile){return Err("OpenCode service model list changed. Refresh and reselect.".into());}let instance=cache.service.clone().ok_or("Enable verified OpenCode runtime first.")?;if instance.version==LEGACY&&portable_approved!=Some(true){return Err("Explicit selected-connection portable compatibility approval required.".into());}cache.preparing=true;cache.selected=None;(instance,PrepareGuard)};
 let models=instance.model_list(&instance.root.0).await?;if models.get(&profile.reference)!=Some(&profile){return Err("Exact installed OpenCode model changed. Refresh and reselect.".into());}let recipient=instance.recipient(&profile,&instance.root.0).await?;
 let (selected_instance,selected_profile)=if instance.version==LEGACY{stage_legacy(&app,&instance,&profile,&recipient).await?}else{(instance.clone(),profile)};
 let selected=Selected{instance:selected_instance,profile:selected_profile,recipient,id:random_id()?};let view=selected.view();let mut cache=state().lock().map_err(|_|"OpenCode service state busy.")?;if !cache.service.as_ref().is_some_and(|current|Arc::ptr_eq(current,&instance)){return Err("OpenCode runtime changed during model selection.".into());}cache.selected=Some(selected);Ok(view)
}
#[tauri::command]
pub fn disconnect_opencode_service(app:AppHandle)->Result<(),String>{if crate::runner::is_running(&app.state::<crate::runner::RunnerState>()){return Err("Stop current Freefall task before disconnecting OpenCode.".into());}let mut cache=state().lock().map_err(|_|"OpenCode service state busy.")?;if cache.preparing{return Err("OpenCode runtime verification already in progress.".into());}let service=cache.service.take();cache.profiles.clear();cache.selected=None;drop(cache);if let Some(service)=service{service.stop();}Ok(())}
pub fn shutdown(){let service=state().lock().ok().and_then(|mut c|{c.selected=None;c.profiles.clear();c.service.take()});if let Some(service)=service{service.stop();}}
pub struct ServicePlan{pub instance:Arc<ServiceInstance>,pub location:PrivateRoot,pub profile:ServiceProfile,pub recipient:String,pub root:PathBuf}
impl ServicePlan{pub fn disclosure(&self)->String{let runtime=if self.instance.managed_home.is_some(){"app-managed private compatible OpenCode runtime"}else{"installed OpenCode runtime"};let auth=if self.instance.managed_home.is_some(){"Only the previously approved selected connection settings and chosen saved, inline or environment key are used in a private temporary profile. The original OpenCode installation is not upgraded or migrated. No chats or unrelated credential rows are copied."}else{"OpenCode uses its existing authentication; Freefall does not read or copy keys or credential files."};format!("Use the approved {} for this task?\n\nProvider: {}\nOpenCode model: {}\nResolved model: {}\nDriver: {}\nDeclared recipient: {}\nRuntime: OpenCode {}\n\nFreefall will send your screen, task text and application text to the approved OpenCode runtime. Its configured providers, connections, plugins and routing may transform or forward requests beyond the declared recipient. Model requests may be billed. {} The temporary session has deny-all permissions, uses only its transient generate endpoint, and may add OpenCode's own instructions. Responses are buffered, and OpenCode controls sampling and output limits; temporary instructions and usage metadata may be stored. Freefall attempts to delete only its dedicated session on completion or stop. No screen capture or model inference starts before you accept. Original Freefall consent and stop controls still apply.",runtime,self.profile.original_provider,self.profile.original_model,self.profile.model,self.profile.package,self.recipient,VERSION,auth)}pub fn start_json(&self)->Value{serde_json::json!({"type":"start","consent":true,"serviceURL":self.instance.url,"serviceAuth":self.instance.auth,"serviceVersion":VERSION,"servicePID":self.instance.pid,"directory":self.location.0,"providerID":self.profile.original_provider,"modelAlias":self.profile.original_model,"variant":"default","modelID":self.profile.model,"declaredRecipient":self.recipient,"package":self.profile.package,"maxOutputTokens":self.profile.max_output_tokens,"capabilities":self.profile.capabilities})}pub fn cleanup_failed(&self){self.instance.stop();if let Ok(mut cache)=state().lock(){if cache.selected.as_ref().is_some_and(|selected|Arc::ptr_eq(&selected.instance,&self.instance)){cache.selected=None;}if cache.service.as_ref().is_some_and(|current|Arc::ptr_eq(current,&self.instance)){cache.profiles.clear();cache.service=None;}}}}
async fn reverify_task_location(selected:&Selected,directory:&Path)->Result<(),String>{let until=Instant::now()+Duration::from_secs(12);loop{let models=match selected.instance.model_list(directory).await{Ok(models)=>Some(models),Err(e) if e=="OpenCode service metadata is not ready."=>None,Err(e)=>return Err(e)};if let Some(models)=models{if let Some(profile)=models.get(&selected.profile.reference){if profile!=&selected.profile{return Err("OpenCode model or declared recipient changed. No task started.".into());}match selected.instance.recipient(profile,directory).await{Ok(recipient) if recipient==selected.recipient=>return Ok(()),Ok(_)=>return Err("OpenCode model or declared recipient changed. No task started.".into()),Err(e) if e=="OpenCode service metadata is not ready."=>{},Err(e)=>return Err(e)}}}if Instant::now()>=until{return Err("OpenCode did not settle the exact selected model in the dedicated task location. No task started.".into());}tauri::async_runtime::spawn_blocking(||std::thread::sleep(Duration::from_millis(250))).await.map_err(|_|"OpenCode task location verification interrupted.")?;}}
pub async fn plan(app:&AppHandle,id:&str)->Result<ServicePlan,String>{if id.len()!=64||!id.bytes().all(|b|b.is_ascii_hexdigit()){return Err("Invalid OpenCode service selection identity.".into());}let root=resource_root(app)?;opencode_bridge::verify_service_packaged(&root)?;let selected={let cache=state().lock().map_err(|_|"OpenCode service state busy.")?;cache.selected.as_ref().filter(|s|s.id==id).cloned().ok_or("Reselect this exact installed OpenCode model before starting.")?};if selected.instance.version!=VERSION{return Err("Legacy OpenCode cannot perform image tasks. Select the compatible runtime.".into());}let location=child_dir(&selected.instance.root.0)?;reverify_task_location(&selected,&location.0).await?;if !state().lock().map_err(|_|"OpenCode service state busy.")?.selected.as_ref().is_some_and(|s|s.id==id&&Arc::ptr_eq(&s.instance,&selected.instance)){return Err("OpenCode service selection changed during verification.".into());}Ok(ServicePlan{instance:selected.instance,location,profile:selected.profile,recipient:selected.recipient,root})}
#[cfg(test)]
mod tests{use super::*;use serde_json::json;const REF:&str="google-vertex/claude-fable-5-1@default";fn model()->Value{json!({"providerID":"google-vertex","id":"claude-fable-5-1@default","modelID":"fixture-vision-wire","name":"Synthetic Fable","package":"@opencode/ai/providers/openai-compatible","type":"chat","enabled":true,"status":"active","settings":{"baseURL":"https://fixture.invalid/v1","apiKey":"SYNTH_SECRET"},"capabilities":{"tools":true,"input":["text","image"],"output":["text"],"temperature":false},"limit":{"output":8192}})}
#[test]
#[cfg(target_os="linux")]
fn owned_service_survives_retirement_of_starting_thread_and_reaps_on_stop(){
 let caller=thread::spawn(||supervise_child(||{let mut cmd=Command::new("/bin/sleep");cmd.arg("60").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());configure_owned_process(&mut cmd);let child=cmd.spawn().map_err(|_|"Could not start synthetic lifetime fixture.")?;let pid=child.id();Ok((child,pid))}));
 let (pid,mut supervisor)=caller.join().unwrap().unwrap();
 thread::sleep(Duration::from_secs(12));assert!(supervisor.alive());assert_eq!(unsafe{libc::kill(pid as i32,0)},0);
 supervisor.stop();assert!(!supervisor.alive());assert!(supervisor.thread.is_none());
}
#[test]fn nested_location_query_is_explicit_and_attested(){
 #[cfg(windows)]
 let root=private_root().unwrap();
 #[cfg(windows)]
 let directory=crate::windows_platform::create_private_dir(&root.0.join("task nested")).unwrap();
 #[cfg(not(windows))]
 let directory=PathBuf::from("/tmp/fixture/task nested");
 #[cfg(windows)]
 let other=root.0.to_str().unwrap();
 #[cfg(not(windows))]
 let other="/tmp/fixture";
 let dir=directory.to_str().unwrap();
 let endpoint=location_url("http://127.0.0.1:53213","/api/model",Some(&directory)).unwrap();
 assert_eq!(endpoint.query_pairs().collect::<Vec<_>>(),vec![("location[directory]".into(),dir.into())]);
 assert!(endpoint.as_str().contains("location%5Bdirectory%5D="));
 assert!(exact_location(&json!({"location":{"directory":dir}}),&directory));
 assert!(!exact_location(&json!({"location":{"directory":other}}),&directory));
}
#[test]fn exact_version_and_owned_service_identity(){let mut i=json!({"version":"2.6.7","pid":42,"hostname":"fixture-machine","urls":["http://127.0.0.1:53213"]});assert!(attest_info(&i,"http://127.0.0.1:53213",42));i["version"]="2.4.5".into();assert!(!attest_info(&i,"http://127.0.0.1:53213",42));i["version"]="2.6.7".into();assert!(!attest_info(&i,"http://127.0.0.1:53213",43));i["urls"][0]="http://other.invalid:53213".into();assert!(!attest_info(&i,"http://127.0.0.1:53213",42));}
#[test]fn literal_ref_and_actual_resolved_model_are_distinct_and_no_secrets_exported(){let location=private_root().unwrap();let dir=location.0.to_str().unwrap();let data=json!({"location":{"directory":dir},"data":[model()]});let profiles=project_models(&data,Path::new(dir)).unwrap();let p=&profiles[REF];assert_eq!(p.model,"fixture-vision-wire");assert_eq!(p.original_model,"claude-fable-5-1@default");assert!(!p.available&&p.service_available);let wire=serde_json::to_string(p).unwrap();assert!(!wire.contains("SYNTH_SECRET"));let mut wrong=model();wrong["modelID"]="other".into();let ambiguous=json!({"location":{"directory":dir},"data":[model(),wrong]});assert!(project_models(&ambiguous,Path::new(dir)).unwrap().is_empty());assert!(project_models(&data,Path::new("/tmp/other")).is_err());}
#[test]fn exact_declared_recipient_fails_closed_on_change_unknown_or_secret(){let location=private_root().unwrap();let dir=location.0.to_str().unwrap();let p=profile_from_model(&model()).unwrap();let mut data=json!({"location":{"directory":dir},"data":{"id":"google-vertex","activation":"enabled","settings":{"baseURL":"https://fixture.invalid/v1","apiKey":"SYNTH_SECRET"}}});assert_eq!(project_recipient(&data,&p,Path::new(dir)).unwrap(),"https://fixture.invalid/v1");data["data"]["settings"]["baseURL"]="https://different.invalid/v1".into();assert!(project_recipient(&data,&p,Path::new(dir)).is_err());data["data"]["settings"]["baseURL"]="https://fixture.invalid/v1?key=secret".into();assert!(project_recipient(&data,&p,Path::new(dir)).is_err());let mut noimage=model();noimage["capabilities"]["input"]=json!(["text"]);assert!(profile_from_model(&noimage).is_none());}
#[test]fn native_inventory_matches_bound_service_preflight(){
let location=private_root().unwrap();let dir=location.0.to_str().unwrap();
 for status in ["active","alpha","beta"]{let mut valid=model();valid["status"]=json!(status);assert!(profile_from_model(&valid).is_some());}
 for status in [json!("deprecated"),json!("unknown"),json!(null),json!(17)]{let mut bad=model();bad["status"]=status;assert!(profile_from_model(&bad).is_none());}
 let mut missing=model();missing.as_object_mut().unwrap().remove("status");assert!(profile_from_model(&missing).is_none());
 for invalid_type in [json!("embedding"),json!(null),json!(42)]{let mut bad=model();bad["type"]=invalid_type;assert!(profile_from_model(&bad).is_none());}
 let mut optional_type=model();optional_type.as_object_mut().unwrap().remove("type");assert!(profile_from_model(&optional_type).is_some());
 let mut duplicate_modality=model();duplicate_modality["capabilities"]["input"]=json!(["text","image","image"]);assert!(profile_from_model(&duplicate_modality).is_none());
 let mut duplicate_output=model();duplicate_output["capabilities"]["output"]=json!(["text","text"]);assert!(profile_from_model(&duplicate_output).is_none());
 let mut inactive=model();inactive["enabled"]=json!(false);
 let mut unrelated=model();unrelated["id"]=json!("real-other-vision");
 for duplicate in [model(),inactive,missing,duplicate_modality]{
  let data=json!({"location":{"directory":dir},"data":[model(),duplicate,unrelated.clone()]});
  let profiles=project_models(&data,Path::new(dir)).unwrap();
  assert!(!profiles.contains_key(REF));assert!(profiles.contains_key("google-vertex/real-other-vision"));assert_eq!(profiles.len(),1);
 }
 let data=json!({"location":{"directory":dir},"data":vec![json!({});30_001]});assert!(project_models(&data,Path::new(dir)).is_err());
}
}
