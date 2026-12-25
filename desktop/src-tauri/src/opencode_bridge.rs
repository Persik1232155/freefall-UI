use crate::bridge_consent::{RemotePermit,REMOTE_CHALLENGE,SERVICE_CHALLENGE};
use crate::providers::opencode_service::ServicePlan;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs::{self, File}, io::{BufRead, BufReader, Read, Write}, path::{Component, Path, PathBuf}, process::{Child, ChildStdin, Command, Stdio}, sync::mpsc, thread, time::{Duration, Instant}};
use url::Url;

#[cfg(all(target_arch="x86_64",any(target_os="linux",windows),freefall_packaged_opencode))]
const PACKAGED_MANIFEST: Option<&str> = Some(include_str!(env!("FREEFALL_OPENCODE_MANIFEST")));
#[cfg(not(all(target_arch="x86_64",any(target_os="linux",windows),freefall_packaged_opencode)))]
const PACKAGED_MANIFEST: Option<&str> = None;
const READY_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_CONTROL: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="camelCase")]
pub struct Modality {
    pub input: Vec<String>,
    pub output: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all="camelCase")]
pub struct BackendSelection {
    #[serde(rename="providerID")]
    pub provider_id: String,
    pub model_alias: String,
    #[serde(rename="modelID")]
    pub model_id: String,
    pub package: String,
    pub recipient: String,
    #[serde(skip_serializing_if="Option::is_none")]
    pub canonical: Option<String>,
    #[serde(rename="integrationID", skip_serializing_if="Option::is_none")]
    pub integration_id: Option<String>,
    #[serde(rename="credentialID", skip_serializing_if="Option::is_none")]
    pub credential_id: Option<String>,
    pub capabilities: Modality,
    pub max_output_tokens: u32,
}

const NATIVE_PACKAGES:&[&str]=&["@opencode/ai/providers/deepseek","@opencode/ai/providers/openai-compatible","@opencode/ai/providers/openai/chat","@opencode/ai/providers/groq","@opencode/ai/providers/cerebras","@opencode/ai/providers/togetherai","@opencode/ai/providers/fireworks","@opencode/ai/providers/moonshot","@opencode/ai/providers/moonshot/chat","@opencode/ai/providers/baseten","@opencode/ai/providers/openrouter","@opencode/ai/providers/deepinfra","@opencode/ai/providers/digitalocean"];

fn identifier(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.bytes().all(|b|b.is_ascii_alphanumeric() || b"-_.:/@+".contains(&b))
}

fn native_id(s:&str,max:usize)->bool{identifier(s,max)&&!s.contains(['/',':'])}
fn credential_id(s:&str)->bool{s.starts_with("cred_")&&s.len()>5&&s.len()<=120&&native_id(s,120)}

fn loopback_host(host:&str)->bool{let host=host.trim_matches(['[',']']).trim_end_matches('.');host.eq_ignore_ascii_case("localhost")||host.parse::<std::net::IpAddr>().is_ok_and(|ip|ip.is_loopback()||matches!(ip,std::net::IpAddr::V6(v6) if v6.to_ipv4_mapped().is_some_and(|v4|v4.is_loopback())))}

impl BackendSelection {
    pub fn core_model(&self) -> String { format!("{}/{}", self.provider_id, self.model_alias) }

    pub fn validate(&self) -> Result<(), String> {
        if !native_id(&self.provider_id, 80) || !identifier(&self.model_alias, 200) || !identifier(&self.model_id, 200) || !identifier(&self.core_model(), 200) || !NATIVE_PACKAGES.contains(&self.package.as_str()) || matches!(self.provider_id.as_str(),"opencode"|"opencode-go") || self.canonical.as_deref().is_some_and(|c|matches!(c,"opencode"|"opencode-go")) || self.canonical.as_deref().is_some_and(|s|!native_id(s,100)) || self.integration_id.as_deref().is_some_and(|s|!native_id(s,120)) || self.credential_id.as_deref().is_some_and(|s|!credential_id(s)) {
            return Err("OpenCode did not provide a valid exact model identity.".into());
        }
        if self.recipient.len()>512 || self.recipient.bytes().any(|b|b.is_ascii_whitespace()||b.is_ascii_control()||b"%{}".contains(&b)) { return Err("OpenCode did not provide a safe recipient.".into()); }
        let u=Url::parse(&self.recipient).map_err(|_|"OpenCode did not provide a valid recipient.")?;
        let host=u.host_str().ok_or("OpenCode recipient has no host.")?;
        if u.scheme()!="https" || loopback_host(host) || !u.username().is_empty() || u.password().is_some() || u.query().is_some() || u.fragment().is_some() || u.as_str().trim_end_matches('/')!=self.recipient || u.path().split('/').filter(|s|!s.is_empty()).any(|s|s.len()>64||!s.bytes().all(|b|b.is_ascii_alphanumeric()||b"-_.".contains(&b))||matches!(s.to_ascii_lowercase().as_str(),"key"|"token"|"password"|"secret"|"auth")||["sk-","ghp_","github_pat_","aiza"].iter().any(|prefix|s.to_ascii_lowercase().starts_with(*prefix))) {
            return Err("OpenCode saved-key reuse requires a disclosed HTTPS recipient, not a local forwarding endpoint.".into());
        }
        if self.package=="@opencode/ai/providers/deepinfra"&&!u.path().ends_with("/openai"){return Err("OpenCode DeepInfra recipient must include its exact /openai endpoint.".into());}
        if !self.capabilities.input.iter().any(|m|m=="text"||m.starts_with("text/")) || !self.capabilities.input.iter().any(|m|m=="image"||m.starts_with("image/")) || !self.capabilities.output.iter().any(|m|m=="text"||m.starts_with("text/")) || self.capabilities.input.len()>16 || self.capabilities.output.len()>16 || self.capabilities.input.iter().chain(&self.capabilities.output).any(|s|!identifier(s,40)) || !(1..=1_000_000).contains(&self.max_output_tokens) {
            return Err("OpenCode model metadata does not prove text and image input with text output.".into());
        }
        Ok(())
    }

    pub fn disclosure(&self) -> String {
        format!("Use the saved OpenCode API key for this task only?\n\nProvider: {}\nOpenCode model: {}\nResolved model: {}\nRecipient: {}\n\nFreefall will send your screen, task text and application text to this endpoint through its local OpenCode companion while this task lasts. The endpoint may forward requests; model requests may be billed. The provider API key stays in the companion and is never sent to the Freefall core or interface. The core receives only a private task-local token. No screen is shared and no model inference is started before you accept. The original Freefall consent and stop controls still apply.",self.provider_id,self.model_alias,self.model_id,self.recipient)
    }
}

