use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashSet, env, fs::{self, OpenOptions}, io::{Read, Write}, net::IpAddr, path::{Path, PathBuf}, sync::{Mutex, OnceLock, atomic::{AtomicU64, Ordering}}, time::{Duration, Instant}};
use tauri::{AppHandle, Manager};
use url::Url;

const MAX_CONFIG_BYTES: u64 = 1024 * 1024;
const SETTINGS_FILE: &str = "provider-settings.json";
static TEMP_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub default_model: &'static str,
    pub default_base_url: Option<&'static str>,
    pub auth: &'static str,
    pub available: bool,
}

const PROVIDERS: &[ProviderInfo] = &[
    ProviderInfo { id: "openai", name: "OpenAI API", description: "OpenAI Responses API · API key", default_model: "", default_base_url: Some("https://api.openai.com/v1"), auth: "api-key", available: true },
    ProviderInfo { id: "chatgpt", name: "Codex (ChatGPT)", description: if cfg!(windows) { "Unavailable in the original Windows core" } else { "Codex CLI · browser sign-in from Settings" }, default_model: "", default_base_url: None, auth: "codex", available: !cfg!(windows) },
    ProviderInfo { id: "anthropic", name: "Claude", description: "Anthropic Messages API · API key", default_model: "", default_base_url: Some("https://api.anthropic.com/v1"), auth: "api-key", available: true },
    ProviderInfo { id: "deepseek", name: "DeepSeek", description: "Native DeepSeek provider · vision-capable model required", default_model: "", default_base_url: Some("https://api.deepseek.com"), auth: "api-key", available: true },
    ProviderInfo { id: "grok", name: "Grok", description: "Grok legacy Chat Completions compatibility · API key", default_model: "", default_base_url: Some("https://api.grok.com/v1"), auth: "api-key", available: true },
    ProviderInfo { id: "kimi", name: "Kimi", description: "Moonshot Chat Completions compatible endpoint", default_model: "", default_base_url: Some("https://api.moonshot.ai/v1"), auth: "api-key", available: true },
    ProviderInfo { id: "gemini", name: "Gemini", description: "Google AI Studio Gemini API · API key", default_model: "", default_base_url: Some("https://generativelanguage.googleapis.com/v1beta"), auth: "api-key", available: true },
    ProviderInfo { id: "vertex", name: "Vertex / Gemini Platform", description: "Google Cloud project endpoint · short-lived access token, no automatic refresh", default_model: "", default_base_url: None, auth: "access-token", available: true },
    ProviderInfo { id: "openrouter", name: "OpenRouter", description: "Hosted model router · API key", default_model: "", default_base_url: Some("https://openrouter.ai/api/v1"), auth: "api-key", available: true },
    ProviderInfo { id: "ollama", name: "Ollama", description: "Local OpenAI-compatible server", default_model: "", default_base_url: Some("http://localhost:11434/v1"), auth: "optional", available: true },
    ProviderInfo { id: "lmstudio", name: "LM Studio", description: "Local OpenAI-compatible server", default_model: "", default_base_url: Some("http://localhost:1234/v1"), auth: "optional", available: true },
    ProviderInfo { id: "vllm", name: "vLLM", description: "Local or self-hosted OpenAI-compatible server", default_model: "", default_base_url: Some("http://localhost:8000/v1"), auth: "optional", available: true },
    ProviderInfo { id: "vercel", name: "Vercel AI Gateway", description: "Vercel gateway · API key", default_model: "", default_base_url: Some("https://ai-gateway.vercel.sh/v1"), auth: "api-key", available: true },
    ProviderInfo { id: "openai-compatible", name: "OpenAI compatible", description: "Custom Chat Completions endpoint · HTTPS or local HTTP", default_model: "", default_base_url: Some("http://localhost:8000/v1"), auth: "optional", available: true },
    ProviderInfo { id: "openai-compatible-key", name: "OpenAI compatible", description: "Custom Chat Completions endpoint · HTTPS or local HTTP", default_model: "", default_base_url: None, auth: "api-key", available: true },
];

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderSettings {
    pub provider: String,
    pub model: String,
    pub base_url: Option<String>,
    #[serde(default)]
    pub open_code_sync: bool,
}

impl Default for ProviderSettings {
    fn default() -> Self {
        Self { provider: String::new(), model: String::new(), base_url: None, open_code_sync: false }
    }
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImportedProfile {
    pub id: String,
    pub name: String,
    pub model: String,
    pub base_url: Option<String>,
    pub auth: String,
    pub available: bool,
    #[serde(default)] pub original_provider: String,
    #[serde(default)] pub original_model: String,
    #[serde(default)] pub model_name: Option<String>,
    #[serde(default)] pub sources: Vec<String>,
    #[serde(default)] pub listed_live: bool,
    #[serde(default)] pub vision: Option<bool>,
    #[serde(default)] pub catalog_only: bool,
    #[serde(default)] pub unavailable_reason: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenCodeImport {
    pub found: bool,
    pub source: String,
    pub profiles: Vec<ImportedProfile>,
    pub warnings: Vec<String>,
    pub live_status: String,
}

fn info(id: &str) -> Option<&'static ProviderInfo> { PROVIDERS.iter().find(|p| p.id == id) }

fn core_vendor(id: &str) -> &str {
    match id { "grok" | "kimi" | "vertex" | "openai-compatible-key" => "openai-compatible", other => other }
}

fn key_vendor(id: &str) -> &str {
    match core_vendor(id) { "lmstudio" | "vllm" => "openai-compatible", other => other }
}

fn key_env(id: &str) -> Option<&'static str> {
    match key_vendor(id) {
        "openai" => Some("OPENAI_API_KEY"), "anthropic" => Some("ANTHROPIC_API_KEY"), "deepseek" => Some("DEEPSEEK_API_KEY"),
        "gemini" => Some("GEMINI_API_KEY"), "openrouter" => Some("OPENROUTER_API_KEY"), "ollama" => Some("OLLAMA_API_KEY"),
        "vercel" => Some("AI_GATEWAY_API_KEY"), "openai-compatible" => Some("OPENAI_COMPATIBLE_API_KEY"), _ => None,
    }
}

fn valid_model(model: &str) -> bool {
    model.len() <= 200 && !model.is_empty() && model.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.:/@".contains(&c))
}

fn loopback(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']').trim_end_matches('.');
    host.eq_ignore_ascii_case("localhost") || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

fn checked_url(value: &str) -> Result<Url, String> {
    if value.len() > 512 || value.bytes().any(|c| c.is_ascii_whitespace() || c.is_ascii_control()) { return Err("Enter a valid base URL without spaces or credentials.".into()); }
    let parsed = Url::parse(value).map_err(|_| "Enter a valid base URL.".to_string())?;
    let host = parsed.host_str().ok_or("The base URL must have a host.")?;
    if !parsed.username().is_empty() || parsed.password().is_some() || parsed.query().is_some() || parsed.fragment().is_some() {
        return Err("Base URLs cannot include credentials, queries or fragments.".into());
    }
    if parsed.scheme() != "https" && !(parsed.scheme() == "http" && loopback(host)) {
        return Err("Use HTTPS for remote providers; HTTP is allowed only on this computer.".into());
    }
    Ok(parsed)
}

fn vertex_url(value: &Url) -> bool {
    let host = value.host_str().unwrap_or_default();
    let parts: Vec<_> = value.path().trim_end_matches('/').split('/').collect();
    let safe_segment = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_');
    value.scheme() == "https" && value.port().is_none()
        && (host == "aiplatform.googleapis.com" || host.strip_suffix("-aiplatform.googleapis.com").is_some_and(safe_segment))
        && parts.len() == 8 && matches!(parts[1], "v1" | "v1beta1") && parts[2] == "projects"
        && safe_segment(parts[3]) && parts[4] == "locations" && safe_segment(parts[5]) && parts[6] == "endpoints" && parts[7] == "openapi"
}

