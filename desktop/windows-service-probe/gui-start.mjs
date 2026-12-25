import http from 'node:http';
import assert from 'node:assert/strict';
import {once} from 'node:events';
import {spawn,spawnSync} from 'node:child_process';
import {randomBytes,createHash} from 'node:crypto';
import readline from 'node:readline';
import {mkdir,writeFile,copyFile,rm,realpath,access,readFile} from 'node:fs/promises';
import {DatabaseSync} from 'node:sqlite';
import path from 'node:path';
assert.equal(process.platform,'win32');
assert.equal(process.env.GITHUB_ACTIONS,'true');assert.equal(process.env.FREEFALL_CI_LOOPBACK_GUARD,'1');
const probe=path.resolve(process.env.FREEFALL_WIN_PROBE),oldCLI=path.resolve(process.env.FREEFALL_OPENCODE_230),desktop=path.resolve(process.env.FREEFALL_WIN_DESKTOP),python=path.resolve(process.env.FREEFALL_WIN_CORE_PYTHON),managedCLI=path.resolve(process.env.FREEFALL_WIN_MANAGED_CLI),analyzer=path.resolve('desktop/windows-service-probe/verify-image.py'),editorScript=path.resolve('desktop/windows-service-probe/fixture-editor.ps1');
const phase=process.argv[2]||'action';assert(['action','decline','real'].includes(phase));const real=phase==='real';
const fixture=spawnSync(probe,['--fixture-root'],{encoding:'utf8',windowsHide:true,timeout:10000});assert.equal(fixture.status,0,fixture.stderr);
const {root,home,project}=JSON.parse(fixture.stdout);
const cli=path.join(home,'.opencode','bin','opencode.exe');
for(const d of ['config','data','cache','state','appdata','localappdata','temp','.opencode/bin'].map(x=>path.join(home,x)))await mkdir(d,{recursive:true});