#[derive(Serialize)]
#[serde(rename_all="camelCase")]
struct Start<'a> {
    #[serde(rename="type")]
    kind: &'static str,
    consent: bool,
    db_path: &'a Path,
    #[serde(flatten)]
    selection: &'a BackendSelection,
}

#[derive(Deserialize)]
#[serde(rename_all="camelCase", deny_unknown_fields)]
struct Ready {
    #[serde(rename="type")]
    kind: String,
    port: u16,
    token: String,
    model: String,
    recipient: String,
    #[serde(rename="providerID")]
    provider_id: String,
    model_alias: String,
    #[serde(rename="modelID")]
    model_id: String,
    package: String,
    credential_type: String,
    #[serde(rename="credentialID")]
    credential_id: String,
}

fn parse_ready(line: &[u8], selection: &BackendSelection) -> Result<Ready, String> {
    if line.len()>MAX_CONTROL || !line.ends_with(b"\n") { return Err("OpenCode companion did not send a bounded readiness message.".into()); }
    let value:Value=serde_json::from_slice(line).map_err(|_|"OpenCode companion readiness was invalid.")?;
    if value.get("type").and_then(Value::as_str)==Some("error"){
        if !value.as_object().is_some_and(|o|o.len()==2&&o.contains_key("code")){return Err("OpenCode companion readiness was invalid.".into());}
        return Err(match value.get("code").and_then(Value::as_str){Some("api_key_connection_required")=>"OpenCode has no active saved API key for this exact model. OAuth and external credentials are not supported.",Some("invalid_credential_store"|"credential_store_changed")=>"The OpenCode saved credential store is unavailable or changed.",Some("model_mismatch"|"recipient_mismatch"|"invalid_selection")=>"The OpenCode model or actual recipient changed. Rescan and select it again.",_=>"OpenCode saved-key companion could not resolve the credential. No model request was sent."}.into());
    }
    let r:Ready=serde_json::from_value(value).map_err(|_|"OpenCode companion readiness was invalid.")?;
    if r.kind!="ready" || r.port==0 || !(32..=128).contains(&r.token.len()) || !r.token.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_') || r.model!=selection.core_model() || r.recipient!=selection.recipient || r.provider_id!=selection.provider_id || r.model_alias!=selection.model_alias || r.model_id!=selection.model_id || r.package!=selection.package || r.credential_type!="api-key" || selection.credential_id.as_deref()!=Some(r.credential_id.as_str()) {
        return Err("OpenCode companion resolved a different credential, model or recipient. Nothing was started.".into());
    }
    Ok(r)
}

fn empty_object(v:Option<&Value>)->bool{v.is_none_or(|v|v.is_null()||v.as_object().is_some_and(|o|o.is_empty()))}
fn empty_collection(v:Option<&Value>)->bool{empty_object(v)||v.and_then(Value::as_array).is_some_and(|a|a.is_empty())}
fn no_custom_identity(v:&Value)->bool{["experimental","identity","overlay","overlays","variants","metadata"].iter().all(|key|empty_collection(v.get(key)))}
fn settings_only_base(v:Option<&Value>)->bool{v.is_none_or(|v|v.is_null()||v.as_object().is_some_and(|o|o.keys().all(|k|k=="baseURL")))}
fn modality_list(v:Option<&Value>)->Option<Vec<String>>{let list=v?.as_array()?;if list.is_empty()||list.len()>16{return None;}list.iter().map(|x|x.as_str().filter(|s|identifier(s,40)).map(str::to_owned)).collect()}

pub fn backend_from_v2_model(model:&Value)->Option<BackendSelection>{
    let id=model.get("providerID")?.as_str()?;
    if model.get("enabled").and_then(Value::as_bool)!=Some(true)||model.get("type").and_then(Value::as_str).is_some_and(|s|s!="chat")||model.get("status").and_then(Value::as_str)==Some("deprecated")||!settings_only_base(model.get("settings"))||!empty_object(model.get("headers"))||!empty_object(model.get("body"))||!empty_object(model.get("compatibility"))||!no_custom_identity(model){return None;}
    let package=model.get("package")?.as_str()?.to_owned();
    let recipient=model.pointer("/settings/baseURL")?.as_str()?.trim_end_matches('/').to_owned();
    let canonical=model.get("canonical").map(|v|v.as_str().map(str::to_owned)).transpose_option()?;
    let selection=BackendSelection{provider_id:id.into(),model_alias:model.get("id")?.as_str()?.into(),model_id:model.get("modelID")?.as_str()?.into(),package,recipient,canonical,integration_id:None,credential_id:None,capabilities:Modality{input:modality_list(model.pointer("/capabilities/input"))?,output:modality_list(model.pointer("/capabilities/output"))?},max_output_tokens:u32::try_from(model.pointer("/limit/output")?.as_u64()?).ok()?};
    selection.validate().ok()?;Some(selection)
}

pub fn backend_provider_metadata(model:&BackendSelection,provider:&Value)->Option<BackendSelection>{
    let package=provider.get("package")?.as_str()?;
    let explicit_chat_override=package=="@opencode/ai/providers/openai"&&model.package=="@opencode/ai/providers/openai/chat"&&provider.pointer("/settings/baseURL").is_none_or(|v|v.as_str().is_some_and(|s|s.trim_end_matches('/')==model.recipient));
    if provider.get("id")?.as_str()?!=model.provider_id || !matches!(provider.get("activation").and_then(Value::as_str),Some("auto"|"enabled")) || (!NATIVE_PACKAGES.contains(&package)&&!explicit_chat_override) || !settings_only_base(provider.get("settings")) || !empty_object(provider.get("headers")) || !empty_object(provider.get("body")) || !empty_object(provider.get("compatibility")){return None;}
    let mut selection=model.clone();
    if selection.canonical.is_none(){selection.canonical=provider.get("canonical").map(|v|v.as_str().map(str::to_owned)).transpose_option()?;}
    selection.integration_id=provider.get("integrationID").map(|v|v.as_str().map(str::to_owned)).transpose_option()?;
    selection.validate().ok()?;Some(selection)
}

pub fn bridge_candidates(models:&Value)->Result<std::collections::BTreeMap<String,BackendSelection>,String>{
    let all=models.get("data").and_then(Value::as_array).ok_or("OpenCode V2 resolved model metadata is unavailable.")?;
    let mut result=std::collections::BTreeMap::new();let mut ambiguous=std::collections::HashSet::new();
    for model in all.iter().take(20_000){if let Some(candidate)=backend_from_v2_model(model){let reference=candidate.core_model();if let Some(previous)=result.insert(reference.clone(),candidate.clone()){if previous!=candidate{ambiguous.insert(reference);}}}}
    result.retain(|reference,_|!ambiguous.contains(reference));Ok(result)
}

