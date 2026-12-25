import assert from 'node:assert/strict';
import {spawn,spawnSync} from 'node:child_process';
import {mkdir,readFile,writeFile,rm,realpath} from 'node:fs/promises';
import {once} from 'node:events';
import path from 'node:path';
assert.equal(process.platform,'win32');assert.equal(process.env.GITHUB_ACTIONS,'true');
const native=path.resolve(process.argv[2]),host=path.resolve(process.argv[3]),hostHome=await realpath(process.env.USERPROFILE),hostTemp=await realpath(path.join(process.env.LOCALAPPDATA,'Temp'));
assert(hostTemp.toLowerCase().startsWith(hostHome.toLowerCase()+path.sep));
const fixture=spawnSync(native,['--fixture-root'],{encoding:'utf8',windowsHide:true,timeout:10000,env:{...process.env,TEMP:hostTemp,TMP:hostTemp}});assert.equal(fixture.status,0);
const {root,home}=JSON.parse(fixture.stdout);
for(const d of ['config','data','cache','state','appdata','localappdata','temp'].map(x=>path.join(home,x)))await mkdir(d,{recursive:true});
const systemRoot=process.env.SystemRoot||process.env.SYSTEMROOT||'C:\\Windows';
const env={SystemRoot:systemRoot,WINDIR:systemRoot,HOME:home,USERPROFILE:home,APPDATA:path.join(home,'appdata'),LOCALAPPDATA:path.join(home,'localappdata'),TEMP:path.join(home,'temp'),TMP:path.join(home,'temp'),XDG_CONFIG_HOME:path.join(home,'config'),XDG_DATA_HOME:path.join(home,'data'),XDG_CACHE_HOME:path.join(home,'cache'),XDG_STATE_HOME:path.join(home,'state'),PATH:path.join(systemRoot,'System32'),FREEFALL_HOST_PROBE:'1'};
const originalObserverEnv={SystemRoot:systemRoot,WINDIR:systemRoot,HOME:home,USERPROFILE:home,APPDATA:path.join(home,'appdata'),LOCALAPPDATA:path.join(home,'localappdata'),TEMP:path.join(home,'temp'),TMP:path.join(home,'temp'),XDG_CONFIG_HOME:path.join(home,'config'),XDG_DATA_HOME:path.join(home,'data'),XDG_CACHE_HOME:path.join(home,'cache'),XDG_STATE_HOME:path.join(home,'state'),PATH:[path.join(home,'.opencode','bin'),path.dirname(process.execPath),path.join(systemRoot,'System32')].join(path.delimiter),OPENCODE_CONFIG:path.join(home,'config','opencode','opencode.json'),OPENCODE_DISABLE_MODELS_DEV:'1',OPENCODE_DISABLE_AUTOUPDATE:'1',OPENCODE_DISABLE_EXTERNAL_PLUGINS:'1',HTTP_PROXY:'http://127.0.0.1:9',HTTPS_PROXY:'http://127.0.0.1:9',ALL_PROXY:'http://127.0.0.1:9',NO_PROXY:'127.0.0.1,localhost',GITHUB_ACTIONS:'true',FREEFALL_CI_LOOPBACK_GUARD:'1'};
const powershell=path.join(systemRoot,'System32','WindowsPowerShell','v1.0','powershell.exe'),driver=path.resolve('desktop/windows-service-probe/ghost-proof.ps1'),status=path.join(root,'host-state.json');
const profile=path.join(home,'webview-test');const app=spawn(host,['ghost-ui',profile,status],{cwd:path.dirname(host),env:{...env,WEBVIEW2_USER_DATA_FOLDER:profile},windowsHide:false,stdio:'ignore'});
const wait=ms=>new Promise(r=>setTimeout(r,ms));
async function get(name){try{return await readFile(path.join(root,name),'utf8');}catch{return null;}}
const validStages=new Set(['launched','drawing-loaded','compiled','baseline','pointer-unavailable','pre-consent-visible','pre-consent-absent','ready','finished']);
let observer=null;
async function stop(p){if(p&&p.exitCode===null&&p.signalCode===null){p.kill();await Promise.race([once(p,'exit'),wait(5000)]);}}
async function sample(mode,isolated=false){
 for(const name of ['ghost-ready','ghost-stage','ghost-stop','ghost-result.json'])await rm(path.join(root,name),{force:true});
 let stderr='',spawnError=false;
 observer=spawn(powershell,['-NoProfile','-STA','-File',driver,'-TargetPid',String(app.pid),'-Root',root],{cwd:root,env:isolated?originalObserverEnv:{...process.env,GITHUB_ACTIONS:'true',FREEFALL_CI_LOOPBACK_GUARD:'1'},windowsHide:true,stdio:mode.endsWith('ignore')?'ignore':['ignore','ignore','pipe']});
 if(observer.stderr)observer.stderr.on('data',x=>{stderr=(stderr+x.toString()).slice(-4096)});observer.on('error',()=>spawnError=true);
 let start=Date.now(),ready=false,last='';
 while(Date.now()-start<15000){const raw=await get('ghost-stage'),s=validStages.has(raw)?raw:raw===null?'none':'unknown';if(s!==last){last=s;console.log('Native nested WebView2 observer stage',mode,s,Date.now()-start);}if(await get('ghost-ready')==='ready'){ready=true;break;}if(spawnError||observer.exitCode!==null||observer.signalCode!==null)break;await wait(100);}
 console.log('Native nested WebView2 observer result',JSON.stringify({mode,ready,elapsed:Date.now()-start,stage:last,exit:observer.exitCode,signal:observer.signalCode,spawnError,compileFailure:/cannot add type|compilation errors|compiler error|CS[0-9]{4}/i.test(stderr),accessFailure:/access.*denied|unauthorizedaccess/i.test(stderr)}));
 if(!ready){await stop(observer);observer=null;return false;}
 await writeFile(path.join(root,'ghost-stop'),'stop');await Promise.race([once(observer,'exit'),wait(8000)]);assert.equal(observer.exitCode,0);
 const result=JSON.parse(await get('ghost-result.json'));assert(result.visible===0&&result.painted===0&&result.clickThrough===0&&result.pointerStable&&result.notFocused&&!result.multiple&&!result.preConsent);
 observer=null;console.log('PASS nested protected root and hidden same-PID ghost with actual WebView2 modal',mode);return true;
}
try{
 let ready=false;for(let i=0;i<180;i++){try{const state=JSON.parse(await readFile(status,'utf8'));ready=state.modal&&state.main&&state.hidden;if(ready)break;}catch{}if(app.exitCode!==null||app.signalCode!==null)break;await wait(250);}
 assert(ready,'Actual isolated native WebView2 modal and hidden ghost unavailable');
 const isolatedIgnore=await sample('isolated-ignore',true),isolatedPipe=await sample('isolated-pipe',true),hostPipe=await sample('host-pipe');assert(hostPipe,'Nested protected observer with legitimate host diagnostics environment failed');console.log('Nested observer environment comparison',JSON.stringify({isolatedIgnore,isolatedPipe,hostPipe}));
}finally{await stop(observer);await stop(app);await rm(root,{recursive:true,force:true,maxRetries:10,retryDelay:300});}
