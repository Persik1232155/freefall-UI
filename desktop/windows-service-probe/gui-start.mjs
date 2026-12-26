import http from 'node:http';
import assert from 'node:assert/strict';
import {once} from 'node:events';
import {spawn,spawnSync} from 'node:child_process';
import {randomBytes,createHash} from 'node:crypto';
import readline from 'node:readline';
import {mkdir,writeFile,copyFile,rm,realpath,access,readFile} from 'node:fs/promises';
import {DatabaseSync} from 'node:sqlite';
import path from 'node:path';
import {groundedEditorField} from './grounded-editor.mjs';
import {terminalUiEvidence} from './terminal-ui-evidence.mjs';
assert.equal(process.platform,'win32');
assert.equal(process.env.GITHUB_ACTIONS,'true');assert.equal(process.env.FREEFALL_CI_LOOPBACK_GUARD,'1');
const probe=path.resolve(process.env.FREEFALL_WIN_PROBE),oldCLI=path.resolve(process.env.FREEFALL_OPENCODE_230),desktop=path.resolve(process.env.FREEFALL_WIN_DESKTOP),python=path.resolve(process.env.FREEFALL_WIN_CORE_PYTHON),managedCLI=path.resolve(process.env.FREEFALL_WIN_MANAGED_CLI),analyzer=path.resolve('desktop/windows-service-probe/verify-image.py'),editorBinary=path.resolve(process.env.FREEFALL_WIN_EDITOR);
const phase=process.argv[2]||'action';assert(['action','decline','real','stop'].includes(phase));const real=phase==='real';
const hostHome=await realpath(process.env.USERPROFILE),hostTemp=await realpath(path.join(process.env.LOCALAPPDATA,'Temp'));
assert(hostTemp.toLowerCase().startsWith(hostHome.toLowerCase()+path.sep),'Synthetic CI temp must be inside current disposable Windows profile');
const fixture=spawnSync(probe,['--fixture-root'],{encoding:'utf8',windowsHide:true,timeout:10000,env:{...process.env,TEMP:hostTemp,TMP:hostTemp}});assert.equal(fixture.status,0,fixture.stderr);
const {root,home,project}=JSON.parse(fixture.stdout);
const cli=path.join(home,'.opencode','bin','opencode.exe');
for(const d of ['config','data','cache','state','appdata','localappdata','temp','.opencode/bin'].map(x=>path.join(home,x)))await mkdir(d,{recursive:true});