pub fn exact_bridge_version(info:&Value)->bool{
    info.get("version").or_else(||info.pointer("/server/version")).and_then(Value::as_str).is_some_and(|s|matches!(s.trim(),"2.4.5"|"v2.4.5"|"opencode v2.4.5"))
}

pub fn integration_credential_id(value:&Value,id:&str)->Option<String>{
    let info=value.get("data")?;if info.get("id")?.as_str()?!=id{return None;}
    let first=info.get("connections")?.as_array()?.first()?;
    if first.get("type")?.as_str()? != "credential" || first.get("method")?.as_str()? != "key" || first.get("status").is_some() || ["expiry","expires","expiresAt","expires_at","expired"].iter().any(|key|first.get(key).is_some_and(|v|!v.is_null())) || !empty_collection(first.get("experimental")) || !empty_collection(first.get("identity")){return None;}
    first.get("id")?.as_str().filter(|s|credential_id(s)).map(str::to_owned)
}

trait TransposeOption<T>{fn transpose_option(self)->Option<Option<T>>;}
impl<T> TransposeOption<T> for Option<Option<T>>{fn transpose_option(self)->Option<Option<T>>{match self{None=>Some(None),Some(Some(value))=>Some(Some(value)),Some(None)=>None}}}

pub fn packaging_declared()->bool{cfg!(all(target_arch="x86_64",any(target_os="linux",windows)))&&PACKAGED_MANIFEST.is_some()}
pub fn saved_key_packaging_declared()->bool{cfg!(all(target_os="linux",target_arch="x86_64"))&&PACKAGED_MANIFEST.is_some()}
#[cfg(windows)] const NODE_RESOURCE:&str="runtime/node.exe";
#[cfg(not(windows))] const NODE_RESOURCE:&str="runtime/node";

struct VerifiedBundle { node: PathBuf, entry: PathBuf }

fn hash_file(path: &Path) -> Result<String, String> {
    let mut f=File::open(path).map_err(|_|"Could not inspect bundled OpenCode companion.")?;
    let mut h=Sha256::new();let mut b=[0u8;65536];
    loop {let n=f.read(&mut b).map_err(|_|"Could not verify bundled OpenCode companion.")?;if n==0{break;}h.update(&b[..n]);}
    Ok(format!("{:x}", h.finalize()))
}

fn collect_files(root:&Path, p:&Path, out:&mut BTreeMap<String,String>, max:usize)->Result<(),String>{
    let m=fs::symlink_metadata(p).map_err(|_|"OpenCode companion is missing.")?;
    if m.file_type().is_symlink(){return Err("OpenCode companion contains a symbolic link.".into());}
    #[cfg(unix)] { use std::os::unix::fs::MetadataExt; if m.mode()&0o6022!=0 || ![0,unsafe{libc::geteuid()}].contains(&m.uid()){return Err("OpenCode companion file permissions are unsafe.".into());} }
    #[cfg(windows)] if !crate::windows_platform::trusted_resource(p){return Err("OpenCode companion resource permissions or reparse path are unsafe.".into());}
    if m.is_dir(){for entry in fs::read_dir(p).map_err(|_|"Could not enumerate OpenCode companion.")?{collect_files(root,&entry.map_err(|_|"Could not enumerate OpenCode companion file.")?.path(),out,max)?;}return Ok(());}
    if !m.is_file()||out.len()>=max{return Err("Unexpected OpenCode companion file.".into());}
    let name=p.strip_prefix(root).map_err(|_|"Invalid companion resource path.")?.components().map(|c|match c{Component::Normal(s)=>s.to_str().ok_or("Invalid companion filename."),_=>Err("Invalid companion path.")}).collect::<Result<Vec<_>,_>>()?.join("/");
    out.insert(name,hash_file(p)?);Ok(())
}

fn verified_bundle_from_manifest(root:&Path, manifest:&str)->Result<VerifiedBundle,String>{
    #[cfg(not(windows))]
    let canonical=root.canonicalize().map_err(|_|"Cannot locate verified companion.")?;
    #[cfg(not(windows))]
    if !root.is_absolute()||canonical!=root{return Err("OpenCode companion resource path is not canonical.".into());}
    #[cfg(windows)]
    let canonical=crate::windows_platform::canonical_local_path(root).map_err(|_|"Cannot locate canonical Windows companion resources.")?;
    #[cfg(windows)]
    if !crate::windows_platform::trusted_resource(root){return Err("Windows companion resource path is not trusted.".into());}
    let root=canonical.as_path();
    let mut expected=BTreeMap::new();
    for line in manifest.lines(){let(sha,name)=line.split_once("  ").ok_or("Invalid companion manifest.")?;if sha.len()!=64||!sha.bytes().all(|b|b.is_ascii_hexdigit())||name.len()>512||name.contains('\\')||name.starts_with('/')||name.split('/').any(|s|s.is_empty()||s==".."||s==".")||expected.insert(name.to_owned(),sha.to_owned()).is_some(){return Err("Invalid companion manifest.".into());}}
    if expected.is_empty()||expected.len()>10_000{return Err("Invalid companion manifest.".into());}
    let mut actual=BTreeMap::new();collect_files(root,root,&mut actual,expected.len())?;
    if actual!=expected||!expected.contains_key(NODE_RESOURCE)||!expected.contains_key("companion.mjs"){return Err("Bundled OpenCode companion integrity check failed.".into());}
    #[cfg(unix)] { use std::os::unix::fs::MetadataExt; if fs::metadata(root.join("runtime/node")).map_err(|_|"Cannot inspect bundled Node runtime.")?.mode()&0o111==0{return Err("Bundled Node runtime is not executable.".into());} }
    Ok(VerifiedBundle{node:root.join(NODE_RESOURCE),entry:root.join("companion.mjs")})
}

pub fn packaged_available(root:&Path)->bool {
    packaging_declared() && PACKAGED_MANIFEST.is_some_and(|manifest|verified_bundle_from_manifest(root,manifest).is_ok())
}

