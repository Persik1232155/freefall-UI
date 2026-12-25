import http from 'node:http';
import assert from 'node:assert/strict';
import {once} from 'node:events';
import {spawn,spawnSync} from 'node:child_process';
import {randomBytes,createHash} from 'node:crypto';
import readline from 'node:readline';
import {mkdir,writeFile,copyFile,rm,realpath,readFile,access} from 'node:fs/promises';
import {DatabaseSync} from 'node:sqlite';
import path from 'node:path';
assert.equal(process.platform,'win32');
assert.equal(process.env.GITHUB_ACTIONS,'true');assert.equal(process.env.FREEFALL_CI_LOOPBACK_GUARD,'1');
const probe=path.resolve(process.env.FREEFALL_WIN_PROBE),oldCLI=path.resolve(process.env.FREEFALL_OPENCODE_230),newCLI=path.resolve(process.env.FREEFALL_OPENCODE_267),profileHelper=path.resolve(process.env.FREEFALL_PORTABLE_HELPER);
const hostHome=await realpath(process.env.USERPROFILE),hostTemp=await realpath(path.join(process.env.LOCALAPPDATA,'Temp'));
assert(hostTemp.toLowerCase().startsWith(hostHome.toLowerCase()+path.sep),'Diagnostic host temp is not under current disposable Windows profile');
const fixture=spawnSync(probe,['--fixture-root'],{encoding:'utf8',windowsHide:true,timeout:10000,env:{...process.env,TEMP:hostTemp,TMP:hostTemp}});assert.equal(fixture.status,0,fixture.stderr);
const {root,home,project,managed:shortManaged}=JSON.parse(fixture.stdout);
let realCliRoot=null;
const cli=path.join(home,'.opencode','bin','opencode.exe');
for(const d of ['config','data','cache','state','appdata','localappdata','temp','.opencode/bin'].map(x=>path.join(home,x)))await mkdir(d,{recursive:true});

