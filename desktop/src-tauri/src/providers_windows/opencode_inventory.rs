use super::*;
use crate::opencode_bridge::{self,BackendSelection};

const MAX_CATALOG_BYTES:u64=32*1024*1024;
const MAX_CATALOG_MODELS:usize=20000;
const LIVE_RETRY:Duration=Duration::from_secs(300);

#[derive(Clone,Default)]
struct Catalog {
    data:Value,
    refs:std::collections::BTreeSet<String>,
    live:HashSet<String>,
    source:String,
}
#[derive(Default)]
struct InventoryState {
    server:Option<Catalog>,
    cli:Option<Catalog>,
    last_cli:Option<Instant>,
    cli_busy:bool,
    profiles:Vec<ImportedProfile>,
    cli_status:String,
    bridge_models:std::collections::BTreeMap<String,BackendSelection>,
    bridge_port:Option<u16>,
    selected_bridge:Option<BridgeSnapshot>,
}
static STATE:OnceLock<Mutex<InventoryState>>=OnceLock::new();
fn state()->&'static Mutex<InventoryState>{STATE.get_or_init(||Mutex::new(InventoryState::default()))}

#[derive(Clone,PartialEq,Eq)]
pub struct BridgeSnapshot {pub settings:ProviderSettings,pub selection:BackendSelection,pub port:u16}

pub fn clear_bridge_selection(){if let Ok(mut cache)=state().lock(){cache.selected_bridge=None;}}

pub fn bridge_selection(settings:&ProviderSettings)->Result<BridgeSnapshot,String>{
    let cache=state().lock().map_err(|_|"OpenCode inventory is busy.")?;
    let chosen=cache.selected_bridge.as_ref().filter(|s|&s.settings==settings).ok_or("Reselect this exact model from a verified running OpenCode V2 service.")?;
    if cache.bridge_port!=Some(chosen.port)||cache.bridge_models.get(&chosen.selection.core_model())!=Some(&chosen.selection){return Err("OpenCode model metadata changed. Refresh and reselect the model.".into());}
    Ok(chosen.clone())
}

async fn probe_bridge_models(port:u16)->Result<std::collections::BTreeMap<String,BackendSelection>,String>{
    let client=reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).connect_timeout(Duration::from_millis(300)).timeout(Duration::from_secs(3)).build().map_err(|_|"Could not initialize the local OpenCode connection.")?;
    let info=local_json(&client,port,"/api/info").await?;
    if !opencode_bridge::exact_bridge_version(&info){return Err("Saved-key reuse requires a verified compatible OpenCode V2.4.5 service.".into());}
    let models=local_json(&client,port,"/api/model").await?;
    opencode_bridge::bridge_candidates(&models)
}

async fn reverify_bridge_metadata(port:u16,expected:&BackendSelection)->Result<BackendSelection,String>{
    let fresh=probe_bridge_models(port).await?;
    if fresh.get(&expected.core_model())!=Some(expected){return Err("OpenCode model or recipient changed. Rescan and reselect it before starting.".into());}
    let client=reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).connect_timeout(Duration::from_millis(300)).timeout(Duration::from_secs(3)).build().map_err(|_|"Could not initialize the local OpenCode connection.")?;
    let provider=&expected.provider_id;
    if provider.is_empty()||provider.len()>120||!provider.bytes().all(|c|c.is_ascii_alphanumeric()||b"-_.@+".contains(&c)){return Err("OpenCode did not provide a valid provider identity.".into());}
    let metadata=local_json(&client,port,&format!("/api/provider/{provider}")).await?;
    let mut selection=metadata.get("data").and_then(|v|opencode_bridge::backend_provider_metadata(expected,v)).ok_or("OpenCode did not provide compatible exact provider metadata. No task started.")?;
    let integration=selection.integration_id.as_deref().unwrap_or(&selection.provider_id);
    if integration.is_empty()||integration.len()>120||!integration.bytes().all(|c|c.is_ascii_alphanumeric()||b"-_.@+".contains(&c)){return Err("OpenCode did not provide a valid credential integration identity.".into());}
    let metadata=local_json(&client,port,&format!("/api/integration/{integration}")).await?;
    selection.credential_id=Some(opencode_bridge::integration_credential_id(&metadata,integration).ok_or("OpenCode does not report an exact active saved API-key connection for this model. OAuth and external credentials are not supported.")?);selection.validate()?;
    Ok(selection)
}
pub async fn reverify_bridge_selection(snapshot:&BridgeSnapshot)->Result<BackendSelection,String>{
    let selection=reverify_bridge_metadata(snapshot.port,&snapshot.selection).await?;
    if bridge_selection(&snapshot.settings)?!=*snapshot{return Err("OpenCode selection changed while checking the recipient.".into());}
    Ok(selection)
}