fn fixed_endpoint(id: &str) -> bool {
    matches!(id, "openai" | "anthropic" | "deepseek" | "grok" | "kimi" | "gemini" | "openrouter" | "vercel")
}

fn normalized_url(raw: &str) -> Result<String, String> { Ok(checked_url(raw)?.as_str().trim_end_matches('/').to_owned()) }

fn validate(mut settings: ProviderSettings) -> Result<ProviderSettings, String> {
    let p = info(&settings.provider).ok_or("Unknown provider. Choose a provider from the catalog.")?;
    settings.model = settings.model.trim().to_string();
    if p.id == "vertex" && settings.model.starts_with("gemini-") { settings.model = format!("google/{}", settings.model); }
    if !(settings.model.is_empty() && p.id == "chatgpt") && !valid_model(&settings.model) {
        return Err("Enter a valid model ID; choose a model that supports images.".into());
    }
    let url = settings.base_url.as_deref().map(str::trim).filter(|s| !s.is_empty()).or(p.default_base_url);
    settings.base_url = match (p.id, url) {
        ("chatgpt", None) => None,
        ("chatgpt", Some(_)) => return Err("ChatGPT plan uses the signed-in Codex CLI, not an API endpoint.".into()),
        ("vertex", Some(value)) => {
            let parsed = checked_url(value)?;
            if !vertex_url(&parsed) { return Err("Enter the Google Cloud Chat Completions endpoint ending in /endpoints/openapi.".into()); }
            Some(parsed.as_str().trim_end_matches('/').to_owned())
        }
        ("vertex", None) => return Err("Enter your Google Cloud project and location endpoint.".into()),
        (_, Some(value)) => {
            let normalized = normalized_url(value)?;
            if fixed_endpoint(p.id) && Some(normalized.as_str()) != p.default_base_url && !(p.id == "grok" && normalized == "https://api.x.ai/v1") {
                return Err("This provider uses its official endpoint. For a gateway, choose OpenAI compatible and use a separate gateway key.".into());
            }
            Some(normalized)
        }
        (_, None) => return Err("Enter a base URL.".into()),
    };
    Ok(settings)
}

#[tauri::command]
pub fn provider_catalog() -> Vec<ProviderInfo> { PROVIDERS.to_vec() }

fn settings_path(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_config_dir().map(|p| p.join(SETTINGS_FILE)).map_err(|_| "Could not find the app configuration folder.".into())
}

fn read_small(path: &Path) -> Result<Option<String>, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m, Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None), Err(_) => return Err("Could not inspect the configuration file.".into()),
    };
    if !meta.is_file() || meta.len() > MAX_CONFIG_BYTES { return Err("The configuration must be a regular file smaller than 1 MB.".into()); }
    let f = fs::File::open(path).map_err(|_| "Could not open the configuration file.")?;
    let mut bytes = Vec::new();
    f.take(MAX_CONFIG_BYTES + 1).read_to_end(&mut bytes).map_err(|_| "Could not read the configuration file.")?;
    if bytes.len() as u64 > MAX_CONFIG_BYTES { return Err("Configuration exceeds 1 MB.".into()); }
    String::from_utf8(bytes).map(|s| Some(s.trim_start_matches('\u{feff}').to_owned())).map_err(|_| "Configuration must be UTF-8.".into())
}

fn write_settings(path: &Path, settings: ProviderSettings) -> Result<ProviderSettings, String> {
    let settings = validate(settings)?;
    let contents = serde_json::to_vec_pretty(&settings).map_err(|_| "Could not encode settings.")?;
    let parent = path.parent().ok_or("Could not find the app configuration folder.")?;
    fs::create_dir_all(parent).map_err(|_| "Could not create the app configuration folder.")?;
    let temp = parent.join(format!(".provider-settings-{}-{}.tmp", std::process::id(), TEMP_ID.fetch_add(1, Ordering::Relaxed)));
    let result = (|| -> std::io::Result<()> {
        #[cfg(not(windows))]
        let mut options = { let mut o = OpenOptions::new(); o.write(true).create_new(true); o };
        #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; options.mode(0o600); }
        #[cfg(not(windows))]
        let mut file = options.open(&temp)?;
        #[cfg(windows)]
        let mut file = crate::windows_platform::create_private(&temp)?;
        file.write_all(&contents)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() { let _ = fs::remove_file(&temp); return Err("Could not save provider settings. Existing settings were not replaced.".into()); }
    Ok(settings)
}

#[tauri::command]
pub fn provider_settings(app: AppHandle) -> Result<ProviderSettings, String> {
    match read_small(&settings_path(&app)?)? {
        None => Ok(ProviderSettings::default()),
        Some(text) => validate(serde_json::from_str(&text).map_err(|_| "Could not parse saved provider settings.")?),
    }
}

#[tauri::command]
pub fn save_provider_settings(app: AppHandle, settings: ProviderSettings) -> Result<ProviderSettings, String> { let saved=write_settings(&settings_path(&app)?, settings)?;opencode_inventory::clear_bridge_selection();Ok(saved) }

#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct OpenCodeChatPackage {package:String,provider:String,api:String,kind:String,auth:String,base_url:Option<String>,#[serde(default)] legacy_packages:Vec<String>}
fn upstream_chat_package(package:&str)->Option<&'static OpenCodeChatPackage>{
    static PACKAGES:OnceLock<Vec<OpenCodeChatPackage>>=OnceLock::new();
    let package=package.strip_prefix("aisdk:").unwrap_or(package);
    PACKAGES.get_or_init(||serde_json::from_str(include_str!("providers/opencode-chat-packages.json")).expect("pinned OpenCode package data")).iter().find(|p|p.api=="chat-completions"&&p.kind=="language"&&p.auth=="api-key"&&p.base_url.is_some()&&(p.package==package||p.legacy_packages.iter().any(|alias|alias==package)))
}
fn source_chat_route(id:&str,def:Option<&Value>,model:Option<&Value>)->Option<(&'static str,String)>{
    let canonical=model.and_then(|d|d.get("canonical")).or_else(||def.and_then(|d|d.get("canonical"))).and_then(Value::as_str).unwrap_or(id);
    let package=model.and_then(|d|d.get("package").or_else(||d.get("npm")).or_else(||d.pointer("/api/npm"))).or_else(||def.and_then(|d|d.get("package").or_else(||d.get("npm")))).and_then(Value::as_str)?;
    let driver=upstream_chat_package(package)?;
    let default=driver.base_url.as_deref()?;
    let explicit=[model,def].into_iter().flatten().any(|v|v.pointer("/settings/baseURL").or_else(||v.pointer("/options/baseURL")).or_else(||v.pointer("/api/url").filter(|v|v.as_str()!=Some(""))).or_else(||v.get("api").filter(|v|v.is_string())).is_some());
    let mut url=if explicit{import_endpoint(def,model,"openai-compatible").ok().flatten()?}else if canonical==driver.provider{default.to_owned()}else{return None;};
    if driver.provider=="deepinfra"&&!url.ends_with("/openai"){url.push_str("/openai");}
    let parsed=checked_url(&url).ok()?;
    if !safe_opencode_path(parsed.path())||url.ends_with("/chat/completions")||url.contains("/inference/go/"){return None;}
    if driver.provider=="opencode"&&(id=="opencode-go"||canonical=="opencode-go"){return None;}
    let direct=match driver.provider.as_str(){"deepseek" if url==default||url=="https://api.deepseek.com"=>Some("deepseek"),"moonshotai" if url==default=>Some("kimi"),"openrouter" if url==default=>Some("openrouter"),_=>None};
    if let Some(native)=direct{if native=="deepseek"{url="https://api.deepseek.com".into();}return Some((native,url));}
    Some((if loopback(parsed.host_str()?){"openai-compatible"}else{"openai-compatible-key"},url))
}

fn map_opencode(id: &str, definition: Option<&Value>, model: Option<&Value>) -> Option<&'static str> {
    let canonical=model.and_then(|d|d.get("canonical")).or_else(||definition.and_then(|d|d.get("canonical"))).and_then(Value::as_str).unwrap_or(id);
    let known = match canonical {
        "openai" => Some("openai"), "chatgpt" | "codex" => Some("chatgpt"), "anthropic" | "claude" => Some("anthropic"),
        "deepseek" => Some("deepseek"), "xai" | "grok" => Some("grok"), "moonshot" | "moonshotai" | "kimi" => Some("kimi"),
        "google" | "gemini" => Some("gemini"), "google-vertex" | "vertex" => Some("vertex"), "openrouter" => Some("openrouter"),
        "ollama" => Some("ollama"), "lmstudio" | "lm-studio" => Some("lmstudio"), "vllm" => Some("vllm"), "vercel" => Some("vercel"),
        "openai-compatible" => Some("openai-compatible"), _ => None,
    };
    let package = model.and_then(|d| d.get("package").or_else(||d.get("npm")).or_else(||d.pointer("/api/npm"))).or_else(||definition.and_then(|d|d.get("package").or_else(||d.get("npm")))).and_then(Value::as_str).map(|p|p.strip_prefix("aisdk:").unwrap_or(p));
    let protocol=model.and_then(|d|d.get("protocol")).and_then(Value::as_str);
    let endpoint=import_endpoint(definition,model,"openai-compatible").ok().flatten();
    if matches!(package,Some("@ai-sdk/openai-compatible" | "openai-compatible" | "@opencode/ai/providers/openai-compatible" | "@opencode/ai/providers/openai/chat")) ||
       (protocol==Some("chat-completions") && matches!(package,Some("@ai-sdk/openai"|"@opencode/ai/providers/openai"))) {
        return if matches!(known,Some("ollama"|"lmstudio"|"vllm")) {known} else {Some("openai-compatible")};
    }
    if let Some(package) = package {
        let native = match package {
            "@ai-sdk/openai"|"@opencode/ai/providers/openai"|"@opencode/ai/providers/openai/responses" => Some("openai"),
            "@ai-sdk/anthropic"|"@opencode/ai/providers/anthropic" => Some("anthropic"),
            "@ai-sdk/deepseek"|"@opencode/ai/providers/deepseek" => Some("deepseek"),
            "@ai-sdk/xai"|"@opencode/ai/providers/xai" => Some("grok"),
            "@ai-sdk/google"|"@opencode/ai/providers/google" => Some("gemini"),
            "@ai-sdk/google-vertex"|"@opencode/ai/providers/google-vertex"|"@opencode/ai/providers/google-vertex/gemini" => None,
            "@opencode/ai/providers/google-vertex/chat" => Some("vertex"),
            "@openrouter/ai-sdk-provider"|"@opencode/ai/providers/openrouter" => Some("openrouter"),
            "@ai-sdk/moonshotai"|"@opencode/ai/providers/moonshotai" => Some("kimi"),
            "@ai-sdk/gateway"|"@opencode/ai/providers/gateway" => Some("vercel"),
            _ => None,
        }?;
        return if known==Some(native) || endpoint.as_deref().is_some_and(|url| info(native).is_some_and(|p|p.default_base_url==Some(url))) {Some(native)} else {None};
    }
    if known.is_none()&&endpoint.is_some()&&definition.and_then(|d|d.get("implicitCompatible")).and_then(Value::as_bool)==Some(true){return Some("openai-compatible");}
    known
}