const modelAlias='claude-fable-5-1@default',wireID='fixture-vision-wire',providerID='fixture-gateway',key='synthetic-key-for-loopback-only',mode=process.argv[2]||'saved',envName='FIXTURE_API_KEY';assert(['saved','inline','env'].includes(mode));
const png='iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAGUlEQVR4nGPUCKhgIAUwkaR6VMOohiGlAQARDQEQnT610QAAAABJRU5ErkJggg==';
let calls=0,ended=0,closed=0,issues=[],captured=[],waiters=[];
const gateway=http.createServer(async(req,res)=>{try{
 if(req.url==='/v1/models'){res.writeHead(200,{'Content-Type':'application/json'});res.end(JSON.stringify({data:[{id:wireID}]}));return;}
 const n=++calls;let raw='';for await(const chunk of req)raw+=chunk;const body=JSON.parse(raw);
 assert.equal(req.url,'/v1/chat/completions');assert.equal(body.model,wireID);assert.equal(req.headers.authorization,'Bearer '+key);
 assert(body.messages.some(m=>/data:image\/(?:png|jpeg);base64,/.test(JSON.stringify(m))));assert(body.messages.some(m=>JSON.stringify(m).includes('synthetic transient prompt')));
 const imagePart=body.messages.flatMap(m=>Array.isArray(m.content)?m.content:[]).find(p=>p.type==='image_url');const imageWire=imagePart?.image_url?.url;captured.push({imageWire,model:body.model,roles:body.messages.map(m=>m.role),tools:body.tools?.length??0,image:true,system:body.messages.some(m=>m.role==='system'&&JSON.stringify(m).includes('Freefall exact fixture system'))});
 res.writeHead(200,{'Content-Type':'text/event-stream'});res.once('close',()=>{closed++;for(const f of waiters.splice(0))f();});
 const send=(delta,finish=null)=>res.write('data: '+JSON.stringify({id:'fixture',object:'chat.completion.chunk',created:0,model:wireID,choices:[{index:0,delta,finish_reason:finish}]})+'\n\n');
 send({role:'assistant',content:'synthetic first '});
 const timer=setTimeout(()=>{if(res.destroyed)return;send({content:'second'});send({},'stop');res.write('data: '+JSON.stringify({id:'fixture',object:'chat.completion.chunk',created:0,model:wireID,choices:[],usage:{prompt_tokens:10,completion_tokens:2,total_tokens:12}})+'\n\n');res.write('data: [DONE]\n\n');res.end();ended++;},n===1?150:8000);res.once('close',()=>clearTimeout(timer));
}catch(e){issues.push(String(e));res.writeHead(400);res.end('fixture rejected');}});
gateway.listen(0,'127.0.0.1');await once(gateway,'listening');const recipient='http://127.0.0.1:'+gateway.address().port+'/v1';
const portProbe=http.createServer();portProbe.listen(0,'127.0.0.1');await once(portProbe,'listening');const port=portProbe.address().port;await new Promise(r=>portProbe.close(r));const base='http://127.0.0.1:'+port;
const config={model:providerID+'/'+modelAlias,automations:false,snapshots:false,plugins:[],providers:{[providerID]:{name:'Synthetic custom gateway',package:'@opencode/ai/providers/openai-compatible',settings:{baseURL:recipient,...(mode==='inline'?{apiKey:key}:{})},env:mode==='env'?[envName]:['SYNTH_FIXTURE_KEY'],models:{[modelAlias]:{modelID:wireID,name:'Synthetic Fable',type:'chat',capabilities:{tools:true,input:['text','image'],output:['text'],temperature:false},limit:{context:16384,output:512}}}}},agents:{freefall_fixture:{description:'Synthetic transient no tools',mode:'primary',system:'Freefall exact fixture system',permissions:[{action:'*',resource:'*',effect:'deny'}]}}};
config.providers['other-fixture']={name:'Unrelated synthetic provider',package:'@opencode/ai/providers/openai-compatible',env:['SYNTH_OTHER_KEY'],settings:{baseURL:recipient},models:{other:{modelID:'unrelated-wire',capabilities:{tools:false,input:['text'],output:['text']}}}};
const configDir=path.join(home,'config','opencode');await mkdir(configDir,{recursive:true});const configPath=path.join(configDir,'opencode.json');await writeFile(configPath,JSON.stringify(config),{mode:0o600});
const systemRoot=process.env.SystemRoot||process.env.SYSTEMROOT||'C:\\Windows';
const env={...(mode==='env'?{[envName]:key}:{}),SystemRoot:systemRoot,WINDIR:systemRoot,HOME:home,USERPROFILE:home,APPDATA:path.join(home,'appdata'),LOCALAPPDATA:path.join(home,'localappdata'),TEMP:path.join(home,'temp'),TMP:path.join(home,'temp'),XDG_CONFIG_HOME:path.join(home,'config'),XDG_DATA_HOME:path.join(home,'data'),XDG_CACHE_HOME:path.join(home,'cache'),XDG_STATE_HOME:path.join(home,'state'),PATH:[path.dirname(cli),path.dirname(process.execPath),path.join(systemRoot,'System32')].join(path.delimiter),OPENCODE_CONFIG:configPath,OPENCODE_DISABLE_MODELS_DEV:'1',OPENCODE_DISABLE_AUTOUPDATE:'1',OPENCODE_DISABLE_EXTERNAL_PLUGINS:'1',HTTP_PROXY:'http://127.0.0.1:9',HTTPS_PROXY:'http://127.0.0.1:9',ALL_PROXY:'http://127.0.0.1:9',NO_PROXY:'127.0.0.1,localhost'};

const rules=[];
function firewall(program){
 assert.equal(process.env.GITHUB_ACTIONS,'true');
 assert.equal(process.env.FREEFALL_CI_LOOPBACK_GUARD,'1');
 const name='Freefall synthetic fixture '+randomBytes(12).toString('hex');
 const powershell=path.join(systemRoot,'System32','WindowsPowerShell','v1.0','powershell.exe');
 const command="$ErrorActionPreference='Stop'; New-NetFirewallRule -DisplayName $env:FREEFALL_RULE_NAME -Direction Outbound -Action Block -Program $env:FREEFALL_RULE_PROGRAM -RemoteAddress @('0.0.0.0-126.255.255.255','128.0.0.0-255.255.255.255','::2-ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff') -Profile Any | Out-Null; if (!(Get-NetFirewallRule -DisplayName $env:FREEFALL_RULE_NAME | Where-Object Enabled -eq 'True')) { throw 'Fixture network guard unavailable' }";
 rules.push(name);
 const result=spawnSync(powershell,['-NoProfile','-NonInteractive','-Command',command],{env:{...process.env,FREEFALL_RULE_NAME:name,FREEFALL_RULE_PROGRAM:program},encoding:'utf8',windowsHide:true});
 if(result.status!==0)throw Error('Could not establish fixture loopback-only firewall: '+result.stderr);
}
function removeFirewall(){
 const powershell=path.join(systemRoot,'System32','WindowsPowerShell','v1.0','powershell.exe');
 for(const name of rules){const result=spawnSync(powershell,['-NoProfile','-NonInteractive','-Command',"$ErrorActionPreference='Stop'; Remove-NetFirewallRule -DisplayName $env:FREEFALL_RULE_NAME"],{env:{...process.env,FREEFALL_RULE_NAME:name},encoding:'utf8',windowsHide:true});if(result.status!==0){console.error('Fixture firewall cleanup failed');process.exitCode=1;}}
}

