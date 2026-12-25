import {DatabaseSync} from 'node:sqlite';
import {spawn} from 'node:child_process';
import {lstat,realpath,readdir,mkdir,writeFile,chmod} from 'node:fs/promises';
import {pathToFileURL,fileURLToPath} from 'node:url';
import path from 'node:path';
const windows=process.platform==='win32';
const privateMode=st=>windows||(st.uid===process.getuid()&&(st.mode&0o077)===0);
const executableMode=st=>windows||([0,process.getuid()].includes(st.uid)&&(st.mode&0o6022)===0&&(st.mode&0o111)!==0);
const PACKAGES=new Set(['deepseek','openai-compatible','openai/chat','groq','cerebras','togetherai','fireworks','moonshot','moonshot/chat','baseten','openrouter','deepinfra','digitalocean'].map(x=>'@opencode/ai/providers/'+x));
const fail=code=>Object.assign(new Error(code),{safeCode:code});
let diagnosticStage='input';
const diagnosticErrnos=new Set(['ENAMETOOLONG','ENOENT','EINVAL','EACCES','EPERM','EEXIST','ENOTDIR','EBUSY','ERR_SQLITE_ERROR','SQLITE_BUSY','SQLITE_CANTOPEN','SQLITE_IOERR','SQLITE_READONLY','SQLITE_LOCKED']);
function diagnosticCode(e){const os=diagnosticErrnos.has(e?.code)?e.code:'UNKNOWN';const sqlite=Number.isSafeInteger(e?.errcode)&&e.errcode>=0&&e.errcode<=65535?e.errcode:0;return `portable_profile_failed.${diagnosticStage}.${os}.${sqlite}`;}
const ID=/^[A-Za-z0-9._@+-]{1,120}$/;const MODEL=/^[A-Za-z0-9._@+:/-]{1,200}$/;
const isObj=x=>x!==null&&typeof x==='object'&&!Array.isArray(x);
const empty=x=>x===undefined||x===null||isObj(x)&&Object.keys(x).length===0||Array.isArray(x)&&x.length===0;
const keySafe=x=>typeof x==='string'&&x.length>0&&x.length<=16384&&!/[\x00-\x1f\x7f{ }]/.test(x);
function assertShape(x,keys,required=keys){if(!isObj(x)||Object.keys(x).some(k=>!keys.includes(k))||required.some(k=>!Object.hasOwn(x,k)))throw fail('invalid_request');}
function endpoint(raw){if(typeof raw!=='string'||raw.length>512||/[\s%{}]/.test(raw))throw fail('invalid_recipient');const u=new URL(raw);if(u.username||u.password||u.search||u.hash||!u.hostname||(u.protocol!=='https:'&&!(u.protocol==='http:'&&['127.0.0.1','localhost','[::1]'].includes(u.hostname))))throw fail('invalid_recipient');if(u.pathname.split('/').filter(Boolean).some(x=>!/^[-_.A-Za-z0-9]{1,64}$/.test(x)||/^(key|token|password|secret|auth)$/i.test(x)||/^(sk-|ghp_|github_pat_|aiza)/i.test(x)))throw fail('invalid_recipient');return u.href.replace(/\/+$/,'');}
async function ownerDir(p,emptyRequired=false){if(typeof p!=='string'||!path.isAbsolute(p)||await realpath(p)!==p)throw fail('unsafe_private_profile');const st=await lstat(p);if(!st.isDirectory()||st.isSymbolicLink()||!privateMode(st)||(emptyRequired&&(await readdir(p)).length))throw fail('unsafe_private_profile');}
export function configProjection(provider,model,expected,{inlineKey,envName}={}){
 if(!isObj(provider)||!isObj(model)||provider.id!==expected.providerID||model.providerID!==expected.providerID||model.id!==expected.modelAlias||model.modelID!==expected.modelID||model.package!==expected.package||!PACKAGES.has(model.package)||model.enabled!==true||!['enabled','auto'].includes(provider.activation))throw fail('model_changed');
 if(!empty(provider.headers)||!empty(provider.body)||!empty(provider.identity)||!empty(provider.experimental)||!empty(model.headers)||!empty(model.body)||!empty(model.experimental?.identity))throw fail('unsupported_connection_options');
 const ps=provider.settings??{},ms=model.settings??{};if(!isObj(ps)||!isObj(ms)||Object.keys(ps).some(k=>!['baseURL','apiKey','project','location'].includes(k))||Object.keys(ms).some(k=>!['baseURL','apiKey','project','location'].includes(k)))throw fail('unsupported_connection_options');
 const base=ps.baseURL===undefined?undefined:endpoint(ps.baseURL),modelBase=ms.baseURL===undefined?undefined:endpoint(ms.baseURL);if(base&&modelBase&&base!==modelBase||expected.recipient!==(modelBase??base))throw fail('recipient_changed');
 if(model.package.endsWith('/deepinfra')&&!expected.recipient.endsWith('/openai'))throw fail('recipient_changed');
 if(!isObj(model.capabilities)||!Array.isArray(model.capabilities.input)||!Array.isArray(model.capabilities.output)||!model.capabilities.input.some(x=>x==='image'||x.startsWith('image/'))||!model.capabilities.output.includes('text')||!Number.isSafeInteger(model.limit?.context)||model.limit.context<=0||!Number.isSafeInteger(model.limit?.output)||model.limit.output!==expected.maxOutputTokens)throw fail('model_changed');
 const optionalSettings=(s,base)=>{let o={};if(base!==undefined)o.baseURL=base;for(const k of ['project','location'])if(s[k]!==undefined){if(typeof s[k]!=='string'||s[k].length>120||!ID.test(s[k]))throw fail('unsupported_connection_options');o[k]=s[k];}return o;};
 const providerSettings=optionalSettings(ps,base),modelSettings=optionalSettings(ms,modelBase);
 if(inlineKey!==undefined){if(!keySafe(inlineKey))throw fail('unsupported_connection_key');if(ms.apiKey!==undefined)modelSettings.apiKey=inlineKey;else providerSettings.apiKey=inlineKey;}
 const p={name:expected.providerID,package:expected.package,settings:providerSettings,models:{[expected.modelAlias]:{modelID:expected.modelID,package:expected.package,name:typeof model.name==='string'?model.name:expected.modelAlias,type:'chat',settings:modelSettings,capabilities:{tools:model.capabilities.tools===true,input:model.capabilities.input,output:model.capabilities.output,...(typeof model.capabilities.temperature==='boolean'?{temperature:model.capabilities.temperature}:{})},limit:{context:model.limit.context,output:model.limit.output}}}};
 if(envName)p.env=[envName];
 if(typeof model.canonical==='string'&&ID.test(model.canonical))p.canonical=model.canonical;else if(typeof provider.canonical==='string'&&ID.test(provider.canonical))p.canonical=provider.canonical;
 return {model:expected.providerID+'/'+expected.modelAlias,plugins:[],automations:false,snapshots:false,providers:{[expected.providerID]:p}};
}
async function copyAuth(sourcePath,targetPath,credentialID,integrationID){
 diagnosticStage='source_path';if(typeof sourcePath!=='string'||!path.isAbsolute(sourcePath)||await realpath(sourcePath)!==sourcePath)throw fail('credential_store_unavailable');
 diagnosticStage='source_stat';const st=await lstat(sourcePath);if(!st.isFile()||st.isSymbolicLink()||!privateMode(st)||st.size>4*1024*1024*1024)throw fail('credential_store_unavailable');
 diagnosticStage='target_db_open';const db=new DatabaseSync(targetPath,{allowExtension:false,timeout:1000});const sourceURL=pathToFileURL(sourcePath);sourceURL.searchParams.set('mode','ro');
 try{
  diagnosticStage='source_attach';db.exec('PRAGMA trusted_schema=OFF;');db.prepare('ATTACH DATABASE ? AS source').run(sourceURL.href);
  diagnosticStage='schema';const schema=[['id','TEXT',0,1],['integration_id','TEXT',0,0],['label','TEXT',1,0],['value','TEXT',1,0],['connector_id','TEXT',0,0],['method_id','TEXT',0,0],['active','INTEGER',0,0],['time_created','INTEGER',1,0],['time_updated','INTEGER',1,0]];
  for(const scope of ['main','source']){if(db.prepare('SELECT type FROM '+scope+'.sqlite_master WHERE name=?').get('credential')?.type!=='table'||JSON.stringify(db.prepare('PRAGMA '+scope+'.table_info(credential)').all().map(r=>[r.name,r.type,r.notnull,r.pk]))!==JSON.stringify(schema))throw fail('credential_schema_unsupported');}
  diagnosticStage='counts';if(db.prepare('SELECT COUNT(*) AS n FROM main.credential').get().n!==0||db.prepare('SELECT COUNT(*) AS n FROM main.session_v2').get().n!==0)throw fail('private_profile_not_empty');
  diagnosticStage='begin';db.exec('BEGIN DEFERRED;');diagnosticStage='select';const selected=db.prepare('SELECT id FROM source.credential WHERE integration_id=? ORDER BY active DESC,time_created DESC,id DESC LIMIT 1').get(integrationID);if(selected?.id!==credentialID)throw fail('active_connection_changed');
  diagnosticStage='insert';const q=db.prepare("INSERT INTO main.credential(id,integration_id,label,value,connector_id,method_id,active,time_created,time_updated) SELECT id,integration_id,label,value,connector_id,method_id,active,time_created,time_updated FROM source.credential WHERE id=? AND integration_id=? AND connector_id IS NULL AND method_id IS NULL AND json_valid(value) AND json_extract(value,'$.type')='key' AND json_type(value,'$.key')='text' AND length(value)<=65536");
  if(q.run(credentialID,integrationID).changes!==1||db.prepare('SELECT COUNT(*) AS n FROM main.credential').get().n!==1||db.prepare('SELECT COUNT(*) AS n FROM main.session_v2').get().n!==0)throw fail('unsupported_connection_key');
  diagnosticStage='commit';db.exec('COMMIT;');diagnosticStage='detach';db.exec('DETACH DATABASE source');
 }finally{db.close();}
 diagnosticStage='source_recheck';const after=await lstat(sourcePath);if(after.ino!==st.ino||after.dev!==st.dev)throw fail('credential_store_changed');
}
async function startEmpty(cli,home){const env={HOME:home,XDG_CONFIG_HOME:path.join(home,'config'),XDG_DATA_HOME:path.join(home,'data'),XDG_CACHE_HOME:path.join(home,'cache'),XDG_STATE_HOME:path.join(home,'state'),XDG_RUNTIME_DIR:path.join(home,'runtime'),TMPDIR:path.join(home,'tmp'),PATH:'/usr/bin:/bin',OPENCODE_CONFIG:path.join(home,'config','opencode','opencode.json'),OPENCODE_CONFIG_CONTENT:'{"automations":false,"snapshots":false}',OPENCODE_DISABLE_MODELS_FETCH:'1',OPENCODE_DISABLE_AUTOUPDATE:'1',OPENCODE_DISABLE_EXTERNAL_PLUGINS:'1',NO_COLOR:'1',TERM:'dumb'};
 if(windows){const system=process.env.SystemRoot||process.env.SYSTEMROOT;if(!system||!path.isAbsolute(system))throw fail('native_permissions_unverified');Object.assign(env,{SystemRoot:system,WINDIR:system,USERPROFILE:home,APPDATA:path.join(home,'config'),LOCALAPPDATA:path.join(home,'data'),TEMP:path.join(home,'tmp'),TMP:path.join(home,'tmp'),PATH:[path.dirname(cli),path.join(system,'System32')].join(path.delimiter)});}
 await new Promise((ok,reject)=>{const c=spawn(cli,['auth','list','--standalone','--log-level','none'],{cwd:home,env,stdio:'ignore'});const timer=setTimeout(()=>{c.kill('SIGKILL');reject(fail('portable_initialization_timeout'));},15000);c.once('error',()=>{clearTimeout(timer);reject(fail('portable_initialization_failed'));});c.once('exit',code=>{clearTimeout(timer);code===0?ok():reject(fail('portable_initialization_failed'));});});
}
export async function preparePrivateProfile(s){
 assertShape(s,['consent','home','cli','sourceDB','provider','model','expected','credentialID','integrationID','inlineKey','envName','nativeWindows'],['consent','home','cli','provider','model','expected']);if(s.consent!==true)throw fail('consent_required');if(windows?s.nativeWindows!==true:s.nativeWindows!==undefined)throw fail('native_permissions_unverified');
 const e=s.expected;assertShape(e,['providerID','modelAlias','modelID','package','recipient','maxOutputTokens']);if(typeof e.providerID!=='string'||!ID.test(e.providerID)||typeof e.modelAlias!=='string'||!MODEL.test(e.modelAlias)||typeof e.modelID!=='string'||!MODEL.test(e.modelID)||!PACKAGES.has(e.package)||endpoint(e.recipient)!==e.recipient)throw fail('invalid_model');
 diagnosticStage='owner_path';await ownerDir(s.home,true);diagnosticStage='runtime_path';if(typeof s.cli!=='string'||!path.isAbsolute(s.cli)||await realpath(s.cli)!==s.cli||path.basename(s.cli)!==(windows?'opencode.exe':'opencode'))throw fail('portable_runtime_unverified');
 diagnosticStage='runtime_stat';const c=await lstat(s.cli);if(!c.isFile()||c.isSymbolicLink()||!executableMode(c))throw fail('portable_runtime_unverified');
 let auth='inline';if(s.credentialID!==undefined){if(typeof s.credentialID!=='string'||!/^cred_[A-Za-z0-9_-]{1,120}$/.test(s.credentialID)||typeof s.integrationID!=='string'||!ID.test(s.integrationID)||s.inlineKey!==undefined||s.envName!==undefined)throw fail('invalid_connection');auth='saved';}else if(s.envName!==undefined){if(typeof s.envName!=='string'||!/^[_A-Z][_A-Z0-9]{0,127}$/.test(s.envName)||s.inlineKey!==undefined)throw fail('invalid_connection');auth='environment';}else if(!keySafe(s.inlineKey)){throw fail('unsupported_connection_key');}
 diagnosticStage='projection';const config=configProjection(s.provider,s.model,e,{inlineKey:s.inlineKey,envName:s.envName});diagnosticStage='profile_dirs';for(const d of ['config','data','cache','state','runtime','tmp'])await mkdir(path.join(s.home,d),{mode:0o700});diagnosticStage='config_dir';await mkdir(path.join(s.home,'config','opencode'),{mode:0o700});diagnosticStage='config_write';await writeFile(path.join(s.home,'config','opencode','opencode.json'),JSON.stringify(config),{flag:'wx',mode:0o600});diagnosticStage='init_cli';await startEmpty(s.cli,s.home);
 diagnosticStage='db_stat';const target=path.join(s.home,'data','opencode','opencode.db');const t=await lstat(target);if(!t.isFile()||t.isSymbolicLink()||!privateMode(t))throw fail('private_profile_invalid');
 if(auth==='saved')await copyAuth(s.sourceDB,target,s.credentialID,s.integrationID);
 return {type:'prepared',auth};
}
if(process.argv[1]&&path.resolve(process.argv[1])===path.resolve(fileURLToPath(import.meta.url))){
 let data='',done=false;for await(const chunk of process.stdin){data+=chunk;if(Buffer.byteLength(data)>1024*1024){process.stdout.write(JSON.stringify({type:'error',code:'invalid_request'})+'\n');process.exit(1);}}
 try{const p=await preparePrivateProfile(JSON.parse(data));process.stdout.write(JSON.stringify(p)+'\n');}catch(e){process.stdout.write(JSON.stringify({type:'error',code:e?.safeCode||diagnosticCode(e)})+'\n');process.exitCode=1;}
}