struct PrivateHome(PathBuf);
impl Drop for PrivateHome { fn drop(&mut self){let _=fs::remove_dir_all(&self.0);} }
#[cfg(unix)]
fn private_home()->Result<PrivateHome,String>{
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    let mut random=[0u8;32];File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut random)).map_err(|_|"Could not create private companion workspace.")?;
    let suffix:String=random.iter().map(|b|format!("{b:02x}")).collect();let temp=Path::new("/tmp");let metadata=fs::symlink_metadata(temp).map_err(|_|"Cannot inspect private workspace parent.")?;if !metadata.is_dir()||!(metadata.uid()==0||metadata.uid()==unsafe{libc::geteuid()})||(metadata.mode()&0o022!=0&&metadata.mode()&0o1000==0){return Err("Private workspace parent has unsafe permissions.".into());}let root=temp.join(format!("freefall-opencode-{suffix}"));
    fs::DirBuilder::new().mode(0o700).create(&root).map_err(|_|"Could not create private companion workspace.")?;
    let home=PrivateHome(root);for name in ["config","data","cache","state","tmp"]{fs::DirBuilder::new().mode(0o700).create(home.0.join(name)).map_err(|_|"Could not create private companion directory.")?;}
    Ok(home)
}
#[cfg(windows)]
fn private_home()->Result<PrivateHome,String>{
    let home=PrivateHome(crate::windows_platform::private_workspace("freefall-opencode-").map_err(|_|"Could not create protected Windows companion workspace.")?);
    for name in ["config","data","cache","state","tmp"]{crate::windows_platform::create_private_dir(&home.0.join(name)).map_err(|_|"Could not create protected Windows companion directory.")?;}
    Ok(home)
}
#[cfg(not(any(unix,windows)))]
fn private_home()->Result<PrivateHome,String>{Err("Private companion workspace is not available on this platform.".into())}

pub struct Companion { child:Child, stdin:Option<ChildStdin>, ready:Ready, stopped:bool, _home:PrivateHome }

impl Companion {
    pub fn provider_env(&self)->Vec<(String,String)>{vec![("FREEFALL_PROVIDER".into(),format!("openai-compatible:{}",self.ready.model)),("FREEFALL_OPENAI_COMPATIBLE_BASE_URL".into(),format!("http://127.0.0.1:{}/v1",self.ready.port)),("OPENAI_COMPATIBLE_API_KEY".into(),self.ready.token.clone())]}
    pub fn local_token(&self)->String{self.ready.token.clone()}
    pub fn exited(&mut self)->bool{!matches!(self.child.try_wait(),Ok(None))}
    pub fn stop(&mut self){if self.stopped{return;}self.stopped=true;drop(self.stdin.take());terminate(&mut self.child);}
}
impl Drop for Companion { fn drop(&mut self){self.stop();} }

#[cfg(unix)]
fn terminate(child:&mut Child){
    if matches!(child.try_wait(),Ok(None)){
        let pid=child.id() as libc::pid_t;
        unsafe{if pid>1 && libc::getpgid(pid)==pid{libc::kill(-pid,libc::SIGTERM);}}
        let until=Instant::now()+Duration::from_millis(300);
        while Instant::now()<until{if !matches!(child.try_wait(),Ok(None)){return;}thread::sleep(Duration::from_millis(15));}
        unsafe{if pid>1 && libc::getpgid(pid)==pid{libc::kill(-pid,libc::SIGKILL);}}
        let _=child.kill();
    }
    let _=child.wait();
}
#[cfg(not(unix))]
fn terminate(child:&mut Child){let _=child.kill();let _=child.wait();}

pub fn start_packaged(root:&Path, db:&Path, selection:&BackendSelection, permit:RemotePermit, stopped:impl Fn()->bool)->Result<Companion,String>{
    if !cfg!(all(target_os="linux",target_arch="x86_64")) {return Err("OpenCode saved-key companion is not verified for this platform.".into());}
    if permit.challenge()!=REMOTE_CHALLENGE{return Err("The saved-key task did not receive its matching remote sharing consent.".into());}
    let manifest=PACKAGED_MANIFEST.ok_or("OpenCode saved-key companion is not packaged in this build.")?;
    let bundle=verified_bundle_from_manifest(root,manifest)?;
    start_verified(bundle,db,selection,permit,stopped)
}

fn start_verified(bundle:VerifiedBundle,db:&Path,selection:&BackendSelection,_permit:RemotePermit,stopped:impl Fn()->bool)->Result<Companion,String>{
    selection.validate()?;
    if selection.credential_id.as_deref().is_none_or(|id|!credential_id(id)){return Err("OpenCode did not attest the exact active saved API-key connection.".into());}
    if stopped(){return Err("OpenCode session stopped before companion launch.".into());}
    if !db.is_absolute()||!fs::symlink_metadata(db).is_ok_and(|m|m.is_file()&&!m.file_type().is_symlink()){return Err("The OpenCode credential database was not found at its configured location.".into());}
    let mut message=serde_json::to_vec(&Start{kind:"start",consent:true,db_path:db,selection}).map_err(|_|"Could not prepare OpenCode companion identity.")?;message.push(b'\n');
    if message.len()>MAX_CONTROL{return Err("OpenCode companion identity exceeds the control-message limit.".into());}
    let home=private_home()?;
    let mut cmd=Command::new(&bundle.node);cmd.arg(&bundle.entry).current_dir(&home.0).env_clear().env("HOME",&home.0).env("XDG_CONFIG_HOME",home.0.join("config")).env("XDG_DATA_HOME",home.0.join("data")).env("XDG_CACHE_HOME",home.0.join("cache")).env("XDG_STATE_HOME",home.0.join("state")).env("TMPDIR",home.0.join("tmp")).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(target_os="linux")]
    {use std::os::unix::process::CommandExt;cmd.process_group(0);let owner=unsafe{libc::getpid()};unsafe{cmd.pre_exec(move||{if libc::prctl(libc::PR_SET_PDEATHSIG,libc::SIGKILL)!=0{return Err(std::io::Error::last_os_error());}if libc::getppid()!=owner{return Err(std::io::Error::other("Desktop exited"));}Ok(())});}}
    let mut child=cmd.spawn().map_err(|_|"Could not launch the verified OpenCode companion.")?;
    let result=(||->Result<(ChildStdin,Ready),String>{
        let mut input=child.stdin.take().ok_or("OpenCode companion control channel unavailable.")?;
        let output=child.stdout.take().ok_or("OpenCode companion readiness channel unavailable.")?;
        input.write_all(&message).and_then(|_|input.flush()).map_err(|_|"Could not start OpenCode companion.")?;
        let (tx,rx)=mpsc::sync_channel(1);thread::spawn(move||{let mut b=Vec::new();let result=BufReader::new(output.take(MAX_CONTROL as u64+1)).read_until(b'\n',&mut b).map(|_|b);let _=tx.send(result);});
        let deadline=Instant::now()+READY_TIMEOUT;
        loop{
            if stopped(){return Err("OpenCode session stopped during startup.".into());}
            if Instant::now()>=deadline{return Err("OpenCode companion readiness timed out.".into());}
            match rx.recv_timeout(Duration::from_millis(50)){Ok(Ok(line))=>return Ok((input,parse_ready(&line,selection)?)),Ok(Err(_))|Err(mpsc::RecvTimeoutError::Disconnected)=>return Err("OpenCode companion readiness failed.".into()),Err(mpsc::RecvTimeoutError::Timeout)=>{if !matches!(child.try_wait(),Ok(None)){return Err("OpenCode companion exited before readiness.".into());}}}
        }
    })();
    match result{Ok((stdin,ready))=>Ok(Companion{child,stdin:Some(stdin),ready,stopped:false,_home:home}),Err(e)=>{terminate(&mut child);Err(e)}}
}