fn safe_opencode_path(path:&str)->bool {
    path.split('/').filter(|s|!s.is_empty()).all(|s|s.len()<=64 && s.bytes().all(|c|c.is_ascii_alphanumeric()||b"-_.".contains(&c)) && !looks_like_secret(s) && !matches!(s.to_ascii_lowercase().as_str(),"token"|"key"|"secret"|"password"|"auth"|"api_key"|"api-key"))
}

fn import_endpoint(def: Option<&Value>, model: Option<&Value>, mapped: &str) -> Result<Option<String>, ()> {
    fn endpoint(v:&Value)->Option<&Value>{v.pointer("/settings/baseURL").or_else(||v.pointer("/options/baseURL")).or_else(||v.pointer("/api/url").filter(|v|v.as_str()!=Some(""))).or_else(||v.get("api").filter(|a|a.is_string()))}
    let base = model.and_then(endpoint).or_else(||def.and_then(endpoint));
    let Some(base) = base else {
        return if mapped == "openai-compatible" || mapped == "vertex" { Err(()) } else { Ok(None) };
    };
    let base = base.as_str().ok_or(())?;
    if base.contains('{') || base.contains('}') || base.contains('%') { return Err(()); }
    let parsed = checked_url(base).map_err(|_| ())?;
    if !fixed_endpoint(mapped) && mapped != "vertex" && !safe_opencode_path(parsed.path()) { return Err(()); }
    let normalized = parsed.as_str().trim_end_matches('/');
    if mapped == "deepseek" && normalized == "https://api.deepseek.com/v1" { return Ok(Some("https://api.deepseek.com".into())); }
    Ok(Some(normalized.into()))
}

fn metadata_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 400 && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.:/@+~".contains(&c)) && !looks_like_secret(s)
}

fn looks_like_secret(s: &str) -> bool {
    let lowercase = s.to_ascii_lowercase();
    lowercase.contains("bearer ") || lowercase.split(|c: char| c.is_whitespace() || c=='/' || c==':').any(|part| ["sk-", "xai-", "ghp_", "github_pat_", "aiza"].iter().any(|prefix| part.starts_with(prefix)))
}

fn metadata_name(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).filter(|s| !s.trim().is_empty() && s.len() <= 256 && !s.chars().any(char::is_control) && !s.contains("://") && !looks_like_secret(s)).map(str::to_owned)
}

