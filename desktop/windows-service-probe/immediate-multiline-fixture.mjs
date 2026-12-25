import http from 'node:http';
import assert from 'node:assert/strict';
import {once} from 'node:events';
import {spawn,spawnSync} from 'node:child_process';
import {randomBytes} from 'node:crypto';
import readline from 'node:readline';
import {mkdir,writeFile,copyFile,rm,realpath} from 'node:fs/promises';
import {DatabaseSync} from 'node:sqlite';
import path from 'node:path';
import {groundedEditorField} from './grounded-editor.mjs';
assert.equal(process.platform,'win32');
assert.equal(process.env.GITHUB_ACTIONS,'true');assert.equal(process.env.FREEFALL_CI_LOOPBACK_GUARD,'1');
const probe=path.resolve(process.env.FREEFALL_WIN_PROBE),oldCLI=path.resolve(process.env.FREEFALL_OPENCODE_245),newCLI=path.resolve(process.env.FREEFALL_OPENCODE_267);
const fixture=spawnSync(probe,['--fixture-root'],{encoding:'utf8',windowsHide:true,timeout:10000});assert.equal(fixture.status,0,fixture.stderr);
const {root,home,project,task}=JSON.parse(fixture.stdout);
const cli=path.join(home,'.opencode','bin','opencode.exe');
for(const d of ['config','data','cache','state','appdata','localappdata','temp','.opencode/bin'].map(x=>path.join(home,x)))await mkdir(d,{recursive:true});

