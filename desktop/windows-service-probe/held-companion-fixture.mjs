import http from 'node:http';
import assert from 'node:assert/strict';
import {once} from 'node:events';
import {spawn,spawnSync} from 'node:child_process';
import {randomBytes,createHash} from 'node:crypto';
import readline from 'node:readline';
import {mkdir,writeFile,copyFile,rm,realpath,readFile} from 'node:fs/promises';
import {DatabaseSync} from 'node:sqlite';
import path from 'node:path';
assert.equal(process.platform,'win32');
assert.equal(process.env.GITHUB_ACTIONS,'true');assert.equal(process.env.FREEFALL_CI_LOOPBACK_GUARD,'1');
const probe=path.resolve(process.env.FREEFALL_WIN_PROBE),oldCLI=path.resolve(process.env.FREEFALL_OPENCODE_230),newCLI=path.resolve(process.env.FREEFALL_OPENCODE_267),profileHelper=path.resolve(process.env.FREEFALL_PORTABLE_HELPER);
const companionPath=path.resolve(process.env.FREEFALL_SERVICE_COMPANION);
const fixture=spawnSync(probe,['--fixture-root'],{encoding:'utf8',windowsHide:true,timeout:10000});assert.equal(fixture.status,0,fixture.stderr);
const {root,home,project,task,managed,runtime}=JSON.parse(fixture.stdout);
const cli=path.join(home,'.opencode','bin','opencode.exe');
for(const d of ['config','data','cache','state','appdata','localappdata','temp','.opencode/bin'].map(x=>path.join(home,x)))await mkdir(d,{recursive:true});