const rememberedConsent=path.join(home,'.freefall','client-consent.json');const rememberedBytes='{"accepted":[]}\n';await mkdir(path.dirname(rememberedConsent),{recursive:true});await writeFile(rememberedConsent,rememberedBytes,{mode:0o600});const attestRememberedConsent=async()=>assert.equal(await readFile(rememberedConsent,'utf8'),rememberedBytes,'Existing synthetic remembered consent was read as permission or modified');
const modelAlias='claude-fable-5-1@default',wireID=real?'qwen3-vl-2b-instruct':'fixture-vision-wire',providerID='fixture-gateway',key=real?randomBytes(32).toString('base64url'):'synthetic-key-for-loopback-only';
const editorFile=path.join(root,'editor-value.txt'),expected='FREEFALL TEST OK';
let editor=null,coreApproved=false,llama=null,llamaURL=null,receipts=[];
let taskOrdinal=1,consentStage='initial-no-original-consent',lastStopAt=null;const timeline=Date.now(),approvedSessions=new Map(),blockedRequests=[];
let calls=0,ended=0,closed=0,issues=[],captured=[],waiters=[],gatewayStage='idle',gatewayFailureStage=null;
const gateway=http.createServer(async(req,res)=>{try{
 const uri=new URL(req.url,'http://127.0.0.1'),method=['GET','POST','HEAD'].includes(req.method)?req.method:'other',kind=uri.pathname==='/v1/models'?(uri.search?'models-with-query':'models'):uri.pathname==='/v1/chat/completions'?'chat-completions':'other';
 if(method==='GET'&&kind==='models'){res.writeHead(200,{'Content-Type':'application/json'});res.end(JSON.stringify({data:[{id:wireID}]}));return;}
 const header=typeof req.headers['x-opencode-session-id']==='string'&&req.headers['x-opencode-session-id'].length>0&&req.headers['x-opencode-session-id'].length<=128?req.headers['x-opencode-session-id']:null;
 const prior=approvedSessions.get(taskOrdinal-1),current=approvedSessions.get(taskOrdinal);
 const relation=header===null?'absent':prior&&header===prior?'same-prior-task':current&&header===current?'same-current-task':prior||current?'different-session':'first-observed';
 const unapproved=phase==='decline'||!coreApproved;
 const wrongSession=phase==='stop'&&taskOrdinal>1&&(!header||!prior||relation==='same-prior-task'||current&&header!==current);
 if(unapproved||wrongSession||method!=='POST'||kind!=='chat-completions'){
   const receipt={taskOrdinal,stage:consentStage,method,kind,relation,reason:unapproved?'before-original-consent-or-after-stop':wrongSession?'unverified-or-prior-session':'unexpected-route',elapsedMs:Date.now()-timeline,msAfterStop:lastStopAt===null?null:Date.now()-lastStopAt};
   blockedRequests.push(receipt);issues.push('provider-request-blocked');gatewayFailureStage=consentStage;console.log('Blocked actual native provider request',JSON.stringify(receipt));res.writeHead(403,{'Content-Type':'text/plain'});res.end('synthetic consent guard rejected');return;
 }
 if(header&&!current)approvedSessions.set(taskOrdinal,header);
 const n=++calls;gatewayStage='request-received';let raw='';for await(const chunk of req){raw+=chunk;if(raw.length>24*1024*1024)throw Error('Synthetic request exceeds limit');}const body=JSON.parse(raw);
 assert.equal(req.url,'/v1/chat/completions');assert.equal(body.model,wireID);assert.equal(req.headers.authorization,'Bearer '+key);assert.equal(body.tools?.length??0,0);gatewayStage='body-attested';
 const parts=body.messages.flatMap(m=>Array.isArray(m.content)?m.content:[]).filter(p=>p.type==='image_url');const imageWire=parts.at(-1)?.image_url?.url;assert(/^data:image\/(?:png|jpeg);base64,/.test(imageWire||''));
 const parsed=spawnSync(python,['-I','-B',analyzer],{input:Buffer.from(imageWire.split(',')[1],'base64'),encoding:'utf8',timeout:12000,windowsHide:true,env});assert.equal(parsed.status,0,'Native screenshot failed strict synthetic editor marker/field check');const location=JSON.parse(parsed.stdout);assert(Number.isInteger(location.x)&&Number.isInteger(location.y));captured.push({width:location.width,height:location.height,marker:location.marker,field:location.field,tools:0,image:true});gatewayStage='image-attested';
 if(phase==='stop'&&n<=2){
   assert.equal(await readFile(editorFile,'utf8'),'','Unexpected stop fixture editor action');
   res.writeHead(200,{'Content-Type':'text/event-stream'});res.once('close',()=>{closed++;});res.flushHeaders();gatewayStage='held-for-stop';return;
 }
 if(real){
   assert(llamaURL,'Verified local vision runtime is not ready');gatewayStage='local-vision-request';const started=Date.now();
   const reply=await fetch(llamaURL+'/v1/chat/completions',{method:'POST',headers:{Authorization:'Bearer '+key,'Content-Type':'application/json'},body:raw,signal:AbortSignal.timeout(300000)});
   assert.equal(reply.status,200);assert(reply.headers.get('content-type')?.includes('text/event-stream'));
   res.writeHead(200,{'Content-Type':'text/event-stream'});let chunks=0,done=false,tail='';for await(const chunk of reply.body){const bytes=Buffer.from(chunk);tail=(tail+bytes.toString('utf8')).slice(-32768);chunks++;if(tail.includes('data: [DONE]'))done=true;if(!res.destroyed)res.write(bytes);}if(!res.destroyed)res.end();
   receipts.push({status:reply.status,done,chunks,elapsedMs:Date.now()-started,image:true,tools:0});assert(done&&chunks>0);gatewayStage='local-vision-response';return;
 }
 const value=await readFile(editorFile,'utf8');let response;
 if(phase==='stop'){assert(n>=3&&n<=10&&value==='','Bounded native invalid-DSL fixture exceeded or target changed');const target=groundedEditorField(body,location.fieldBounds);captured.at(-1).element={id:target.id,x:target.x,y:target.y,role:'field'};response='qa_invalid_command #'+target.id+'\n';}
 else if(n===1){assert.equal(value,'');const target=groundedEditorField(body,location.fieldBounds);captured.at(-1).element={id:target.id,x:target.x,y:target.y,role:'field'};console.log('PASS actual exact native element row and verified image field geometry',JSON.stringify(captured.at(-1).element));response='type #'+target.id+' "'+expected+'"\n';}else{assert.equal(value,expected,'Native editor state did not change before next model turn');response='done "Synthetic editor verified"\n';}
 res.writeHead(200,{'Content-Type':'text/event-stream'});res.once('close',()=>{closed++;});const send=(delta,finish=null)=>res.write('data: '+JSON.stringify({id:'fixture',object:'chat.completion.chunk',created:0,model:wireID,choices:[{index:0,delta,finish_reason:finish}]})+'\n\n');
 send({role:'assistant',content:response});send({},'stop');res.write('data: '+JSON.stringify({id:'fixture',object:'chat.completion.chunk',created:0,model:wireID,choices:[],usage:{prompt_tokens:10,completion_tokens:2,total_tokens:12}})+'\n\n');res.end('data: [DONE]\n\n');ended++;gatewayStage='deterministic-response-ended';

}catch(e){gatewayFailureStage=gatewayStage;issues.push(String(e));res.writeHead(400);res.end('fixture rejected');}});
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
let app=null,realCliRoot=null,lastNativeSnapshot=null,ghostProbe=null;
try{
 await copyFile(oldCLI,cli);
 firewall(cli);firewall(process.execPath);firewall(desktop);firewall(managedCLI);firewall(python);firewall(path.resolve(process.env.FREEFALL_WIN_CORE_CLIENT));
 if(real)await startLocalModel();const oldCredential=await setupLegacy(),oldConfigDigest=await digest(configPath);assert.equal(calls,0);
 const hostProfile=hostHome;
 const fakeProfile=await realpath(home);
 if(hostProfile.toLowerCase()!==fakeProfile.toLowerCase()){
  const candidate=path.join(hostProfile,'.opencode');
  try{await access(candidate);throw Error('CI account unexpectedly has existing OpenCode directory');}catch(e){if(e.code!=='ENOENT')throw e;}
  await mkdir(candidate);realCliRoot=candidate;await mkdir(path.join(realCliRoot,'bin'));
  const realCli=path.join(realCliRoot,'bin','opencode.exe');await copyFile(oldCLI,realCli);firewall(realCli);
 }

 const webData=path.join(home,'webview-test');
 const appEnv={...env,WEBVIEW2_USER_DATA_FOLDER:webData};
 app=spawn(desktop,[],{cwd:path.dirname(desktop),env:appEnv,windowsHide:false,stdio:'ignore'});
 const powershell=path.join(systemRoot,'System32','WindowsPowerShell','v1.0','powershell.exe'),driver=path.resolve('desktop/windows-service-probe/uia-driver.ps1');
 const uia=(operation,name='',type='',match='exact',value='',automationId='')=>{
   if(app.exitCode!==null)throw Error('Native Freefall app exited: '+app.exitCode);
   const args=['-NoProfile','-STA','-File',driver,'-TargetPid',String(app.pid),'-Operation',operation];
   if(name)args.push('-Name',name);if(type)args.push('-Type',type);if(match!=='exact')args.push('-Match',match);if(value)args.push('-Value',value);if(automationId)args.push('-AutomationId',automationId);
   const result=spawnSync(powershell,args,{encoding:'utf8',timeout:15000,windowsHide:true,env:{...process.env,GITHUB_ACTIONS:'true',FREEFALL_CI_LOOPBACK_GUARD:'1'}});
   if(result.status!==0)throw Error('Native UIA '+operation+' '+name+': '+String(result.stderr||result.error||'unavailable').slice(0,200));
   const parsed=JSON.parse(result.stdout.trim().split(/\r?\n/).at(-1));if(operation==='snapshot')lastNativeSnapshot=parsed;return parsed;
 };
 const snapshot=()=>uia('snapshot'),norm=s=>String(s??'').replace(/\s+/g,' ').trim().toLowerCase();
 const attestEditor=()=>{
   if(!editor||editor.exitCode!==null||path.basename(editorBinary)!=='FreefallCoreFixtureEditor.exe')return false;
   const verify="$ErrorActionPreference='Stop'; $p=@(Get-CimInstance Win32_Process | Where-Object {$_.Name -ieq 'FreefallCoreFixtureEditor.exe'}); if($p.Count -ne 1 -or $p[0].ProcessId -ne [int]$env:FREEFALL_EDITOR_PID -or $p[0].ExecutablePath -ine $env:FREEFALL_EDITOR_PATH){exit 2}; Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class ProbeVisible { [DllImport(\"user32.dll\")] public static extern bool IsWindowVisible(IntPtr hwnd); }'; $proc=Get-Process -Id ([int]$env:FREEFALL_EDITOR_PID); $proc.Refresh(); if($proc.MainWindowHandle -eq 0 -or $proc.MainWindowTitle -cne 'FreefallFixtureEditor' -or ![ProbeVisible]::IsWindowVisible($proc.MainWindowHandle)){exit 3}; Write-Output 'unique-visible-owned-editor'";
   const q=spawnSync(powershell,['-NoProfile','-NonInteractive','-Command',verify],{encoding:'utf8',timeout:10000,windowsHide:true,env:{...process.env,FREEFALL_EDITOR_PID:String(editor.pid),FREEFALL_EDITOR_PATH:editorBinary}});
   return q.status===0&&q.stdout.trim()==='unique-visible-owned-editor';
 };

 const controls=()=>snapshot().controls||[];
 const visibleText=()=>norm(controls().map(x=>x.Name).join(' '));
 const hasText=(phrase)=>visibleText().includes(norm(phrase));
 const found=(name,type='Button',match='exact',id='')=>controls().filter(x=>x.Enabled&&x.Type===type&&(!id||x.Id===id)&&(match==='contains'?norm(x.Name).includes(norm(name)):x.Name===name));
 const waitText=(phrase,timeout=40000)=>eventually(()=>hasText(phrase),'Visible native text: '+phrase,timeout);
 const click=async(name,type='Button',match='exact',id='')=>{await eventually(()=>found(name,type,match,id).length===1,'Unique native control '+name+(id?' #'+id:''));const result=uia('click',name,type,match,'',id);assert(result.ok&&(!id||result.id===id));console.log('PASS native UIA action',name,id||'(unique label)',result.method||'native');};
 const type=async(name,value,id='')=>{await eventually(()=>found(name,'Edit','exact',id).length===1,'Unique native edit '+name+(id?' #'+id:''));try{const result=uia('type',name,'Edit','exact',value,id);assert(result.ok&&result.method==='FocusedSendWaitFreshValue'&&id&&result.id===id);}catch(err){let evidence={found:false,foreground:false,focused:false,valueSupported:false,valueLength:-1,valueMatches:false};try{const current=uia('focus-evidence',name,'Edit','exact',value,id);evidence={found:current.found===true,foreground:current.foreground===true,focused:current.focused===true,valueSupported:current.valueSupported===true,valueLength:Number.isSafeInteger(current.valueLength)?current.valueLength:-1,valueMatches:current.valueMatches===true};}catch{}console.log('Native synthetic typing mismatch evidence',JSON.stringify({control:id,expectedLength:value.length,...evidence}));throw err}};
 const modalTitle=items=>{const titles=items.filter(x=>x.Id==='dialog-title'&&x.Type==='Text');assert(titles.length<=1,'Ambiguous native dialog title');return titles[0]?.Name||'';};
 const dialog=async(title,confirm=null,fragments=[])=>eventually(()=>{const items=controls(),actual=modalTitle(items);if(actual!==title)return false;const text=norm(items.map(x=>x.Name).join(' '));if(confirm&&!items.some(x=>x.Id==='dialog-confirm'&&x.Type==='Button'&&x.Enabled&&x.Name===confirm))return false;if(!fragments.every(x=>text.includes(norm(x))))return false;return text;},'Exact native dialog '+title,90000);
 const assertNoModelCalls=()=>assert.equal(calls,0,'Unexpected model request before both real task consents');
 const coreFailureCodes={"D001":"A required engine runtime component could not be loaded. Check the supported Linux build and package dependencies.","D002":"Cannot create desktop cache.","D003":"Cannot create protected Windows OpenCode workspace.","D004":"Cannot inspect Freefall engine.","D005":"Cannot inspect bundled Node runtime.","D006":"Cannot locate canonical Windows companion resources.","D007":"Cannot locate desktop cache.","D008":"Cannot locate the OpenCode companion.","D009":"Cannot locate verified companion.","D010":"Cannot open Freefall session input.","D011":"Cannot read Freefall session output.","D012":"Cannot verify Freefall engine.","D013":"Could not check Freefall client status.","D014":"Could not check stopping client.","D015":"Could not check the local engine.","D016":"Could not create a private Windows session config.","D017":"Could not create a private brain handshake.","D018":"Could not create a private session config.","D019":"Could not create an owned OpenCode version job.","D020":"Could not create an owned Windows brain job.","D021":"Could not create an owned Windows client job.","D022":"Could not create owned Windows companion job.","D023":"Could not create private companion workspace.","D024":"Could not create protected Windows companion directory.","D025":"Could not create the GUI's private Freefall session.","D026":"Could not create the desktop lifetime job.","D027":"Could not display the OpenCode sharing consent.","D028":"Could not enumerate OpenCode companion file.","D029":"Could not enumerate OpenCode companion.","D030":"Could not generate private directory identity.","D031":"Could not inspect bundled OpenCode companion.","D032":"Could not launch the bundled Windows brain.","D033":"Could not launch the local Freefall brain. Check AppImage permissions and PipeWire.","D034":"Could not launch the verified OpenCode companion.","D035":"Could not launch verified OpenCode service companion.","D036":"Could not locate OpenCode data.","D037":"Could not monitor OpenCode version.","D038":"Could not open installed OpenCode version.","D039":"Could not prepare exact OpenCode service task identity.","D040":"Could not reap Freefall client.","D041":"Could not reserve a local brain address.","D042":"Could not send the consent response.","D043":"Could not start OpenCode companion.","D044":"Could not start OpenCode service companion.","D045":"Could not start the bundled Freefall client.","D046":"Could not verify bundled OpenCode companion.","D047":"Could not write private session config.","D048":"Freefall could not establish the local brain’s identity. No new session should be trusted; stop and retry.","D049":"Freefall ended with an error. See session details.","D050":"Freefall reported a PipeWire capture problem. Check the system’s screen-sharing services and retry in the desktop session.","D051":"Freefall reported a connection failure. Check the local brain and selected provider connection.","D052":"Freefall reported a desktop screen-sharing portal problem. Check the desktop’s XDG portal backend and screen-share permission.","D053":"Freefall reported a timeout. Check provider connectivity and the configured task duration.","D054":"Freefall reported an unavailable display or target window. Open the intended app in the active graphical session and retry.","D055":"Freefall reported denied access. Review application permissions or the provider’s authorization.","D056":"OpenCode companion contains a symbolic link.","D057":"OpenCode companion control channel unavailable.","D058":"OpenCode companion exited before readiness.","D059":"OpenCode companion file permissions are unsafe.","D060":"OpenCode companion identity exceeds the control-message limit.","D061":"OpenCode companion is missing.","D062":"OpenCode companion manifest unavailable.","D063":"OpenCode companion readiness channel unavailable.","D064":"OpenCode companion readiness failed.","D065":"OpenCode companion readiness timed out.","D066":"OpenCode companion readiness was invalid.","D067":"OpenCode companion resolved a different credential, model or recipient. Nothing was started.","D068":"OpenCode companion resource path is not canonical.","D069":"OpenCode companion resource permissions or reparse path are unsafe.","D070":"OpenCode could not create the verified dedicated transient session. No Freefall task started.","D071":"OpenCode dedicated transient session startup timed out.","D072":"OpenCode service companion control unavailable.","D073":"OpenCode service companion exited before readiness.","D074":"OpenCode service companion is not packaged in this build.","D075":"OpenCode service companion readiness unavailable.","D076":"OpenCode service identity exceeds private control limit.","D077":"OpenCode service stopped before task startup.","D078":"OpenCode service task did not receive matching remote sharing consent.","D079":"OpenCode service task stopped before readiness.","D080":"OpenCode transient session readiness failed.","D081":"OpenCode transient session resolved a different model or recipient. Nothing started.","D082":"The OpenCode companion exited before Freefall started.","D083":"The OpenCode companion exited. Freefall is ending this session.","D084":"The Windows terminal could not finish initialization.","D085":"The Windows terminal did not expose a verifiable Freefall disclosure. The session was stopped.","D086":"The local brain did not start within 60 seconds.","D087":"The local brain exited during startup. Check engine dependencies and provider settings.","D088":"The local brain exited unexpectedly.","D089":"The local brain exited unexpectedly. Freefall is ending this session.","D090":"The local brain reported a port collision. Stop the current session and retry.","D091":"The provider reported a credential or authentication problem. Review the selected provider’s connection settings.","D092":"The provider reported a rate limit or quota problem. Check its usage limits before retrying.","D093":"Windows companion resource path is not trusted.","D094":"Windows could not verify lifetime process containment. The engine was not launched.","D095":"Windows refused lifetime process containment. The engine was not launched.","D096":"Windows refused owned OpenCode companion job.","D097":"Windows refused the OpenCode version job.","D098":"Windows refused the owned brain job.","D099":"Windows refused the owned client job.","D100":"Windows temporary folder path is too long for a private OpenCode workspace.","D101":"Windows temporary parent is not trusted."};
 const coreFailureMessages=Object.values(coreFailureCodes);
 const coreStartupSignals=['Preparing the OpenCode recipient disclosure.','Review the actual OpenCode recipient before starting Freefall.','Waiting for the Freefall session and screen-sharing disclosure.','Review recipients before allowing screen sharing.'];
 const ownedCoreCounts=()=>{
   const inputs=[python,path.resolve(process.env.FREEFALL_WIN_CORE_CLIENT),managedCLI];
   const q=spawnSync(powershell,['-NoProfile','-NonInteractive','-Command',"$ErrorActionPreference='Stop'; $p=ConvertFrom-Json $env:FREEFALL_PROBE_PATHS; $a=@(Get-CimInstance Win32_Process | Where-Object {$_.ExecutablePath}); $counts=@(foreach($i in $p){@($a|Where-Object {$_.ExecutablePath -ieq $i}).Count}); ConvertTo-Json -InputObject $counts -Compress"],{encoding:'utf8',timeout:10000,windowsHide:true,env:{...process.env,FREEFALL_PROBE_PATHS:JSON.stringify(inputs)}});
   if(q.status!==0)return {available:false};
   try{const counts=JSON.parse(q.stdout.trim());if(!Array.isArray(counts)||counts.length!==3||!counts.every(n=>Number.isSafeInteger(n)&&n>=0))return {available:false};return {available:true,brain:counts[0],client:counts[1],managed:counts[2]};}catch{return {available:false};}
 };

 const gatewayEvidence=()=>({calls,ended,closed,captured:captured.length,receipts:receipts.length,issues:issues.length,stage:gatewayStage,failureStage:gatewayFailureStage,blockedRequests});
 const originalConsentSignals=['Review recipients before allowing screen sharing.','Screen sharing was accepted for this session.','brain verified: it is the brain this launch started','consent: accepted for','no screen sent: you did not accept','no screen sent: Freefall needs your yes before the first frame','first capture sent no frame','No pending Freefall disclosure for this session.','No matching Freefall core disclosure for this session.','Freefall input is not available.','Could not send the consent response.'];
 const runLabels=['Awaiting consent','Starting','Running','Stopping','Finished','Completed','Ended','Error'];
 const freshApprovalInfo=()=>{
   const items=controls(),title=modalTitle(items),text=norm(items.map(x=>x.Name).join(' '));
   const labels=runLabels.filter(x=>items.some(item=>item.Type==='Text'&&item.Name===x));
   const signals=originalConsentSignals.filter(x=>text.includes(norm(x)));
   let reasons=coreFailureMessages.filter(x=>text.includes(norm(x)));
   if(labels.includes('Error')&&!reasons.length){const d=uia('core-diagnostic');if(d.kind==='core-diagnostic'&&Array.isArray(d.codes))reasons=d.codes.filter(x=>Object.hasOwn(coreFailureCodes,x)).map(x=>coreFailureCodes[x]);}
   return {modal:title==='Screen sharing consent'?'original-consent':title?'unexpected-modal':'closed',labels,signals,reasons,stop:items.some(x=>x.Id==='stop-task'&&x.Type==='Button'&&x.Enabled),start:items.some(x=>x.Id==='start-task'&&x.Type==='Button'&&x.Enabled)};
 };

 const terminalCopyCategories=async()=>{
   if(!found('Copy','Button','exact','copy-output').length)return {available:false,reason:'output-copy-not-visible'};
   const sentinel='FREEFALL SYNTHETIC TRANSCRIPT '+randomBytes(12).toString('hex');
   const clipEnv={...process.env,FREEFALL_TRANSCRIPT_SENTINEL:sentinel};
   const ps=cmd=>spawnSync(powershell,['-NoProfile','-STA','-NonInteractive','-Command',cmd],{encoding:'utf8',timeout:10000,windowsHide:true,env:clipEnv});
   if(ps("$ErrorActionPreference='Stop';Set-Clipboard -Value $env:FREEFALL_TRANSCRIPT_SENTINEL").status!==0)return {available:false,reason:'clipboard-sentinel-unavailable'};
   try{
     if(found('Copy','Button','exact','copy-output').length!==1)return {available:false,reason:'output-copy-not-unique'};
     const result=uia('click','Copy','Button','exact','','copy-output');
     if(!result.ok||result.id!=='copy-output')return {available:false,reason:'output-copy-action-failed'};
     const classify="$ErrorActionPreference='Stop';$t=Get-Clipboard -Raw;if(!$t -or $t -ceq $env:FREEFALL_TRANSCRIPT_SENTINEL){[pscustomobject]@{available=$false;reason='pending'}|ConvertTo-Json -Compress;exit};if($t.Length -gt 40000 -or !$t.Contains('brain verified: it is the brain this launch started') -or !$t.Contains('consent: accepted for')){[pscustomobject]@{available=$false;reason='unattested'}|ConvertTo-Json -Compress;exit};$known=@('confirm false','confirm true','off_target_window','off_target','no_target_app','bad_command','stale_target','task stopped','command failed or denied','click denied','el_type denied','type denied','brain error stopped','brain error safety','first capture sent no frame','no screen sent','risk ','always asks','no usable risk score','provider error','connection closed','screen capture','protected','safety','confirmation','invalid','timeout','timed out','missing_key','bad_config','dry_run_only');$codes=@(foreach($c in $known){if($t.IndexOf($c,[StringComparison]::OrdinalIgnoreCase) -ge 0){$c}});$ok=[regex]::Matches($t,'(?m)^c_[A-Za-z0-9_-]+ ok=true').Count;$failed=[regex]::Matches($t,'(?m)^c_[A-Za-z0-9_-]+ ok=false').Count;[pscustomobject]@{available=$true;owner=$true;accepted=$true;commandsOk=$ok;commandsFailed=$failed;codes=$codes}|ConvertTo-Json -Compress";
     const end=Date.now()+5000;
     while(Date.now()<end){const q=ps(classify);if(q.status===0){try{const v=JSON.parse(q.stdout.trim());if(v.available===true||v.reason!=='pending')return v;}catch{}}await wait(250);}
     return {available:false,reason:'output-copy-timeout'};
   }finally{ps("$ErrorActionPreference='Stop';Set-Clipboard -Value ''");}
 };

 const accessibleTerminalReceipts=()=>{
   try{const d=uia('core-diagnostic');if(d.kind==='core-diagnostic'&&d.owner===true&&d.accepted===true&&Number.isSafeInteger(d.commandsOk)&&Number.isSafeInteger(d.commandsFailed))return {available:true,source:'accessible-terminal',owner:true,accepted:true,commandsOk:d.commandsOk,commandsFailed:d.commandsFailed,codes:Array.isArray(d.codes)?d.codes.filter(x=>Object.hasOwn(coreFailureCodes,x)):[]};}catch{}
   return {available:false,reason:'accessible-terminal-receipts-unavailable'};
 };
 const originalTerminalReceipts=async()=>{
   let copied={available:false,reason:'copy-unavailable'};try{copied=await terminalCopyCategories();}catch{}
   if(copied.available&&copied.commandsOk>0)return {...copied,source:'copy'};
   const accessible=accessibleTerminalReceipts();return accessible.available?accessible:copied;
 };
 const awaitNativeEditorAction=async()=>{
   const began=Date.now(),deadline=began+(real?420000:120000);let lastInfo=null,lastReport='',lastPoll=0,seenClosed=false;
   while(Date.now()<deadline){
     let changed=false;
     try{changed=(await readFile(editorFile,'utf8'))===expected;}catch{}
     if(Date.now()-lastPoll>=(seenClosed?(real?5000:3000):1500)||changed||issues.length){
       lastPoll=Date.now();const info=freshApprovalInfo(),counts=ownedCoreCounts(),gateway=gatewayEvidence();
       lastInfo={...info,counts,gateway};
       const signature=JSON.stringify(lastInfo);if(signature!==lastReport){console.log('Native after single original consent confirmation',signature);lastReport=signature;}
       if(info.modal==='closed'&&!seenClosed){seenClosed=true;console.log('PASS actual fresh original consent modal closed after one confirmation');}
       if(info.modal==='unexpected-modal')throw Error('Unexpected native modal after one original consent confirmation: '+JSON.stringify(lastInfo));
       if(issues.length)throw Error('Synthetic gateway rejected actual request: '+JSON.stringify(lastInfo));
       if(info.signals.some(x=>['No pending Freefall disclosure for this session.','No matching Freefall core disclosure for this session.','Freefall input is not available.','Could not send the consent response.','no screen sent: you did not accept','no screen sent: Freefall needs your yes before the first frame'].includes(x)))throw Error('Original native consent or terminal rejected the single confirmation: '+JSON.stringify(lastInfo));
       if(!changed&&info.modal==='closed'&&info.start&&info.labels.some(x=>['Error','Finished','Completed','Ended'].includes(x))){try{lastInfo.terminal=await originalTerminalReceipts();}catch{lastInfo.terminal={available:false,reason:'copy-classification-unavailable'};}throw Error('Native task ended before requested editor action: '+JSON.stringify(lastInfo));}
       if(!seenClosed&&Date.now()-began>=15000)throw Error('Fresh native original consent remained pending after a single click: '+JSON.stringify(lastInfo));
       if(changed&&seenClosed)return true;
     }
     await wait(250);
   }
   throw Error('Independent native editor action timed out after actual consent state: '+JSON.stringify(lastInfo||{gateway:gatewayEvidence()}));
 };

 const copyCurrentNativeOutcome=async()=>{
   await click('Diagnostics','Button');await eventually(()=>found('Copy report','Button','exact','copy-diagnostics').length===1,'Native diagnostic report action');
   const sentinel='FREEFALL SYNTHETIC REPORT '+randomBytes(12).toString('hex'),clipEnv={...process.env,FREEFALL_TRANSCRIPT_SENTINEL:sentinel};
   const ps=cmd=>spawnSync(powershell,['-NoProfile','-STA','-NonInteractive','-Command',cmd],{encoding:'utf8',timeout:10000,windowsHide:true,env:clipEnv});
   assert.equal(ps("$ErrorActionPreference='Stop';Set-Clipboard -Value $env:FREEFALL_TRANSCRIPT_SENTINEL").status,0);
   try{
     await click('Copy report','Button','exact','copy-diagnostics');
     const classify="$ErrorActionPreference='Stop';$t=Get-Clipboard -Raw;if(!$t -or $t -ceq $env:FREEFALL_TRANSCRIPT_SENTINEL){exit 2};if($t.Length -gt 4096 -or !$t.StartsWith('Freefall Desktop 0.5.8')){exit 3};$a=[regex]::Match($t,'(?m)^Task active: (yes|no|unknown)\\r?$');$r=[regex]::Match($t,'(?m)^Current task run: (none|[1-9][0-9]{0,14})\\r?$');$i=[regex]::Match($t,'(?m)^Current task terminal run: (none|[1-9][0-9]{0,14})\\r?$');$o=[regex]::Match($t,'(?m)^Current task terminal outcome: (none|stopped|exited|error)\\r?$');if(!$a.Success -or !$r.Success -or !$i.Success -or !$o.Success){exit 4};[pscustomobject]@{active=$a.Groups[1].Value;run=$r.Groups[1].Value;terminal=$i.Groups[1].Value;outcome=$o.Groups[1].Value}|ConvertTo-Json -Compress";
     return await eventually(()=>{const q=ps(classify);if(q.status===2)return false;assert.equal(q.status,0,'Native sanitized report classification failed');return JSON.parse(q.stdout.trim());},'Fresh sanitized native terminal report',10000);
   }finally{ps("$ErrorActionPreference='Stop';Set-Clipboard -Value ''");}
 };

 const awaitTerminalProjection=async(outcome,timeout)=>{
   const deadline=Date.now()+timeout,other=outcome==='stopped'?'error':'stopped';let last=null,lastOther=null;
   while(Date.now()<deadline){
     try{const native=snapshot();last=terminalUiEvidence(native,outcome);lastOther=terminalUiEvidence(native,other);if(last.ok)return last;if(lastOther.ok)break;}catch{}
     await wait(250);
   }
   console.log('Native terminal projection mismatch',JSON.stringify({expected:outcome,observed:last,opposite:lastOther,gateway:gatewayEvidence(),counts:ownedCoreCounts()}));
   throw Error('Actual native terminal projection not verified: '+outcome);
 };
 const terminalFailureEvidence=async(expected,knownReport=null)=>{
   let current=knownReport;try{if(!current)current=await copyCurrentNativeOutcome();}catch{}
   console.log('Actual native terminal failure evidence',JSON.stringify({expected,report:current,gateway:gatewayEvidence(),counts:ownedCoreCounts()}));
 };
 const verifyHeldStop=async(method,n,previous=null)=>{
   await eventually(()=>{const info=freshApprovalInfo();if(issues.length||info.labels?.includes('Error'))throw Error('Native stop fixture failed before Stop');return info.modal==='closed'&&calls===n&&captured.length===n&&gatewayStage==='held-for-stop'&&found('Stop','Button','exact','stop-task').length===1;},'Actual held native request and visible Stop',90000);
   assert.equal(await readFile(editorFile,'utf8'),'');assert.equal(ended,0);assert.equal(closed,n-1);
   const active=await copyCurrentNativeOutcome();assert.equal(active.active,'yes');assert(/^[1-9][0-9]*$/.test(active.run));assert.equal(active.terminal,'none');assert.equal(active.outcome,'none');if(previous!==null)assert(Number(active.run)>Number(previous),'Old native stopped receipt survived new task');
   await click('Assistant','Button');await eventually(()=>found('Stop','Button','exact','stop-task').length===1,'Actual composer restored with Stop');
   coreApproved=false;lastStopAt=Date.now();consentStage='stop-requested-'+method;
   if(method==='composer')await click('Stop','Button','exact','stop-task');else{const r=uia('escape-stop','Stop','Button','exact','','stop-task');assert(r.ok&&r.id==='stop-task'&&r.method==='native-escape-twice');console.log('PASS native focused Escape twice');}
   let terminal=null;
   try{
     const projection=await awaitTerminalProjection('stopped',30000);
     await eventually(()=>closed===n,'Actual held peer EOF after Stop',30000);await wait(1800);
     const editorUnchanged=await readFile(editorFile,'utf8')==='';
     const terminalReceipts=await originalTerminalReceipts();
     terminal=await copyCurrentNativeOutcome();
     console.log('Actual native '+method+' Stop evidence',JSON.stringify({active,terminal,projection,calls,closed,ended,captured:captured.length,issues:issues.length,editorUnchanged,terminalReceipts}));
     assert.equal(calls,n);assert.equal(captured.length,n);assert.equal(closed,n);assert.equal(ended,0);assert.equal(issues.length,0);assert(editorUnchanged);
     assert(terminalReceipts.available&&terminalReceipts.owner&&terminalReceipts.accepted&&terminalReceipts.commandsOk===0&&terminalReceipts.commandsFailed===0,'No-action original terminal receipt not verified');
     assert.deepEqual(terminal,{active:'no',run:active.run,terminal:active.run,outcome:'stopped'});
     await attestRememberedConsent();consentStage='stopped-await-new-task';console.log('PASS actual native Windows '+method+' Stop: matching native run, old terminal cleared, peer EOF, quiet, no action and distinct visible Stopped');return active.run;
   }catch(err){await terminalFailureEvidence('stopped',terminal);throw err}
 };
 const nextScopedTask=async(previousCalls,reference,afterRefusal=false)=>{
   coreApproved=false;if(!afterRefusal)taskOrdinal++;consentStage='new-task-before-remote-consent';
   await click('New task','Button');await waitText('Assistant');
   assert.equal(calls,previousCalls);assert.equal(blockedRequests.length,0);
   await eventually(()=>found('Your task','Edit','exact','prompt').length===1,'Clean native task composer');
   await type('Your task','Type exactly FREEFALL TEST OK into the open editor field. Finish when the text is present.','prompt');
   assert(attestEditor());assert.equal(await readFile(editorFile,'utf8'),'');
   await click('Start','Button','exact','start-task');await dialog('Start task?','Start task',[reference,recipient,'Task timeout: 300 seconds','separate native screen-sharing consent']);assert.equal(calls,previousCalls);await click('Start task','Button','exact','dialog-confirm');
   await dialog('OpenCode service remote consent','Allow this recipient',[providerID,modelAlias,wireID,recipient,'2.6.7','compatible OpenCode runtime','No screen capture or model inference starts before you accept','Original Freefall consent and stop controls still apply']);assert.equal(calls,previousCalls);consentStage='new-task-remote-consent-click';await click('Allow this recipient','Button','exact','dialog-confirm');
   consentStage='new-task-awaiting-original-consent';await coreConsentState();await attestRememberedConsent();assert.equal(calls,previousCalls);assert.equal(blockedRequests.length,0);assert(attestEditor());consentStage='new-task-original-consent-click';coreApproved=true;await click('Allow this recipient','Button','exact','dialog-confirm');consentStage='active-scoped-task';
 };
 const verifyInvalidTerminal=async(previous)=>{
   let terminal=null;
   try{
     const projection=await awaitTerminalProjection('error',120000);
     await eventually(()=>calls>=3&&closed===calls&&ended===calls-2,'Bounded invalid DSL requests closed',30000);
     const n=calls;await wait(1800);
     const editorUnchanged=await readFile(editorFile,'utf8')==='';
     const terminalReceipts=await originalTerminalReceipts();terminal=await copyCurrentNativeOutcome();
     console.log('Actual native Windows invalid DSL evidence',JSON.stringify({terminal,projection,calls:n,ended,closed,captured:captured.length,issues:issues.length,editorUnchanged,terminalReceipts}));
     assert.equal(calls,n);assert(n<=10&&issues.length===0);assert.equal(captured.length,n);assert(captured.slice(2).every(x=>x.element?.role==='field'));assert(editorUnchanged);
     assert(terminalReceipts.available&&terminalReceipts.owner&&terminalReceipts.accepted&&terminalReceipts.commandsOk===0,'Invalid command affected native editor');
     assert.equal(terminal.active,'no');assert.equal(terminal.run,terminal.terminal);assert(Number(terminal.run)>Number(previous));assert.equal(terminal.outcome,'error');
     console.log('PASS actual native Windows invalid DSL terminal Error, no stale Stopped or native side effect');
   }catch(err){await terminalFailureEvidence('error',terminal);throw err}
 };
 const coreConsentState=async()=>{
   let lastSignal='',lastCount='',lastCountAt=0;
   const state=await eventually(()=>{
     if(blockedRequests.length)return {kind:'blocked-provider-request',blockedRequests,counts:ownedCoreCounts(),lastSignal};
     const items=controls(),title=modalTitle(items),text=norm(items.map(x=>x.Name).join(' '));
     const matched=coreStartupSignals.filter(x=>text.includes(norm(x)));
     const signal=matched.join(' | ');
     if(signal&&signal!==lastSignal){lastSignal=signal;console.log('Native core startup milestone',signal);}
     if(title==='Screen sharing consent'){
       if(!items.some(x=>x.Id==='dialog-confirm'&&x.Type==='Button'&&x.Enabled&&x.Name==='Allow this recipient'))return false;
       if(!['Freefall sends your screen, the text you type and the text of the app you use to','Press Enter to accept, or type n and Enter to stop'].every(x=>text.includes(norm(x))))return false;
       return {kind:'consent'};
     }
     if(title==='OpenCode service remote consent')return false;
     if(title)return {kind:'unexpected-modal'};
     if(items.some(x=>x.Type==='Text'&&x.Name==='Error')&&items.some(x=>x.Id==='start-task'&&x.Type==='Button'&&x.Enabled)){
       let reasons=coreFailureMessages.filter(x=>text.includes(norm(x)));
       if(!reasons.length){const diagnostic=uia('core-diagnostic');if(diagnostic.kind==='core-diagnostic'&&Array.isArray(diagnostic.codes))reasons=diagnostic.codes.filter(x=>Object.hasOwn(coreFailureCodes,x)).map(x=>coreFailureCodes[x]);}
       return {kind:'terminal-error',reasons:reasons.length?reasons:['unclassified-native-error'],counts:ownedCoreCounts(),lastSignal};
     }
     if(Date.now()-lastCountAt>=3000){lastCountAt=Date.now();const counts=JSON.stringify(ownedCoreCounts());if(counts!==lastCount){lastCount=counts;console.log('Native owned core process counts',counts);}}
     return false;
   },'Native screen-sharing consent or actual terminal startup state',90000);
   if(state.kind!=='consent')throw Error('Actual core startup failed before original consent: '+JSON.stringify(state));
 };

 const reference=providerID+'/'+modelAlias;
 const safeState=items=>items.filter(x=>/open.?code|model|connection|runtime|error|failed|cannot|not found|available|permission|consent|configured/i.test(x.Name)).map(x=>({name:x.Name.slice(0,400),id:x.Id,type:x.Type,enabled:x.Enabled})).slice(0,30);
 const modelState=()=>{const items=controls(),title=modalTitle(items),text=norm(items.map(x=>x.Name).join(' '));if(title)return {kind:'modal',title};const picker=items.find(x=>x.Id==='model-picker-toggle'&&x.Type==='Button'&&x.Enabled);const configured=items.some(x=>x.Type==='Button'&&norm(x.Name).includes(norm(reference))&&norm(x.Name).includes('configured'));const prompt=items.some(x=>x.Id==='prompt'&&x.Type==='Edit'&&x.Enabled);if(picker&&norm(picker.Name)===norm(reference)&&configured&&prompt)return {kind:'selected'};const retry=items.some(x=>x.Id==='picker-service'&&x.Type==='Button'&&x.Enabled);const blocked=items.some(x=>x.Id==='service-clear'&&x.Type==='Button'&&x.Enabled)&&items.some(x=>norm(x.Name).includes('opencode service is unavailable. no direct model has been selected.'));if(retry||blocked)return {kind:'failed',labels:safeState(items)};return false;};
 await waitText('Assistant',90000);
 const first=snapshot();assert(/^Freefall(?: Desktop)?$/.test(first.window)&&first.bounds[2]>=500&&first.bounds[3]>=300);
 await click('Select model','Button','exact','model-picker-toggle');
 await waitText('Synthetic Fable',90000);await click(reference,'Button','contains');
 await dialog('Connect OpenCode?','Connect OpenCode',[reference,'Freefall connects to OpenCode on this computer','separate compatible runtime','private temporary copy','chosen saved key','does not upgrade or rewrite','No chat history is copied','No task starts until separate approval']);
 assertNoModelCalls();await click('Connect OpenCode','Button','exact','dialog-confirm');
 await eventually(()=>modalTitle(controls())!=='Connect OpenCode?','Model-scoped connection consent closed',30000);
 let state=await eventually(modelState,'Exact selected model or terminal connection state',90000);
 if(state.kind==='modal'&&state.title==='Prepare a compatible OpenCode runtime?'){
   await dialog(state.title,'Use OpenCode',[reference,'Your installed OpenCode 2.3.0 cannot safely send screenshots','private temporary profile','chosen saved key','no chat history is copied','Nothing runs yet']);
   assertNoModelCalls();await click('Use OpenCode','Button','exact','dialog-confirm');
   await eventually(()=>modalTitle(controls())!==state.title,'Exact portable profile consent closed',30000);
   state=await eventually(modelState,'Exact selected model or terminal portable connection state',90000);
 }
 if(state.kind!=='selected')throw Error('Actual model-scoped connection not configured: '+JSON.stringify(state));
 assertNoModelCalls();console.log('PASS actual exact model row, model-scoped consent, configured reference and no pending modal',reference);
 if(phase!=='decline'){
   assert.equal(path.basename(editorBinary),'FreefallCoreFixtureEditor.exe');
   editor=spawn(editorBinary,[editorFile],{cwd:root,env:{...env,GITHUB_ACTIONS:'true',FREEFALL_CI_LOOPBACK_GUARD:'1',FREEFALL_FIXTURE_ROOT:root},windowsHide:false,stdio:'ignore'});
   await eventually(async()=>{try{return (await readFile(editorFile,'utf8'))===''&&attestEditor();}catch{return false;}},'Unique owned visible synthetic WinForms editor');
   console.log('PASS unique exact synthetic editor executable and visible owned window');
   await click('Task settings');await click('Background');
   assert(!controls().some(x=>x.Id==='quality'&&x.Type==='ComboBox'));
   await waitText('Screenshot width is managed by the original Windows engine.');
   await type('Your task','Synthetic unsupported PID test, no sharing allowed','prompt');
   await type('Application name','pid:'+editor.pid,'private-target');
   await click('Start','Button','exact','start-task');
   await waitText('Use the app executable name on Windows, not a PID (for example notepad.exe).');
   assert.equal(modalTitle(controls()),'');assertNoModelCalls();assert(attestEditor());
   console.log('PASS unsupported Windows PID rejected before consent or model access');
   await type('Application name','FreefallCoreFixtureEditor.exe','private-target');
   await eventually(()=>found('Task timeout','ComboBox','exact','timeout').length===1,'Native task timeout selector');
   try{
     const timeout=op=>uia(op,'Task timeout','ComboBox','exact','300 seconds','timeout');
     const selected=timeout('select');
     const exact=r=>r.ok&&r.id==='timeout'&&r.selectedValue==='300 seconds'&&r.timeoutDetails?.found===true&&r.timeoutDetails.expanded==='Collapsed'&&r.timeoutDetails.foreground===true&&r.timeoutDetails.focused===true&&(r.timeoutDetails.valueLabel==='300 seconds'||r.timeoutDetails.selectionLabel==='300 seconds');
     assert(exact(selected)&&['ExactNativeSelectionItem','ExactNativeOptionInvoke','FocusCheckedObservedOptionOrder','AlreadyExactNativeSelection'].includes(selected.method),'Native exact timeout selection attestation');
     const fresh=timeout('selected');assert(exact(fresh)&&fresh.method==='FreshNativeActualSelection','Fresh native collapsed timeout exact readback');
     console.log('PASS native selected timeout 300 seconds',JSON.stringify({method:selected.method,observed:fresh.timeoutDetails}));
   }catch(err){let evidence=null;try{evidence=uia('timeout-evidence','Task timeout','ComboBox','exact','300 seconds','timeout')}catch{}console.log('Native timeout selection mismatch evidence',JSON.stringify(evidence));throw err}

 }
 await type('Your task',phase!=='decline'?'Type exactly FREEFALL TEST OK into the open editor field. Finish when the text is present.':'Synthetic task; no capture allowed','prompt');
 if(phase!=='decline')assert(attestEditor(),'Exact synthetic editor identity changed before Start');
 await click('Start','Button','exact','start-task');await dialog('Start task?','Start task',[reference,recipient,phase==='decline'?'Task timeout':'Task timeout: 300 seconds','separate native screen-sharing consent']);assertNoModelCalls();await click('Start task','Button','exact','dialog-confirm');
 await dialog('OpenCode service remote consent','Allow this recipient',[providerID,modelAlias,wireID,recipient,'2.6.7','compatible OpenCode runtime','No screen capture or model inference starts before you accept','Original Freefall consent and stop controls still apply']);const disclosure=visibleText();assert(disclosure.includes(norm(modelAlias))&&disclosure.includes(norm(wireID))&&disclosure.includes(norm(recipient))&&disclosure.includes('2.6.7')&&disclosure.includes('compatible opencode runtime'));assert.equal(calls,0);
 if(phase==='decline'){
    await click('Cancel');
    await eventually(()=>!hasText('OpenCode service remote consent')&&found('Stop','Button','exact','stop-task').length===0,'Native task refusal');
    assert.equal(calls,0,'Unexpected model call before native consent');
    const clientProcesses=spawnSync(path.join(systemRoot,'System32','tasklist.exe'),['/FI','IMAGENAME eq freefall-windows.exe','/FO','CSV','/NH'],{encoding:'utf8',windowsHide:true});assert.equal(clientProcesses.status,0);assert(!clientProcesses.stdout.toLowerCase().includes('freefall-windows.exe'),'Core capture/client process started before native consent');
    console.log('PASS actual installed Windows WebView2 app using genuine native UIA controls: legacy saved connection, managed 2.6.7 selection, Start, exact native remote sharing consent, refusal, no capture or model call');
 }else{
    consentStage='first-remote-consent-click';await click('Allow this recipient','Button','exact','dialog-confirm');consentStage='first-awaiting-original-consent';await coreConsentState();assertNoModelCalls();assert(attestEditor(),'Exact synthetic editor identity changed before original sharing consent');assert.equal(await readFile(editorFile,'utf8'),'');
if(!real&&phase!=='stop'){
      const knownStages=new Set(['launched','drawing-loaded','compiled','baseline','pointer-unavailable','dpi-unavailable','pre-consent-visible','pre-consent-absent','ready','finished']);
      let observerStderr='',observerSpawnError=false,stage='none';
      const started=Date.now();
      ghostProbe=spawn(powershell,['-NoProfile','-STA','-File',path.resolve('desktop/windows-service-probe/ghost-proof.ps1'),'-TargetPid',String(app.pid),'-Root',root],{cwd:root,env:{...process.env,GITHUB_ACTIONS:'true',FREEFALL_CI_LOOPBACK_GUARD:'1'},windowsHide:true,stdio:['ignore','ignore','pipe']});
      ghostProbe.stderr.on('data',x=>{observerStderr=(observerStderr+x.toString()).slice(-4096)});
      ghostProbe.on('error',()=>observerSpawnError=true);
      const observerMeta=()=>({stage,elapsed:Date.now()-started,exit:ghostProbe.exitCode,signal:ghostProbe.signalCode,spawnError:observerSpawnError,compileFailure:/cannot add type|compilation errors|compiler error|CS[0-9]{4}/i.test(observerStderr),accessFailure:/access.*denied|unauthorizedaccess/i.test(observerStderr),fileFailure:/path.*not found|directory.*not found/i.test(observerStderr),earlyVisible:/Native ghost visible before core consent/i.test(observerStderr)});
      let ready=false;
      while(Date.now()-started<15000){
        let current=null;try{current=await readFile(path.join(root,'ghost-stage'),'utf8');}catch{}
        const next=knownStages.has(current)?current:current===null?'none':'unknown';
        if(next!==stage){stage=next;console.log('Native ghost observer stage',stage,'elapsedMs',Date.now()-started);}
        if(observerSpawnError||ghostProbe.exitCode!==null||ghostProbe.signalCode!==null)break;
        try{ready=(await readFile(path.join(root,'ghost-ready'),'utf8'))==='ready'&&stage==='ready';}catch{}
        if(ready)break;
        await wait(100);
      }
      console.log('Native ghost observer readiness',JSON.stringify({...observerMeta(),ready}));
      if(!ready||observerSpawnError||ghostProbe.exitCode!==null||ghostProbe.signalCode!==null)throw Error('Native ghost observer failed before original consent: '+JSON.stringify(observerMeta()));
      assertNoModelCalls();assert.equal(modalTitle(controls()),'Screen sharing consent');assert.equal(await readFile(editorFile,'utf8'),'');
      await writeFile(path.join(root,'ghost-armed'),'consent');
    }
    if(phase==='stop'){
      await attestRememberedConsent();
      consentStage='original-refusal';await click('Cancel');
      await eventually(()=>!hasText('Screen sharing consent')&&found('Stop','Button','exact','stop-task').length===0,'Actual fresh original sharing refusal',30000);
      assertNoModelCalls();assert.equal(blockedRequests.length,0);assert.equal(captured.length,0);assert.equal(await readFile(editorFile,'utf8'),'');await attestRememberedConsent();
      console.log('PASS actual fresh original consent refused with existing remembered consent unmodified; no request, capture or editor change');
      await nextScopedTask(0,reference,true);
    }else{
      consentStage='first-original-consent-click';coreApproved=true;await click('Allow this recipient','Button','exact','dialog-confirm');consentStage='active-scoped-task';
    }
    if(phase==='stop'){
      const prior=await verifyHeldStop('composer',1);
      await nextScopedTask(1,reference);
      const next=await verifyHeldStop('escape',2,prior);
      await nextScopedTask(2,reference);
      await verifyInvalidTerminal(next);await attestRememberedConsent();
    }else{
    await awaitNativeEditorAction();
    assert(calls>=1&&captured.length>=1&&captured.every(c=>c.image&&c.tools===0));
    if(found('Stop','Button','exact','stop-task').length===1){try{await eventually(()=>found('Stop','Button','exact','stop-task').length===0,'Native task completion',real?90000:20000);}catch{if(found('Stop','Button','exact','stop-task').length===1){await click('Stop','Button','exact','stop-task');await eventually(()=>found('Stop','Button','exact','stop-task').length===0,'Native task stop',30000);}}}
    assert.equal(await readFile(editorFile,'utf8'),expected);
    assert.equal(issues.length,0);if(real){assert(receipts.length>=1&&receipts.every(r=>r.done&&r.status===200&&r.image&&r.tools===0));console.log('PASS actual Windows app + real core + actual offline Qwen3-VL native private editor action, genuine UIA controls and both consents, verified screenshot and exact independent editor state',JSON.stringify({calls,captured,receipts}));}else console.log('PASS actual Windows app + real core + native private editor action with deterministic loopback mock model, genuine UIA controls and both consents, verified synthetic screenshot pixels and exact independent editor state',JSON.stringify({calls,captured}));
    if(ghostProbe){await writeFile(path.join(root,'ghost-stop'),'stop');await Promise.race([once(ghostProbe,'exit'),wait(8000)]);assert.equal(ghostProbe.exitCode,0,'Native ghost proof process failed');const ghost=JSON.parse(await readFile(path.join(root,'ghost-result.json'),'utf8'));console.log('Native Windows ghost evidence',JSON.stringify(ghost));assert(ghost.visible>0&&ghost.painted>0&&ghost.clickThrough>0&&ghost.pointerStable&&ghost.notFocused&&!ghost.multiple&&!ghost.preConsent&&ghost.paintErrors===0&&ghost.focusErrors===0&&ghost.noActivate===ghost.visible&&ghost.exactBand>=200&&ghost.pairedCorners>0&&ghost.pairedChanged>=20&&ghost.hiddenFrames>0&&ghost.hiddenAfter,'Native visual cursor verification incomplete');}
    const terminalReceipts=await originalTerminalReceipts();console.log('Native original terminal action receipts',JSON.stringify(terminalReceipts));
    if(!real){assert(captured[0].element&&captured[0].element.role==='field','Exact grounded native field receipt missing');assert(terminalReceipts.available&&terminalReceipts.owner&&terminalReceipts.accepted&&terminalReceipts.commandsOk>=1&&terminalReceipts.commandsFailed===0,'Actual original native command receipt not verified');}
    }
 }
 await click('OpenCode sync');await waitText('Enable synchronization');
 const toggle=found('Enable synchronization','CheckBox','exact','opencode-sync');assert.equal(toggle.length,1);assert.equal(toggle[0].Toggle,'On');
 await click('Enable synchronization','CheckBox','exact','opencode-sync');
 await eventually(()=>{const items=found('Enable synchronization','CheckBox','exact','opencode-sync');return items.length===1&&items[0].Toggle==='Off';},'Native synchronization disabled');
 assert.equal(await digest(configPath),oldConfigDigest);
 const db=new DatabaseSync(database,{readOnly:true});try{assert.equal(db.prepare('SELECT id FROM credential WHERE integration_id=? ORDER BY active DESC,time_created DESC,id DESC LIMIT 1').get(providerID).id,oldCredential);}finally{db.close();}
 const paths=[cli,managedCLI,...(realCliRoot?[path.join(realCliRoot,'bin','opencode.exe')]:[])].map(p=>path.resolve(p).toLowerCase());
 const query=spawnSync(powershell,['-NoProfile','-NonInteractive','-Command','$targets=ConvertFrom-Json $env:FREEFALL_PROBE_PATHS; @((Get-CimInstance Win32_Process | Where-Object {$_.ExecutablePath -and $targets -contains $_.ExecutablePath.ToLowerInvariant()})).Count'],{encoding:'utf8',windowsHide:true,timeout:10000,env:{...process.env,FREEFALL_PROBE_PATHS:JSON.stringify(paths)}});
 if(query.status!==0)throw Error('Could not independently verify owned runtime shutdown');
 assert.equal(Number(query.stdout.trim()),0,'Owned synthetic OpenCode process survived disconnect');

}catch(e){console.error(String(e));console.error('Native app exit code',app?.exitCode,'synthetic gateway evidence',JSON.stringify({calls,ended,closed,captured:captured.length,receipts:receipts.length,issues:issues.length,stage:gatewayStage,failureStage:gatewayFailureStage,blockedRequests}));process.exitCode=1;}
finally{if(ghostProbe&&ghostProbe.exitCode===null&&ghostProbe.signalCode===null){ghostProbe.kill();await Promise.race([once(ghostProbe,'exit'),wait(4000)]);}if(app&&app.exitCode===null){app.kill();await Promise.race([once(app,'exit'),wait(10000)]);}if(legacy&&legacy.exitCode===null){legacy.stdin.end();await Promise.race([once(legacy,'exit'),wait(5000)]);}if(editor&&editor.exitCode===null){editor.kill();await Promise.race([once(editor,'exit'),wait(5000)]);}if(llama&&llama.exitCode===null){llama.kill();await Promise.race([once(llama,'exit'),wait(10000)]);}gateway.closeAllConnections();gateway.close();removeFirewall();if(realCliRoot){await rm(realCliRoot,{recursive:true,force:true});}await rm(root,{recursive:true,force:true});}