const modelAlias='claude-fable-5-1@default',wireID='fixture-vision-wire',providerID=process.argv[2]||'fixture-vertex-label',key='synthetic-key-for-loopback-only';
const png='iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAGUlEQVR4nGPUCKhgIAUwkaR6VMOohiGlAQARDQEQnT610QAAAABJRU5ErkJggg==';
const expected='type #17 "FREEFALL TEST OK"\n';
let calls=0,ended=0,closed=0,issues=[],captured=[],waiters=[];
const gateway=http.createServer(async(req,res)=>{try{
 if(req.url==='/v1/models'){res.writeHead(200,{'Content-Type':'application/json'});res.end(JSON.stringify({data:[{id:wireID}]}));return;}
 const n=++calls;let raw='';for await(const chunk of req)raw+=chunk;const body=JSON.parse(raw);
 assert.equal(req.url,'/v1/chat/completions');assert.equal(body.model,wireID);assert.equal(req.headers.authorization,'Bearer '+key);
 assert(body.messages.some(m=>/data:image\/(?:png|jpeg);base64,/.test(JSON.stringify(m))));assert(body.messages.some(m=>JSON.stringify(m).includes('synthetic transient prompt')));const target=groundedEditorField(body,[0,0,15,15]);assert(target.id===17&&target.x===8&&target.y===8);console.log('PASS exact named field row and geometry received through actual OpenCode companion');
 const imagePart=body.messages.flatMap(m=>Array.isArray(m.content)?m.content:[]).find(p=>p.type==='image_url');const imageWire=imagePart?.image_url?.url;captured.push({imageWire,model:body.model,roles:body.messages.map(m=>m.role),tools:body.tools?.length??0,image:true,system:body.messages.some(m=>m.role==='system'&&JSON.stringify(m).includes('Freefall exact fixture system'))});
 res.writeHead(200,{'Content-Type':'text/event-stream'});res.once('close',()=>{closed++;for(const f of waiters.splice(0))f();});
 const send=(delta,finish=null)=>res.write('data: '+JSON.stringify({id:'fixture',object:'chat.completion.chunk',created:0,model:wireID,choices:[{index:0,delta,finish_reason:finish}]})+'\n\n');
 send({role:'assistant',content:expected});send({},'stop');res.write('data: '+JSON.stringify({id:'fixture',object:'chat.completion.chunk',created:0,model:wireID,choices:[],usage:{prompt_tokens:10,completion_tokens:2,total_tokens:12}})+'\n\n');res.end('data: [DONE]\n\n');ended++;
}catch(e){issues.push(String(e));res.writeHead(400);res.end('fixture rejected');}});
gateway.listen(0,'127.0.0.1');await once(gateway,'listening');const recipient='http://127.0.0.1:'+gateway.address().port+'/v1';
const portProbe=http.createServer();portProbe.listen(0,'127.0.0.1');await once(portProbe,'listening');const port=portProbe.address().port;await new Promise(r=>portProbe.close(r));const base='http://127.0.0.1:'+port;
const config={model:providerID+'/'+modelAlias,automations:false,snapshots:false,plugins:[],providers:{[providerID]:{name:'Synthetic custom gateway',package:'@opencode/ai/providers/openai-compatible',settings:{baseURL:recipient,apiKey:key},models:{[modelAlias]:{modelID:wireID,name:'Synthetic Fable',type:'chat',capabilities:{tools:true,input:['text','image'],output:['text'],temperature:false},limit:{context:16384,output:512}}}}},agents:{freefall_fixture:{description:'Synthetic transient no tools',mode:'primary',system:'Freefall exact fixture system',permissions:[{action:'*',resource:'*',effect:'deny'}]}}};
const configDir=path.join(home,'config','opencode');await mkdir(configDir,{recursive:true});const configPath=path.join(configDir,'opencode.json');await writeFile(configPath,JSON.stringify(config),{mode:0o600});
const systemRoot=process.env.SystemRoot||process.env.SYSTEMROOT||'C:\\Windows';
const env={SystemRoot:systemRoot,WINDIR:systemRoot,HOME:home,USERPROFILE:home,APPDATA:path.join(home,'appdata'),LOCALAPPDATA:path.join(home,'localappdata'),TEMP:path.join(home,'temp'),TMP:path.join(home,'temp'),XDG_CONFIG_HOME:path.join(home,'config'),XDG_DATA_HOME:path.join(home,'data'),XDG_CACHE_HOME:path.join(home,'cache'),XDG_STATE_HOME:path.join(home,'state'),PATH:[path.dirname(cli),path.dirname(process.execPath),path.join(systemRoot,'System32')].join(path.delimiter),OPENCODE_CONFIG:configPath,OPENCODE_DISABLE_MODELS_DEV:'1',OPENCODE_DISABLE_AUTOUPDATE:'1',OPENCODE_DISABLE_EXTERNAL_PLUGINS:'1',HTTP_PROXY:'http://127.0.0.1:9',HTTPS_PROXY:'http://127.0.0.1:9',ALL_PROXY:'http://127.0.0.1:9',NO_PROXY:'127.0.0.1,localhost'};
const password=randomBytes(32).toString('hex');
const auth=()=> 'Basic '+Buffer.from('opencode:'+password).toString('base64');
const identity=()=>({binary:cli,home,directory:project,port,password});
function launchProbe(){
 const p=spawn(probe,['--fixture-service'],{cwd:project,env,windowsHide:true,stdio:['pipe','pipe','pipe']});
 let err='';p.stderr.on('data',d=>err+=d);
 const messages=[],waiters=[];const rl=readline.createInterface({input:p.stdout});
 rl.on('line',l=>{try{messages.push(JSON.parse(l));}catch{messages.push({type:'invalid'});}for(const resolve of waiters.splice(0))resolve();});
 const exit=once(p,'exit');
 const next=async()=>{while(!messages.length){await Promise.race([new Promise(r=>waiters.push(r)),exit.then(([code])=>{if(!messages.length)throw Error('probe exited: '+code+' '+err);}),new Promise((_,j)=>setTimeout(()=>j(Error('probe timeout')),20000).unref())]);}return messages.shift();};
 p.stdin.write(JSON.stringify(identity())+'\n');
 return {p,next,exit,error:()=>err};
}
let service=null,servicePid=null;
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
async function request(method,payload,url,signal){const r=await fetch(base+url,{method,headers:{'Content-Type':'application/json','Authorization':auth()},...(payload===undefined?{}:{body:JSON.stringify(payload)}),signal:signal||AbortSignal.timeout(3000)});const text=await r.text();if(!r.ok)throw Error(method+' '+url+' '+r.status+' '+text.slice(0,500));return text?JSON.parse(text):null;}
async function health(){for(let i=0;i<150;i++){try{return await request('GET',undefined,'/api/info');}catch{await new Promise(r=>setTimeout(r,250));}}throw Error('CLI failed authenticated health');}
let bridge=null;
try {
 await copyFile(oldCLI,cli);
 firewall(cli);firewall(process.execPath);
 const negative=launchProbe();negative.p.stdin.end();const [negativeCode]=await Promise.race([negative.exit,new Promise((_,reject)=>setTimeout(()=>{negative.p.kill();reject(Error("2.4.5 rejection timed out"));},25000).unref())]);assert.notEqual(negativeCode,0,'2.4.5 unexpectedly started');assert.equal(calls,0);
 await copyFile(newCLI,cli);
 service=launchProbe();const serviceReady=await service.next();assert.equal(serviceReady.type,'ready');servicePid=serviceReady.pid;
 const info=await health();assert.equal(info.version,'2.6.7');assert.equal(info.pid,servicePid);

 const rootInventory=await request('GET',undefined,'/api/model?location%5Bdirectory%5D='+encodeURIComponent(project));assert.equal(rootInventory.location.directory,await realpath(project));
 let inv,entry;for(let i=0;i<30;i++){inv=await request('GET',undefined,'/api/model?location%5Bdirectory%5D='+encodeURIComponent(task));entry=inv.data.find(x=>x.providerID===providerID&&x.id===modelAlias);if(entry)break;await new Promise(r=>setTimeout(r,200));}assert(entry);
 const p=await request('GET',undefined,'/api/provider/'+providerID+'?location%5Bdirectory%5D='+encodeURIComponent(task));assert.equal(inv.location.directory,await realpath(task));assert.equal(p.location.directory,await realpath(task));assert.notEqual(p.location.directory,await realpath(project));
 console.log('PASS actual OpenCode runtime/version/model identity and exact nested location');
 const companion=path.resolve(process.env.FREEFALL_SERVICE_COMPANION);
 bridge=spawn(process.execPath,[companion],{cwd:project,env,windowsHide:true,stdio:['pipe','pipe','pipe']});
 let errLog='',outLog='';bridge.stdout.on('data',d=>outLog+=d);bridge.stderr.on('data',d=>errLog+=d);
 const lines=readline.createInterface({input:bridge.stdout});const pending=[];const queue=[];lines.on('line',l=>{queue.push(JSON.parse(l));for(const resolve of pending.splice(0))resolve();});const get=async()=>{while(!queue.length)await Promise.race([new Promise(r=>pending.push(r)),new Promise((_,j)=>setTimeout(()=>j(Error('bridge timeout')),30000).unref())]);return queue.shift();};
 bridge.stdin.write(JSON.stringify({type:'start',consent:true,serviceURL:base,serviceAuth:auth(),serviceVersion:'2.6.7',servicePID:servicePid,directory:await realpath(task),providerID,modelAlias,modelID:wireID,declaredRecipient:recipient,package:entry.package,maxOutputTokens:entry.limit.output,capabilities:{input:entry.capabilities.input,output:entry.capabilities.output}})+'\n');
 const ready=await get();assert.equal(ready.type,'ready',JSON.stringify(ready));assert.equal(ready.recipient,recipient);
 const response=await fetch('http://127.0.0.1:'+ready.port+'/v1/chat/completions',{method:'POST',headers:{Authorization:'Bearer '+ready.token,'Content-Type':'application/json'},body:JSON.stringify({model:ready.model,stream:true,max_tokens:80,messages:[{role:'system',content:'Freefall exact fixture system'},{role:'user',content:[{type:'text',text:'synthetic transient prompt\n#17 field "Freefall synthetic editor field" @8,8'},{type:'image_url',image_url:{url:'data:image/png;base64,'+png}}]}],stream_options:{include_usage:true}})});
 const sse=await response.text();assert.equal(response.status,200,'Companion local response status');const events=sse.trim().split('\n\n').map(l=>l.slice(6));const output=events.filter(x=>x!=='[DONE]').map(x=>JSON.parse(x).choices?.[0]?.delta?.content||'').join('');const exact=output.trimEnd()===expected.trimEnd();console.log('Native actual companion immediate multiline response attestation',JSON.stringify({status:response.status,exact,lines:output.trimEnd().split('\n').length,done:events.at(-1)==='[DONE]',finish:events.some(x=>x!=='[DONE]'&&JSON.parse(x).choices?.[0]?.finish_reason==='stop'),calls,ended,closed,issues:issues.length}));assert(exact,'Grounded element response changed in actual companion');assert(events.at(-1)==='[DONE]');assert.equal(calls,1);assert.equal(captured[0].tools,0);assert(captured[0].system);
 bridge.stdin.write('{"type":"stop"}\n');const stop=await get();assert.deepEqual(stop,{type:'stopped',cleanup:'deleted'});await once(bridge,'exit');bridge=null;assert(!outLog.includes(key));assert(!errLog.includes(key));assert(!outLog.includes(png));assert(!errLog.includes(png));
 service.p.stdin.write('stop\n');const serviceStopped=await service.next();assert.deepEqual(serviceStopped,{type:'stopped',pid:servicePid,exited:true});const [serviceCode]=await service.exit;assert.equal(serviceCode,0);service=null;
 console.log('PASS actual Windows OpenCode 2.6.7 supervised service + companion: exact model alias and dedicated nested location, one call, inline image, no tools, exact system, buffered SSE, dedicated session deleted, owned service PID exited; 2.4.5 rejected');
}catch(e){console.error('Actual immediate companion fixture failed',JSON.stringify({calls,ended,closed,captured:captured.length,issues:issues.length}));process.exitCode=1;}finally{bridge?.kill('SIGKILL');if(service){service.p.stdin.end();await Promise.race([service.exit,new Promise(r=>setTimeout(r,5000))]);if(service.p.exitCode===null)service.p.kill('SIGKILL');}gateway.closeAllConnections();gateway.close();removeFirewall();await rm(root,{recursive:true,force:true});}
