import assert from 'node:assert/strict';
import {spawn,spawnSync} from 'node:child_process';
import {mkdir,readFile,writeFile,rm} from 'node:fs/promises';
import {once} from 'node:events';
import path from 'node:path';
assert.equal(process.platform,'win32');assert.equal(process.env.GITHUB_ACTIONS,'true');
const root=path.resolve(process.env.RUNNER_TEMP,'freefall-ghost-observer-proof-'+process.pid),editorBinary=path.resolve(process.argv[2]),editorFile=path.join(root,'editor-value.txt');
await mkdir(root,{recursive:false});
const powershell=path.join(process.env.SystemRoot,'System32','WindowsPowerShell','v1.0','powershell.exe'),driver=path.resolve('desktop/windows-service-probe/ghost-proof.ps1');
const env={...process.env,GITHUB_ACTIONS:'true',FREEFALL_CI_LOOPBACK_GUARD:'1',FREEFALL_FIXTURE_ROOT:root};
const allowed=new Set(['launched','drawing-loaded','compiled','baseline','pointer-unavailable','pre-consent-visible','pre-consent-absent','ready','finished']);
const wait=ms=>new Promise(r=>setTimeout(r,ms));
async function stage(dir){try{const s=await readFile(path.join(dir,'ghost-stage'),'utf8');return allowed.has(s)?s:'unknown';}catch{return 'none';}}
async function file(dir,name){try{return await readFile(path.join(dir,name),'utf8');}catch{return null;}}
async function stop(p){if(p&&p.exitCode===null){p.kill();await Promise.race([once(p,'exit'),wait(5000)]);}}
function startObserver(pid,dir){let stderr='',error=false;const p=spawn(powershell,['-NoProfile','-STA','-File',driver,'-TargetPid',String(pid),'-Root',dir],{cwd:root,env,windowsHide:true,stdio:['ignore','ignore','pipe']});p.stderr.on('data',x=>{stderr=(stderr+x.toString()).slice(-4096)});p.on('error',()=>error=true);return {p,meta:()=>({exit:p.exitCode,error,compileFailure:/cannot add type|compilation errors|compiler error|CS[0-9]{4}/i.test(stderr),accessFailure:/access.*denied|unauthorizedaccess/i.test(stderr),fileFailure:/path.*not found|directory.*not found/i.test(stderr),earlyVisible:/Native ghost visible before core consent/i.test(stderr)})};}
async function readyOrExit(pid,dir){let started=Date.now(),last='none';const observer=startObserver(pid,dir);try{const deadline=Date.now()+60000;while(Date.now()<deadline){const s=await stage(dir);if(s!==last){last=s;console.log('Native observer fixture stage',s,'elapsedMs',Date.now()-started);}if(await file(dir,'ghost-ready')==='ready')return {observer,ready:true,elapsed:Date.now()-started,stage:s};if(observer.p.exitCode!==null||observer.meta().error)return {observer,ready:false,elapsed:Date.now()-started,stage:s};await wait(100);}return {observer,ready:false,elapsed:Date.now()-started,stage:last};}catch(e){await stop(observer.p);throw e;}}
let editor=null,decoy=null,observer=null;
try{
 editor=spawn(editorBinary,[editorFile],{cwd:root,env,windowsHide:false,stdio:'ignore'});
 const source=await readFile('desktop/windows-service-probe/gui-start.mjs','utf8'),literal=source.match(/const verify=("(?:\\.|[^"\\])*");/);assert(literal);const verify=JSON.parse(literal[1]);
 let exact=false;for(let i=0;i<20;i++){const q=spawnSync(powershell,['-NoProfile','-NonInteractive','-Command',verify],{encoding:'utf8',timeout:15000,windowsHide:true,env:{...env,FREEFALL_EDITOR_PID:String(editor.pid),FREEFALL_EDITOR_PATH:editorBinary}});if(q.status===0&&q.stdout.trim()==='unique-visible-owned-editor'&&await file(root,'editor-value.txt')===''){exact=true;break;}await wait(250);}
 assert(exact,'Synthetic editor identity unavailable');
 const a=path.join(root,'absent');await mkdir(a);
 const normal=await readyOrExit(editor.pid,a);observer=normal.observer.p;console.log('Native absent observer result',JSON.stringify({ready:normal.ready,elapsed:normal.elapsed,stage:normal.stage,...normal.observer.meta()}));assert(normal.ready,'Native absent observer failed readiness');
 await writeFile(path.join(a,'ghost-stop'),'stop');await Promise.race([once(observer,'exit'),wait(8000)]);assert.equal(observer.exitCode,0,'Native absent observer failed stop');
 const result=JSON.parse(await readFile(path.join(a,'ghost-result.json'),'utf8'));assert(result.visible===0&&result.painted===0&&result.clickThrough===0&&result.pointerStable&&result.notFocused&&!result.multiple&&!result.preConsent);console.log('PASS actual observer readiness with zero pre-consent visible windows, zero painted, clean stop');
 observer=null;
 const decoyCommand="$ErrorActionPreference='Stop'; Add-Type -AssemblyName System.Windows.Forms; $f=New-Object Windows.Forms.Form; $f.Text='Freefall virtual cursor'; $f.Width=80; $f.Height=80; [Windows.Forms.Application]::Run($f)";
 decoy=spawn(powershell,['-NoProfile','-STA','-Command',decoyCommand],{cwd:root,env,windowsHide:false,stdio:'ignore'});
 let visible=false;for(let i=0;i<25;i++){const q=spawnSync(powershell,['-NoProfile','-NonInteractive','-Command',"$p=Get-Process -Id ([int]$env:FREEFALL_DECOY_PID);$p.Refresh();if($p.MainWindowHandle -ne 0 -and $p.MainWindowTitle -ceq 'Freefall virtual cursor'){Write-Output 'visible'}"],{encoding:'utf8',timeout:10000,windowsHide:true,env:{...env,FREEFALL_DECOY_PID:String(decoy.pid)}});if(q.status===0&&q.stdout.trim()==='visible'){visible=true;break;}await wait(250);}
 assert(visible,'Owned synthetic pre-consent decoy unavailable');
 const b=path.join(root,'present');await mkdir(b);const negative=await readyOrExit(decoy.pid,b);observer=negative.observer.p;
 console.log('Native pre-consent decoy result',JSON.stringify({ready:negative.ready,elapsed:negative.elapsed,stage:negative.stage,...negative.observer.meta()}));
 assert(!negative.ready&&negative.stage==='pre-consent-visible'&&negative.observer.meta().earlyVisible&&observer.exitCode!==null&&observer.exitCode!==0);assert.equal(await file(b,'ghost-ready'),null);console.log('PASS pre-consent visible same-PID decoy rejected without sampling');
}finally{await stop(observer);await stop(decoy);await stop(editor);await rm(root,{recursive:true,force:true});}