const modelAlias='claude-fable-5-1@default',wireID=real?'qwen3-vl-2b-instruct':'fixture-vision-wire',providerID='fixture-gateway',key=real?randomBytes(32).toString('base64url'):'synthetic-key-for-loopback-only';
const editorFile=path.join(root,'editor-value.txt'),expected='FREEFALL TEST OK';
let editor=null,coreApproved=false,llama=null,llamaURL=null,receipts=[];
let calls=0,ended=0,closed=0,issues=[],captured=[],waiters=[];
const gateway=http.createServer(async(req,res)=>{try{
 if(req.url==='/v1/models'){res.writeHead(200,{'Content-Type':'application/json'});res.end(JSON.stringify({data:[{id:wireID}]}));return;}
 assert.notEqual(phase,'decline');assert(coreApproved,'Model request preceded genuine core screen consent');
 const n=++calls;let raw='';for await(const chunk of req){raw+=chunk;if(raw.length>24*1024*1024)throw Error('Synthetic request exceeds limit');}const body=JSON.parse(raw);
 assert.equal(req.url,'/v1/chat/completions');assert.equal(body.model,wireID);assert.equal(req.headers.authorization,'Bearer '+key);assert.equal(body.tools?.length??0,0);
 const parts=body.messages.flatMap(m=>Array.isArray(m.content)?m.content:[]).filter(p=>p.type==='image_url');const imageWire=parts.at(-1)?.image_url?.url;assert(/^data:image\/(?:png|jpeg);base64,/.test(imageWire||''));
 const parsed=spawnSync(python,['-I','-B',analyzer],{input:Buffer.from(imageWire.split(',')[1],'base64'),encoding:'utf8',timeout:12000,windowsHide:true,env});assert.equal(parsed.status,0,'Native screenshot failed strict synthetic editor marker/field check');const location=JSON.parse(parsed.stdout);assert(Number.isInteger(location.x)&&Number.isInteger(location.y));captured.push({width:location.width,height:location.height,marker:location.marker,field:location.field,tools:0,image:true});
 if(real){
   assert(llamaURL,'Verified local vision runtime is not ready');const started=Date.now();
   const reply=await fetch(llamaURL+'/v1/chat/completions',{method:'POST',headers:{Authorization:'Bearer '+key,'Content-Type':'application/json'},body:raw,signal:AbortSignal.timeout(300000)});
   assert.equal(reply.status,200);assert(reply.headers.get('content-type')?.includes('text/event-stream'));
   res.writeHead(200,{'Content-Type':'text/event-stream'});let chunks=0,done=false,tail='';for await(const chunk of reply.body){const bytes=Buffer.from(chunk);tail=(tail+bytes.toString('utf8')).slice(-32768);chunks++;if(tail.includes('data: [DONE]'))done=true;if(!res.destroyed)res.write(bytes);}if(!res.destroyed)res.end();
   receipts.push({status:reply.status,done,chunks,elapsedMs:Date.now()-started,image:true,tools:0});assert(done&&chunks>0);return;
 }
 const value=await readFile(editorFile,'utf8');let response;if(n===1){assert.equal(value,'');response='click '+location.x+' '+location.y+'\ntype "'+expected+'"\n';}else{assert.equal(value,expected,'Native editor state did not change before next model turn');response='done "Synthetic editor verified"\n';}
 res.writeHead(200,{'Content-Type':'text/event-stream'});res.once('close',()=>{closed++;});const send=(delta,finish=null)=>res.write('data: '+JSON.stringify({id:'fixture',object:'chat.completion.chunk',created:0,model:wireID,choices:[{index:0,delta,finish_reason:finish}]})+'\n\n');
 send({role:'assistant',content:response});send({},'stop');res.write('data: '+JSON.stringify({id:'fixture',object:'chat.completion.chunk',created:0,model:wireID,choices:[],usage:{prompt_tokens:10,completion_tokens:2,total_tokens:12}})+'\n\n');res.end('data: [DONE]\n\n');ended++;

}catch(e){issues.push(String(e));res.writeHead(400);res.end('fixture rejected');}});
gateway.listen(0,'127.0.0.1');await once(gateway,'listening');const recipient='http://127.0.0.1:'+gateway.address().port+'/v1';
const config={model:providerID+'/'+modelAlias,automations:false,snapshots:false,plugins:[],providers:{[providerID]:{name:'Synthetic custom gateway',package:'@opencode/ai/providers/openai-compatible',settings:{baseURL:recipient},env:['FIXTURE_API_KEY'],models:{[modelAlias]:{modelID:wireID,name:'Synthetic Fable',type:'chat',capabilities:{tools:true,input:['text','image'],output:['text'],temperature:false},limit:{context:16384,output:512}}}}},agents:{freefall_fixture:{description:'Synthetic transient no tools',mode:'primary',system:'Freefall exact fixture system',permissions:[{action:'*',resource:'*',effect:'deny'}]}}};
const configDir=path.join(home,'config','opencode');await mkdir(configDir,{recursive:true});const configPath=path.join(configDir,'opencode.json');await writeFile(configPath,JSON.stringify(config),{mode:0o600});
const systemRoot=process.env.SystemRoot||process.env.SYSTEMROOT||'C:\\Windows';
const env={SystemRoot:systemRoot,WINDIR:systemRoot,HOME:home,USERPROFILE:home,APPDATA:path.join(home,'appdata'),LOCALAPPDATA:path.join(home,'localappdata'),TEMP:path.join(home,'temp'),TMP:path.join(home,'temp'),XDG_CONFIG_HOME:path.join(home,'config'),XDG_DATA_HOME:path.join(home,'data'),XDG_CACHE_HOME:path.join(home,'cache'),XDG_STATE_HOME:path.join(home,'state'),PATH:[path.dirname(cli),path.dirname(process.execPath),path.join(systemRoot,'System32')].join(path.delimiter),OPENCODE_CONFIG:configPath,OPENCODE_DISABLE_MODELS_DEV:'1',OPENCODE_DISABLE_AUTOUPDATE:'1',OPENCODE_DISABLE_EXTERNAL_PLUGINS:'1',HTTP_PROXY:'http://127.0.0.1:9',HTTPS_PROXY:'http://127.0.0.1:9',ALL_PROXY:'http://127.0.0.1:9',NO_PROXY:'127.0.0.1,localhost'};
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

