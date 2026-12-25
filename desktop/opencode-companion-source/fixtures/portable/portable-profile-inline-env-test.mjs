import http from 'node:http';
import assert from 'node:assert/strict';
import {once} from 'node:events';
import {spawn} from 'node:child_process';
import {randomBytes,createHash} from 'node:crypto';
import {mkdtemp,mkdir,writeFile,readFile,rm,chmod,copyFile,realpath,readdir} from 'node:fs/promises';
import {DatabaseSync,backup} from 'node:sqlite';
import path from 'node:path';import os from 'node:os';import {preparePrivateProfile} from './portable-profile.mjs';import {pathToFileURL} from 'node:url';
const oldCLI=path.resolve('cli230/package/bin/opencode'),newCLI=path.resolve('cli/package/bin/opencode'),guard=path.resolve('loopback-only.so');
const root=await realpath(await mkdtemp(path.join(os.tmpdir(),'freefall-synthetic-migration-')));await chmod(root,0o700);
const oldHome=path.join(root,'old-home'),cloneHome=path.join(root,'clone-home');const project=path.join(root,'private-project');await mkdir(project,{mode:0o700});
const authMode=process.argv[2]||'inline';const providerID='migration-fixture',modelAlias='claude-fable-5-1@default',wireID='synthetic-migrated-vision',key='synthetic-old-saved-key-never-log';
const png='iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAGUlEQVR4nGPUCKhgIAUwkaR6VMOohiGlAQARDQEQnT610QAAAABJRU5ErkJggg==';
let calls=0,ended=0,closed=0,error=null,waiters=[];
const gateway=http.createServer(async(req,res)=>{try{
 if(req.url==='/v1/models'){res.writeHead(200,{'Content-Type':'application/json'});res.end(JSON.stringify({data:[{id:wireID}]}));return;}
 const n=++calls;let raw='';for await(const chunk of req)raw+=chunk;const body=JSON.parse(raw);
 assert.equal(req.url,'/v1/chat/completions');assert.equal(body.model,wireID);assert.equal(req.headers.authorization,'Bearer '+key);
 assert(body.messages.some(m=>/data:image\/(?:png|jpeg);base64,/.test(JSON.stringify(m))));assert(body.messages.some(m=>JSON.stringify(m).includes('synthetic migrated prompt')));assert.equal(body.tools?.length??0,0);
 res.writeHead(200,{'Content-Type':'text/event-stream'});res.once('close',()=>{closed++;for(const f of waiters.splice(0))f();});const send=(d,f=null)=>res.write('data: '+JSON.stringify({id:'fixture',object:'chat.completion.chunk',created:0,model:wireID,choices:[{index:0,delta:d,finish_reason:f}]})+'\n\n');send({role:'assistant',content:'migrated '});const timer=setTimeout(()=>{if(res.destroyed)return;send({content:'image success'});send({},'stop');res.write('data: [DONE]\n\n');res.end();ended++;},n===1?150:8000);res.once('close',()=>clearTimeout(timer));
}catch(e){error=e;res.writeHead(400);res.end('fixture rejected');}});
gateway.listen(0,'127.0.0.1');await once(gateway,'listening');const recipient='http://127.0.0.1:'+gateway.address().port+'/v1';
const config={model:providerID+'/'+modelAlias,automations:false,snapshots:false,plugins:[],providers:{[providerID]:{name:'Synthetic custom gateway',package:'@opencode/ai/providers/openai-compatible',env:['SYNTH_FIXTURE_KEY'],settings:{baseURL:recipient,...(authMode==='inline'?{apiKey:key}:{})},models:{[modelAlias]:{modelID:wireID,package:'@opencode/ai/providers/openai-compatible',name:'Synthetic Migration',type:'chat',capabilities:{tools:true,input:['text','image'],output:['text'],temperature:false},limit:{context:16384,output:512}}}}}};