const localCLI=newCLI,node=process.execPath,helper=profileHelper;
const newPrivateRoot=()=>{const r=spawnSync(probe,['--fixture-private-root'],{encoding:'utf8',windowsHide:true,timeout:10000,env});assert.equal(r.status,0,'Diagnostic: private workspace creation failed');return JSON.parse(r.stdout).root;};
let legacyLocation,managed,managedLocation;
const exactChild=()=>{const r=spawnSync(probe,['--fixture-private-child',managedLocation],{encoding:'utf8',windowsHide:true,timeout:10000,env});if(r.status!==0)throw Error('Diagnostic: private task child creation failed at nested installed layout');return JSON.parse(r.stdout).child;};

const q=(d)=>'?location%5Bdirectory%5D='+encodeURIComponent(d);
const wait=ms=>new Promise(r=>setTimeout(r,ms));
const digest=async p=>createHash('sha256').update(await readFile(p)).digest('hex');
const database=h=>path.join(h,'data','opencode','opencode.db');
let services=[];
async function launch(binary,profile,version,isManaged=false,envKey=null,location=legacyLocation){
 const server=http.createServer();server.listen(0,'127.0.0.1');await once(server,'listening');const port=server.address().port;await new Promise(r=>server.close(r));
 const password=randomBytes(32).toString('hex'),url='http://127.0.0.1:'+port,auth='Basic '+Buffer.from('opencode:'+password).toString('base64');
 const p=spawn(probe,['--fixture-service'],{cwd:project,env,windowsHide:true,stdio:['pipe','pipe','pipe']});services.push(p);let err='';p.stderr.on('data',d=>err+=d);
 const messages=[],waiters=[];const rl=readline.createInterface({input:p.stdout});
 rl.on('line',l=>{try{messages.push(JSON.parse(l));}catch{messages.push({type:'invalid'});}for(const resolve of waiters.splice(0))resolve();});
 const exit=once(p,'exit');
 const next=async()=>{while(!messages.length){await Promise.race([new Promise(r=>waiters.push(r)),exit.then(([code])=>{if(!messages.length)throw Error('probe exited: '+code+' '+err);}),new Promise((_,j)=>setTimeout(()=>j(Error('probe timeout')),30000).unref())]);}return messages.shift();};
 p.stdin.write(JSON.stringify({binary,home:profile,directory:location,port,password,version,managed:isManaged,env_key:envKey})+'\n');
 const ready=await next();assert.equal(ready.type,'ready');
 async function request(method,route,body,signal){const r=await fetch(url+route,{method,headers:{Authorization:auth,'Content-Type':'application/json'},...(body===undefined?{}:{body:JSON.stringify(body)}),signal:signal||AbortSignal.timeout(10000)});const raw=await r.text();if(!r.ok)throw Error(method+' '+route.split('?')[0]+' '+r.status);return raw?JSON.parse(raw):null;}
 for(let i=0;i<100;i++){try{let info=await request('GET','/api/info');assert.equal(info.version,version);assert.equal(info.pid,ready.pid);return {p,ready,next,exit,request};}catch{await wait(200);}}throw Error('owned service health failed');
}
async function stop(s){s.p.stdin.write('stop\n');assert.deepEqual(await s.next(),{type:'stopped',pid:s.ready.pid,exited:true});assert.equal((await s.exit)[0],0);}
async function model(s,d){for(let i=0;i<60;i++){let inv;try{inv=await s.request('GET','/api/model'+q(d));}catch(e){if(!/ (404|503)$/.test(String(e)))throw e;await wait(200);continue;}assert.equal(inv.location.directory,await realpath(d));const found=inv.data.find(m=>m.providerID===providerID&&m.id===modelAlias);if(found)return found;await wait(200);}throw Error('selected model missing');}
function counts(dbPath){const db=new DatabaseSync(dbPath,{readOnly:true});try{return {credentials:db.prepare('SELECT COUNT(*) AS n FROM credential').get().n,sessions:db.prepare('SELECT COUNT(*) AS n FROM session_v2').get().n}}finally{db.close();}}
try{
 legacyLocation=newPrivateRoot();managed=newPrivateRoot();managedLocation=newPrivateRoot();
 console.log('Diagnostic installed layout UTF16 lengths',JSON.stringify({host:hostHome.length,source:home.length,legacy:legacyLocation.length,managed:managed.length,managedLocation:managedLocation.length,node:node.length,cli:localCLI.length,helper:helper.length}));
 await copyFile(oldCLI,cli);
 const hostDir=path.join(hostHome,'.opencode');try{await access(hostDir);throw Error('Diagnostic host already has OpenCode directory');}catch(e){if(e.code!=='ENOENT')throw e;}
 await mkdir(hostDir);realCliRoot=hostDir;await mkdir(path.join(hostDir,'bin'));const hostCli=path.join(hostDir,'bin','opencode.exe');await copyFile(oldCLI,hostCli);
 for(const p of [cli,hostCli,localCLI,node])firewall(p);
 const old=await launch(hostCli,hostHome,'2.3.0',false,null,legacyLocation);
 console.log('PASS actual installed-layout trusted legacy service launched before selected profile');
 await model(old,legacyLocation);let r;for(let i=0;i<40;i++){try{r=await old.request('GET','/api/integration/'+providerID+q(legacyLocation));break;}catch(e){if(!/ (404|503)$/.test(String(e)))throw e;await wait(200);}}assert(r?.data?.id===providerID,'Selected legacy integration unavailable after model warmup');
 let credentialID;
 if(mode==='saved'){
   assert(r.data.methods.some(m=>m.type==='key'));
   await old.request('POST','/api/integration/'+providerID+'/connect/key'+q(legacyLocation),{key,label:'Synthetic migrated saved key'});
   const integration=(await old.request('GET','/api/integration/'+providerID+q(legacyLocation))).data;
   assert.equal(integration.connections[0].method,'key');credentialID=integration.connections[0].id;assert(credentialID.startsWith('cred_'));
   await old.request('POST','/api/integration/other-fixture/connect/key'+q(legacyLocation),{key:'synthetic-unrelated-never-copy',label:'Unrelated synthetic key'});
   await old.request('POST','/api/session',{title:'synthetic unrelated historical session',agent:'build',model:{providerID,id:modelAlias},location:{directory:legacyLocation},permissions:[{action:'*',resource:'*',effect:'deny'}]});
 }
 const original=await model(old,legacyLocation);const provider=(await old.request('GET','/api/provider/'+providerID+q(legacyLocation))).data;assert.equal(original.modelID,wireID);assert.equal(original.package,'@opencode/ai/providers/openai-compatible');
 assert.equal(calls,0);console.log('PASS actual exact legacy metadata and selected saved connection, service still alive');
 const oldDigest=await digest(database(home)),configDigest=await digest(configPath);const before=counts(database(home));if(mode==='saved')assert.deepEqual(before,{credentials:2,sessions:1});
 const control={consent:true,nativeWindows:true,home:managed,cli:localCLI,provider,model:original,expected:{providerID,modelAlias,modelID:wireID,package:original.package,recipient,maxOutputTokens:original.limit.output},...(mode==='saved'?{sourceDB:database(home),credentialID,integrationID:providerID}:mode==='inline'?{inlineKey:key}:{envName})};
 const request={node,helper,home:managed,sourceHome:hostHome,control};
 const denied=spawnSync(probe,['--fixture-prepare'],{input:JSON.stringify({...request,control:{...control,consent:false}}),encoding:'utf8',timeout:30000,windowsHide:true,env});assert.notEqual(denied.status,0);assert.equal(calls,0);
 const longPrepared=spawnSync(probe,['--fixture-prepare'],{input:JSON.stringify(request),encoding:'utf8',timeout:45000,windowsHide:true,env});
 assert.notEqual(longPrepared.status,0,'Expected long private profile rejection not reproduced');
 assert(longPrepared.stderr.includes('Portable helper diagnostic: portable_profile_failed.source_attach.ERR_SQLITE_ERROR.14.'),'Unexpected original long-profile diagnostic: '+longPrepared.stderr);
 assert.equal(await digest(database(home)),oldDigest,'Source DB changed during long failure');
 assert.equal(await digest(configPath),configDigest,'Source config changed during long failure');
 console.log('PASS controlled long profile failure, same live source unchanged; length '+managed.length);
 const shortRequest={...request,home:shortManaged,control:{...control,home:shortManaged}};
 const prepared=spawnSync(probe,['--fixture-prepare'],{input:JSON.stringify(shortRequest),encoding:'utf8',timeout:45000,windowsHide:true,env});
 if(prepared.status!==0)throw Error('SHORT private profile failed with same live source: '+prepared.stderr);
 assert.deepEqual(JSON.parse(prepared.stdout),{type:'prepared'});managed=shortManaged;
 assert.equal(await digest(database(home)),oldDigest,'Source DB changed during short preparation');
 assert.equal(await digest(configPath),configDigest,'Source config changed during short preparation');
 console.log('PASS controlled SHORT profile same live legacy source/helper/CLI and equivalent native ACL profile; length '+managed.length);
 assert.deepEqual(counts(database(managed)),{credentials:mode==='saved'?1:0,sessions:0});
 const clone=JSON.parse(await readFile(path.join(managed,'config/opencode/opencode.json'),'utf8'));assert.deepEqual(Object.keys(clone.providers),[providerID]);assert(!JSON.stringify(clone).includes('synthetic-unrelated-never-copy'));
 if(mode!=='inline')assert(!JSON.stringify(clone).includes(key));
 const newer=await launch(localCLI,managed,'2.6.7',true,mode==='env'?[envName,key]:null,managedLocation);
 const resolved=await model(newer,managedLocation);assert.equal(resolved.modelID,wireID);console.log('PASS actual installed managed service selected exact model at owned root');
 const task=exactChild();console.log('PASS actual nested private task child creation UTF16 length '+task.length);
 const selected=await model(newer,task);assert.equal(selected.modelID,wireID);assert.equal(selected.package,original.package);
 const rp=await newer.request('GET','/api/provider/'+providerID+q(task));assert.equal(rp.location.directory,await realpath(task));assert.equal(rp.data.settings.baseURL,recipient);
 if(mode==='saved'){const connection=(await newer.request('GET','/api/integration/'+providerID+q(task))).data.connections[0];assert.equal(connection.id,credentialID);}
 const make=async()=>{let r=await newer.request('POST','/api/session',{title:'Freefall migrated synthetic fixture',agent:'build',model:{providerID,id:modelAlias,variant:'default'},location:{directory:task},permissions:[{action:'*',resource:'*',effect:'deny'}]});return r.data.id};
 const id=await make();let reply=await newer.request('POST','/api/session/'+id+'/generate',{prompt:'synthetic transient prompt',files:[{uri:'data:image/png;base64,'+png,name:'synthetic.png'}]});assert.equal(reply.data.text,'synthetic first second');assert.equal(calls,1);assert.equal(captured[0].tools,0);await newer.request('DELETE','/api/session/'+id);await assert.rejects(newer.request('GET','/api/session/'+id),/404/);
 const second=await make();const controller=new AbortController();const pending=newer.request('POST','/api/session/'+second+'/generate',{prompt:'synthetic transient prompt',files:[{uri:'data:image/png;base64,'+png,name:'synthetic.png'}]},controller.signal).catch(()=>{});for(let i=0;i<60&&calls<2;i++)await wait(100);assert.equal(calls,2);controller.abort();await pending;if(closed<2)await Promise.race([new Promise(r=>waiters.push(r)),new Promise((_,j)=>setTimeout(()=>j(Error('cancel timeout')),2500))]);assert.equal(ended,1);await newer.request('DELETE','/api/session/'+second);await assert.rejects(newer.request('GET','/api/session/'+second),/404/);
 await stop(newer);assert.equal(await digest(database(home)),oldDigest);assert.equal(await digest(configPath),configDigest);await stop(old);assert.equal(issues.length,0);
 console.log('PASS actual Windows 2.3.0 → owned private 2.6.7 '+mode+' connection, negative unapproved, exact model/recipient and task child, synthetic PNG request plus cancellation, zero tools, source DB/config SHA unchanged, owned PID stopped, temporary session deleted');
}catch(e){console.error(String(e));console.error('captured',JSON.stringify(captured.map(({imageWire,...m})=>m)),'issues',issues);process.exitCode=1;}
finally{for(const p of services){if(p.exitCode===null){p.stdin.end();await Promise.race([once(p,'exit'),wait(5000)]);if(p.exitCode===null)p.kill('SIGKILL');}}gateway.closeAllConnections();gateway.close();removeFirewall();if(realCliRoot)await rm(realCliRoot,{recursive:true,force:true});await rm(root,{recursive:true,force:true});}