fn profile_from(model_ref: &str, map: &serde_json::Map<String, Value>) -> Result<ImportedProfile, ()> {
    let (provider, model_id) = model_ref.split_once('/').ok_or(())?;
    let model_id = model_id.split('#').next().unwrap_or_default();
    if !metadata_id(provider) || !metadata_id(model_id) { return Err(()); }
    let def = map.get(provider);
    let model_def = def.and_then(|v| v.get("models")).and_then(|v| v.get(model_id));
    let source_route=source_chat_route(provider,def,model_def);
    let mapped=source_route.as_ref().map(|(id,_)|*id).or_else(||map_opencode(provider, def, model_def));
    let model = model_def.and_then(|v| v.get("modelID").or_else(||v.pointer("/api/id")).or_else(|| v.get("id"))).and_then(Value::as_str).unwrap_or(model_id);
    if !metadata_id(model) { return Err(()); }
    let normalized = if mapped == Some("vertex") && model.starts_with("gemini-") { format!("google/{model}") } else { model.to_owned() };
    let p = mapped.and_then(info);
    let settings = mapped.and_then(|id| {
        let base_url=if let Some((_,url))=&source_route{Some(url.clone())}else{import_endpoint(def, model_def, id).ok()?};
        validate(ProviderSettings { provider:id.into(), model:normalized.clone(), base_url, open_code_sync:true }).ok()
    });
    let base_url = settings.as_ref().and_then(|s| s.base_url.clone()).or_else(|| import_endpoint(def,model_def,"openai-compatible").ok().flatten());
    let custom_request=[def,model_def].into_iter().flatten().any(|d|d.get("manualSetup").and_then(Value::as_bool)==Some(true));
    let enabled = [def,model_def].into_iter().flatten().all(|d|d.get("enabled").and_then(Value::as_bool)!=Some(false)&&d.get("disabled").and_then(Value::as_bool)!=Some(true)&&d.get("activation").and_then(Value::as_str)!=Some("disabled")&&d.get("manualSetup").and_then(Value::as_bool)!=Some(true));
    let vision=model_def.and_then(model_vision);
    let unavailable_reason=if vision==Some(false)||(source_route.is_some()&&vision.is_none()){Some("Image input required")}else if custom_request{Some("OpenCode requires custom request settings")}else if !enabled{Some("Model disabled in OpenCode")}else if provider=="opencode"&&(model_id.ends_with("-free")||model_def.and_then(|d|d.get("openCodeFree")).and_then(Value::as_bool)==Some(true)){Some("Free model restricted to OpenCode")}else if mapped.is_none(){Some("Unsupported provider protocol")}else if settings.is_none(){Some("Model endpoint missing or unsupported")}else if p.is_none_or(|p|!p.available){Some("Provider unavailable on this platform")}else{None};
    let fallback_name = if matches!(mapped,Some("openai-compatible"|"openai-compatible-key")) && provider != "openai-compatible" { provider.to_owned() } else { p.map(|x| x.name.to_owned()).unwrap_or_else(|| provider.to_owned()) };
    Ok(ImportedProfile { id: mapped.map(str::to_owned).unwrap_or_else(|| provider.to_owned()), name: metadata_name(def.and_then(|d|d.get("name"))).unwrap_or(fallback_name), model: settings.as_ref().map(|s|s.model.clone()).unwrap_or(normalized), base_url, auth:p.map(|p|p.auth).unwrap_or("manual").into(), available:unavailable_reason.is_none(), original_provider:provider.into(), original_model:model_id.into(), model_name:metadata_name(model_def.and_then(|d|d.get("name"))), sources:vec![], listed_live:false, vision, catalog_only:false, unavailable_reason:unavailable_reason.map(str::to_owned) })
}

fn profile_key(p:&ImportedProfile)->(String,String,String,String,Option<String>,String,Option<String>,bool) {
    (p.original_provider.clone(),p.original_model.clone(),p.id.clone(),p.model.clone(),p.base_url.clone(),p.name.clone(),p.model_name.clone(),p.available)
}

const MAX_OPENCODE_MODELS: usize=4096;

fn model_vision(value:&Value)->Option<bool>{
    if let Some(b)=value.pointer("/capabilities/input/image").and_then(Value::as_bool){return Some(b);}
    for path in ["/capabilities/input","/modalities/input"] {
        if let Some(a)=value.pointer(path).and_then(Value::as_array){return Some(a.iter().any(|v|v.as_str().is_some_and(|s|s=="image"||s.starts_with("image/"))));}
    }
    value.get("vision").and_then(Value::as_bool)
}

fn parse_opencode(text: &str, warnings:&mut Vec<String>)->Result<Vec<ImportedProfile>,String>{
    let data:Value=json5::from_str(text).map_err(|_|"Could not parse the OpenCode JSON/JSONC configuration.")?;
    parse_opencode_value(&data,&[],MAX_OPENCODE_MODELS,warnings)
}
fn parse_opencode_value(data:&Value, additional:&[String],limit:usize,warnings:&mut Vec<String>)->Result<Vec<ImportedProfile>,String>{
    let mut map=data.get("provider").and_then(Value::as_object).cloned().unwrap_or_default();
    if let Some(v2)=data.get("providers").and_then(Value::as_object){
        for (id,def) in v2 {
            let mut merged=map.get(id).and_then(Value::as_object).cloned().unwrap_or_default();
            if let Some(fields)=def.as_object(){
                for(k,v)in fields {
                    if k=="models" {
                        let mut models=merged.get(k).and_then(Value::as_object).cloned().unwrap_or_default();
                        if let Some(extra)=v.as_object(){models.extend(extra.clone());}
                        merged.insert(k.clone(),Value::Object(models));
                    } else {merged.insert(k.clone(),v.clone());}
                }
                map.insert(id.clone(),Value::Object(merged));
            }
        }
    }
    let mut refs=additional.to_vec();
    for key in ["model","small_model","smallModel"]{
        if let Some(s)=data.get(key).and_then(Value::as_str){refs.push(s.to_owned());}
    }
    for key in ["agent","agents"]{
        if let Some(agents)=data.get(key).and_then(Value::as_object){
            for agent in agents.values(){if let Some(s)=agent.get("model").and_then(Value::as_str){refs.push(s.to_owned());}}
        }
    }
    for (provider,def) in &map {if let Some(models)=def.get("models").and_then(Value::as_object){refs.extend(models.keys().map(|model|format!("{provider}/{model}")));}}
    let unique_refs:Vec<_>={let mut seen=HashSet::new();refs.into_iter().filter(|r|seen.insert(r.clone())).collect()};
    if unique_refs.len()>limit{warnings.push(format!("Scan limited to {limit} model references; {} additional references omitted.",unique_refs.len()-limit));}
    let mut seen=HashSet::new();
    let mut result=Vec::new();
    let mut omitted=0;
    for model_ref in unique_refs.into_iter().take(limit){
        match profile_from(&model_ref,&map){
            Ok(mut profile)=>{
                let disabled=data.get("disabled_providers").and_then(Value::as_array).is_some_and(|a|a.iter().any(|v|v.as_str()==Some(profile.original_provider.as_str())));
                let allowed=data.get("enabled_providers").and_then(Value::as_array).is_none_or(|a|a.iter().any(|v|v.as_str()==Some(profile.original_provider.as_str())));
                if disabled||!allowed{profile.available=false;profile.unavailable_reason=Some("Model disabled in OpenCode".into());}
                if seen.insert(profile_key(&profile)){result.push(profile);}
            },
            Err(())=>omitted+=1
        }
    }
    if omitted>0 {warnings.push(format!("{omitted} malformed or sensitive model reference(s) omitted."));}
    Ok(result)
}

#[path = "providers_windows/opencode_inventory.rs"]
pub mod opencode_inventory;
#[path = "providers_windows/opencode_service.rs"]
pub mod opencode_service;
#[cfg(test)]
use opencode_inventory::scan_opencode_dir;

pub fn provider_launch_env(settings: &ProviderSettings, key: Option<&str>) -> Result<Vec<(String, String)>, String> {
    let s = validate(settings.clone())?;
    let p = info(&s.provider).ok_or("Unknown provider.")?;
    if !p.available { return Err("This provider is unavailable in the original engine on this platform.".into()); }
    if key.is_some_and(|k| k.len() > 8192 || k.bytes().any(|c| c.is_ascii_control())) { return Err("Credential format is invalid.".into()); }
    if p.auth == "codex" && key.is_some_and(|k| !k.trim().is_empty()) { return Err("ChatGPT plan does not require an API key.".into()); }
    if matches!(p.auth, "api-key" | "access-token") && !key.is_some_and(|k| !k.trim().is_empty()) { return Err("Enter the provider credential for this session.".into()); }
    let vendor = core_vendor(&s.provider);
    let mut vars = vec![("FREEFALL_PROVIDER".into(), format!("{vendor}:{}", s.model))];
    if let Some(url) = s.base_url { vars.push((format!("FREEFALL_{}_BASE_URL", vendor.to_uppercase().replace('-', "_")), url)); }
    if let Some(name) = key_env(&s.provider) { vars.push((name.into(), key.unwrap_or_default().to_owned())); }
    Ok(vars)
}


#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexStatus {
    pub status: &'static str,
    pub message: &'static str,
}