function cfg(home){return path.join(home,'config','opencode','opencode.json');}
function database(home){return path.join(home,'data','opencode','opencode.db');}
async function initialize(home){await mkdir(home,{mode:0o700});for(const d of ['config/opencode','data/opencode','cache','state'])await mkdir(path.join(home,d),{recursive:true,mode:0o700});await writeFile(cfg(home),JSON.stringify(config),{mode:0o600});}
const digest=async p=>createHash('sha256').update(await readFile(p)).digest('hex');
function environment(home,password){return {...(authMode==='env'?{SYNTH_FIXTURE_KEY:key}:{}),HOME:home,XDG_CONFIG_HOME:path.join(home,'config'),XDG_DATA_HOME:path.join(home,'data'),XDG_CACHE_HOME:path.join(home,'cache'),XDG_STATE_HOME:path.join(home,'state'),PATH:'/usr/bin:/bin',OPENCODE_CONFIG:cfg(home),OPENCODE_SERVER_PASSWORD:password,OPENCODE_CONFIG_CONTENT:'{"automations":false,"snapshots":false}',OPENCODE_DISABLE_MODELS_FETCH:'1',OPENCODE_DISABLE_AUTOUPDATE:'1',OPENCODE_DISABLE_EXTERNAL_PLUGINS:'1',HTTP_PROXY:'http://127.0.0.1:9',HTTPS_PROXY:'http://127.0.0.1:9',ALL_PROXY:'http://127.0.0.1:9',NO_PROXY:'127.0.0.1,localhost',LD_PRELOAD:guard};}
let services=[];
async function launch(cli,home,version){const probe=http.createServer();probe.listen(0,'127.0.0.1');await once(probe,'listening');const port=probe.address().port;await new Promise(r=>probe.close(r));const url='http://127.0.0.1:'+port,password=randomBytes(32).toString('base64url'),auth='Basic '+Buffer.from('opencode:'+password).toString('base64');const proc=spawn(cli,['serve','--hostname','127.0.0.1','--port',String(port),'--log-level','none'],{cwd:project,env:environment(home,password),stdio:'ignore'});services.push(proc);async function request(method,route,body,signal){const r=await fetch(url+route,{method,headers:{Authorization:auth,'Content-Type':'application/json'},...(body===undefined?{}:{body:JSON.stringify(body)}),signal});const raw=await r.text();if(!r.ok)throw Error(method+' '+route.split('?')[0]+' '+r.status);return raw?JSON.parse(raw):null;}
 for(let i=0;i<80;i++){try{const info=await request('GET','/api/info');assert.equal(info.version,version);assert.equal(info.pid,proc.pid);return {proc,request};}catch{await new Promise(r=>setTimeout(r,150));}}throw Error('version-specific local service did not start');}
