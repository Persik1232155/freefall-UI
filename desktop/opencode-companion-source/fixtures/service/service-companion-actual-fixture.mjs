import http from 'node:http';
import assert from 'node:assert/strict';
import {once} from 'node:events';
import {spawn} from 'node:child_process';
import {mkdtemp,mkdir,writeFile,readFile,readdir,rm,chmod,lstat} from 'node:fs/promises';
import {DatabaseSync} from 'node:sqlite';
import path from 'node:path';import os from 'node:os';
const cli=path.resolve('cli/package/bin/opencode'),guard=path.resolve('loopback-only.so');
const root=await mkdtemp(path.join(os.tmpdir(),'freefall-opencode-transient-fixture-'));await chmod(root,0o700);
const home=path.join(root,'home'),project=path.join(root,'project');for(const d of [home,project,...['config','data','cache','state'].map(x=>path.join(home,x))])await mkdir(d,{recursive:true});
await chmod(project,0o700);
const taskLocation=path.join(project,'task-child');await mkdir(taskLocation,{mode:0o700});
const modelAlias='claude-fable-5-1@default',wireID='fixture-vision-wire',providerID=process.argv[2]||'fixture-vertex-label',key='synthetic-key-for-loopback-only';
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
const config={model:providerID+'/'+modelAlias,automations:false,snapshots:false,plugins:[],providers:{[providerID]:{name:'Synthetic custom gateway',package:'@opencode/ai/providers/openai-compatible',settings:{baseURL:recipient,apiKey:key},models:{[modelAlias]:{modelID:wireID,name:'Synthetic Fable',type:'chat',capabilities:{tools:true,input:['text','image'],output:['text'],temperature:false},limit:{context:16384,output:512}}}}},agents:{freefall_fixture:{description:'Synthetic transient no tools',mode:'primary',system:'Freefall exact fixture system',permissions:[{action:'*',resource:'*',effect:'deny'}]}}};
const configDir=path.join(home,'config','opencode');await mkdir(configDir,{recursive:true});const configPath=path.join(configDir,'opencode.json');await writeFile(configPath,JSON.stringify(config),{mode:0o600});
const env={HOME:home,XDG_CONFIG_HOME:path.join(home,'config'),XDG_DATA_HOME:path.join(home,'data'),XDG_CACHE_HOME:path.join(home,'cache'),XDG_STATE_HOME:path.join(home,'state'),PATH:'/usr/bin:/bin',OPENCODE_CONFIG:configPath,OPENCODE_DISABLE_MODELS_DEV:'1',OPENCODE_DISABLE_AUTOUPDATE:'1',OPENCODE_DISABLE_EXTERNAL_PLUGINS:'1',HTTP_PROXY:'http://127.0.0.1:9',HTTPS_PROXY:'http://127.0.0.1:9',ALL_PROXY:'http://127.0.0.1:9',NO_PROXY:'127.0.0.1,localhost',LD_PRELOAD:guard};
const proc=spawn(cli,['serve','--hostname','127.0.0.1','--port',String(port),'--log-level','none'],{cwd:project,env,stdio:['ignore','pipe','pipe']});let out='',err='';proc.stdout.on('data',d=>out+=d);proc.stderr.on('data',d=>err+=d);
const auth=()=>{const password=out.match(/server password ([^\s]+)/)?.[1];return password?'Basic '+Buffer.from('opencode:'+password).toString('base64'):'';};
async function request(method,payload,url,signal){const r=await fetch(base+url,{method,headers:{'Content-Type':'application/json','Authorization':auth()},...(payload===undefined?{}:{body:JSON.stringify(payload)}),signal});const text=await r.text();if(!r.ok)throw Error(method+' '+url+' '+r.status+' '+text.slice(0,500));return text?JSON.parse(text):null;}
async function health(){for(let i=0;i<80;i++){try{return await request('GET',undefined,'/api/info');}catch{await new Promise(r=>setTimeout(r,150));}}throw Error('CLI failed authenticated health');}
import readline from 'node:readline';
let bridge=null;
try {
 const info=await health();
 const flat=await request('GET',undefined,'/api/model?directory='+encodeURIComponent(taskLocation));assert.equal(flat.location.directory,project,'legacy flat query must resolve the service default, not the task child');
 let inv,entry,p;const query='?location%5Bdirectory%5D='+encodeURIComponent(taskLocation);for(let i=0;i<60;i++){try{inv=await request('GET',undefined,'/api/model'+query);assert.equal(inv.location.directory,taskLocation);entry=inv.data.find(x=>x.providerID===providerID&&x.id===modelAlias);if(entry){p=await request('GET',undefined,'/api/provider/'+providerID+query);assert.equal(p.location.directory,taskLocation);break;}}catch(e){if(e.name==='AssertionError')throw e;p=undefined;}await new Promise(r=>setTimeout(r,250));}assert(entry&&p,'nested task metadata did not settle');
 console.log('actual schema',JSON.stringify({info,modelLocation:inv.location,providerLocation:p.location,package:entry.package,limit:entry.limit,caps:entry.capabilities,activation:p.data.activation}));
 const companion=path.resolve('service-companion.mjs');
 bridge=spawn(process.execPath,[companion],{cwd:project,env,stdio:['pipe','pipe','pipe']});
 let errLog='',outLog='';bridge.stdout.on('data',d=>outLog+=d);bridge.stderr.on('data',d=>errLog+=d);
 const lines=readline.createInterface({input:bridge.stdout});const pending=[];const queue=[];lines.on('line',l=>{queue.push(JSON.parse(l));for(const resolve of pending.splice(0))resolve();});const get=async()=>{while(!queue.length)await Promise.race([new Promise(r=>pending.push(r)),new Promise((_,j)=>setTimeout(()=>j(Error('bridge timeout')),5000).unref())]);return queue.shift();};
 bridge.stdin.write(JSON.stringify({type:'start',consent:true,serviceURL:base,serviceAuth:auth(),serviceVersion:'2.6.7',servicePID:proc.pid,directory:await import('node:fs/promises').then(x=>x.realpath(taskLocation)),providerID,modelAlias,modelID:wireID,declaredRecipient:recipient,package:entry.package,maxOutputTokens:entry.limit.output,capabilities:{input:entry.capabilities.input,output:entry.capabilities.output}})+'\n');
 const ready=await get();assert.equal(ready.type,'ready',JSON.stringify(ready));assert.equal(ready.recipient,recipient);
 const response=await fetch('http://127.0.0.1:'+ready.port+'/v1/chat/completions',{method:'POST',headers:{Authorization:'Bearer '+ready.token,'Content-Type':'application/json'},body:JSON.stringify({model:ready.model,stream:true,max_tokens:80,messages:[{role:'system',content:'Freefall exact fixture system'},{role:'user',content:[{type:'text',text:'synthetic transient prompt'},{type:'image_url',image_url:{url:'data:image/png;base64,'+png}}]}],stream_options:{include_usage:true}})});
 const sse=await response.text();assert.equal(response.status,200,sse);assert(sse.includes('synthetic first second'));assert(sse.includes('[DONE]'));assert.equal(calls,1);assert.equal(captured[0].tools,0);assert(captured[0].system);
 bridge.stdin.write('{"type":"stop"}\n');const stop=await get();assert.deepEqual(stop,{type:'stopped',cleanup:'deleted'});await once(bridge,'exit');bridge=null;assert(!outLog.includes(key));assert(!errLog.includes(key));assert(!outLog.includes(png));assert(!errLog.includes(png));
 console.log('PASS actual OpenCode 2.6.7 service + companion with synthetic isolated fixture: exact model alias, one call, inline image, no tools, exact system, buffered SSE, owned session cleanup');
}catch(e){console.error(String(e));console.error('captured',JSON.stringify(captured.map(({imageWire,...m})=>m)),'issues',issues);process.exitCode=1;}finally{bridge?.kill('SIGKILL');proc.kill('SIGTERM');await Promise.race([once(proc,'exit'),new Promise(r=>setTimeout(r,1500))]);if(proc.exitCode===null)proc.kill('SIGKILL');gateway.closeAllConnections();gateway.close();await rm(root,{recursive:true,force:true});}
