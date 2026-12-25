import assert from 'node:assert/strict';
import {spawn,spawnSync} from 'node:child_process';
import {mkdir,readFile,rm,realpath} from 'node:fs/promises';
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
const powershell=path.join(systemRoot,'System32','WindowsPowerShell','v1.0','powershell.exe'),driver=path.resolve('desktop/windows-service-probe/uia-driver.ps1'),status=path.join(root,'consent-events.json');
const profile=path.join(home,'webview-test');const app=spawn(host,['consent-ui',profile,status],{cwd:path.dirname(host),env:{...env,WEBVIEW2_USER_DATA_FOLDER:profile},windowsHide:false,stdio:'ignore'});
const wait=ms=>new Promise(r=>setTimeout(r,ms));
const uia=(operation,...args)=>{if(app.exitCode!==null||app.signalCode!==null)throw Error('Synthetic native host exited');const q=spawnSync(powershell,['-NoProfile','-STA','-File',driver,'-TargetPid',String(app.pid),'-Operation',operation,...args],{encoding:'utf8',timeout:15000,windowsHide:true,env:{...process.env,GITHUB_ACTIONS:'true',FREEFALL_CI_LOOPBACK_GUARD:'1'}});if(q.status!==0)return null;return JSON.parse(q.stdout.trim().split(/\r?\n/).at(-1));};
const poll=async(fn,ms)=>{const end=Date.now()+ms;while(Date.now()<end){const v=await fn();if(v)return v;await wait(250);}throw Error('Synthetic sequential consent state timed out');};
const events=async()=>{try{return JSON.parse(await readFile(status,'utf8'));}catch{return [];}};
const dialog=async(title,body)=>poll(()=>{const s=uia('snapshot');return s&&s.controls.some(x=>x.Id==='dialog-title'&&x.Name===title&&x.Type==='Text')&&s.controls.some(x=>x.Name===body&&x.Type==='Text')&&s.controls.filter(x=>x.Id==='dialog-confirm'&&x.Name==='Allow this recipient'&&x.Type==='Button'&&x.Enabled).length===1;},90000);
try{
 await dialog('OpenCode service remote consent','Synthetic exact remote disclosure');assert.deepEqual(await events(),[]);
 const remote=uia('click','-Name','Allow this recipient','-Type','Button','-AutomationId','dialog-confirm');assert(remote?.ok&&remote.id==='dialog-confirm');console.log('PASS real native first consent Invoke');
 await dialog('Screen sharing consent','Synthetic exact original disclosure');assert.deepEqual(await poll(async()=>{const x=await events();return x.length===1?x:null;},15000),[{kind:'remote',accepted:true}]);
 const core=uia('click','-Name','Allow this recipient','-Type','Button','-AutomationId','dialog-confirm');assert(core?.ok&&core.id==='dialog-confirm');console.log('PASS real native second consent Invoke exactly once');
 await poll(()=>{const s=uia('snapshot');return s&&!s.controls.some(x=>x.Id==='dialog-title'||x.Id==='dialog-confirm');},15000);
 assert.deepEqual(await poll(async()=>{const x=await events();return x.length===2?x:null;},15000),[{kind:'remote',accepted:true},{kind:'core',accepted:true}]);
 console.log('PASS actual isolated WebView2 same dialog sequential close events and independent accepted markers; fresh post-click modal closed');
}finally{if(app.exitCode===null&&app.signalCode===null){app.kill();await Promise.race([once(app,'exit'),wait(5000)]);}await rm(root,{recursive:true,force:true,maxRetries:10,retryDelay:300});}