async function stop(proc){if(proc.exitCode===null){proc.kill('SIGTERM');await Promise.race([once(proc,'exit'),new Promise(r=>setTimeout(r,1500))]);if(proc.exitCode===null){proc.kill('SIGKILL');await once(proc,'exit');}}}
async function copySelectedAuth(sourcePath,targetPath,credentialID){
 const db=new DatabaseSync(targetPath,{allowExtension:false,timeout:1000});const sourceURL=pathToFileURL(sourcePath);sourceURL.searchParams.set('mode','ro');
 try{
  db.exec('PRAGMA trusted_schema=OFF;');
  db.prepare('ATTACH DATABASE ? AS source').run(sourceURL.href);
  const expected=[['id','TEXT',0,1],['integration_id','TEXT',0,0],['label','TEXT',1,0],['value','TEXT',1,0],['connector_id','TEXT',0,0],['method_id','TEXT',0,0],['active','INTEGER',0,0],['time_created','INTEGER',1,0],['time_updated','INTEGER',1,0]];
  for(const scope of ['main','source']){const t=db.prepare('SELECT type FROM '+scope+'.sqlite_master WHERE name=?').get('credential');assert.equal(t.type,'table');const schema=db.prepare('PRAGMA '+scope+'.table_info(credential)').all().map(r=>[r.name,r.type,r.notnull,r.pk]);assert.deepEqual(schema,expected);}
  assert.throws(()=>db.exec('DELETE FROM source.credential WHERE 0'),/readonly|read.only/i);
  assert.equal(db.prepare('SELECT COUNT(*) AS n FROM main.credential').get().n,0);
  assert.equal(db.prepare('SELECT COUNT(*) AS n FROM source.credential').get().n,2);
  assert.equal(db.prepare('SELECT COUNT(*) AS n FROM source.session_v2').get().n,1);assert.equal(db.prepare('SELECT COUNT(*) AS n FROM main.session_v2').get().n,0);
  db.exec('BEGIN DEFERRED;');
  const current=db.prepare('SELECT id FROM source.credential WHERE integration_id=? ORDER BY active DESC,time_created DESC,id DESC LIMIT 1').get(providerID);
  assert.equal(current?.id,credentialID);
  const stmt=db.prepare("INSERT INTO main.credential(id,integration_id,label,value,connector_id,method_id,active,time_created,time_updated) SELECT id,integration_id,label,value,connector_id,method_id,active,time_created,time_updated FROM source.credential WHERE id=? AND integration_id=? AND connector_id IS NULL AND method_id IS NULL AND json_valid(value) AND json_extract(value,'$.type')='key' AND json_type(value,'$.key')='text' AND length(value)<=65536");
  assert.equal(stmt.run(credentialID,providerID).changes,1);
  assert.equal(db.prepare('SELECT COUNT(*) AS n FROM main.credential').get().n,1);assert.equal(db.prepare('SELECT COUNT(*) AS n FROM main.session_v2').get().n,0);
  
  db.exec('COMMIT;');db.exec('DETACH DATABASE source');
 }finally{db.close();}
}
function schemaStats(dbPath){const db=new DatabaseSync(dbPath,{readOnly:true});const rows=db.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name").all().map(r=>r.name);const cred=db.prepare('SELECT id,integration_id,active FROM credential WHERE integration_id=? ORDER BY active DESC,time_created DESC,id DESC').get(providerID);db.close();return {tables:rows.length,credentialID:cred?.id,active:cred?.active};}
try{
 await initialize(oldHome);const old=await launch(oldCLI,oldHome,'2.3.0');const q='?directory='+encodeURIComponent(project);let integ;for(let i=0;i<30;i++){try{integ=await old.request('GET','/api/integration/'+providerID+q);break;}catch{await new Promise(r=>setTimeout(r,200));}}assert(integ);const first=integ.data.connections?.[0];if(authMode==='env'){assert.equal(first.type,'env');assert.equal(first.name,'SYNTH_FIXTURE_KEY');}else assert(!first);console.log('Old actual auth metadata',authMode,first?.type??'no saved connection');
 let originalModel;for(let i=0;i<30;i++){const inv=await old.request('GET','/api/model'+q);originalModel=inv.data.find(m=>m.providerID===providerID&&m.id===modelAlias);if(originalModel)break;await new Promise(r=>setTimeout(r,200));}assert(originalModel);assert.equal(originalModel.modelID,wireID);assert.equal(originalModel.package,'@opencode/ai/providers/openai-compatible');
 const oldProvider=(await old.request('GET','/api/provider/'+providerID+q)).data;const inlineKey=originalModel.settings?.apiKey??oldProvider.settings?.apiKey;if(authMode==='inline')assert.equal(inlineKey,key);else assert.equal(inlineKey,undefined);await stop(old.proc);const oldDigest=await digest(database(oldHome)),oldConfigDigest=await digest(cfg(oldHome));
 await mkdir(cloneHome,{mode:0o700});const ready=await preparePrivateProfile({consent:true,home:cloneHome,cli:newCLI,provider:oldProvider,model:originalModel,expected:{providerID,modelAlias,modelID:wireID,package:originalModel.package,recipient,maxOutputTokens:originalModel.limit.output},...(authMode==='inline'?{inlineKey}:{envName:first.name})});assert.deepEqual(ready,{type:'prepared',auth:authMode==='inline'?'inline':'environment'});const d=new DatabaseSync(database(cloneHome),{readOnly:true});assert.equal(d.prepare('SELECT COUNT(*) AS n FROM credential').get().n,0);assert.equal(d.prepare('SELECT COUNT(*) AS n FROM session_v2').get().n,0);d.close();const cfgClone=JSON.parse(await readFile(cfg(cloneHome),'utf8'));assert.deepEqual(Object.keys(cfgClone.providers),[providerID]);assert.equal(JSON.stringify(cfgClone).includes(key),authMode==='inline');console.log('Production profile helper: selected config only, zero credential rows/history; inline key exists only for explicitly selected inline route');
 const newer=await launch(newCLI,cloneHome,'2.6.7');
 let resolved;for(let i=0;i<30;i++){const inv=await newer.request('GET','/api/model'+q);resolved=inv.data.find(m=>m.providerID===providerID&&m.id===modelAlias);if(resolved)break;await new Promise(r=>setTimeout(r,200));}assert(resolved);assert.equal(resolved.modelID,originalModel.modelID);assert.equal(resolved.package,originalModel.package);const provider=(await newer.request('GET','/api/provider/'+providerID+q)).data;assert.equal(provider.settings.baseURL,recipient);
 const newIntegration=(await newer.request('GET','/api/integration/'+providerID+q)).data;const active=newIntegration.connections?.[0];if(authMode==='env'){assert.equal(active.type,'env');assert.equal(active.name,'SYNTH_FIXTURE_KEY');}else assert(!active);console.log('New actual exact auth route verified',authMode);
 const make=async()=>{const r=await newer.request('POST','/api/session',{title:'Freefall migrated synthetic fixture',agent:'build',model:{providerID,id:modelAlias,variant:'default'},location:{directory:project},permissions:[{action:'*',resource:'*',effect:'deny'}]});return r.data.id;};
 const payload={prompt:'synthetic migrated prompt',files:[{uri:'data:image/png;base64,'+png,name:'synthetic.png'}]};
 const id=await make();const result=await newer.request('POST','/api/session/'+id+'/generate',payload);assert.equal(result.data.text,'migrated image success');assert.equal(calls,1);assert.equal(ended,1);await newer.request('DELETE','/api/session/'+id);await assert.rejects(newer.request('GET','/api/session/'+id),/404/);
 const second=await make();const ctl=new AbortController();const pending=newer.request('POST','/api/session/'+second+'/generate',payload,ctl.signal).catch(()=>{});for(let i=0;i<40&&calls<2;i++)await new Promise(r=>setTimeout(r,100));assert.equal(calls,2);ctl.abort();await pending;if(closed<2)await Promise.race([new Promise(r=>waiters.push(r)),new Promise((_,j)=>setTimeout(()=>j(Error('cancel timeout')),2500))]);assert.equal(ended,1);await newer.request('DELETE','/api/session/'+second);await stop(newer.proc);assert.equal(await digest(database(oldHome)),oldDigest);assert.equal(await digest(cfg(oldHome)),oldConfigDigest);if(error)throw error;
 console.log('PASS: actual 2.3.0 selected inline/env auth reused in fresh 2.6.7 private profile, exact resolved model and endpoint, synthetic PNG+text success and cancellation, source DB/config SHA unchanged; no real user data.');
}catch(e){console.error(String(e));if(error)console.error(String(error));process.exitCode=1;}finally{for(const proc of services)await stop(proc);gateway.closeAllConnections();gateway.close();await rm(root,{recursive:true,force:true});}