const modelAlias='claude-fable-5-1@default',wireID='fixture-vision-wire',providerID='fixture-gateway',key='synthetic-key-for-loopback-only',mode=process.argv[2]||'saved',envName='FIXTURE_API_KEY';assert(['saved','inline','env'].includes(mode));
const png='iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAGUlEQVR4nGPUCKhgIAUwkaR6VMOohiGlAQARDQEQnT610QAAAABJRU5ErkJggg==';
let calls=0,ended=0,closed=0,issues=[],captured=[],waiters=[],stage='startup',bridge=null,allowModel=false,blocked=[],timeline=Date.now(),afterStopAt=null,firstSessionHeader=null;
const gateway=http.createServer(async(req,res)=>{try{
 const uri=new URL(req.url,'http://127.0.0.1');const method=['GET','POST','HEAD'].includes(req.method)?req.method:'other',kind=uri.pathname==='/v1/models'?(uri.search?'models-with-query':'models'):uri.pathname==='/v1/chat/completions'?'chat-completions':'other';
 const sessionHeader=typeof req.headers['x-opencode-session-id']==='string'&&req.headers['x-opencode-session-id'].length<=128?req.headers['x-opencode-session-id']:null;
 if(method==='GET'&&kind==='models'){res.writeHead(200,{'Content-Type':'application/json'});res.end(JSON.stringify({data:[{id:wireID}]}));return;}
 if(!allowModel){const receipt={stage,method,kind,sessionRelation:sessionHeader===null||firstSessionHeader===null?'absent':sessionHeader===firstSessionHeader?'same-first-session':'different-session',elapsedMs:Date.now()-timeline,msAfterStop:afterStopAt===null?null:Date.now()-afterStopAt};blocked.push(receipt);console.log('Blocked actual unapproved or post-stop provider request',JSON.stringify(receipt));res.writeHead(403,{'Content-Type':'text/plain'});res.end('synthetic consent guard rejected');return;}
 const n=++calls;if(n===1)firstSessionHeader=sessionHeader;let raw='';for await(const chunk of req)raw+=chunk;const body=JSON.parse(raw);
 assert.equal(req.url,'/v1/chat/completions');assert.equal(body.model,wireID);assert.equal(req.headers.authorization,'Bearer '+key);
 assert(body.messages.some(m=>/data:image\/(?:png|jpeg);base64,/.test(JSON.stringify(m))));assert(body.messages.some(m=>JSON.stringify(m).includes('synthetic transient prompt')));
 const imagePart=body.messages.flatMap(m=>Array.isArray(m.content)?m.content:[]).find(p=>p.type==='image_url');const imageWire=imagePart?.image_url?.url;captured.push({imageWire,model:body.model,roles:body.messages.map(m=>m.role),tools:body.tools?.length??0,image:true,system:body.messages.some(m=>m.role==='system'&&JSON.stringify(m).includes('Freefall exact fixture system'))});
 res.writeHead(200,{'Content-Type':'text/event-stream'});res.once('close',()=>{closed++;for(const f of waiters.splice(0))f();});
 res.flushHeaders();
 stage='held-image-request';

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

const localCLI=path.join(runtime,'opencode.exe'),node=path.join(runtime,'node.exe'),helper=path.join(runtime,'portable-profile.mjs');
const q=(d)=>'?location%5Bdirectory%5D='+encodeURIComponent(d);
const wait=ms=>new Promise(r=>setTimeout(r,ms));
const digest=async p=>createHash('sha256').update(await readFile(p)).digest('hex');
const database=h=>path.join(h,'data','opencode','opencode.db');
let services=[];
async function launch(binary,profile,version,isManaged=false,envKey=null){
 const server=http.createServer();server.listen(0,'127.0.0.1');await once(server,'listening');const port=server.address().port;await new Promise(r=>server.close(r));
 const password=randomBytes(32).toString('hex'),url='http://127.0.0.1:'+port,auth='Basic '+Buffer.from('opencode:'+password).toString('base64');
 const p=spawn(probe,['--fixture-service'],{cwd:project,env,windowsHide:true,stdio:['pipe','pipe','pipe']});services.push(p);let err='';p.stderr.on('data',d=>err+=d);
 const messages=[],waiters=[];const rl=readline.createInterface({input:p.stdout});
 rl.on('line',l=>{try{messages.push(JSON.parse(l));}catch{messages.push({type:'invalid'});}for(const resolve of waiters.splice(0))resolve();});
 const exit=once(p,'exit');
 const next=async()=>{while(!messages.length){await Promise.race([new Promise(r=>waiters.push(r)),exit.then(([code])=>{if(!messages.length)throw Error('probe exited: '+code+' '+err);}),new Promise((_,j)=>setTimeout(()=>j(Error('probe timeout')),30000).unref())]);}return messages.shift();};
 p.stdin.write(JSON.stringify({binary,home:profile,directory:project,port,password,version,managed:isManaged,env_key:envKey})+'\n');
 const ready=await next();assert.equal(ready.type,'ready');
 async function request(method,route,body,signal){const r=await fetch(url+route,{method,headers:{Authorization:auth,'Content-Type':'application/json'},...(body===undefined?{}:{body:JSON.stringify(body)}),signal:signal||AbortSignal.timeout(10000)});const raw=await r.text();if(!r.ok)throw Error(method+' '+route.split('?')[0]+' '+r.status);return raw?JSON.parse(raw):null;}
 for(let i=0;i<100;i++){try{let info=await request('GET','/api/info');assert.equal(info.version,version);assert.equal(info.pid,ready.pid);return {p,ready,next,exit,request,url,auth};}catch{await wait(200);}}throw Error('owned service health failed');
}
async function stop(s){s.p.stdin.write('stop\n');assert.deepEqual(await s.next(),{type:'stopped',pid:s.ready.pid,exited:true});assert.equal((await s.exit)[0],0);}
async function model(s,d){for(let i=0;i<60;i++){let inv;try{inv=await s.request('GET','/api/model'+q(d));}catch(e){if(!/ (404|503)$/.test(String(e)))throw e;await wait(200);continue;}assert.equal(inv.location.directory,await realpath(d));const found=inv.data.find(m=>m.providerID===providerID&&m.id===modelAlias);if(found)return found;await wait(200);}throw Error('selected model missing');}
function counts(dbPath){const db=new DatabaseSync(dbPath,{readOnly:true});try{return {credentials:db.prepare('SELECT COUNT(*) AS n FROM credential').get().n,sessions:db.prepare('SELECT COUNT(*) AS n FROM session_v2').get().n}}finally{db.close();}}
try{
 await copyFile(oldCLI,cli);await copyFile(newCLI,localCLI);await copyFile(process.execPath,node);await copyFile(profileHelper,helper);
 for(const p of [cli,localCLI,node,process.execPath])firewall(p);
 const old=await launch(cli,home,'2.3.0');
 await model(old,project);let r;for(let i=0;i<40;i++){try{r=await old.request('GET','/api/integration/'+providerID+q(project));break;}catch(e){if(!/ (404|503)$/.test(String(e)))throw e;await wait(200);}}assert(r?.data?.id===providerID,'Selected legacy integration unavailable after model warmup');
 let credentialID;
 if(mode==='saved'){
   assert(r.data.methods.some(m=>m.type==='key'));
   await old.request('POST','/api/integration/'+providerID+'/connect/key'+q(project),{key,label:'Synthetic migrated saved key'});
   const integration=(await old.request('GET','/api/integration/'+providerID+q(project))).data;
   assert.equal(integration.connections[0].method,'key');credentialID=integration.connections[0].id;assert(credentialID.startsWith('cred_'));
   await old.request('POST','/api/integration/other-fixture/connect/key'+q(project),{key:'synthetic-unrelated-never-copy',label:'Unrelated synthetic key'});
   await old.request('POST','/api/session',{title:'synthetic unrelated historical session',agent:'build',model:{providerID,id:modelAlias},location:{directory:project},permissions:[{action:'*',resource:'*',effect:'deny'}]});
 }
 const original=await model(old,project);const provider=(await old.request('GET','/api/provider/'+providerID+q(project))).data;assert.equal(original.modelID,wireID);assert.equal(original.package,'@opencode/ai/providers/openai-compatible');
 await stop(old);assert.equal(calls,0);
 const oldDigest=await digest(database(home)),configDigest=await digest(configPath);const before=counts(database(home));if(mode==='saved')assert.deepEqual(before,{credentials:2,sessions:1});
 const control={consent:true,nativeWindows:true,home:managed,cli:localCLI,provider,model:original,expected:{providerID,modelAlias,modelID:wireID,package:original.package,recipient,maxOutputTokens:original.limit.output},...(mode==='saved'?{sourceDB:database(home),credentialID,integrationID:providerID}:mode==='inline'?{inlineKey:key}:{envName})};
 const request={node,helper,home:managed,sourceHome:home,control};
 const denied=spawnSync(probe,['--fixture-prepare'],{input:JSON.stringify({...request,control:{...control,consent:false}}),encoding:'utf8',timeout:30000,windowsHide:true,env});assert.notEqual(denied.status,0);assert.equal(calls,0);
 const prepared=spawnSync(probe,['--fixture-prepare'],{input:JSON.stringify(request),encoding:'utf8',timeout:45000,windowsHide:true,env});if(prepared.status!==0)throw Error('native profile helper failed: '+prepared.stderr);assert.deepEqual(JSON.parse(prepared.stdout),{type:'prepared'});
 assert.deepEqual(counts(database(managed)),{credentials:mode==='saved'?1:0,sessions:0});
 const clone=JSON.parse(await readFile(path.join(managed,'config/opencode/opencode.json'),'utf8'));assert.deepEqual(Object.keys(clone.providers),[providerID]);assert(!JSON.stringify(clone).includes('synthetic-unrelated-never-copy'));
 if(mode!=='inline')assert(!JSON.stringify(clone).includes(key));
 const newer=await launch(localCLI,managed,'2.6.7',true,mode==='env'?[envName,key]:null);
 const selected=await model(newer,task);assert.equal(selected.modelID,wireID);assert.equal(selected.package,original.package);
 const rp=await newer.request('GET','/api/provider/'+providerID+q(task));assert.equal(rp.location.directory,await realpath(task));assert.equal(rp.data.settings.baseURL,recipient);
 if(mode==='saved'){const connection=(await newer.request('GET','/api/integration/'+providerID+q(task))).data.connections[0];assert.equal(connection.id,credentialID);}
 const bridgeHome=path.join(root,'held-bridge-home');for(const d of ['','appdata','localappdata','temp','config','data','cache','state'])await mkdir(path.join(bridgeHome,d),{recursive:true});
 const bridgeEnv={...env,HOME:bridgeHome,USERPROFILE:bridgeHome,APPDATA:path.join(bridgeHome,'appdata'),LOCALAPPDATA:path.join(bridgeHome,'localappdata'),TEMP:path.join(bridgeHome,'temp'),TMP:path.join(bridgeHome,'temp'),XDG_CONFIG_HOME:path.join(bridgeHome,'config'),XDG_DATA_HOME:path.join(bridgeHome,'data'),XDG_CACHE_HOME:path.join(bridgeHome,'cache'),XDG_STATE_HOME:path.join(bridgeHome,'state')};delete bridgeEnv.OPENCODE_CONFIG;
 const p=spawn(node,[companionPath],{cwd:project,env:bridgeEnv,windowsHide:true,stdio:['pipe','pipe','pipe']});bridge=p;
 const exit=once(p,'exit'),queue=[],pending=[];let outLog='',errLog='';p.stdout.on('data',d=>outLog+=d);p.stderr.on('data',d=>errLog+=d);
 readline.createInterface({input:p.stdout}).on('line',l=>{try{queue.push(JSON.parse(l));}catch{queue.push({type:'invalid'})}for(const wake of pending.splice(0))wake();});
 const read=async(ms)=>{const end=Date.now()+ms;while(!queue.length){const left=end-Date.now();if(left<=0)throw Error('Companion control response timeout');await Promise.race([new Promise(r=>pending.push(r)),exit.then(([code])=>{if(!queue.length)throw Error('Companion unexpected exit:'+code)}),new Promise((_,j)=>setTimeout(()=>j(Error('Companion control response timeout')),left).unref())]);}return queue.shift();};
 p.stdin.write(JSON.stringify({type:'start',consent:true,serviceURL:newer.url,serviceAuth:newer.auth,serviceVersion:'2.6.7',servicePID:newer.ready.pid,directory:await realpath(task),providerID,modelAlias,modelID:wireID,declaredRecipient:recipient,package:selected.package,maxOutputTokens:selected.limit.output,capabilities:{input:selected.capabilities.input,output:selected.capabilities.output}})+'\n');
 const ready=await read(30000);assert.equal(ready.type,'ready');assert.equal(ready.recipient,recipient);assert.equal(calls,0);
 for(let i=0;i<30&&counts(database(managed)).sessions!==1;i++)await wait(100);
 assert.equal(counts(database(managed)).sessions,1,'Exact managed dedicated session not observed');
 allowModel=true;stage='first-consented-synthetic-request';const localController=new AbortController();
 const local=fetch('http://127.0.0.1:'+ready.port+'/v1/chat/completions',{method:'POST',signal:localController.signal,headers:{Authorization:'Bearer '+ready.token,'Content-Type':'application/json'},body:JSON.stringify({model:ready.model,stream:true,max_tokens:80,messages:[{role:'system',content:'Freefall exact fixture system'},{role:'user',content:[{type:'text',text:'synthetic transient prompt'},{type:'image_url',image_url:{url:'data:image/png;base64,'+png}}]}],stream_options:{include_usage:true}})}).then(async response=>({status:response.status,body:await response.text()})).catch(()=>({closed:true}));
 for(let i=0;i<100&&calls<1;i++)await wait(100);assert.equal(calls,1);assert.equal(captured.length,1);assert.equal(captured[0].tools,0);assert(captured[0].system);
 await wait(10000);assert.equal(calls,1);assert.equal(ended,0);assert.equal(closed,0);
 console.log('Actual managed exact held request before Stop',JSON.stringify({calls,ended,closed,sessionCount:counts(database(managed)).sessions,serviceVersion:'2.6.7',heldMs:10000}));
 const began=Date.now();afterStopAt=began;allowModel=false;stage='local-client-disconnect-before-stop';localController.abort();await wait(80);
 console.log('Actual local client disconnected before companion Stop',JSON.stringify({elapsedMs:Date.now()-began,calls,closed,sessionHeaderPresent:firstSessionHeader!==null}));
 stage='first-stop-control';p.stdin.write('{"type":"stop"}\n');
 let ack;try{ack=await read(5000)}catch(e){console.log('Native held cleanup did not acknowledge within original Rust bound',JSON.stringify({elapsedMs:Date.now()-began,calls,ended,closed,sessionCount:counts(database(managed)).sessions,stage}));throw e}
 const ackMs=Date.now()-began;stage='cleanup-ack';
 const safeAck={type:ack?.type==='stopped'?'stopped':'unexpected',cleanup:['deleted','not_created','unconfirmed'].includes(ack?.cleanup)?ack.cleanup:'unknown'};
 console.log('Actual managed held companion Stop acknowledgment',JSON.stringify({ack:safeAck,ackMs,calls,ended,closed,sessionCount:counts(database(managed)).sessions,stage}));
 assert.deepEqual(safeAck,{type:'stopped',cleanup:'deleted'});assert(ackMs<=5000);
 const [exitCode]=await Promise.race([exit,new Promise((_,j)=>setTimeout(()=>j(Error('Companion exit timeout')),3000))]);assert.equal(exitCode,0);bridge=null;
 const localResult=await Promise.race([local,new Promise((_,j)=>setTimeout(()=>j(Error('Local held request did not end')),3000))]);assert(localResult.closed===true||!localResult.body?.includes('data: [DONE]'),'Unexpected model completion during held cancellation');
 if(closed!==1)await Promise.race([new Promise(r=>waiters.push(r)),new Promise((_,j)=>setTimeout(()=>j(Error('Actual upstream held peer remained open')),2500))]);
 assert.equal(closed,1);assert.equal(ended,0);assert.equal(calls,1);assert.equal(issues.length,0);
 const infoAfter=await newer.request('GET','/api/info');assert.equal(infoAfter.pid,newer.ready.pid);assert.equal(infoAfter.version,'2.6.7');assert.equal(counts(database(managed)).sessions,0);
 assert(!outLog.includes(key)&&!errLog.includes(key)&&!outLog.includes(png)&&!errLog.includes(png));
 stage='post-stop-managed-quiet';
 while(Date.now()-afterStopAt<24000){await wait(250);}
 console.log('Actual same managed instance quiet before new companion',JSON.stringify({elapsedMs:Date.now()-afterStopAt,blocked,sessionCount:counts(database(managed)).sessions,calls,closed,ended}));
 const secondHome=path.join(root,'second-bridge-home');for(const d of ['','appdata','localappdata','temp','config','data','cache','state'])await mkdir(path.join(secondHome,d),{recursive:true});
 const secondEnv={...bridgeEnv,HOME:secondHome,USERPROFILE:secondHome,APPDATA:path.join(secondHome,'appdata'),LOCALAPPDATA:path.join(secondHome,'localappdata'),TEMP:path.join(secondHome,'temp'),TMP:path.join(secondHome,'temp'),XDG_CONFIG_HOME:path.join(secondHome,'config'),XDG_DATA_HOME:path.join(secondHome,'data'),XDG_CACHE_HOME:path.join(secondHome,'cache'),XDG_STATE_HOME:path.join(secondHome,'state')};
 stage='second-companion-startup-no-model-consent';
 const p2=spawn(node,[companionPath],{cwd:project,env:secondEnv,windowsHide:true,stdio:['pipe','pipe','pipe']});bridge=p2;
 const exit2=once(p2,'exit'),q2=[],w2=[];let out2='',err2='';p2.stdout.on('data',d=>out2+=d);p2.stderr.on('data',d=>err2+=d);
 readline.createInterface({input:p2.stdout}).on('line',l=>{try{q2.push(JSON.parse(l));}catch{q2.push({type:'invalid'})}for(const wake of w2.splice(0))wake();});
 const read2=async(ms)=>{const end=Date.now()+ms;while(!q2.length){const left=end-Date.now();if(left<=0)throw Error('Second companion control response timeout');await Promise.race([new Promise(r=>w2.push(r)),exit2.then(([code])=>{if(!q2.length)throw Error('Second companion unexpected exit:'+code)}),new Promise((_,j)=>setTimeout(()=>j(Error('Second companion control response timeout')),left).unref())]);}return q2.shift();};
 p2.stdin.write(JSON.stringify({type:'start',consent:true,serviceURL:newer.url,serviceAuth:newer.auth,serviceVersion:'2.6.7',servicePID:newer.ready.pid,directory:await realpath(task),providerID,modelAlias,modelID:wireID,declaredRecipient:recipient,package:selected.package,maxOutputTokens:selected.limit.output,capabilities:{input:selected.capabilities.input,output:selected.capabilities.output}})+'\n');
 let ready2=null;try{ready2=await read2(15000);}catch(e){console.log('Actual sequential companion startup unavailable',JSON.stringify({blocked,stage,sessionCount:counts(database(managed)).sessions,calls,closed,signal:e.message.includes('exit')?'exit':'timeout'}));throw e}
 const safeReady2={type:['ready','error','stopped'].includes(ready2?.type)?ready2.type:'unknown',code:typeof ready2?.code==='string'&&/^[a-z_]{1,60}$/.test(ready2.code)?ready2.code:null};
 console.log('Actual sequential companion startup state',JSON.stringify({ready:safeReady2,blocked,stage,sessionCount:counts(database(managed)).sessions,calls,closed,elapsedMs:Date.now()-afterStopAt}));
 assert.equal(safeReady2.type,'ready');assert.equal(ready2.recipient,recipient);
 for(let i=0;i<30&&counts(database(managed)).sessions!==1;i++)await wait(100);
 assert.equal(counts(database(managed)).sessions,1);
 stage='second-ready-without-original-sharing-consent';await wait(8000);
 assert.equal(calls,1);assert.equal(closed,1);assert.equal(ended,0);
 stage='second-stop-without-model-request';const stopAt2=Date.now();p2.stdin.write('{"type":"stop"}\n');const ack2=await read2(5000);const ack2Ms=Date.now()-stopAt2;
 const safeAck2={type:ack2?.type==='stopped'?'stopped':'unexpected',cleanup:['deleted','not_created','unconfirmed'].includes(ack2?.cleanup)?ack2.cleanup:'unknown'};
 const [rc2]=await Promise.race([exit2,new Promise((_,j)=>setTimeout(()=>j(Error('Second companion exit timeout')),3000))]);bridge=null;
 assert.deepEqual(safeAck2,{type:'stopped',cleanup:'deleted'});assert.equal(rc2,0);assert.equal(counts(database(managed)).sessions,0);
 assert(!out2.includes(key)&&!err2.includes(key)&&!out2.includes(png)&&!err2.includes(png));
 stage='second-stop-quiet';await wait(12000);
 console.log('Actual same managed instance sequential lifecycle',JSON.stringify({firstAckMs:ackMs,secondAckMs:ack2Ms,secondAck:safeAck2,elapsedAfterFirstStop:Date.now()-afterStopAt,blocked,calls,closed,ended,sessionCount:counts(database(managed)).sessions}));
 assert.equal(blocked.length,0,'Unexpected post-stop or pre-consent provider request was blocked');assert.equal(issues.length,0);assert.equal(calls,1);assert.equal(closed,1);assert.equal(ended,0);
 await stop(newer);assert.equal(await digest(database(home)),oldDigest);assert.equal(await digest(configPath),configDigest);
 console.log('PASS actual managed sequential companion restart with original stop cleanup, no late provider request, second startup without inference, second session deleted and unchanged synthetic source');

}catch(e){console.error('Actual managed held companion probe failed',JSON.stringify({stage,calls,ended,closed,captured:captured.length,issues:issues.length,blocked}));process.exitCode=1;}
finally{if(bridge&&bridge.exitCode===null){bridge.kill();await Promise.race([once(bridge,'exit'),wait(5000)]);}for(const p of services){if(p.exitCode===null){p.stdin.end();await Promise.race([once(p,'exit'),wait(5000)]);if(p.exitCode===null)p.kill('SIGKILL');}}gateway.closeAllConnections();gateway.close();removeFirewall();await rm(root,{recursive:true,force:true});}