const wait=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function eventually(fn,description,timeout=40000){const until=Date.now()+timeout;let last;while(Date.now()<until){try{const result=await fn();if(result)return result;}catch(e){last=e;}await wait(250);}throw Error(description+' timed out'+(last?' : '+String(last):''));}
async function cdp(url){
 const ws=new WebSocket(url);await once(ws,'open');let id=0;const awaiting=new Map(),errors=[];
 ws.addEventListener('message',e=>{const m=JSON.parse(e.data);if(m.id){const p=awaiting.get(m.id);if(!p)return;awaiting.delete(m.id);if(m.error)p.reject(Error(m.error.message));else p.resolve(m.result);}else if(m.method==='Runtime.exceptionThrown'){errors.push(m.params.exceptionDetails.text);}});
 const send=(method,params={})=>new Promise((resolve,reject)=>{const n=++id;const t=setTimeout(()=>{awaiting.delete(n);reject(Error('CDP timeout '+method));},5000);awaiting.set(n,{resolve:r=>{clearTimeout(t);resolve(r);},reject:e=>{clearTimeout(t);reject(e);}});ws.send(JSON.stringify({id:n,method,params}));});
 const evaluate=async(expression)=>{const r=await send('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true});if(r.exceptionDetails)throw Error('Page evaluation failed: '+r.exceptionDetails.text);return r.result.value;};
 return {send,evaluate,errors,close:()=>ws.close()};
}

const digest=async p=>createHash('sha256').update(await readFile(p)).digest('hex');
const database=path.join(home,'data/opencode/opencode.db');
let legacy=null;
async function setupLegacy(){
 const portProbe=http.createServer();portProbe.listen(0,'127.0.0.1');await once(portProbe,'listening');const port=portProbe.address().port;await new Promise(r=>portProbe.close(r));
 const password=randomBytes(32).toString('hex'),url='http://127.0.0.1:'+port,auth='Basic '+Buffer.from('opencode:'+password).toString('base64');
 const p=spawn(probe,['--fixture-service'],{cwd:project,env,windowsHide:true,stdio:['pipe','pipe','pipe']});legacy=p;let err='';p.stderr.on('data',d=>err+=d);const messages=[],waiters=[];readline.createInterface({input:p.stdout}).on('line',l=>{messages.push(JSON.parse(l));for(const wake of waiters.splice(0))wake();});const exited=once(p,'exit');
 const next=async()=>{while(!messages.length)await Promise.race([new Promise(r=>waiters.push(r)),exited.then(([code])=>{if(!messages.length)throw Error('legacy startup exited: '+code+' '+err);}),new Promise((_,j)=>setTimeout(()=>j(Error('legacy startup timeout')),30000).unref())]);return messages.shift();};
 p.stdin.write(JSON.stringify({binary:cli,home,directory:project,port,password,version:'2.3.0',managed:false})+'\n');
 const ready=await next();assert.equal(ready.type,'ready');
 const request=async(method,route,body)=>{const r=await fetch(url+route,{method,headers:{Authorization:auth,'Content-Type':'application/json'},...(body?{body:JSON.stringify(body)}:{}),signal:AbortSignal.timeout(8000)});if(!r.ok)throw Error(String(r.status));const raw=await r.text();return raw?JSON.parse(raw):null;};
 await eventually(async()=>{const info=await request('GET','/api/info');return info.version==='2.3.0'&&info.pid===ready.pid;},'Legacy owned health');
 const q='?location%5Bdirectory%5D='+encodeURIComponent(project);
 await eventually(async()=>{const inv=await request('GET','/api/model'+q);return inv.data.some(m=>m.providerID===providerID&&m.id===modelAlias);},'Legacy configured model');
 const integration=await eventually(()=>request('GET','/api/integration/'+providerID+q),'Legacy configured integration');
 assert(integration.data.methods.some(m=>m.type==='key'));
 await request('POST','/api/integration/'+providerID+'/connect/key'+q,{key,label:'Synthetic GUI selected key'});
 const creds=(await request('GET','/api/integration/'+providerID+q)).data.connections;assert(creds[0].method==='key'&&creds[0].id.startsWith('cred_'));
 const identity=creds[0].id;
 p.stdin.write('stop\n');assert.deepEqual(await next(),{type:'stopped',pid:ready.pid,exited:true});assert.equal((await exited)[0],0);legacy=null;return identity;
}

async function startLocalModel(){
 const assets=path.resolve(process.env.FREEFALL_VISION_ASSETS),exe=path.resolve(process.env.FREEFALL_VISION_SERVER);
 assert(path.isAbsolute(assets)&&path.basename(exe).toLowerCase()==='llama-server.exe');firewall(exe);
 const portProbe=http.createServer();portProbe.listen(0,'127.0.0.1');await once(portProbe,'listening');const port=portProbe.address().port;await new Promise(r=>portProbe.close(r));llamaURL='http://127.0.0.1:'+port;
 const keyfile=path.join(root,'local-vision-key');await writeFile(keyfile,key,{flag:'wx'});
 const args=['-m',path.join(assets,'Qwen3VL-2B-Instruct-Q4_K_M.gguf'),'--mmproj',path.join(assets,'mmproj-Qwen3VL-2B-Instruct-Q8_0.gguf'),'--alias',wireID,'--host','127.0.0.1','--port',String(port),'--api-key-file',keyfile,'--offline','--no-webui','--no-agent','--no-webui-mcp-proxy','--log-disable','-c','8192','-np','1','-t','4','-tb','4','-ngl','0','--no-mmproj-offload','--image-max-tokens','1024'];
 const localEnv={SystemRoot:systemRoot,WINDIR:systemRoot,HOME:home,USERPROFILE:home,TEMP:path.join(home,'temp'),TMP:path.join(home,'temp'),PATH:[path.dirname(exe),path.join(systemRoot,'System32')].join(path.delimiter)};
 llama=spawn(exe,args,{cwd:path.dirname(exe),env:localEnv,stdio:'ignore',windowsHide:true});
 await eventually(async()=>{if(llama.exitCode!==null)throw Error('Local vision runtime exited');const r=await fetch(llamaURL+'/health',{headers:{Authorization:'Bearer '+key},signal:AbortSignal.timeout(1500)});return r.ok;},'Verified local Windows vision runtime',180000);
}
let app=null,client=null,realCliRoot=null;
try{
 await copyFile(oldCLI,cli);
 firewall(cli);firewall(process.execPath);firewall(desktop);firewall(managedCLI);firewall(python);firewall(path.resolve(process.env.FREEFALL_WIN_CORE_CLIENT));
 if(real)await startLocalModel();const oldCredential=await setupLegacy(),oldConfigDigest=await digest(configPath);assert.equal(calls,0);
 const hostProfile=await realpath(process.env.USERPROFILE);
 const fakeProfile=await realpath(home);
 if(hostProfile.toLowerCase()!==fakeProfile.toLowerCase()){
  const candidate=path.join(hostProfile,'.opencode');
  try{await access(candidate);throw Error('CI account unexpectedly has existing OpenCode directory');}catch(e){if(e.code!=='ENOENT')throw e;}
  await mkdir(candidate);realCliRoot=candidate;await mkdir(path.join(realCliRoot,'bin'));
  const realCli=path.join(realCliRoot,'bin','opencode.exe');await copyFile(oldCLI,realCli);firewall(realCli);
 }
 const debug=http.createServer();debug.listen(0,'127.0.0.1');await once(debug,'listening');const debugPort=debug.address().port;await new Promise(r=>debug.close(r));
 const webData=path.join(home,'webview-test');
 const appEnv={...env,WEBVIEW2_USER_DATA_FOLDER:webData,WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-address=127.0.0.1 --remote-debugging-port='+debugPort};
 app=spawn(desktop,[],{cwd:path.dirname(desktop),env:appEnv,windowsHide:false,stdio:'ignore'});
 const targets=await eventually(async()=>{const r=await fetch('http://127.0.0.1:'+debugPort+'/json/list',{signal:AbortSignal.timeout(1000)});if(!r.ok)return;const data=await r.json();return data.find(t=>t.type==='page'&&t.webSocketDebuggerUrl&&/tauri\.localhost|localhost\/index|asset\.localhost/.test(t.url)&&!/overlay/i.test(t.url));},'Actual installed WebView2 debug page',60000);
 const debugURL=new URL(targets.webSocketDebuggerUrl);assert(['127.0.0.1','localhost'].includes(debugURL.hostname));client=await cdp(debugURL.href);await client.send('Runtime.enable');
 const evaluate=client.evaluate,query=(s)=>'document.querySelector('+JSON.stringify(s)+')';
 const exists=async(s)=>Boolean(await evaluate('Boolean('+query(s)+')'));
 const click=async(s)=>{assert(await evaluate('(()=>{const e='+query(s)+';if(!e||e.disabled||!e.getClientRects().length)return false;e.click();return true})()'),'Unavailable control: '+s);};
 const waitControl=async(s)=>eventually(()=>evaluate('Boolean('+query(s)+' && !'+query(s)+'.disabled)'),s);
 const dialog=async(title)=>eventually(()=>evaluate('document.querySelector("#dialog").open && document.querySelector("#dialog-title").textContent.includes('+JSON.stringify(title)+')'),title);
 await eventually(()=>evaluate('Boolean(window.__TAURI__?.core?.invoke && document.querySelector("#model-picker-toggle"))'),'Native Tauri compositor');
 assert.equal(await evaluate('APP_VERSION'),process.env.FREEFALL_TEST_DESKTOP_VERSION||'0.5.7');
 await click('#model-picker-toggle');await waitControl('#picker-service');await click('#picker-service');await dialog('Connect OpenCode');await click('#dialog-confirm');
 await eventually(()=>evaluate('Array.from(document.querySelectorAll("[data-picker-service]")).some(e=>e.textContent.includes("Synthetic Fable")&&!e.disabled)'),'actual service model list',90000);
 const option=await evaluate('Array.from(document.querySelectorAll("[data-picker-service]")).find(e=>e.textContent.includes("Synthetic Fable")).getAttribute("data-picker-service")');
 await click('[data-picker-service="'+option+'"]');if(await evaluate('document.querySelector("#dialog").open')){await dialog('Prepare a compatible OpenCode runtime');await click('#dialog-confirm');}await eventually(()=>evaluate('Boolean(serviceSelection && serviceSelection.modelId==='+JSON.stringify(wireID)+' && serviceSelection.managedPortable===true)'),'exact managed UI model selection',90000);

 if(phase!=='decline'){
   editor=spawn(path.join(systemRoot,'System32','WindowsPowerShell','v1.0','powershell.exe'),['-NoProfile','-STA','-File',editorScript,editorFile],{cwd:root,env:{...env,GITHUB_ACTIONS:'true',FREEFALL_CI_LOOPBACK_GUARD:'1'},windowsHide:false,stdio:'ignore'});
   await eventually(async()=>{try{return (await readFile(editorFile,'utf8'))==='';}catch{return false;}},'Synthetic WinForms editor');
   await click('.task-settings-button');await waitControl('[data-mode="background"]');await click('[data-mode="background"]');
   await eventually(()=>evaluate('Boolean(document.querySelector("#private-target"))'),'Private application target');
   await evaluate('(()=>{const e=document.querySelector("#private-target");e.value='+JSON.stringify('pid:'+editor.pid)+';e.dispatchEvent(new Event("input",{bubbles:true}));const t=document.querySelector("#timeout");t.value="300";t.dispatchEvent(new Event("change",{bubbles:true}));})()');
 }
 await evaluate('(()=>{const e=document.querySelector("#prompt");e.value='+JSON.stringify(phase!=='decline'?'Type exactly FREEFALL TEST OK into the open editor. Do not send it anywhere. Then stop.':'Synthetic task; no capture allowed')+';e.dispatchEvent(new Event("input",{bubbles:true}));})()');
 await waitControl('#start-task');await click('#start-task');await dialog('Start task');assert.equal(calls,0);await click('#dialog-confirm');
 await dialog('OpenCode service remote consent');const disclosure=await evaluate('document.querySelector("#dialog-body").textContent');assert(disclosure.includes(modelAlias)&&disclosure.includes(wireID)&&disclosure.includes(recipient)&&disclosure.includes('2.6.7'));assert.equal(calls,0);
 if(phase==='decline'){
    await click('#dialog-form button[value="cancel"]');
    await eventually(()=>evaluate('run && !run.active && !document.querySelector("#dialog").open'),'native task refusal');
    assert.equal(calls,0,'Unexpected model call before native consent');
    const clientProcesses=spawnSync(path.join(systemRoot,'System32','tasklist.exe'),['/FI','IMAGENAME eq freefall-windows.exe','/FO','CSV','/NH'],{encoding:'utf8',windowsHide:true});assert.equal(clientProcesses.status,0);assert(!clientProcesses.stdout.toLowerCase().includes('freefall-windows.exe'),'Core capture/client process started before native consent');
    console.log('PASS actual installed Windows WebView2 app: native 2.3.0 connection, managed 2.6.7 selection, Start, exact native remote sharing consent, refusal, no capture or model call');
 }else{
    await click('#dialog-confirm');await dialog('Screen sharing consent');assert.equal(calls,0);assert.equal(await readFile(editorFile,'utf8'),'');coreApproved=true;await click('#dialog-confirm');
    await eventually(async()=>{if(issues.length)throw Error('Synthetic gateway rejected actual screen');return (await readFile(editorFile,'utf8'))===expected;},'Independent native editor action',real?420000:120000);
    assert(calls>=1&&captured.length>=1&&captured.every(c=>c.image&&c.tools===0));
    if(await evaluate('Boolean(run?.active)')){try{await eventually(()=>evaluate('run&&!run.active'),'Native task completion',real?90000:20000);}catch{if(await evaluate('Boolean(run?.active)')){await click('#start-task');await eventually(()=>evaluate('run&&!run.active'),'Native task stop',30000);}}}
    assert.equal(await readFile(editorFile,'utf8'),expected);
    assert.equal(issues.length,0);if(real){assert(receipts.length>=1&&receipts.every(r=>r.done&&r.status===200&&r.image&&r.tools===0));console.log('PASS actual Windows app + real core + actual offline Qwen3-VL native private editor action, both genuine consents, verified screenshot and exact independent editor state',JSON.stringify({calls,captured,receipts}));}else console.log('PASS actual Windows app + real core + native private editor action with deterministic loopback mock model, both genuine consents, verified synthetic screenshot pixels and exact independent editor state',JSON.stringify({calls,captured}));
 }
 assert.equal(client.errors.length,0,JSON.stringify(client.errors));assert.equal(await digest(configPath),oldConfigDigest);
 const db=new DatabaseSync(database,{readOnly:true});try{assert.equal(db.prepare('SELECT id FROM credential WHERE integration_id=? ORDER BY active DESC,time_created DESC,id DESC LIMIT 1').get(providerID).id,oldCredential);}finally{db.close();}

}catch(e){console.error(String(e));if(client){try{console.error(await client.evaluate('({dialog:document.querySelector("#dialog-title")?.textContent,footer:document.querySelector("#footer-provider")?.textContent,status:document.querySelector("#opencode-service-status")?.textContent,taskStatus:run?.status,taskMessage:run?.message,diagnostic:run?.diagnostic?.code})'));}catch{}}process.exitCode=1;}
finally{client?.close();if(app&&app.exitCode===null){app.kill();await Promise.race([once(app,'exit'),wait(10000)]);}if(legacy&&legacy.exitCode===null){legacy.stdin.end();await Promise.race([once(legacy,'exit'),wait(5000)]);}if(editor&&editor.exitCode===null){editor.kill();await Promise.race([once(editor,'exit'),wait(5000)]);}if(llama&&llama.exitCode===null){llama.kill();await Promise.race([once(llama,'exit'),wait(10000)]);}gateway.closeAllConnections();gateway.close();removeFirewall();if(realCliRoot){await rm(realCliRoot,{recursive:true,force:true});}await rm(root,{recursive:true,force:true});}