fn status(kind: &'static str) -> CodexStatus {
    let message = match kind {
        "unsupported" => "ChatGPT-plan authentication is unavailable in the original Windows engine.",
        "missing" => "No trusted Codex CLI found. Install Codex using its official distribution, then use this sign-in button.",
        "chatgpt" => "Codex reports an existing ChatGPT sign-in.",
        "api-key" => "Codex is signed in with an API key, not a ChatGPT plan.",
        "signed-out" => "Codex is installed but signed out.",
        _ => "Could not determine Codex sign-in status.",
    };
    CodexStatus { status: kind, message }
}

fn classify_codex(exit_success: bool, output: &str) -> CodexStatus {
    let output = output.to_ascii_lowercase();
    if !exit_success || output.contains("not logged in") { status("signed-out") }
    else if output.contains("chatgpt") { status("chatgpt") }
    else if output.contains("api key") { status("api-key") }
    else { status("unknown") }
}

#[cfg(unix)]
fn safe_owned(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    fs::metadata(path).is_ok_and(|m| (m.uid() == 0 || m.uid() == unsafe { libc::geteuid() }) && m.mode() & 0o022 == 0)
}

#[cfg(unix)]
fn trusted_codex(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    if !path.is_absolute() { return false; }
    let Ok(real) = path.canonicalize() else { return false; };
    let Ok(metadata) = fs::metadata(&real) else { return false; };
    metadata.is_file() && metadata.permissions().mode() & 0o111 != 0 && safe_owned(&real)
        && path.parent().is_some_and(safe_owned) && real.parent().is_some_and(safe_owned)
}

#[cfg(unix)]
fn codex_dirs(home: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![home.join(".local/bin"), PathBuf::from("/opt/homebrew/bin"), PathBuf::from("/usr/local/bin"),
        home.join(".npm-global/bin"), home.join(".bun/bin"), home.join(".volta/bin"), home.join(".cargo/bin")];
    if let Ok(entries) = fs::read_dir(home.join(".nvm/versions/node")) {
        let mut bins: Vec<_> = entries.flatten().map(|e| e.path().join("bin")).collect();
        bins.sort_by(|a,b| b.cmp(a));
        dirs.extend(bins);
    }
    let cwd = env::current_dir().ok().and_then(|p| p.canonicalize().ok());
    dirs.extend(env::var_os("PATH").into_iter().flat_map(|p| env::split_paths(&p).collect::<Vec<_>>()).filter(|p| p.is_absolute() && p.canonicalize().ok() != cwd));
    dirs.extend(["/usr/bin", "/bin", "/usr/sbin", "/sbin"].map(PathBuf::from));
    let mut seen = HashSet::new();
    dirs.retain(|p| p.is_absolute() && p.is_dir() && safe_owned(p) && seen.insert(p.clone()));
    dirs
}

#[cfg(unix)]
fn find_codex(home: &Path) -> Option<PathBuf> {
    codex_dirs(home).into_iter().map(|p| p.join("codex")).find(|p| trusted_codex(p))
}

#[cfg(unix)]
fn codex_command(codex: &Path, home: &Path) -> std::process::Command {
    let mut command = std::process::Command::new(codex);
    command.env_clear().current_dir(home).stdin(std::process::Stdio::null());
    for (k, v) in env::vars_os() {
        let key = k.to_string_lossy();
        if matches!(key.as_ref(), "HOME" | "USER" | "LOGNAME" | "SHELL" | "TMPDIR" | "LANG" | "TERM" | "CODEX_HOME" | "SSL_CERT_FILE" | "SSL_CERT_DIR" | "HTTPS_PROXY" | "HTTP_PROXY" | "NO_PROXY" | "ALL_PROXY" | "https_proxy" | "http_proxy" | "no_proxy" | "all_proxy" | "DISPLAY" | "WAYLAND_DISPLAY" | "XAUTHORITY" | "DBUS_SESSION_BUS_ADDRESS" | "XDG_RUNTIME_DIR" | "XDG_SESSION_TYPE" | "XDG_CURRENT_DESKTOP" | "DESKTOP_SESSION" | "XDG_CONFIG_HOME" | "XDG_DATA_HOME") || key.starts_with("LC_") { command.env(k,v); }
    }
    let mut dirs: Vec<PathBuf> = codex.parent().map(Path::to_path_buf).into_iter().collect();
    if let Some(dir) = codex.canonicalize().ok().and_then(|p| p.parent().map(Path::to_path_buf)) { dirs.push(dir); }
    dirs.extend(codex_dirs(home));
    let mut seen = HashSet::new();
    dirs.retain(|p| p.is_dir() && safe_owned(p) && seen.insert(p.clone()));
    if let Ok(path) = env::join_paths(dirs) { command.env("PATH", path); }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        let owner = unsafe { libc::getpid() };
        unsafe { command.pre_exec(move || { if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 { return Err(std::io::Error::last_os_error()); } if libc::getppid() != owner { return Err(std::io::Error::new(std::io::ErrorKind::Interrupted,"Desktop app exited")); } Ok(()) }); }
    }
    command
}