fn read_metadata(path:&Path,limit:u64)->Result<Option<String>,String>{
    let real=match path.canonicalize(){Ok(p)=>p,Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(None),Err(_)=>return Err("Could not inspect the OpenCode metadata file.".into())};
    let filename=real.file_name().and_then(|s|s.to_str()).unwrap_or_default().to_ascii_lowercase();
    if matches!(filename.as_str(),"auth.json"|"credentials.json"|"service.json"|".env"|"opencode.db"){return Err("OpenCode auth and service files are not scanned.".into());}
    let mut opts=OpenOptions::new();opts.read(true);
    #[cfg(unix)] {use std::os::unix::fs::OpenOptionsExt;opts.custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK);}
    let f=opts.open(&real).map_err(|_|"Could not open the OpenCode metadata file.")?;
    let meta=f.metadata().map_err(|_|"Could not inspect the OpenCode metadata file.")?;
    if !meta.is_file()||meta.len()>limit{return Err("OpenCode metadata is not a bounded regular file.".into());}
    let mut bytes=Vec::new();f.take(limit+1).read_to_end(&mut bytes).map_err(|_|"Could not read the OpenCode metadata file.")?;
    if bytes.len() as u64>limit{return Err("OpenCode metadata exceeds the scan size limit.".into());}
    String::from_utf8(bytes).map(|s|Some(s.trim_start_matches('\u{feff}').to_owned())).map_err(|_|"OpenCode metadata must be UTF-8.".into())
}
fn merge(to:&mut Value,from:Value){
    match (to,from){
        (Value::Object(a),Value::Object(b))=>for(k,v)in b{merge(a.entry(k).or_insert(Value::Null),v)},
        (a,b)=>*a=b,
    }
}
fn compact_config(value:&Value)->Value{
    let mut out=serde_json::Map::new();
    for key in ["model","small_model","smallModel"]{if let Some(v)=value.get(key).and_then(Value::as_str).filter(|v|metadata_id(v.split('#').next().unwrap_or_default())){out.insert(key.into(),Value::String(v.into()));}}
    for key in ["enabled_providers","disabled_providers"]{if let Some(v)=value.get(key).and_then(Value::as_array){out.insert(key.into(),Value::Array(v.iter().filter(|v|v.as_str().is_some_and(metadata_id)).cloned().collect()));}}
    for key in ["agent","agents"]{if let Some(v)=value.get(key).and_then(Value::as_object){let agents:serde_json::Map<String,Value>=v.iter().filter_map(|(id,agent)|{let model=agent.get("model").and_then(Value::as_str)?;if !metadata_id(id)||!metadata_id(model.split('#').next().unwrap_or_default()){return None;}Some((id.clone(),serde_json::json!({"model":model}))) }).collect();out.insert(key.into(),Value::Object(agents));}}
    if let Some(port)=value.pointer("/server/port").and_then(Value::as_u64).filter(|v|(1..=65535).contains(v)){out.insert("server".into(),serde_json::json!({"port":port}));}
    let mut providers=serde_json::json!({});
    for key in ["provider","providers"]{
        if let Some(map)=value.get(key).and_then(Value::as_object){
            for(id,def)in map{if !metadata_id(id)||id.contains('/')||!def.is_object(){continue;}
                let mut projected=projected_fields(def,false);
                if key=="providers"&&def.get("package").is_none()&&def.get("npm").is_none()&&def.get("canonical").is_none()&&(def.pointer("/discovery/format").and_then(Value::as_str)==Some("openai")||def.get("models").and_then(Value::as_object).is_some_and(|m|!m.is_empty()))&&def.pointer("/settings/baseURL").is_some(){projected["implicitCompatible"]=Value::Bool(true);}
                if has_custom_request(def){projected["manualSetup"]=Value::Bool(true);}
                if let Some(models)=def.get("models").and_then(Value::as_object){for(model,v)in models{
                    if !metadata_id(model){continue;}
                    let mut m=projected_fields(v,true);
                    if has_custom_request(v)||v.get("modelID").or_else(||v.get("id")).is_some_and(|s|s.as_str().is_none_or(|s|!metadata_id(s))){m["manualSetup"]=Value::Bool(true);}
                    projected["models"][model]=m;
                }}
                merge(&mut providers[id],projected);
            }
        }
    }
    out.insert("providers".into(),providers);
    Value::Object(out)
}
fn has_custom_request(value:&Value)->bool{
    ["headers","body"].into_iter().any(|key|value.get(key).or_else(||value.get("settings").and_then(|v|v.get(key))).or_else(||value.get("options").and_then(|v|v.get(key))).is_some_and(|v|v.as_object().is_some_and(|o|!o.is_empty())))
}
fn read_sources(sources:&[(String,PathBuf)],inline:Option<String>)->(Value,Vec<String>,Vec<String>,bool){
    let mut data=serde_json::json!({});let mut labels=Vec::new();let mut warnings=Vec::new();let mut found=false;let mut seen=HashSet::new();
    for (label,path) in sources {
        if let Ok(real)=path.canonicalize(){if !seen.insert(real){continue;}}
        match read_metadata(path,MAX_CONFIG_BYTES){
            Ok(None)=>{},
            Ok(Some(text))=>{found=true;match json5::from_str::<Value>(&text){
                Ok(v) if v.is_object()=>{merge(&mut data,compact_config(&v));labels.push(label.clone());},
                _=>warnings.push(format!("{label}: Could not parse the OpenCode JSON/JSONC configuration.")),
            }},
            Err(e)=>{found=true;warnings.push(format!("{label}: {e}"));}
        }
    }
    if let Some(text)=inline{found=true;if text.len() as u64<=MAX_CONFIG_BYTES{
        if let Ok(v)=json5::from_str::<Value>(&text){if v.is_object(){merge(&mut data,compact_config(&v));labels.push("OPENCODE_CONFIG_CONTENT".into());}else{warnings.push("OpenCode inline configuration is not an object.".into());}}
        else{warnings.push("Could not parse OpenCode inline configuration.".into());}
    }else{warnings.push("OpenCode inline configuration exceeds the scan size limit.".into());}}
    (data,labels,warnings,found)
}
fn add_dir(out:&mut Vec<(String,PathBuf)>,label:&str,dir:&Path){
    for filename in ["opencode.json","opencode.jsonc"]{
        let name=if label.is_empty(){filename.into()}else{format!("{label}/{filename}")};
        out.push((name,dir.join(filename)));
    }
}
fn xdg(var:&str,fallback:PathBuf)->PathBuf{env::var_os(var).map(PathBuf::from).filter(|p|p.is_absolute()).unwrap_or(fallback)}
fn config_sources(home:&Path)->Vec<(String,PathBuf)>{
    let mut sources=Vec::new();let home_config=home.join(".config/opencode");let global=xdg("XDG_CONFIG_HOME",home.join(".config")).join("opencode");
    if global!=home_config{add_dir(&mut sources,"Home configuration",&home_config);}
    add_dir(&mut sources,"Global configuration",&global);
    if let Some(path)=env::var_os("OPENCODE_CONFIG").map(PathBuf::from).filter(|p|p.is_absolute()){sources.push(("OPENCODE_CONFIG".into(),path));}
    if let Some(dir)=env::var_os("OPENCODE_CONFIG_DIR").map(PathBuf::from).filter(|p|p.is_absolute()){add_dir(&mut sources,"OPENCODE_CONFIG_DIR",&dir);}
    #[cfg(target_os="linux")] add_dir(&mut sources,"System configuration",Path::new("/etc/opencode"));
    #[cfg(target_os="macos")] add_dir(&mut sources,"System configuration",Path::new("/Library/Application Support/opencode"));
    #[cfg(target_os="windows")] if let Some(dir)=env::var_os("ProgramData"){add_dir(&mut sources,"System configuration",&PathBuf::from(dir).join("opencode"));}
    sources
}
fn safe_endpoint(raw:&Value)->Value{
    let Some(s)=raw.as_str() else{return Value::Null;};
    if s.contains(['{','}','%'])||looks_like_secret(s){return Value::Null;}
    match checked_url(s){Ok(url) if safe_opencode_path(url.path())=>Value::String(url.as_str().trim_end_matches('/').into()),_=>Value::Null}
}
fn projected_fields(value:&Value,model:bool)->Value{
    let mut out=serde_json::Map::new();
    if let Some(name)=metadata_name(value.get("name")){out.insert("name".into(),Value::String(name));}
    for key in ["package","npm","modelID","id","canonical"]{
        if let Some(s)=value.get(key).and_then(Value::as_str).filter(|s|metadata_id(s)){out.insert(key.into(),Value::String(s.into()));}
    }
    if let Some(legacy)=value.get("provider").and_then(Value::as_object){if let Some(pkg)=legacy.get("npm").and_then(Value::as_str).filter(|s|metadata_id(s)){out.insert("npm".into(),Value::String(pkg.into()));}}
    if let Some(api)=value.get("api").filter(|v|v.is_object()){
        if let Some(s)=api.get("npm").and_then(Value::as_str).filter(|s|metadata_id(s)){out.insert("npm".into(),Value::String(s.into()));}
        if model{if let Some(s)=api.get("id").and_then(Value::as_str).filter(|s|metadata_id(s)){out.insert("modelID".into(),Value::String(s.into()));}}
    }
    if model&&value.pointer("/api/chat-completions/path").is_some_and(|p|p.as_str()!=Some("/chat/completions")){out.insert("manualSetup".into(),Value::Bool(true));}
    let protocol_api=if model{value.pointer("/api/chat-completions").filter(|v|v.get("base_url").is_some()&&v.get("path").is_none_or(|p|p.as_str()==Some("/chat/completions")))}else{None};
    if let Some(api)=protocol_api{if value.get("package").is_none()&&value.get("npm").is_none(){
        let native=api.pointer("/sdk/opencodeai").and_then(Value::as_str).filter(|p|metadata_id(p));
        let legacy=api.pointer("/sdk/aisdk").and_then(Value::as_str).filter(|p|matches!(*p,"@ai-sdk/openai"|"@ai-sdk/openai-compatible")||upstream_chat_package(p).is_some());
        if let Some(pkg)=native.or(legacy){out.insert("package".into(),Value::String(pkg.into()));out.insert("protocol".into(),Value::String("chat-completions".into()));}
    }}
    let endpoint=value.pointer("/settings/baseURL").or_else(||value.pointer("/options/baseURL")).or_else(||value.pointer("/api/url").filter(|v|v.as_str()!=Some(""))).or_else(||value.pointer("/provider/api")).or_else(||value.get("api").filter(|v|v.is_string())).or_else(||protocol_api.and_then(|v|v.get("base_url")));
    if let Some(v)=endpoint{out.insert("settings".into(),serde_json::json!({"baseURL":safe_endpoint(v)}));}
    for key in ["enabled","disabled"]{if let Some(b)=value.get(key).and_then(Value::as_bool){out.insert(key.into(),Value::Bool(b));}}
    if value.get("activation").and_then(Value::as_str)==Some("disabled")||value.get("status").and_then(Value::as_str)==Some("deprecated"){out.insert("disabled".into(),Value::Bool(true));}
    if model{if let Some(vision)=model_vision(value){out.insert("vision".into(),Value::Bool(vision));}
        if value.get("body").and_then(Value::as_object).is_some_and(|o|!o.is_empty()) || value.get("headers").and_then(Value::as_object).is_some_and(|o|o.keys().any(|k|!k.eq_ignore_ascii_case("authorization"))){out.insert("manualSetup".into(),Value::Bool(true));}
        if value.get("providerID").and_then(Value::as_str)==Some("opencode")&&(value.get("cost").and_then(Value::as_array).is_some_and(|cost|!cost.iter().any(|v|v.get("input").and_then(Value::as_f64).is_some_and(|n|n>0.0)))||value.get("cost").filter(|v|v.is_object()).is_some_and(|cost|cost.get("input").and_then(Value::as_f64)==Some(0.0)&&cost.get("output").and_then(Value::as_f64)==Some(0.0))){out.insert("openCodeFree".into(),Value::Bool(true));}
    }
    Value::Object(out)
}
fn add_catalog_model(c:&mut Catalog,provider:&str,model:&str,provider_data:Option<&Value>,model_data:Option<&Value>,live:bool){
    if c.refs.len()>=MAX_CATALOG_MODELS||!metadata_id(provider)||provider.contains('/')||!metadata_id(model){return;}
    let reference=format!("{provider}/{model}");
    if let Some(value)=provider_data{merge(&mut c.data["providers"][provider],projected_fields(value,false));}
    if let Some(value)=model_data{merge(&mut c.data["providers"][provider]["models"][model],projected_fields(value,true));}
    else if c.data["providers"][provider]["models"][model].is_null(){c.data["providers"][provider]["models"][model]=serde_json::json!({});}
    if live{c.live.insert(reference.clone());}
    c.refs.insert(reference);
}
fn public_catalog(body:&str)->Result<Catalog,String>{
    let data:Value=serde_json::from_str(body).map_err(|_|"Could not parse OpenCode's cached public model catalog.")?;
    let map=data.as_object().ok_or("Unsupported OpenCode public catalog format.")?;
    let mut catalog=Catalog{source:"OpenCode public cache".into(),..Default::default()};
    for (id,provider) in map{
        if let Some(models)=provider.get("models").and_then(Value::as_object){
            for (model,value) in models{add_catalog_model(&mut catalog,id,model,Some(provider),Some(value),false);}
        }
    }
    if catalog.refs.is_empty(){return Err("OpenCode's public catalog contains no model metadata.".into());}
    Ok(catalog)
}
fn scan_public_cache(home:&Path,warnings:&mut Vec<String>)->Option<Catalog>{
    let path=xdg("XDG_CACHE_HOME",home.join(".cache")).join("opencode/models.json");
    match read_metadata(&path,MAX_CATALOG_BYTES){
        Ok(Some(text))=>match public_catalog(&text){Ok(c)=>Some(c),Err(e)=>{warnings.push(e);None}},
        Ok(None)=>None,
        Err(e)=>{warnings.push(e);None}
    }
}
fn v1_catalog(data:&Value)->Result<Catalog,String>{
    let all=data.get("all").and_then(Value::as_array).ok_or("OpenCode V1 returned an unsupported model catalog.")?;
    let connected:HashSet<_>=data.get("connected").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    let mut c=Catalog{source:"Running OpenCode server".into(),..Default::default()};
    for provider in all{if let (Some(id),Some(models))=(provider.get("id").and_then(Value::as_str),provider.get("models").and_then(Value::as_object)){
        if connected.contains(id){for(model,value)in models{add_catalog_model(&mut c,id,model,Some(provider),Some(value),true);}}
    }}
    Ok(c)
}
fn v2_catalog(data:&Value)->Result<Catalog,String>{
    let models=data.get("data").and_then(Value::as_array).or_else(||data.as_array()).ok_or("OpenCode V2 returned an unsupported model catalog.")?;
    let mut c=Catalog{source:"Running OpenCode server".into(),..Default::default()};
    for value in models{if let (Some(provider),Some(id))=(value.get("providerID").and_then(Value::as_str),value.get("id").and_then(Value::as_str)){
        if value.get("type").and_then(Value::as_str).is_some_and(|v|v!="chat")||value.get("enabled").and_then(Value::as_bool)==Some(false){continue;}
        add_catalog_model(&mut c,provider,id,None,Some(value),value.get("enabled").and_then(Value::as_bool)!=Some(false));
    }}
    Ok(c)
}
async fn local_json(client:&reqwest::Client,port:u16,path:&str)->Result<Value,String>{
    let url=format!("http://127.0.0.1:{port}{path}");
    let mut response=client.get(url).header("Accept","application/json").send().await.map_err(|_|"No local OpenCode server answered.")?;
    if response.status().as_u16()==401||response.status().as_u16()==403{return Err("OpenCode's local server requires sign-in; use the installed OpenCode model list.".into());}
    if !response.status().is_success(){return Err("The local OpenCode server did not expose a compatible catalog.".into());}
    if response.content_length().is_some_and(|n|n>MAX_CATALOG_BYTES){return Err("OpenCode model catalog exceeds the scan size limit.".into());}
    let mut bytes=Vec::new();while let Some(chunk)=response.chunk().await.map_err(|_|"Could not read the OpenCode model catalog.")?{
        if bytes.len().saturating_add(chunk.len())>MAX_CATALOG_BYTES as usize{return Err("OpenCode model catalog exceeds the scan size limit.".into());}
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_|"The local server did not return an OpenCode JSON catalog.".into())
}
async fn probe_server(port:u16)->Result<Catalog,String>{
    let client=reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).connect_timeout(Duration::from_millis(300)).timeout(Duration::from_secs(3)).build().map_err(|_|"Could not initialize the local OpenCode connection.")?;
    if let Ok(health)=local_json(&client,port,"/global/health").await{
        if health.get("healthy").and_then(Value::as_bool)==Some(true)&&health.get("version").and_then(Value::as_str).is_some(){return v1_catalog(&local_json(&client,port,"/provider").await?);}
    }
    let info=local_json(&client,port,"/api/info").await?;
    if info.get("version").and_then(Value::as_str).is_none()&&info.pointer("/server/version").and_then(Value::as_str).is_none(){return Err("No verified local OpenCode service was found.".into());}
    v2_catalog(&local_json(&client,port,"/api/model").await?)
}
fn cli_catalog(text:&str)->Result<Catalog,String>{
    let mut c=Catalog{source:"Installed OpenCode model list".into(),..Default::default()};let mut seen=HashSet::new();
    for line in text.lines(){
        let line=line.trim();if let Some((provider,model))=line.split_once('/'){
            if metadata_id(provider)&&!provider.contains('/')&&metadata_id(model)&&seen.insert(line.to_owned()){add_catalog_model(&mut c,provider,model,None,None,true);}
        }
    }
    if c.refs.is_empty(){return Err("Installed OpenCode returned no model names.".into());}Ok(c)
}
fn cli_verbose_v1(text:&str)->Result<Catalog,String>{
    let mut c=Catalog{source:"Installed OpenCode model list".into(),..Default::default()};
    let mut lines=text.lines().peekable();
    while let Some(line)=lines.next(){
        let Some((provider,model))=line.trim().split_once('/') else{continue;};
        if !metadata_id(provider)||provider.contains('/')||!metadata_id(model)||lines.peek().copied()!=Some("{"){continue;}
        let mut block=String::new();
        for line in lines.by_ref(){block.push_str(line);block.push('\n');if line=="}"{break;}if block.len()>MAX_CONFIG_BYTES as usize{return Err("Installed OpenCode model list exceeds the scan size limit.".into());}}
        let Ok(value)=serde_json::from_str::<Value>(&block) else{continue;};
        if value.get("providerID").and_then(Value::as_str)==Some(provider)&&value.get("id").and_then(Value::as_str)==Some(model){add_catalog_model(&mut c,provider,model,None,Some(&value),true);}
    }
    if c.refs.is_empty(){return Err("Installed OpenCode returned no model names.".into());}Ok(c)
}
fn installed_major(version:&str)->Option<u32>{
    version.split_whitespace().rev().find_map(|token|{
        let mut parts=token.trim_start_matches('v').split('.');
        let major=parts.next()?.parse::<u32>().ok()?;
        parts.next()?.parse::<u32>().ok()?;
        Some(major)
    })
}
#[cfg(unix)]
fn installed_models(home:&Path)->Result<Catalog,String>{
    let mut dirs=vec![home.join(".opencode/bin"),home.join(".local/bin"),home.join(".nix-profile/bin")];dirs.extend(codex_dirs(home));
    let binary=dirs.into_iter().map(|dir|dir.join("opencode")).find(|path|trusted_codex(path)).ok_or("No trusted installed OpenCode executable was found.")?;
    if let Ok(version)=read_cli(&binary,home,&["--version"],Duration::from_secs(5),4096){
        let major=installed_major(&version);
        if major.is_some_and(|v|v>=2){
            let available=read_cli(&binary,home,&["models"],Duration::from_secs(18),MAX_CONFIG_BYTES as usize*4).ok().and_then(|output|cli_catalog(&output).ok());
            if let Ok(output)=read_cli(&binary,home,&["api","GET","/api/model"],Duration::from_secs(18),MAX_CATALOG_BYTES as usize){
                if let Ok(value)=serde_json::from_str::<Value>(&output){if let Ok(mut catalog)=v2_catalog(&value){
                    if !catalog.refs.is_empty(){
                        if let Some(available)=available{catalog.refs.extend(available.refs);catalog.live.extend(available.live);}
                        catalog.source="Installed OpenCode model list".into();return Ok(catalog);
                    }
                }}
            }
            if let Some(available)=available{return Ok(available);}
        }else if major==Some(1){
            if let Ok(output)=read_cli(&binary,home,&["models","--verbose"],Duration::from_secs(18),MAX_CATALOG_BYTES as usize){if let Ok(catalog)=cli_verbose_v1(&output){return Ok(catalog);}}
        }
    }
    cli_catalog(&read_cli(&binary,home,&["models"],Duration::from_secs(35),MAX_CONFIG_BYTES as usize*4)?)
}
#[cfg(unix)]
pub(super) fn read_cli(binary:&Path,home:&Path,args:&[&str],timeout:Duration,max_bytes:usize)->Result<String,String>{
    use std::{os::{fd::AsRawFd,unix::process::CommandExt},process::{Command,Stdio}};
    let mut command=Command::new(binary);command.args(args).current_dir(home).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).env("NO_COLOR","1").env("TERM","dumb").process_group(0);
    let mut child=command.spawn().map_err(|_|"Could not open the installed OpenCode model list.")?;
    let pid=child.id() as i32;
    let mut stdout=child.stdout.take().ok_or("Could not read the installed OpenCode model list.")?;
    let fd=stdout.as_raw_fd();let flags=unsafe{libc::fcntl(fd,libc::F_GETFL)};
    if flags<0||unsafe{libc::fcntl(fd,libc::F_SETFL,flags|libc::O_NONBLOCK)}<0{let _=child.kill();let _=child.wait();return Err("Could not read the installed OpenCode model list.".into());}
    let result=(||->Result<String,String>{
        let start=Instant::now();let mut bytes=Vec::new();let mut chunk=[0u8;8192];let mut ended=None;
        loop {
            let mut eof=false;
            match stdout.read(&mut chunk){Ok(0)=>eof=true,Ok(n)=>{if bytes.len()+n>max_bytes{return Err("Installed OpenCode model list exceeds the scan size limit.".into());}bytes.extend_from_slice(&chunk[..n]);},Err(e) if e.kind()==std::io::ErrorKind::WouldBlock=>{},Err(_)=>return Err("Could not read the installed OpenCode model list.".into())}
            if ended.is_none(){ended=child.try_wait().map_err(|_|"Could not monitor the installed OpenCode model list.")?;}
            if let Some(status)=ended{if eof {if !status.success(){return Err("Installed OpenCode could not list models. OpenCode may need its own sign-in or setup.".into());}return String::from_utf8(bytes).map_err(|_|"Installed OpenCode returned invalid model metadata.".into());}}
            if start.elapsed()>timeout{return Err("Installed OpenCode model list timed out. Rescan to retry.".into());}
            std::thread::sleep(Duration::from_millis(10));
        }
    })();
    if result.is_err()&&child.try_wait().ok().flatten().is_none(){unsafe{libc::kill(-pid,libc::SIGKILL);}let _=child.wait();}
    result
}
#[cfg(not(unix))]
fn installed_models(_: &Path)->Result<Catalog,String>{Err("Installed OpenCode CLI discovery is not available on this platform.".into())}

