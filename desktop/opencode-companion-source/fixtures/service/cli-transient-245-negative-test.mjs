import http from 'node:http';
import assert from 'node:assert/strict';
import {once} from 'node:events';
import {spawn} from 'node:child_process';
import {mkdtemp,mkdir,writeFile,readFile,readdir,rm,chmod} from 'node:fs/promises';
import {DatabaseSync} from 'node:sqlite';
import path from 'node:path';import os from 'node:os';
const cli=path.resolve('cli245/package/bin/opencode'),guard=path.resolve('loopback-only.so');
const root=await mkdtemp(path.join(os.tmpdir(),'freefall-opencode-transient-fixture-'));await chmod(root,0o700);
const home=path.join(root,'home'),project=path.join(root,'project');for(const d of [home,project,...['config','data','cache','state'].map(x=>path.join(home,x))])await mkdir(d,{recursive:true});
const modelAlias='claude-fable-5-1@default',wireID='fixture-vision-wire',providerID=process.argv[2]||'fixture-vertex-label',key='synthetic-key-for-loopback-only';
const png='iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAGUlEQVR4nGPUCKhgIAUwkaR6VMOohiGlAQARDQEQnT610QAAAABJRU5ErkJggg==';
let calls=0,ended=0,closed=0,issues=[],captured=[],waiters=[];
const gateway=http.createServer(async(req,res)=>{try{
 if(req.url==='/v1/models'){res.writeHead(200,{'Content-Type':'application/json'});res.end(JSON.stringify({data:[{id:wireID}]}));return;}
 const n=++calls;let raw='';for await(const chunk of req)raw+=chunk;const body=JSON.parse(raw);
 assert.equal(req.url,'/v1/chat/completions');assert.equal(body.model,wireID);assert.equal(req.headers.authorization,'Bearer '+key);
 assert(!body.messages.some(m=>/data:image\/(?:png|jpeg);base64,/.test(JSON.stringify(m))), 'unexpected v2.4.5 wire screenshot');assert(body.messages.some(m=>JSON.stringify(m).includes('synthetic transient prompt')));
 const imagePart=body.messages.flatMap(m=>Array.isArray(m.content)?m.content:[]).find(p=>p.type==='image_url');const imageWire=imagePart?.image_url?.url;captured.push({imageWire,model:body.model,roles:body.messages.map(m=>m.role),tools:body.tools?.length??0,image:false,system:body.messages.some(m=>m.role==='system'&&JSON.stringify(m).includes('Freefall exact fixture system'))});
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
const created=[];
try{
 const info=await health();console.log('info',JSON.stringify(info).slice(0,300));
 let inv,entry;for(let i=0;i<30;i++){inv=await request('GET',undefined,'/api/model?location%5Bdirectory%5D='+encodeURIComponent(project));entry=inv.data.find(x=>x.providerID===providerID&&x.id===modelAlias);if(entry)break;await new Promise(r=>setTimeout(r,200));}if(!entry){console.error('model count',inv.data.length,'matching provider IDs',inv.data.filter(x=>x.providerID===providerID).slice(0,5).map(x=>x.id));const prov=await request('GET',undefined,'/api/provider?location%5Bdirectory%5D='+encodeURIComponent(project));console.error('provider count',prov.data.length,'matching',prov.data.some(x=>x.id===providerID));}assert(entry,'actual configured model not found');assert.equal(entry.modelID,wireID);assert.equal(entry.package,'@opencode/ai/providers/openai-compatible');console.log('actual resolved model',JSON.stringify({id:entry.id,modelID:entry.modelID,package:entry.package,providerID:entry.providerID,capabilities:entry.capabilities}).slice(0,600));
 const p=await request('GET',undefined,'/api/provider/'+providerID+'?location%5Bdirectory%5D='+encodeURIComponent(project));assert.equal(p.data.settings.baseURL,recipient);
 async function make(){const created=await request('POST',{title:'Freefall disposable fixture',agent:'build',model:{providerID,id:modelAlias,variant:'default'},location:{directory:project},permissions:[{action:'*',resource:'*',effect:'deny'}]},'/api/session');return created.data.id;}
 const id=await make();created.push(id);await request('PUT',{value:'Freefall exact fixture system'},'/api/experimental/session/'+id+'/instructions/entries/freefall-system');
 const payload={prompt:'synthetic transient prompt',files:[{uri:'data:image/png;base64,'+png,name:'synthetic.png'}]};
 let result;try{result=await request('POST',payload,'/api/session/'+id+'/generate');}catch(e){if(!String(e).includes('400'))throw e;}
 if(result){assert.equal(result.data.text,'synthetic first second');assert.equal(calls,1);assert.equal(captured[0].image,false);console.log('VERIFIED V2.4.5 accepts unknown files field but strips screenshot: MUST FAIL CLOSED before send');}else{assert.equal(calls,0);console.log('VERIFIED V2.4.5 rejects files payload before send: MUST FAIL CLOSED');}
 await request('DELETE',undefined,'/api/session/'+id);created.pop();
 if(issues.length)throw Error(issues.join(';'));

}catch(e){console.error(String(e));console.error('captured',JSON.stringify(captured.map(({imageWire,...m})=>m)),'issues',issues);process.exitCode=1;}finally{for(const id of created){try{await request('DELETE',undefined,'/api/session/'+id);}catch{}}proc.kill('SIGTERM');await Promise.race([once(proc,'exit'),new Promise(r=>setTimeout(r,1500))]);if(proc.exitCode===null)proc.kill('SIGKILL');gateway.closeAllConnections();gateway.close();await rm(root,{recursive:true,force:true});}