pub fn service_packaging_declared()->bool{packaging_declared()&&PACKAGED_MANIFEST.is_some_and(|m|m.lines().any(|line|line.split_once("  ").is_some_and(|(_,name)|name=="service-companion.mjs")))}
pub fn service_packaged_available(root:&Path)->bool{verify_service_packaged(root).is_ok()}
pub fn verify_service_packaged(root:&Path)->Result<(),String>{
    if !cfg!(all(target_arch="x86_64",any(target_os="linux",windows))){return Err("The OpenCode service is not supported on this platform in this build.".into());}
    if !service_packaging_declared(){return Err("The bundled OpenCode runtime is not packaged in this build.".into());}
    let manifest=PACKAGED_MANIFEST.ok_or("The bundled OpenCode runtime is not packaged in this build.")?;
    verified_bundle_from_manifest(root,manifest).map(|_|())
}
#[cfg(windows)] const PORTABLE_CLI_SHA:&str=crate::windows_service_process::PORTABLE_CLI_SHA_WINDOWS;
#[cfg(not(windows))] const PORTABLE_CLI_SHA:&str="e92f7128630d206bd32ae5a8e9adfed106b1c97082ffdc591e742ae6a396d34f";
#[cfg(windows)] const PORTABLE_CLI_RESOURCE:&str="runtime/opencode.exe";
#[cfg(not(windows))] const PORTABLE_CLI_RESOURCE:&str="runtime/opencode";
#[cfg(windows)] const PORTABLE_CLI_SIZE:u64=273_401_224;
#[cfg(not(windows))] const PORTABLE_CLI_SIZE:u64=271_288_496;
pub fn portable_packaging_declared()->bool{service_packaging_declared()&&PACKAGED_MANIFEST.is_some_and(|m|m.lines().any(|line|line.split_once("  ")==Some((PORTABLE_CLI_SHA,PORTABLE_CLI_RESOURCE)))&&m.lines().any(|line|line.split_once("  ").is_some_and(|(_,name)|name=="portable-profile.mjs")))}
pub fn portable_bundle_paths(root:&Path)->Result<(PathBuf,PathBuf,PathBuf),String>{if !portable_packaging_declared(){return Err("Verified portable OpenCode runtime is not packaged.".into());}let bundle=verified_bundle_from_manifest(root,PACKAGED_MANIFEST.ok_or("Portable manifest unavailable.")?)?;let resource=bundle.entry.parent().ok_or("Portable manifest path invalid.")?;let cli=resource.join(PORTABLE_CLI_RESOURCE);#[cfg(windows)] let cli=crate::windows_platform::canonical_local_path(&cli).map_err(|_|"Verified portable Windows executable path invalid.")?;let m=fs::metadata(&cli).map_err(|_|"Verified portable OpenCode executable missing.")?;if m.len()!=PORTABLE_CLI_SIZE{return Err("Portable OpenCode executable identity changed.".into());}#[cfg(unix)]{use std::os::unix::fs::MetadataExt;if m.mode()&0o111==0{return Err("Portable OpenCode executable is not executable.".into());}}Ok((bundle.node,cli,resource.join("portable-profile.mjs")))}

#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct ServiceReady{#[serde(rename="type")]kind:String,port:u16,token:String,model:String,recipient:String,#[serde(rename="providerID")]provider_id:String,model_alias:String,#[serde(rename="modelID")]model_id:String,package:String,credential_type:String,service_version:String,#[serde(rename="sessionID")]session_id:String}
fn service_session_id(s:&str)->bool{s.starts_with("ses_")&&s.len()>4&&s.len()<=120&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-')}
fn parse_service_ready(line:&[u8],plan:&ServicePlan)->Result<ServiceReady,String>{if line.len()>MAX_CONTROL||!line.ends_with(b"\n"){return Err("OpenCode service companion readiness was not bounded.".into());}let value:Value=serde_json::from_slice(line).map_err(|_|"OpenCode service companion readiness invalid.")?;if value.get("type").and_then(Value::as_str)==Some("error"){return Err("OpenCode could not create the verified dedicated transient session. No Freefall task started.".into());}let ready:ServiceReady=serde_json::from_value(value).map_err(|_|"OpenCode service companion readiness invalid.")?;if ready.kind!="ready"||ready.port==0||!(32..=128).contains(&ready.token.len())||!ready.token.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_')||ready.model!=plan.profile.reference||ready.recipient!=plan.recipient||ready.provider_id!=plan.profile.original_provider||ready.model_alias!=plan.profile.original_model||ready.model_id!=plan.profile.model||ready.package!=plan.profile.package||ready.credential_type!="opencode-service"||ready.service_version!="2.6.7"||!service_session_id(&ready.session_id){return Err("OpenCode transient session resolved a different model or recipient. Nothing started.".into());}Ok(ready)}
fn control_lines(output:impl Read+Send+'static)->mpsc::Receiver<Result<Vec<u8>,std::io::Error>>{let(tx,rx)=mpsc::sync_channel(4);thread::spawn(move||{let mut reader=BufReader::new(output);loop{let mut b=Vec::new();let result=reader.by_ref().take(MAX_CONTROL as u64+1).read_until(b'\n',&mut b);match result{Ok(0)=>break,Ok(n) if n<=MAX_CONTROL&&b.ends_with(b"\n")=>{if tx.send(Ok(b)).is_err(){break;}},Ok(_)=>{let _=tx.send(Err(std::io::Error::other("Unbounded companion control line")));break;},Err(e)=>{let _=tx.send(Err(e));break;}}}});rx}
fn cleanup_ack(line:&[u8])->bool{serde_json::from_slice::<Value>(line).ok().is_some_and(|v|v.as_object().is_some_and(|o|o.len()==2)&&v.get("type").and_then(Value::as_str)==Some("stopped")&&v.get("cleanup").and_then(Value::as_str)==Some("deleted"))}
pub struct ServiceCompanion{child:Child,#[cfg(windows)] job:Option<crate::windows_platform::Job>,stdin:Option<ChildStdin>,control:mpsc::Receiver<Result<Vec<u8>,std::io::Error>>,ready:ServiceReady,stopped:bool,cleanup_confirmed:bool,_home:PrivateHome,plan:ServicePlan}
impl ServiceCompanion{pub fn provider_env(&self)->Vec<(String,String)>{vec![("FREEFALL_PROVIDER".into(),format!("openai-compatible:{}",self.ready.model)),("FREEFALL_OPENAI_COMPATIBLE_BASE_URL".into(),format!("http://127.0.0.1:{}/v1",self.ready.port)),("OPENAI_COMPATIBLE_API_KEY".into(),self.ready.token.clone())]}pub fn local_token(&self)->String{self.ready.token.clone()}pub fn exited(&mut self)->bool{!self.plan.instance.alive()||!matches!(self.child.try_wait(),Ok(None))}pub fn stop(&mut self)->bool{if self.stopped{return self.cleanup_confirmed;}self.stopped=true;if let Some(mut input)=self.stdin.take(){let _=input.write_all(b"{\"type\":\"stop\"}\n").and_then(|_|input.flush());}let until=Instant::now()+Duration::from_secs(5);let mut deleted=false;while Instant::now()<until{match self.control.recv_timeout(Duration::from_millis(100)){Ok(Ok(line))=>{if cleanup_ack(&line){deleted=true;break;}},Ok(Err(_))|Err(mpsc::RecvTimeoutError::Disconnected)=>break,Err(mpsc::RecvTimeoutError::Timeout)=>{}}}terminate(&mut self.child);#[cfg(windows)] drop(self.job.take());if !deleted{self.plan.cleanup_failed();}self.cleanup_confirmed=deleted;deleted}}
impl Drop for ServiceCompanion{fn drop(&mut self){let _=self.stop();}}
pub fn start_service_packaged(plan:ServicePlan,permit:RemotePermit,stopped:impl Fn()->bool)->Result<ServiceCompanion,String>{if permit.challenge()!=SERVICE_CHALLENGE{return Err("OpenCode service task did not receive matching remote sharing consent.".into());}if !service_packaging_declared(){return Err("OpenCode service companion is not packaged in this build.".into());}if stopped()||!plan.instance.alive(){return Err("OpenCode service stopped before task startup.".into());}let bundle=verified_bundle_from_manifest(&plan.root,PACKAGED_MANIFEST.ok_or("OpenCode companion manifest unavailable.")?)?;let entry=bundle.entry.parent().ok_or("Invalid OpenCode companion resource path.")?.join("service-companion.mjs");let mut message=serde_json::to_vec(&plan.start_json()).map_err(|_|"Could not prepare exact OpenCode service task identity.")?;message.push(b'\n');if message.len()>MAX_CONTROL{return Err("OpenCode service identity exceeds private control limit.".into());}let home=private_home()?;let mut cmd=Command::new(&bundle.node);cmd.arg(&entry).current_dir(&home.0).env_clear().env("HOME",&home.0).env("XDG_CONFIG_HOME",home.0.join("config")).env("XDG_DATA_HOME",home.0.join("data")).env("XDG_CACHE_HOME",home.0.join("cache")).env("XDG_STATE_HOME",home.0.join("state")).env("TMPDIR",home.0.join("tmp")).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());#[cfg(target_os="linux")] {use std::os::unix::process::CommandExt;cmd.process_group(0);let owner=unsafe{libc::getpid()};unsafe{cmd.pre_exec(move||{if libc::prctl(libc::PR_SET_PDEATHSIG,libc::SIGKILL)!=0{return Err(std::io::Error::last_os_error());}if libc::getppid()!=owner{return Err(std::io::Error::other("Desktop exited"));}Ok(())});}}#[cfg(windows)]
{use std::os::windows::process::CommandExt;crate::windows_platform::ensure_parent_job()?;cmd.creation_flags(0x08000000).env("USERPROFILE",&home.0).env("APPDATA",home.0.join("config")).env("LOCALAPPDATA",home.0.join("data")).env("TEMP",home.0.join("tmp")).env("TMP",home.0.join("tmp"));for key in ["SYSTEMROOT","WINDIR"]{if let Some(value)=std::env::var_os(key){cmd.env(key,value);}}}
#[cfg(windows)] let job=crate::windows_platform::Job::new().map_err(|_|"Could not create owned Windows companion job.")?;
let mut child=cmd.spawn().map_err(|_|"Could not launch verified OpenCode service companion.")?;
#[cfg(windows)] {use std::os::windows::io::AsRawHandle;if job.assign(child.as_raw_handle()).is_err()||!job.contains(child.as_raw_handle()){let _=child.kill();let _=child.wait();plan.cleanup_failed();return Err("Windows refused owned OpenCode companion job.".into());}}
let Some(mut input)=child.stdin.take() else{terminate(&mut child);plan.cleanup_failed();return Err("OpenCode service companion control unavailable.".into())};let Some(output)=child.stdout.take() else{terminate(&mut child);plan.cleanup_failed();return Err("OpenCode service companion readiness unavailable.".into())};let control=control_lines(output);let result=(||->Result<ServiceReady,String>{input.write_all(&message).and_then(|_|input.flush()).map_err(|_|"Could not start OpenCode service companion.")?;let until=Instant::now()+READY_TIMEOUT;loop{if stopped()||!plan.instance.alive(){return Err("OpenCode service task stopped before readiness.".into());}if Instant::now()>=until{return Err("OpenCode dedicated transient session startup timed out.".into());}match control.recv_timeout(Duration::from_millis(50)){Ok(Ok(line))=>return parse_service_ready(&line,&plan),Ok(Err(_))|Err(mpsc::RecvTimeoutError::Disconnected)=>return Err("OpenCode transient session readiness failed.".into()),Err(mpsc::RecvTimeoutError::Timeout)=>{if !matches!(child.try_wait(),Ok(None)){return Err("OpenCode service companion exited before readiness.".into());}}}}})();match result{Ok(ready)=>Ok(ServiceCompanion{child,#[cfg(windows)] job:Some(job),stdin:Some(input),control,ready,stopped:false,cleanup_confirmed:false,_home:home,plan}),Err(e)=>{let _=input.write_all(b"{\"type\":\"stop\"}\n").and_then(|_|input.flush());drop(input);let until=Instant::now()+Duration::from_secs(5);let mut cleaned=false;while Instant::now()<until{match control.recv_timeout(Duration::from_millis(100)){Ok(Ok(line))=>{if cleanup_ack(&line)||serde_json::from_slice::<Value>(&line).ok().is_some_and(|v|v.as_object().is_some_and(|o|o.len()==2)&&v.get("type").and_then(Value::as_str)==Some("stopped")&&v.get("cleanup").and_then(Value::as_str)==Some("not_created")){cleaned=true;break;}},Ok(Err(_))|Err(mpsc::RecvTimeoutError::Disconnected)=>break,Err(mpsc::RecvTimeoutError::Timeout)=>{}}}terminate(&mut child);if !cleaned{plan.cleanup_failed();}Err(e)}}}

#[cfg(test)]
mod tests {
    use super::*;
    fn selected()->BackendSelection{BackendSelection{provider_id:"test-gateway".into(),model_alias:"alias".into(),model_id:"upstream/vision".into(),package:"@opencode/ai/providers/openai-compatible".into(),recipient:"https://fixture.invalid/v1".into(),canonical:None,integration_id:None,credential_id:Some("cred_fixture".into()),capabilities:Modality{input:vec!["text".into(),"image".into()],output:vec!["text".into()]},max_output_tokens:8192}}
    fn ready(s:&BackendSelection)->serde_json::Value{serde_json::json!({"type":"ready","port":31337,"token":"x".repeat(64),"model":s.core_model(),"recipient":s.recipient,"providerID":s.provider_id,"modelAlias":s.model_alias,"modelID":s.model_id,"package":s.package,"credentialType":"api-key","credentialID":s.credential_id})}
    fn line(v:&serde_json::Value)->Vec<u8>{let mut b=serde_json::to_vec(v).unwrap();b.push(b'\n');b}
    #[test]fn only_exact_attested_credential_model_recipient_and_protocol_are_accepted(){let s=selected();s.validate().unwrap();let valid=ready(&s);assert!(parse_ready(&line(&valid),&s).is_ok());for key in ["providerID","modelAlias","modelID","recipient","package","model","credentialType","credentialID","type","token"]{let mut wrong=valid.clone();wrong[key]=serde_json::Value::String("wrong".into());assert!(parse_ready(&line(&wrong),&s).is_err(),"{key}");}let mut wrong=valid.clone();wrong["port"]=0.into();assert!(parse_ready(&line(&wrong),&s).is_err());let mut bad=valid.clone();bad["providerKey"]="fixture".into();assert!(parse_ready(&line(&bad),&s).is_err());assert!(parse_ready(&vec![b'x';MAX_CONTROL+1],&s).is_err());}
    #[test]fn identity_and_real_recipient_must_be_safe_and_image_capable(){let mut s=selected();s.recipient="http://127.0.0.1/v1".into();assert!(s.validate().is_err());s.recipient="https://fixture.invalid/v1?secret=x".into();assert!(s.validate().is_err());s=selected();s.capabilities.input=vec!["text".into()];assert!(s.validate().is_err());s=selected();s.package="@opencode/ai/providers/openai/responses".into();assert!(s.validate().is_err());s=selected();s.package="@opencode/ai/providers/deepinfra".into();assert!(s.validate().is_err());s.recipient="https://fixture.invalid/v1/openai".into();assert!(s.validate().is_ok());}
    #[test]fn actual_v2_metadata_is_projected_without_credentials_or_guesses(){
        let provider=serde_json::json!({"id":"test-gateway","name":"Synthetic provider","activation":"enabled","package":"@opencode/ai/providers/openai-compatible","integrationID":"test-integration","settings":{"baseURL":"https://fixture.invalid/v1"}});
        let model=serde_json::json!({"id":"alias","modelID":"upstream/vision","providerID":"test-gateway","type":"chat","enabled":true,"status":"active","package":"@opencode/ai/providers/openai-compatible","settings":{"baseURL":"https://fixture.invalid/v1"},"capabilities":{"input":["text/plain","image/png"],"output":["text/plain"]},"limit":{"context":100000,"output":8192}});
        let provisional=backend_from_v2_model(&model).unwrap();assert!(provisional.integration_id.is_none());let s=backend_provider_metadata(&provisional,&provider).unwrap();assert_eq!(s.recipient,"https://fixture.invalid/v1");assert_eq!(s.integration_id.as_deref(),Some("test-integration"));assert_eq!(s.model_id,"upstream/vision");assert_eq!(s.model_alias,"alias");
        let mut bad=provider.clone();bad["settings"]["apiKey"]="SYNTH_SECRET".into();assert!(backend_provider_metadata(&provisional,&bad).is_none());let mut bad=provider.clone();bad["headers"]=serde_json::json!({"x-custom":"value"});assert!(backend_provider_metadata(&provisional,&bad).is_none());let mut bad=model.clone();bad["package"]="unknown-package".into();assert!(backend_from_v2_model(&bad).is_none());let mut generic=provider.clone();generic["package"]="@opencode/ai/providers/openai".into();let mut chat=model.clone();chat["package"]="@opencode/ai/providers/openai/chat".into();let exact_chat=backend_from_v2_model(&chat).unwrap();assert!(backend_provider_metadata(&exact_chat,&generic).is_some());generic["settings"]["baseURL"]="https://different.invalid/v1".into();assert!(backend_provider_metadata(&exact_chat,&generic).is_none());chat["package"]="@opencode/ai/providers/openai".into();assert!(backend_from_v2_model(&chat).is_none());let mut bad=model.clone();bad["providerID"]="another".into();assert!(backend_provider_metadata(&backend_from_v2_model(&bad).unwrap(),&provider).is_none());let mut bad=model.clone();bad["capabilities"]["input"]=serde_json::json!(["text"]);assert!(backend_from_v2_model(&bad).is_none());
    }
    #[test]fn official_v2_info_inventory_and_integration_metadata_fail_closed(){
        assert!(exact_bridge_version(&serde_json::json!({"version":"2.4.5"})));assert!(!exact_bridge_version(&serde_json::json!({"version":"2.4.6"})));assert!(!exact_bridge_version(&serde_json::json!({})));
        let shape=serde_json::json!({"location":{"directory":"/fixture"},"data":{"id":"fixture-gateway","name":"Synthetic integration","methods":[],"connections":[{"type":"credential","id":"cred_fixture","label":"Fixture key","method":"key"}]}});
        assert_eq!(integration_credential_id(&shape,"fixture-gateway").as_deref(),Some("cred_fixture"));assert!(integration_credential_id(&shape,"different").is_none());let mut bad=shape.clone();bad["data"]["connections"][0]["method"]="oauth".into();assert!(integration_credential_id(&bad,"fixture-gateway").is_none());bad=shape.clone();bad["data"]["connections"][0]["status"]=serde_json::json!({"status":"needs_auth"});assert!(integration_credential_id(&bad,"fixture-gateway").is_none());bad=shape.clone();bad["data"]["connections"]=serde_json::json!([]);assert!(integration_credential_id(&bad,"fixture-gateway").is_none());let mut bad=shape.clone();let key=bad["data"]["connections"][0].clone();bad["data"]["connections"][0]["method"]="oauth".into();bad["data"]["connections"].as_array_mut().unwrap().push(key);assert!(integration_credential_id(&bad,"fixture-gateway").is_none());let mut bad=shape.clone();bad["data"]["connections"][0]["experimental"]=serde_json::json!({"identity":"shared"});assert!(integration_credential_id(&bad,"fixture-gateway").is_none());let mut bad=shape.clone();bad["data"]["connections"][0]["expiresAt"]=1.into();assert!(integration_credential_id(&bad,"fixture-gateway").is_none());
        let actual_shape=serde_json::json!({"location":{"directory":"/fixture"},"data":[{"id":"vision-alias","modelID":"upstream/vision","providerID":"fixture-gateway","type":"chat","package":"@opencode/ai/providers/openai-compatible","settings":{"baseURL":"http://127.0.0.1:8123/v1"},"capabilities":{"tools":false,"input":["text/plain","image/png"],"output":["text/plain"]},"limit":{"context":100000,"output":8192},"enabled":true,"status":"active"}]});
        assert!(bridge_candidates(&actual_shape).unwrap().is_empty());let mut synthetic=actual_shape.clone();synthetic["data"][0]["settings"]["baseURL"]="https://fixture.invalid/v1".into();let candidates=bridge_candidates(&synthetic).unwrap();assert_eq!(candidates.len(),1);assert_eq!(candidates["fixture-gateway/vision-alias"].model_id,"upstream/vision");let mut changed=synthetic["data"][0].clone();changed["settings"]["baseURL"]="https://different.invalid/v1".into();synthetic["data"].as_array_mut().unwrap().push(changed);assert!(bridge_candidates(&synthetic).unwrap().is_empty());assert!(bridge_candidates(&serde_json::json!({"models":[]})).is_err());
        let s=selected();let wrong=serde_json::json!({"type":"error","code":"api_key_connection_required"});assert!(parse_ready(&line(&wrong),&s).err().unwrap().contains("OAuth"));let secret=serde_json::json!({"type":"error","code":"SYNTH_SECRET"});assert!(!parse_ready(&line(&secret),&s).err().unwrap().contains("SYNTH_SECRET"));
    }
    #[test]fn missing_packaging_cannot_activate(){assert!(!packaged_available(Path::new("missing")));}
    #[test]
    #[cfg(target_os="linux")]
    fn full_manifest_rejects_modified_extra_link_and_non_executable_files(){
        use std::os::unix::fs::{symlink,PermissionsExt};
        let root=std::env::temp_dir().join(format!("freefall-manifest-fixture-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(root.join("runtime")).unwrap();let node=root.join("runtime/node");let entry=root.join("companion.mjs");fs::write(&node,b"synthetic runtime").unwrap();fs::set_permissions(&node,fs::Permissions::from_mode(0o755)).unwrap();fs::write(&entry,b"synthetic entry").unwrap();
        let manifest=format!("{}  runtime/node\n{}  companion.mjs\n",hash_file(&node).unwrap(),hash_file(&entry).unwrap());
        assert!(verified_bundle_from_manifest(&root,&manifest).is_ok());fs::set_permissions(&node,fs::Permissions::from_mode(0o644)).unwrap();assert!(verified_bundle_from_manifest(&root,&manifest).is_err());fs::set_permissions(&node,fs::Permissions::from_mode(0o755)).unwrap();fs::write(root.join("extra"),b"x").unwrap();assert!(verified_bundle_from_manifest(&root,&manifest).is_err());fs::remove_file(root.join("extra")).unwrap();fs::remove_file(&entry).unwrap();symlink(&node,&entry).unwrap();assert!(verified_bundle_from_manifest(&root,&manifest).is_err());fs::remove_file(&entry).unwrap();fs::write(&entry,b"modified").unwrap();assert!(verified_bundle_from_manifest(&root,&manifest).is_err());fs::remove_dir_all(root).unwrap();
    }
    #[test]
    #[cfg(all(any(target_os="linux",windows),target_arch="x86_64",freefall_packaged_opencode))]
    fn exact_packaged_helper_manifest_verifies_all_resources(){
        let root=Path::new(env!("FREEFALL_OPENCODE_RESOURCE"));assert!(packaging_declared());let manifest=PACKAGED_MANIFEST.unwrap();assert!(manifest.lines().count()>7000);let _=verified_bundle_from_manifest(root,manifest).expect("Packaged companion ACL and exact manifest");assert!(portable_packaging_declared());let (_,cli,helper)=portable_bundle_paths(root).expect("Exact managed runtime packaging");assert!(cli.is_file()&&helper.is_file());
    }
    #[test]
    #[cfg(target_os="linux")]
    fn synthetic_child_readiness_is_bound_to_consumed_consent_and_stop_reaps_it(){
        use crate::bridge_consent::{RemoteConsent,REMOTE_CHALLENGE};
        let root=std::env::temp_dir().join(format!("freefall-bridge-fixture-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();let db=root.join("fixture.db");fs::write(&db,b"synthetic,no credentials").unwrap();let entry=root.join("companion.mjs");let s=selected();
        let json=serde_json::to_string(&ready(&s)).unwrap();fs::write(&entry,format!("IFS= read -r message || exit 1\nprintf '%s\\n' '{}'\nwhile IFS= read -r message; do :; done\n",json)).unwrap();
        let mut latch=RemoteConsent::default();let now=Instant::now();latch.begin(now).unwrap();assert!(latch.consume().is_err());latch.answer(REMOTE_CHALLENGE,true,now).unwrap();let permit=latch.consume().unwrap();
        let mut child=start_verified(VerifiedBundle{node:PathBuf::from("/bin/sh"),entry:entry.clone()},&db,&s,permit,||false).unwrap();
        let env=child.provider_env();assert!(env.contains(&("FREEFALL_PROVIDER".into(),"openai-compatible:test-gateway/alias".into())));assert!(env.contains(&("FREEFALL_OPENAI_COMPATIBLE_BASE_URL".into(),"http://127.0.0.1:31337/v1".into())));assert!(!child.exited());child.stop();assert!(child.exited());drop(child);
        let mut bad=ready(&s);bad["modelID"]="other".into();let json=serde_json::to_string(&bad).unwrap();fs::write(&entry,format!("IFS= read -r message || exit 1\nprintf '%s\\n' '{}'\nwhile IFS= read -r message; do :; done\n",json)).unwrap();let mut latch=RemoteConsent::default();latch.begin(now).unwrap();latch.answer(REMOTE_CHALLENGE,true,now).unwrap();let permit=latch.consume().unwrap();assert!(start_verified(VerifiedBundle{node:PathBuf::from("/bin/sh"),entry},&db,&s,permit,||false).is_err());fs::remove_dir_all(root).unwrap();
    }
}