fn inventory(data:Value,labels:Vec<String>,mut warnings:Vec<String>,found:bool,public:Option<&Catalog>,server:Option<&Catalog>,cli:Option<&Catalog>,live_status:String)->OpenCodeImport{
    let static_profiles=parse_opencode_value(&data,&[],MAX_CATALOG_MODELS,&mut Vec::new()).unwrap_or_default();
    let static_refs:HashSet<_>=static_profiles.iter().map(|p|format!("{}/{}",p.original_provider,p.original_model)).collect();
    let mut merged=serde_json::json!({});let mut extra:std::collections::BTreeSet<String>=static_refs.iter().cloned().collect();
    for c in [server,cli].into_iter().flatten(){extra.extend(c.live.iter().cloned());}
    if let Some(cache)=public{
        for reference in &extra{
            let Some((id,model))=reference.split_once('/') else{continue;};
            if let Some(provider)=cache.data.get("providers").and_then(|v|v.get(id)){
                let metadata=Value::Object(provider.as_object().into_iter().flatten().filter(|(k,_)|k.as_str()!="models").map(|(k,v)|(k.clone(),v.clone())).collect());
                merge(&mut merged["providers"][id],metadata);
                if let Some(value)=provider.get("models").and_then(|v|v.get(model)){merge(&mut merged["providers"][id]["models"][model],value.clone());}
            }
        }
    }
    for c in [server,cli].into_iter().flatten(){merge(&mut merged,c.data.clone());}
    let extra:Vec<_>=extra.into_iter().collect();
    if let Some(defs)=data.get("providers").and_then(Value::as_object){for(id,def) in defs{
        if let Some(models)=merged.get_mut("providers").and_then(|v|v.get_mut(id)).and_then(|v|v.get_mut("models")).and_then(Value::as_object_mut){
            for (mid,model) in models{
                let explicit=def.get("models").and_then(|v|v.get(mid));
                if let Some(base)=def.pointer("/settings/baseURL"){if explicit.and_then(|v|v.pointer("/settings/baseURL")).is_none(){model["settings"]["baseURL"]=base.clone();}}
                if def.get("package").or_else(||def.get("npm")).is_some()&&explicit.and_then(|v|v.get("package").or_else(||v.get("npm"))).is_none(){if let Some(fields)=model.as_object_mut(){for key in ["package","npm","protocol"]{fields.remove(key);}}}
            }
        }
    }}
    merge(&mut merged,data);
    let mut profiles=parse_opencode_value(&merged,&extra,MAX_CATALOG_MODELS,&mut warnings).unwrap_or_default();
    for profile in &mut profiles{
        let reference=format!("{}/{}",profile.original_provider,profile.original_model);
        let explicit=static_refs.contains(&reference);
        if explicit{profile.sources.extend(labels.iter().cloned());}
        for c in [public,server,cli].into_iter().flatten(){if c.refs.contains(&reference){profile.sources.push(c.source.clone());}if c.live.contains(&reference){profile.listed_live=true;}}
        profile.catalog_only=false;
    }
    profiles.retain(|p|static_refs.contains(&format!("{}/{}",p.original_provider,p.original_model))||p.listed_live);
    if profiles.is_empty(){warnings.push("No OpenCode models found. Enable the installed OpenCode model list or check your OpenCode configuration.".into());}
    else if !profiles.iter().any(|p|p.listed_live){warnings.push("Only explicitly configured models are available. Enable the installed OpenCode model list to see connected models.".into());}
    OpenCodeImport{found:found||!profiles.is_empty(),source:"OpenCode model inventory".into(),profiles,warnings,live_status}
}
#[cfg(test)]
pub(super) fn scan_opencode_dir(dir:&Path)->OpenCodeImport{
    let mut sources=Vec::new();add_dir(&mut sources,"",dir);
    let(data,labels,warnings,found)=read_sources(&sources,None);
    inventory(data,labels,warnings,found,None,None,None,String::new())
}
#[tauri::command]
pub async fn preview_opencode_import(app:AppHandle,live:Option<bool>,force:Option<bool>)->Result<OpenCodeImport,String>{
    let home=app.path().home_dir().map_err(|_|"Could not locate the home folder.")?;
    let (data,labels,mut warnings,found)=read_sources(&config_sources(&home),env::var("OPENCODE_CONFIG_CONTENT").ok());
    let public=scan_public_cache(&home,&mut warnings);
    let port=data.pointer("/server/port").and_then(Value::as_u64).filter(|v|(1..=65535).contains(v)).unwrap_or(4096) as u16;
    let server_result=probe_server(port).await;
    let bridge_models=if opencode_bridge::saved_key_packaging_declared(){probe_bridge_models(port).await.unwrap_or_default()}else{std::collections::BTreeMap::new()};
    let server_status;
    {
        let mut cache=state().lock().map_err(|_|"OpenCode inventory is busy.")?;
        match server_result{Ok(c)=>{server_status="Running OpenCode model catalog read.".into();cache.server=Some(c);},Err(e)=>{server_status=e;cache.server=None;}}
    }
    let try_cli=if live==Some(true){
        let mut cache=state().lock().map_err(|_|"OpenCode inventory is busy.")?;
        if !cache.cli_busy&&(force==Some(true)||cache.last_cli.is_none_or(|t|t.elapsed()>=LIVE_RETRY)){
            cache.cli_busy=true;cache.last_cli=Some(Instant::now());true
        }else{false}
    }else{false};
    if try_cli{
        let result=tauri::async_runtime::spawn_blocking(move||installed_models(&home)).await;
        let mut cache=state().lock().map_err(|_|"OpenCode inventory is busy.")?;
        cache.cli_busy=false;
        match result{Ok(Ok(c))=>{cache.cli=Some(c);cache.cli_status="Installed OpenCode model list read.".into();},Ok(Err(e))=>{cache.cli=None;cache.cli_status=e;},Err(_)=>{cache.cli=None;cache.cli_status="Installed OpenCode model scan failed.".into();}}
    }
    let mut cache=state().lock().map_err(|_|"OpenCode inventory is busy.")?;
    let live_status=if live==Some(true)&&!cache.cli_status.is_empty(){cache.cli_status.clone()}else{server_status};
    let result=inventory(data,labels,warnings,found,public.as_ref(),cache.server.as_ref(),if live==Some(true){cache.cli.as_ref()}else{None},live_status);
    cache.bridge_port=if bridge_models.is_empty(){None}else{Some(port)};
    cache.bridge_models=bridge_models;
    cache.profiles=result.profiles.clone();Ok(result)
}
#[tauri::command]
pub fn apply_opencode_profile(app:AppHandle,profile:ImportedProfile)->Result<ProviderSettings,String>{
    let mut cache=state().lock().map_err(|_|"OpenCode inventory is busy.")?;
    let chosen=cache.profiles.iter().find(|p|p.available&&*p==&profile).cloned().ok_or("The selected OpenCode model changed. Refresh the model catalog.")?;
    let settings=write_settings(&settings_path(&app)?,ProviderSettings{provider:chosen.id.clone(),model:chosen.model.clone(),base_url:chosen.base_url.clone(),open_code_sync:true})?;
    let reference=format!("{}/{}",chosen.original_provider,chosen.original_model);
    let snapshot=if chosen.listed_live {cache.bridge_port.and_then(|port|cache.bridge_models.get(&reference).filter(|s|s.model_id==settings.model&&settings.base_url.as_deref()==Some(s.recipient.as_str())).map(|s|BridgeSnapshot{settings:settings.clone(),selection:s.clone(),port}))}else{None};
    cache.selected_bridge=snapshot;Ok(settings)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn symlink_and_global_override_inventory(){
        let dir=env::temp_dir().join(format!("freefall-opencode-source-{}-{}",std::process::id(),TEMP_ID.fetch_add(1,Ordering::Relaxed)));
        fs::create_dir_all(&dir).unwrap();
        let global=dir.join("global.jsonc");let custom=dir.join("custom.json");
        fs::write(&global,r#"{"provider":{"local":{"npm":"@ai-sdk/openai-compatible","options":{"baseURL":"https://gateway.example/openai/v1","apiKey":"PRIVATE_TOKEN"},"models":{"first":{"id":"real-first"}}}}}"#).unwrap();
        fs::write(&custom,r#"{"model":"local/second","providers":{"local":{"models":{"second":{"modelID":"real-second","capabilities":{"input":["text","image"]}}}}}}"#).unwrap();
        #[cfg(unix)] {std::os::unix::fs::symlink(&global,dir.join("opencode.jsonc")).unwrap();}
        #[cfg(not(unix))] {fs::copy(&global,dir.join("opencode.jsonc")).unwrap();}
        let sources=vec![("Global".into(),dir.join("opencode.jsonc")),("Custom".into(),custom)];
        let(data,labels,warnings,found)=read_sources(&sources,None);
        assert!(found&&warnings.is_empty());assert!(!data.to_string().contains("PRIVATE_TOKEN"));
        let inv=inventory(data,labels,warnings,found,None,None,None,String::new());
        assert_eq!(inv.profiles.len(),2);assert!(inv.profiles.iter().all(|p|p.available&&p.base_url.as_deref()==Some("https://gateway.example/openai/v1")));
        assert!(inv.profiles.iter().any(|p|p.original_model=="second"&&p.model=="real-second"&&p.vision==Some(true)));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn actual_catalog_shapes_merge_all_identities_and_never_serialize_secrets(){
        let cache=public_catalog(r#"{"openai":{"name":"OpenAI","npm":"@ai-sdk/openai","api":"https://api.openai.com/v1","models":{"vision":{"name":"Vision","modalities":{"input":["text","image"]}},"text":{"modalities":{"input":["text"]}}}},"foreign":{"name":"Foreign","npm":"@foreign/unsupported","api":"https://foreign.example/v1","models":{"foreign-model":{}}}}"#).unwrap();
        let v1=v1_catalog(&serde_json::json!({"all":[{"id":"not-connected","models":{"phantom":{}}},{"id":"local","name":"Local","models":{"alias":{"name":"Alias","api":{"id":"vendor/model","npm":"@ai-sdk/openai-compatible","url":"https://custom.example/api/openai/v1"},"options":{"apiKey":"SYNTH_SECRET"},"capabilities":{"input":{"image":true}}}}}],"connected":["local"]})).unwrap();
        let v2=v2_catalog(&serde_json::json!({"data":[{"providerID":"custom","id":"dynamic","modelID":"real-dynamic","package":"@opencode/ai/providers/openai-compatible","settings":{"baseURL":"https://custom.example/proxy/v1","apiKey":"SYNTH_SECRET_2"},"headers":{"Authorization":"Bearer SYNTH_SECRET_3"},"capabilities":{"input":["text","image"]}},{"providerID":"foreign","id":"image","type":"image"},{"providerID":"foreign","id":"chat","type":"chat","package":"unsupported-plugin"},{"providerID":"bad","id":"bad","package":"@ai-sdk/openai-compatible","settings":{"baseURL":"https://bad.example/v1?token=SYNTH_SECRET_4"}}]})).unwrap();
        let cli=cli_catalog("OpenCode model list\nopenai/vision\nforeign/unknown-runtime\ncustom/dynamic\nforeign/unknown-runtime\nBearer SYNTH_SECRET_5\n").unwrap();
        let preview=inventory(serde_json::json!({}),vec![],vec![],false,Some(&cache),Some(&v2),Some(&cli),"read".into());
        assert!(preview.profiles.iter().any(|p|p.original_provider=="custom"&&p.original_model=="dynamic"&&p.model=="real-dynamic"&&p.available&&p.listed_live));
        assert!(!preview.profiles.iter().any(|p|p.original_model=="text"));
        assert!(preview.profiles.iter().any(|p|p.original_model=="vision"&&p.vision==Some(true)&&p.listed_live));
        assert!(preview.profiles.iter().any(|p|p.original_model=="unknown-runtime"&&p.listed_live&&!p.available));
        assert!(preview.profiles.iter().any(|p|p.original_provider=="bad"&&!p.available&&p.base_url.is_none()));
        assert!(!preview.profiles.iter().any(|p|p.original_model=="foreign-model"||p.catalog_only));
        assert!(!serde_json::to_string(&preview).unwrap().contains("SYNTH_SECRET"));
        let preview_v1=inventory(serde_json::json!({}),vec![],vec![],false,None,Some(&v1),None,String::new());
        assert!(preview_v1.profiles.iter().any(|p|p.original_provider=="local"&&p.model=="vendor/model"&&p.available&&p.listed_live));
        assert!(!serde_json::to_string(&preview_v1).unwrap().contains("SYNTH_SECRET"));
        assert!(!preview_v1.profiles.iter().any(|p|p.original_model=="phantom"));
        let explicit=inventory(serde_json::json!({"model":"openai/text"}),vec![],vec![],true,Some(&cache),None,None,String::new());
        assert_eq!(explicit.profiles.len(),1);assert_eq!(explicit.profiles[0].original_model,"text");assert_eq!(explicit.profiles[0].vision,Some(false));
    }
    #[test]
    fn thousands_of_models_across_more_than_a_hundred_providers_are_retained(){
        let mut providers=serde_json::Map::new();
        for p in 0..110{let mut models=serde_json::Map::new();for m in 0..60{models.insert(format!("model-{m}"),serde_json::json!({"name":format!("Model {m}")}));}providers.insert(format!("provider-{p}"),serde_json::json!({"npm":"@ai-sdk/openai-compatible","api":format!("https://provider-{p}.example/v1"),"models":models}));}
        let cache=public_catalog(&Value::Object(providers).to_string()).unwrap();
        let empty=inventory(serde_json::json!({}),vec![],vec![],false,Some(&cache),None,None,String::new());
        assert!(empty.profiles.is_empty());
        let cli=cli_catalog(&cache.refs.iter().cloned().collect::<Vec<_>>().join("\n")).unwrap();
        let preview=inventory(serde_json::json!({}),vec![],vec![],false,Some(&cache),None,Some(&cli),String::new());
        assert_eq!(preview.profiles.len(),6600);
        assert_eq!(preview.profiles.iter().map(|p|p.original_provider.as_str()).collect::<HashSet<_>>().len(),110);
        assert!(preview.profiles.iter().any(|p|p.original_provider=="provider-109"&&p.original_model=="model-59"&&p.available));
    }
    #[test]
    fn installed_version_accepts_actual_cli_output(){
        assert_eq!(installed_major("opencode v2.4.5\n"),Some(2));
        assert_eq!(installed_major("1.2.3\n"),Some(1));
        assert_eq!(installed_major("not a version"),None);
    }
    #[test]
    fn actual_opencode_v2_4_5_deepseek_package_custom_gateway_imports(){
        let catalog=v2_catalog(&serde_json::from_str::<Value>(r#"{"data":[{"id":"vision-alias","modelID":"deepseek/custom-vision","providerID":"fixture-deepseek","name":"Fixture vision","package":"@opencode/ai/providers/deepseek","settings":{"baseURL":"http://127.0.0.1:8123/v1"},"capabilities":{"tools":true,"input":["text","image"],"output":["text"]},"variants":[{"id":"low","settings":{"reasoningEffort":"low"},"body":{"thinking":{"type":"enabled"}}},{"id":"high","settings":{"reasoningEffort":"high"},"body":{"thinking":{"type":"enabled"}}},{"id":"max","settings":{"reasoningEffort":"max"},"body":{"thinking":{"type":"enabled"}}}],"time":{"released":0},"cost":[],"status":"active","enabled":true,"limit":{"context":100000,"output":1000}}]}"#).unwrap()).unwrap();
        let preview=inventory(serde_json::json!({}),vec![],vec![],false,None,None,Some(&catalog),String::new());
        assert_eq!(preview.profiles.len(),1);
        let model=&preview.profiles[0];
        assert!(model.available);
        assert_eq!(model.original_provider,"fixture-deepseek");
        assert_eq!(model.original_model,"vision-alias");
        assert_eq!(model.model,"deepseek/custom-vision");
        assert_eq!(model.id,"openai-compatible");
        assert_eq!(model.base_url.as_deref(),Some("http://127.0.0.1:8123/v1"));
        assert_eq!(model.vision,Some(true));
        assert_eq!(model.unavailable_reason,None);
    }
    #[test]
    fn actual_opencode_v2_4_5_resolved_alias_imports_without_manual_setup(){
        let catalog=v2_catalog(&serde_json::from_str::<Value>(r#"{"data":[{"id":"vision-alias","modelID":"upstream/vision","providerID":"fixture-gateway","name":"Fixture Vision","package":"@opencode/ai/providers/openai-compatible","settings":{"baseURL":"http://127.0.0.1:8123/v1"},"capabilities":{"tools":true,"input":["text","image"],"output":["text"]},"variants":[{"id":"low","settings":{"reasoningEffort":"low"}},{"id":"medium","settings":{"reasoningEffort":"medium"}},{"id":"high","settings":{"reasoningEffort":"high"}}],"time":{"released":0},"cost":[],"status":"active","enabled":true,"limit":{"context":100000,"output":1000}}]}"#).unwrap()).unwrap();
        let preview=inventory(serde_json::json!({}),vec![],vec![],false,None,None,Some(&catalog),String::new());
        assert_eq!(preview.profiles.len(),1);
        let model=&preview.profiles[0];
        assert!(model.available);
        assert_eq!(model.original_provider,"fixture-gateway");
        assert_eq!(model.original_model,"vision-alias");
        assert_eq!(model.model,"upstream/vision");
        assert_eq!(model.base_url.as_deref(),Some("http://127.0.0.1:8123/v1"));
        assert_eq!(model.vision,Some(true));
        assert_eq!(model.unavailable_reason,None);
    }
    #[test]
    fn official_resolved_model_info_and_registry_protocol_are_preserved(){
        let resolved=serde_json::json!({"data":[{"id":"vision-alias","modelID":"upstream/vision","providerID":"my-gateway","canonical":"openai","name":"Vision Alias","package":"@opencode/ai/providers/openai/chat","settings":{"baseURL":"http://127.0.0.1:8123/v1","apiKey":"SYNTH_SECRET"},"capabilities":{"tools":true,"input":["text","image/png"],"output":["text"]},"enabled":true,"status":"active","type":"chat","cost":[],"variants":[],"time":{"released":0},"limit":{"context":100000,"output":1000}},{"id":"responses-only","modelID":"resp","providerID":"my-other-gateway","package":"@opencode/ai/providers/openai-compatible/responses","settings":{"baseURL":"https://responses.example/v1"},"capabilities":{"input":["text","image"]},"enabled":true},{"id":"big-pickle","modelID":"big-pickle","providerID":"opencode","package":"@opencode/ai/providers/openai-compatible","settings":{"baseURL":"https://opencode.ai/inference/openai/v1"},"capabilities":{"input":["text","image"]},"cost":[{"input":0.0,"output":0.0}],"enabled":true}]});
        let actual=v2_catalog(&resolved).unwrap();
        let v1_model=serde_json::json!({"providerID":"v1-alias","id":"vision","name":"V1 vision","api":{"id":"upstream-vision","npm":"@ai-sdk/openai-compatible","url":"https://v1-gateway.example/v1"},"capabilities":{"input":{"image":true}},"options":{"apiKey":"SYNTH_SECRET_V1"}});
        let v1_default=serde_json::json!({"providerID":"openai","id":"vision","api":{"id":"gpt-vision","npm":"@ai-sdk/openai","url":""},"capabilities":{"input":{"image":true}}});
        let verbose=cli_verbose_v1(&format!("v1-alias/vision\n{}\nopenai/vision\n{}\n",serde_json::to_string_pretty(&v1_model).unwrap(),serde_json::to_string_pretty(&v1_default).unwrap())).unwrap();
        let v1_preview=inventory(serde_json::json!({}),vec![],vec![],false,None,None,Some(&verbose),String::new());
        assert_eq!(v1_preview.profiles.len(),2);let custom=v1_preview.profiles.iter().find(|p|p.original_provider=="v1-alias").unwrap();assert!(custom.available);assert_eq!(custom.model,"upstream-vision");assert!(v1_preview.profiles.iter().find(|p|p.original_provider=="openai").unwrap().available);assert!(!serde_json::to_string(&v1_preview).unwrap().contains("SYNTH_SECRET"));
        let cache=public_catalog(r#"{"registry-gateway":{"models":{"model":{"name":"Registry vision","modalities":{"input":["text","image/png"]},"api":{"chat-completions":{"base_url":"https://registry.example/v1","sdk":{"aisdk":"@ai-sdk/openai","opencodeai":"@opencode/ai/providers/openai/chat"}}}}}}}"#).unwrap();
        let ids=cli_catalog("registry-gateway/model").unwrap();
        let config=compact_config(&serde_json::json!({"providers":{"local":{"name":"Local","settings":{"baseURL":"http://127.0.0.1:8124/v1"},"models":{"alias":{"name":"Local vision","modelID":"local-real","capabilities":{"input":["text","image"]}}}}}}));
        let preview=inventory(config,vec![],vec![],true,Some(&cache),Some(&actual),Some(&ids),String::new());
        let gateway=preview.profiles.iter().find(|p|p.original_model=="vision-alias").unwrap();assert!(gateway.available);assert_eq!(gateway.id,"openai-compatible");assert_eq!(gateway.model,"upstream/vision");assert_eq!(gateway.base_url.as_deref(),Some("http://127.0.0.1:8123/v1"));assert_eq!(gateway.vision,Some(true));
        let registry=preview.profiles.iter().find(|p|p.original_provider=="registry-gateway").unwrap();assert!(registry.available);assert_eq!(registry.base_url.as_deref(),Some("https://registry.example/v1"));
        let local=preview.profiles.iter().find(|p|p.original_provider=="local").unwrap();assert!(local.available);assert_eq!(local.model,"local-real");
        let response=preview.profiles.iter().find(|p|p.original_model=="responses-only").unwrap();assert!(!response.available);assert_eq!(response.unavailable_reason.as_deref(),Some("Unsupported provider protocol"));
        let free=preview.profiles.iter().find(|p|p.original_model=="big-pickle").unwrap();assert!(!free.available);assert_eq!(free.unavailable_reason.as_deref(),Some("Free model restricted to OpenCode"));assert!(!serde_json::to_string(&preview).unwrap().contains("SYNTH_SECRET"));
    }
    #[test]
    fn pinned_chat_package_resolution_keeps_real_models_and_credentials_separate(){
        let live=v2_catalog(&serde_json::json!({"data":[
            {"providerID":"my-deepseek","canonical":"deepseek","id":"vision-alias","modelID":"deepseek/custom-vision","package":"@opencode/ai/providers/deepseek","settings":{"baseURL":"https://gateway.example/openai/v1","apiKey":"SYNTH_SECRET"},"capabilities":{"input":["text","image/png"]},"enabled":true},
            {"providerID":"groq","id":"vision","modelID":"vendor/vision","package":"@opencode/ai/providers/groq","capabilities":{"input":["text","image"]},"enabled":true},
            {"providerID":"togetherai","id":"vision","modelID":"vendor/vision","package":"@opencode/ai/providers/togetherai","capabilities":{"input":["text","image"]},"enabled":true},
            {"providerID":"cerebras","id":"vision","modelID":"vendor/vision","package":"@opencode/ai/providers/cerebras","capabilities":{"input":["text","image"]},"enabled":true},
            {"providerID":"local-deepseek","id":"alias","modelID":"vision-real","package":"@opencode/ai/providers/deepseek","settings":{"baseURL":"http://127.0.0.1:8123/v1"},"capabilities":{"input":["text","image"]},"enabled":true},
            {"providerID":"cloudflare-ai-gateway","id":"gateway","package":"@opencode/ai/providers/cloudflare-ai-gateway","settings":{"baseURL":"https://gateway.ai.cloudflare.com/v1"},"capabilities":{"input":["text","image"]},"enabled":true},
            {"providerID":"custom-responses","id":"model","package":"@opencode/ai/providers/openai-compatible/responses","settings":{"baseURL":"https://responses.example/v1"},"capabilities":{"input":["text","image"]},"enabled":true},
            {"providerID":"alias-with-no-endpoint","id":"model","package":"@opencode/ai/providers/groq","capabilities":{"input":["text","image"]},"enabled":true},
            {"providerID":"groq","id":"plain","package":"@opencode/ai/providers/groq","capabilities":{"input":["text"]},"enabled":true}
        ]})).unwrap();
        let registry=public_catalog(r#"{"vendor":{"models":{"vision":{"modalities":{"input":["text","image"]},"api":{"chat-completions":{"base_url":"https://vendor.example/v1","sdk":{"aisdk":"@ai-sdk/togetherai","opencodeai":"@opencode/ai/providers/togetherai"}}}},"not-listed":{}}}}"#).unwrap();
        let cli=cli_catalog("vendor/vision").unwrap();
        let preview=inventory(serde_json::json!({}),vec![],vec![],false,Some(&registry),Some(&live),Some(&cli),String::new());
        for (provider,base) in [("my-deepseek","https://gateway.example/openai/v1"),("groq","https://api.groq.com/openai/v1"),("togetherai","https://api.together.xyz/v1"),("cerebras","https://api.cerebras.ai/v1"),("vendor","https://vendor.example/v1")]{let p=preview.profiles.iter().find(|p|p.original_provider==provider&&p.original_model!="plain").unwrap();assert!(p.available,"{provider}");assert_eq!(p.base_url.as_deref(),Some(base));assert_eq!(p.id,"openai-compatible-key");assert_eq!(p.auth,"api-key");let settings=ProviderSettings{provider:p.id.clone(),model:p.model.clone(),base_url:p.base_url.clone(),open_code_sync:true};assert!(provider_launch_env(&settings,None).is_err());assert!(provider_launch_env(&settings,Some("synthetic-key")).unwrap().iter().any(|(k,v)|k=="FREEFALL_PROVIDER"&&v.starts_with("openai-compatible:")));}
        let local=preview.profiles.iter().find(|p|p.original_provider=="local-deepseek").unwrap();assert!(local.available);assert_eq!(local.id,"openai-compatible");assert_eq!(local.model,"vision-real");
        for id in ["cloudflare-ai-gateway","custom-responses","alias-with-no-endpoint"]{assert!(!preview.profiles.iter().find(|p|p.original_provider==id).unwrap().available);}
        assert!(!preview.profiles.iter().find(|p|p.original_model=="plain").unwrap().available);assert!(!preview.profiles.iter().any(|p|p.original_model=="not-listed"));assert!(!serde_json::to_string(&preview).unwrap().contains("SYNTH_SECRET"));
    }
    #[test]
    fn loopback_api_entrypoint_gets_only_catalog_without_auth_headers(){
        use std::{net::TcpListener,io::{Read,Write}};
        let listener=TcpListener::bind("127.0.0.1:0").unwrap();let port=listener.local_addr().unwrap().port();
        let worker=std::thread::spawn(move||{
            for (endpoint,body) in [("/global/health",r#"{"healthy":true,"version":"1.0.0"}"#),("/provider",r#"{"all":[{"id":"openai","models":{"vision":{}}}],"connected":["openai"]}"#)]{
                let(mut socket,_)=listener.accept().unwrap();let mut request=Vec::new();
                while !request.ends_with(b"\r\n\r\n")&&request.len()<8192{let mut b=[0];socket.read_exact(&mut b).unwrap();request.push(b[0]);}
                let header=String::from_utf8(request).unwrap();assert!(header.starts_with(&format!("GET {endpoint} HTTP/1.1")));assert!(!header.to_ascii_lowercase().contains("authorization:"));
                socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).unwrap();
            }
        });
        let result=tauri::async_runtime::block_on(probe_server(port)).unwrap();worker.join().unwrap();assert!(result.live.contains("openai/vision"));
    }
    #[test]
    fn bridge_reverification_requests_only_exact_provider_and_integration_metadata(){
        use std::{net::TcpListener,io::{Read,Write}};
        let listener=TcpListener::bind("127.0.0.1:0").unwrap();let port=listener.local_addr().unwrap().port();
        let model=serde_json::json!({"providerID":"fixture-gateway","id":"vision-alias","modelID":"upstream/vision","type":"chat","package":"@opencode/ai/providers/openai-compatible","settings":{"baseURL":"https://fixture.invalid/v1"},"capabilities":{"tools":false,"input":["text/plain","image/png"],"output":["text/plain"]},"limit":{"context":100000,"output":8192},"enabled":true,"status":"active"});
        let expected=opencode_bridge::backend_from_v2_model(&model).unwrap();
        let bodies=[("/api/info",serde_json::json!({"version":"2.4.5"})),("/api/model",serde_json::json!({"location":{"directory":"/fixture"},"data":[model]})),("/api/provider/fixture-gateway",serde_json::json!({"location":{"directory":"/fixture"},"data":{"id":"fixture-gateway","activation":"enabled","package":"@opencode/ai/providers/openai-compatible","integrationID":"fixture-integration","settings":{"baseURL":"https://fixture.invalid/v1"}}})),("/api/integration/fixture-integration",serde_json::json!({"location":{"directory":"/fixture"},"data":{"id":"fixture-integration","connections":[{"type":"credential","id":"cred_synthetic-only","method":"key","label":"SYNTH_SECRET_NOT_EXPORTED"}]}}))];
        let worker=std::thread::spawn(move||{for(endpoint,body)in bodies{let(mut socket,_)=listener.accept().unwrap();let mut request=Vec::new();while !request.ends_with(b"\r\n\r\n")&&request.len()<8192{let mut b=[0];socket.read_exact(&mut b).unwrap();request.push(b[0]);}let header=String::from_utf8(request).unwrap();assert!(header.starts_with(&format!("GET {endpoint} HTTP/1.1")));assert!(!header.to_ascii_lowercase().contains("authorization:"));let json=body.to_string();socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json}",json.len()).as_bytes()).unwrap();}});
        let selection=tauri::async_runtime::block_on(reverify_bridge_metadata(port,&expected)).unwrap();worker.join().unwrap();assert_eq!(selection.integration_id.as_deref(),Some("fixture-integration"));assert_eq!(selection.credential_id.as_deref(),Some("cred_synthetic-only"));assert_eq!(selection.recipient,"https://fixture.invalid/v1");assert!(!serde_json::to_string(&selection).unwrap().contains("SYNTH_SECRET"));
    }

    #[test]
    fn changed_model_version_or_first_auth_connection_stops_before_companion(){
        use std::{net::TcpListener,io::{Read,Write}};
        let model=serde_json::json!({"providerID":"fixture-gateway","id":"vision-alias","modelID":"upstream/vision","type":"chat","package":"@opencode/ai/providers/openai-compatible","settings":{"baseURL":"https://fixture.invalid/v1"},"capabilities":{"input":["text/plain","image/png"],"output":["text/plain"]},"limit":{"output":8192},"enabled":true,"status":"active"});
        let expected=opencode_bridge::backend_from_v2_model(&model).unwrap();
        let info=serde_json::json!({"version":"2.4.5"});let models=serde_json::json!({"data":[model.clone()]});let mut changed=models.clone();changed["data"][0]["settings"]["baseURL"]="https://different.invalid/v1".into();
        let provider=serde_json::json!({"data":{"id":"fixture-gateway","activation":"enabled","package":"@opencode/ai/providers/openai-compatible","integrationID":"fixture-integration","settings":{"baseURL":"https://fixture.invalid/v1"}}});
        let oauth_first=serde_json::json!({"data":{"id":"fixture-integration","connections":[{"type":"credential","id":"cred_wrong","method":"oauth"},{"type":"credential","id":"cred_other","method":"key"}]}});
        let mut expired=oauth_first.clone();expired["data"]["connections"][0]["method"]="key".into();expired["data"]["connections"][0]["status"]=serde_json::json!({"status":"needs_auth"});
        let cases=vec![(vec![("/api/info",serde_json::json!({"version":"2.4.6"}))],"compatible"),(vec![("/api/info",info.clone()),("/api/model",changed)],"recipient changed"),(vec![("/api/info",info.clone()),("/api/model",models.clone()),("/api/provider/fixture-gateway",provider.clone()),("/api/integration/fixture-integration",oauth_first)],"active saved API-key"),(vec![("/api/info",info),("/api/model",models),("/api/provider/fixture-gateway",provider),("/api/integration/fixture-integration",expired)],"active saved API-key")];
        for (endpoints,reason) in cases{
            let listener=TcpListener::bind("127.0.0.1:0").unwrap();let port=listener.local_addr().unwrap().port();
            let worker=std::thread::spawn(move||{for(endpoint,body)in endpoints{let(mut socket,_)=listener.accept().unwrap();let mut request=Vec::new();while !request.ends_with(b"\r\n\r\n")&&request.len()<8192{let mut b=[0];socket.read_exact(&mut b).unwrap();request.push(b[0]);}let header=String::from_utf8(request).unwrap();assert!(header.starts_with(&format!("GET {endpoint} HTTP/1.1")));assert!(!header.to_ascii_lowercase().contains("authorization:"));let json=body.to_string();socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json}",json.len()).as_bytes()).unwrap();}listener.set_nonblocking(true).unwrap();std::thread::sleep(Duration::from_millis(100));assert!(listener.accept().is_err_and(|e|e.kind()==std::io::ErrorKind::WouldBlock),"unexpected metadata request");});
            let result=tauri::async_runtime::block_on(reverify_bridge_metadata(port,&expected));assert!(result.err().is_some_and(|e|e.contains(reason)));worker.join().unwrap();
        }
    }

}