#[cfg(unix)]
fn local_codex_status(home: &Path) -> CodexStatus {
    use std::{os::fd::AsRawFd, process::Stdio, time::{Duration, Instant}};
    let Some(codex) = find_codex(home) else { return status("missing"); };
    let Ok(mut child) = codex_command(&codex, home).args(["login", "status"]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() else { return status("unknown"); };
    let Some(mut stdout) = child.stdout.take() else { let _=child.kill(); let _=child.wait(); return status("unknown"); };
    let Some(mut stderr) = child.stderr.take() else { let _=child.kill(); let _=child.wait(); return status("unknown"); };
    for fd in [stdout.as_raw_fd(), stderr.as_raw_fd()] {
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
        if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 { let _=child.kill(); let _=child.wait(); return status("unknown"); }
    }
    fn drain(pipe: &mut impl Read, output: &mut Vec<u8>) {
        let mut buffer = [0u8; 2048];
        for _ in 0..8 { match pipe.read(&mut buffer) { Ok(n) if n > 0 => { let take = n.min(8192usize.saturating_sub(output.len())); output.extend_from_slice(&buffer[..take]); }, _ => break } }
    }
    let mut bytes = Vec::new();
    let start = Instant::now();
    loop {
        drain(&mut stdout, &mut bytes); drain(&mut stderr, &mut bytes);
        match child.try_wait() {
            Ok(Some(code)) => { drain(&mut stdout,&mut bytes); drain(&mut stderr,&mut bytes); return classify_codex(code.success(), &String::from_utf8_lossy(&bytes)); },
            Ok(None) if start.elapsed() < Duration::from_secs(15) => std::thread::sleep(Duration::from_millis(30)),
            _ => { let _=child.kill(); let _=child.wait(); return status("unknown"); }
        }
    }
}

#[cfg(not(unix))]
fn local_codex_status(_: &Path) -> CodexStatus { status("unsupported") }

static CODEX_LOGIN_STATE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

#[tauri::command]
pub async fn codex_status(app: AppHandle) -> CodexStatus {
    let Ok(home) = app.path().home_dir() else { return status("unknown"); };
    tauri::async_runtime::spawn_blocking(move || local_codex_status(&home)).await.unwrap_or_else(|_| status("unknown"))
}

#[cfg(unix)]
fn perform_codex_login(home: &Path) -> Result<CodexStatus, String> {
    use std::{process::Stdio, time::{Duration, Instant}};
    let codex = find_codex(home).ok_or("No trusted Codex CLI found. Install the official CLI first.")?;
    if CODEX_LOGIN_STATE.compare_exchange(0,1,Ordering::AcqRel,Ordering::Acquire).is_err() { return Err("Another Codex sign-in is already waiting.".into()); }
    struct ResetBusy;
    impl Drop for ResetBusy { fn drop(&mut self) { CODEX_LOGIN_STATE.store(0,Ordering::Release); } }
    let _reset = ResetBusy;
    let mut child = codex_command(&codex,home).arg("login").stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|_| "Could not launch Codex sign-in.")?;
    let start = Instant::now();
    loop {
        if CODEX_LOGIN_STATE.load(Ordering::Acquire) == 2 { let _=child.kill(); let _=child.wait(); return Err("Codex sign-in cancelled.".into()); }
        if start.elapsed() > Duration::from_secs(180) { let _=child.kill(); let _=child.wait(); return Err("Codex sign-in timed out. Finish in your browser or try again.".into()); }
        match child.try_wait() {
            Ok(Some(code)) => {
                let after = local_codex_status(home);
                if after.status == "chatgpt" { return Ok(after); }
                return Err(if code.success() { "Codex did not report a ChatGPT sign-in. Choose ChatGPT in the browser." } else { "Codex sign-in did not finish. Try again." }.into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => { let _=child.kill(); let _=child.wait(); return Err("Could not monitor Codex sign-in.".into()); }
        }
    }
}

#[cfg(not(unix))]
fn perform_codex_login(_: &Path) -> Result<CodexStatus, String> { Err("Trusted Codex discovery is not available on this platform.".into()) }

#[tauri::command]
pub async fn codex_login(app: AppHandle) -> Result<CodexStatus, String> {
    let home = app.path().home_dir().map_err(|_| "Could not locate the home folder.")?;
    tauri::async_runtime::spawn_blocking(move || perform_codex_login(&home)).await.map_err(|_| "Codex sign-in could not run.")?
}

#[tauri::command]
pub fn cancel_codex_login() -> bool {
    CODEX_LOGIN_STATE.compare_exchange(1,2,Ordering::AcqRel,Ordering::Acquire).is_ok() || CODEX_LOGIN_STATE.load(Ordering::Acquire) == 2
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setting(provider: &str, model: &str, url: Option<&str>) -> ProviderSettings {
        ProviderSettings { provider: provider.into(), model: model.into(), base_url: url.map(str::to_owned), open_code_sync: false }
    }
    #[test] fn direct_catalog_and_fresh_settings_do_not_invent_models_or_launch_routes() {
        assert!(provider_catalog().iter().all(|provider| provider.default_model.is_empty()));
        let settings = ProviderSettings::default();
        assert!(settings.provider.is_empty() && settings.model.is_empty() && settings.base_url.is_none());
        assert!(!settings.open_code_sync);
        assert!(provider_launch_env(&settings, None).is_err());
        assert!(provider_launch_env(&settings, Some("synthetic-test-key")).is_err());
        for provider in provider_catalog().iter().filter(|provider| provider.auth != "codex") {
            assert!(validate(setting(provider.id, "", provider.default_base_url)).is_err());
        }
        let configured = setting("openai-compatible", "explicit-local-model", Some("http://127.0.0.1:8000/v1"));
        assert!(provider_launch_env(&configured, None).unwrap().contains(&("FREEFALL_PROVIDER".into(), "openai-compatible:explicit-local-model".into())));
    }
    #[test] fn codex_status_classifies_without_exposing_output() {
        assert_eq!(classify_codex(true, "Logged in using ChatGPT").status, "chatgpt");
        assert_eq!(classify_codex(true, "Logged in using an API key - sk-secret").status, "api-key");
        assert_eq!(classify_codex(false, "Not logged in").status, "signed-out");
        assert!(!serde_json::to_string(&classify_codex(true, "API key sk-secret")).unwrap().contains("sk-secret"));
    }
    #[test] fn launch_vendor_and_key_mapping() {
        let vars = provider_launch_env(&setting("grok", "grok-model", None), Some("test-only-key")).unwrap();
        assert!(vars.contains(&("FREEFALL_PROVIDER".into(), "openai-compatible:grok-model".into())));
        assert!(vars.contains(&("FREEFALL_OPENAI_COMPATIBLE_BASE_URL".into(), "https://api.grok.com/v1".into())));
        assert!(vars.contains(&("OPENAI_COMPATIBLE_API_KEY".into(), "test-only-key".into())));
        assert!(provider_launch_env(&setting("grok", "grok-model", None), None).is_err());
        assert_eq!(provider_launch_env(&setting("chatgpt", "", None), None).is_ok(), !cfg!(windows));
    }
    #[test] fn endpoint_restrictions() {
        for url in ["http://example.com/v1", "https://user:secret@example.com/v1", "https://example.com/v1?key=secret", "https://example.com/v1#token", "file:///tmp/key"] {
            assert!(checked_url(url).is_err());
        }
        assert!(checked_url("http://127.0.0.1:1234/v1").is_ok());
        assert!(validate(setting("openai", "gpt-model", Some("https://example.com/v1"))).is_err());
        assert!(validate(setting("vertex", "google/gemini-x", Some("https://aiplatform.googleapis.com/v1/projects/my-project/locations/global/endpoints/openapi"))).is_ok());
        assert!(validate(setting("vertex", "google/gemini-x", Some("https://aiplatform.googleapis.com.evil.com/v1/projects/my-project/locations/global/endpoints/openapi"))).is_err());
    }
    #[test] fn opencode_v1_v2_jsonc_and_no_secrets() {
        let mut warnings = Vec::new();
        let result = parse_opencode(r#"{ // V1 and V2 fixtures
            "model": "anthropic/my-alias#fast",
            "provider": {"anthropic":{"options":{"apiKey":"secret-a"},"models":{"my-alias":{"id":"claude-real"}}}},
            "providers":{"local":{"package":"aisdk:@ai-sdk/openai-compatible","settings":{"baseURL":"http://localhost:8000/v1","apiKey":"secret-b"},"models":{"code-model":{"modelID":"real-model"}}},
                         "bad":{"package":"@ai-sdk/openai-compatible","settings":{"baseURL":"https://host/v1?key=secret-c"},"models":{"bad-model":{}}}},
            "apiKey":"secret-d",
        }"#, &mut warnings).unwrap();
        assert_eq!(result.len(), 3);
        assert_eq!(result[0].model, "claude-real");
        assert!(result.iter().any(|p|p.original_provider=="local" && p.model=="real-model" && p.available));
        assert!(result.iter().any(|p|p.original_provider=="bad" && !p.available && p.base_url.is_none()));
        let json = serde_json::to_string(&result).unwrap();
        for secret in ["secret-a", "secret-b", "secret-c", "secret-d"] { assert!(!json.contains(secret)); }
        assert!(warnings.is_empty());
    }
    #[test] fn opencode_explicit_inventory_is_bounded_and_keeps_provenance(){
        let mut configured=serde_json::Map::new();for i in 0..700{configured.insert(format!("model-{i}"),serde_json::json!({"modelID":format!("remote/model-{i}"),"name":format!("Display {i}")}));}
        let fixture=serde_json::json!({"model":"company/model-0","small_model":"openai/small","agent":{"research":{"model":"openai/research"}},"providers":{"company":{"name":"Company models","package":"@opencode/ai/providers/openai-compatible","settings":{"baseURL":"https://gateway.example/v1","apiKey":"synthetic-private-key"},"models":configured},"foreign":{"name":"Foreign","package":"unsupported-plugin","settings":{"baseURL":"https://server.example/v1?token=synthetic-private-token"},"models":{"model-x":{}}}}});
        let mut warnings=Vec::new();let profiles=parse_opencode(&fixture.to_string(),&mut warnings).unwrap();assert_eq!(profiles.len(),703);assert!(profiles.iter().any(|p|p.original_provider=="company"&&p.original_model=="model-699"&&p.model=="remote/model-699"&&p.name=="Company models"&&p.available));assert!(profiles.iter().any(|p|p.original_provider=="foreign"&&!p.available&&p.base_url.is_none()));assert!(profiles.iter().any(|p|p.model=="small"&&p.available));assert!(profiles.iter().any(|p|p.model=="research"&&p.available));let wire=serde_json::to_string(&profiles).unwrap();assert!(!wire.contains("synthetic-private-key"));assert!(!wire.contains("synthetic-private-token"));
        let mut big=serde_json::Map::new();for i in 0..4100{big.insert(format!("model-{i}"),serde_json::json!({}));}let fixture=serde_json::json!({"provider":{"openai":{"models":big}}});let mut warnings=Vec::new();let profiles=parse_opencode(&fixture.to_string(),&mut warnings).unwrap();assert_eq!(profiles.len(),4096);assert!(warnings.iter().any(|w|w.contains("additional references omitted")));
    }
    #[test] fn opencode_multiple_global_files_merge_identity_and_survive_errors() {
        let dir = env::temp_dir().join(format!("freefall-opencode-{}-{}",std::process::id(),TEMP_ID.fetch_add(1,Ordering::Relaxed)));
        fs::create_dir_all(&dir).unwrap();
        let same=r#"{ "providers": {"local":{"name":"Local models","package":"@opencode/ai/providers/openai-compatible","settings":{"baseURL":"http://localhost:8000/v1"},"models":{"alias":{"modelID":"real-model"}}}} }"#;
        fs::write(dir.join("opencode.json"),same).unwrap();
        fs::write(dir.join("opencode.jsonc"),same).unwrap();
        fs::write(dir.join("auth.json"),r#"{"private":"must-not-read"}"#).unwrap();
        let both=scan_opencode_dir(&dir);assert_eq!(both.profiles.len(),1);assert_eq!(both.profiles[0].sources,vec!["opencode.json","opencode.jsonc"]);assert_eq!(both.profiles[0].original_model,"alias");
        fs::write(dir.join("opencode.json"),"{broken").unwrap();
        let partial=scan_opencode_dir(&dir);assert_eq!(partial.profiles.len(),1);assert_eq!(partial.profiles[0].sources,vec!["opencode.jsonc"]);assert_eq!(partial.warnings,vec![String::from("opencode.json: Could not parse the OpenCode JSON/JSONC configuration."),String::from("Only explicitly configured models are available. Enable the installed OpenCode model list to see connected models.")]);
        assert!(!serde_json::to_string(&partial).unwrap().contains("must-not-read"));fs::remove_dir_all(dir).unwrap();
    }
    #[test] fn settings_are_nonsecret_and_atomic() {
        let dir = std::env::temp_dir().join(format!("freefall-provider-test-{}-{}", std::process::id(), TEMP_ID.fetch_add(1, Ordering::Relaxed)));
        let path = dir.join(SETTINGS_FILE);
        assert!(serde_json::from_str::<ProviderSettings>(r#"{"provider":"openai","model":"gpt","baseUrl":null,"apiKey":"secret"}"#).is_err());
        write_settings(&path, setting("ollama", "local-model", None)).unwrap();
        let before = fs::read_to_string(&path).unwrap();
        assert!(write_settings(&path, setting("openai", "model", Some("http://unsafe.test"))).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
        write_settings(&path, setting("gemini", "gemini-model", None)).unwrap();
        let after: ProviderSettings = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(after.provider, "gemini");
        fs::remove_dir_all(dir).unwrap();
    }
}

const MAX_DISCOVERY_BYTES: usize = 2 * 1024 * 1024;
const MAX_DISCOVERY_MODELS: usize = 1000;

#[derive(Serialize)]
pub struct DiscoveredModel {
    pub id: String,
    pub name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveryResult {
    pub models: Vec<DiscoveredModel>,
    pub message: String,
    pub count: usize,
}

fn discovery_request(client: &reqwest::Client, mut settings: ProviderSettings, api_key: Option<&str>) -> Result<reqwest::Request, String> {
    use reqwest::header::{HeaderValue, ACCEPT};
    match settings.provider.as_str() {
        "chatgpt" => return Err("ChatGPT uses Codex sign-in. Check the Codex status and enter the model manually.".into()),
        "vertex" => return Err("Vertex Chat Completions does not provide a compatible model catalog. Enter your deployed model manually.".into()),
        _ => {}
    }
    settings.model = "catalog".into();
    let settings = validate(settings)?;
    let p = info(&settings.provider).ok_or("Unknown provider.")?;
    let base = settings.base_url.as_deref().ok_or("Enter a base URL.")?;
    let mut url = checked_url(&format!("{base}/models"))?;
    if p.id == "anthropic" { url.query_pairs_mut().append_pair("limit", "100"); }
    if p.id == "gemini" { url.query_pairs_mut().append_pair("pageSize", "100"); }
    let mut request = client.get(url).header(ACCEPT, "application/json");
    let key = api_key.filter(|key| !key.is_empty());
    if let Some(key) = key {
        if key.len() > 8192 || !key.bytes().all(|c| (0x21..=0x7e).contains(&c)) {
            return Err("Enter a valid API key without spaces or control characters.".into());
        }
        let (header, value) = match p.id {
            "anthropic" => ("x-api-key", key.to_owned()),
            "gemini" => ("x-goog-api-key", key.to_owned()),
            _ => ("authorization", format!("Bearer {key}")),
        };
        let mut value = HeaderValue::from_str(&value).map_err(|_| "Enter a valid API key.")?;
        value.set_sensitive(true);
        request = request.header(header, value);
    } else if p.auth != "optional" {
        return Err("Enter an API key to check this provider.".into());
    }
    if p.id == "anthropic" { request = request.header("anthropic-version", "2023-06-01"); }
    request.build().map_err(|_| "Could not prepare the model catalog request.".into())
}

fn catalog_status(status: u16) -> &'static str {
    match status {
        300..=399 => "Provider redirected the request. Redirects are blocked; check the base URL.",
        401 | 403 => "Provider rejected access. Check the API key and account permissions.",
        404 | 405 => "This endpoint does not expose a compatible model catalog. Enter the model manually.",
        429 => "Provider rate limit reached. Try again later.",
        500..=599 => "Provider is temporarily unavailable. Try again later.",
        _ => "Provider rejected the model catalog request. Check the connection settings.",
    }
}

fn catalog_network_error(error: reqwest::Error) -> String {
    if error.is_timeout() { "The provider did not respond in time.".into() }
    else { "Could not connect to the provider. Check the network, endpoint and TLS certificate.".into() }
}

fn parse_discovery(provider: &str, body: &[u8], key: Option<&str>) -> Result<DiscoveryResult, String> {
    let json: Value = serde_json::from_slice(body).map_err(|_| "Provider returned an invalid model catalog.")?;
    let gemini = provider == "gemini";
    let entries = json.get(if gemini { "models" } else { "data" }).and_then(Value::as_array)
        .ok_or("Provider returned an unsupported model catalog format.")?;
    let no_key = |value: &str| !key.is_some_and(|key| !key.is_empty() && value.contains(key));
    let mut models = Vec::new();
    let mut seen = HashSet::new();
    for entry in entries {
        let id = if gemini {
            if !entry.get("supportedGenerationMethods").and_then(Value::as_array)
                .is_some_and(|methods| methods.iter().any(|method| method.as_str() == Some("generateContent"))) { continue; }
            entry.get("name").and_then(Value::as_str).and_then(|name| name.strip_prefix("models/"))
        } else {
            entry.get("id").and_then(Value::as_str)
        };
        let Some(id) = id.filter(|id| valid_model(id) && no_key(id)) else { continue; };
        if !seen.insert(id) { continue; }
        let name = entry.get(if gemini { "displayName" } else if provider == "anthropic" { "display_name" } else { "name" })
            .and_then(Value::as_str)
            .filter(|name| !name.trim().is_empty() && name.len() <= 200 && no_key(name) && !name.chars().any(|c| c.is_control() || matches!(c, '<' | '>' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')))
            .unwrap_or(id);
        models.push(DiscoveredModel { id: id.into(), name: name.into() });
        if models.len() >= MAX_DISCOVERY_MODELS { break; }
    }
    let count = models.len();
    let partial = entries.len() > MAX_DISCOVERY_MODELS || json.get("has_more").and_then(Value::as_bool) == Some(true)
        || json.get("nextPageToken").and_then(Value::as_str).is_some_and(|value| !value.is_empty());
    let message = if count == 0 { "Catalog endpoint reached. No selectable models returned; enter a model manually." }
        else if partial { "Catalog endpoint reached. Showing a limited page. Model IDs may also be entered manually." }
        else if matches!(provider, "openrouter" | "vercel") { "Public catalog received. This does not confirm the API key or image input capability." }
        else { "Catalog endpoint reached. Image input capability still needs to be verified before running a task." };
    Ok(DiscoveryResult { models, count, message: message.into() })
}

#[tauri::command]
pub async fn discover_models(settings: ProviderSettings, api_key: Option<String>) -> Result<DiscoveryResult, String> {
    use std::time::Duration;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(15))
        .build().map_err(|_| "Could not initialize a secure provider connection.")?;
    let request = discovery_request(&client, settings.clone(), api_key.as_deref())?;
    let mut response = client.execute(request).await.map_err(catalog_network_error)?;
    if !response.status().is_success() { return Err(catalog_status(response.status().as_u16()).into()); }
    if response.content_length().is_some_and(|length| length > MAX_DISCOVERY_BYTES as u64) {
        return Err("Provider model catalog exceeds the response size limit.".into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(catalog_network_error)? {
        if bytes.len().saturating_add(chunk.len()) > MAX_DISCOVERY_BYTES {
            return Err("Provider model catalog exceeds the response size limit.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    parse_discovery(&settings.provider, &bytes, api_key.as_deref())
}

#[cfg(test)]
mod discovery_tests {
    use super::*;
    fn settings(provider: &str, url: Option<&str>) -> ProviderSettings {
        ProviderSettings { provider: provider.into(), model: "".into(), base_url: url.map(str::to_owned), open_code_sync: false }
    }

    #[test]
    fn catalog_request_routes_and_keeps_keys_out_of_urls() {
        let client = reqwest::Client::new();
        let routes = [
            ("openai", "https://api.openai.com/v1/models", "authorization", "Bearer example-key"),
            ("anthropic", "https://api.anthropic.com/v1/models?limit=100", "x-api-key", "example-key"),
            ("gemini", "https://generativelanguage.googleapis.com/v1beta/models?pageSize=100", "x-goog-api-key", "example-key"),
            ("deepseek", "https://api.deepseek.com/models", "authorization", "Bearer example-key"),
            ("grok", "https://api.grok.com/v1/models", "authorization", "Bearer example-key"),
            ("kimi", "https://api.moonshot.ai/v1/models", "authorization", "Bearer example-key"),
            ("openrouter", "https://openrouter.ai/api/v1/models", "authorization", "Bearer example-key"),
            ("vercel", "https://ai-gateway.vercel.sh/v1/models", "authorization", "Bearer example-key"),
        ];
        for (provider, url, header, value) in routes {
            let request = discovery_request(&client, settings(provider, None), Some("example-key")).unwrap();
            assert_eq!(request.url().as_str(), url);
            assert_eq!(request.method(), reqwest::Method::GET);
            assert_eq!(request.headers()[header], value);
            assert!(request.headers()[header].is_sensitive());
            assert!(request.body().is_none());
        }
        let request = discovery_request(&client, settings("anthropic", None), Some("example-key")).unwrap();
        assert_eq!(request.headers()["anthropic-version"], "2023-06-01");
        let local = discovery_request(&client, settings("ollama", None), None).unwrap();
        assert_eq!(local.url().as_str(), "http://localhost:11434/v1/models");
        assert!(!local.headers().contains_key("authorization"));
    }

    #[test]
    fn rejects_unsupported_untrusted_and_malformed_requests() {
        let client = reqwest::Client::new();
        for provider in ["chatgpt", "vertex", "unknown"] {
            assert!(discovery_request(&client, settings(provider, None), Some("example-key")).is_err());
        }
        for endpoint in ["https://evil.example/v1", "https://api.openai.com@evil.example/v1", "https://api.openai.com/v1?key=secret"] {
            assert!(discovery_request(&client, settings("openai", Some(endpoint)), Some("example-key")).is_err());
        }
        assert!(discovery_request(&client, settings("openai-compatible", Some("http://evil.example/v1")), Some("example-key")).is_err());
        assert!(discovery_request(&client, settings("openai", None), Some("example-key\r\nInjected: yes")).is_err());
        assert!(discovery_request(&client, settings("openai", None), None).is_err());
        assert!(validate(settings("openai", None)).is_err());
    }

    fn mock_catalog(response: &'static str) -> (ProviderSettings, std::thread::JoinHandle<String>) {
        use std::{net::TcpListener, time::Duration};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        let worker = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") && request.len() < 8192 {
                let mut byte = [0];
                socket.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            socket.write_all(response.as_bytes()).unwrap();
            String::from_utf8(request).unwrap()
        });
        (settings("openai-compatible", Some(&base)), worker)
    }

    #[test]
    fn desktop_discovery_reads_local_catalog_and_blocks_redirects() {
        let (settings, worker) = mock_catalog("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{\"data\":[{\"id\":\"local-model\"}]}");
        let result = tauri::async_runtime::block_on(discover_models(settings, Some("example-key".into()))).unwrap();
        let request = worker.join().unwrap();
        assert_eq!(result.count, 1);
        assert!(request.starts_with("GET /v1/models HTTP/1.1\r\n"));
        assert!(request.contains("authorization: Bearer example-key\r\n"));
        let (settings, worker) = mock_catalog("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/redirected\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let result = tauri::async_runtime::block_on(discover_models(settings, None));
        worker.join().unwrap();
        assert_eq!(result.err().as_deref(), Some(catalog_status(302)));
    }

    #[test]
    fn parses_catalogs_and_never_returns_echoed_key() {
        let result = parse_discovery("anthropic", br#"{"data":[{"id":"claude-test","display_name":"Claude Test"},{"id":"claude-test"},{"id":"test-secret"},{"id":"other","display_name":"test-secret"},{"id":"bad id"}],"has_more":true}"#, Some("test-secret")).unwrap();
        assert_eq!(result.count, 2);
        assert_eq!(result.models[0].name, "Claude Test");
        assert_eq!(result.models[1].name, "other");
        assert!(result.message.contains("limited"));
        assert!(!serde_json::to_string(&result).unwrap().contains("test-secret"));
        let result = parse_discovery("gemini", br#"{"models":[{"name":"models/gemini-test","displayName":"Gemini Test","supportedGenerationMethods":["generateContent"]},{"name":"models/embed-test","supportedGenerationMethods":["embedContent"]}]}"#, None).unwrap();
        assert_eq!(result.count, 1);
        assert_eq!(result.models[0].id, "gemini-test");
        assert!(parse_discovery("openai", br#"{"error":{"message":"secret"}}"#, None).is_err());
        assert!(catalog_status(302).contains("blocked"));
        assert!(catalog_status(401).contains("rejected access"));
        assert!(catalog_status(429).contains("rate limit"));
    }
}
