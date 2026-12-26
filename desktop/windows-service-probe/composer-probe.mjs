import assert from 'node:assert/strict';
import {spawn,spawnSync} from 'node:child_process';
import {once} from 'node:events';
import {mkdir,readFile} from 'node:fs/promises';
import path from 'node:path';
assert.equal(process.platform,'win32');assert.equal(process.env.GITHUB_ACTIONS,'true');assert.equal(process.env.FREEFALL_CI_LOOPBACK_GUARD,'1');
const host=path.resolve(process.argv[2]),editorExe=path.resolve(process.argv[3]),root=path.resolve(process.argv[4]);await mkdir(root,{recursive:true});
const sys=process.env.SystemRoot||'C:\\Windows',ps=path.join(sys,'System32','WindowsPowerShell','v1.0','powershell.exe'),driver=path.resolve('desktop/windows-service-probe/uia-driver.ps1');
const wait=ms=>new Promise(r=>setTimeout(r,ms));
async function eventually(fn,label,ms=20000){const t=Date.now()+ms;while(Date.now()<t){try{let v=await fn();if(v)return v;}catch{}await wait(150)}throw Error(label+' timed out');}
const expected='Type exactly FREEFALL TEST OK into the open editor field. Finish when the text is present.';
async function round(operation,index){
 const dir=path.join(root,'round-'+index),profile=path.join(dir,'webview'),status=path.join(dir,'status.json'),editorFile=path.join(dir,'editor-value.txt');await mkdir(dir);
 const env={...process.env,GITHUB_ACTIONS:'true',FREEFALL_CI_LOOPBACK_GUARD:'1',FREEFALL_HOST_PROBE:'1',FREEFALL_FIXTURE_ROOT:dir};
 const app=spawn(host,['composer-ui',profile,status,path.resolve('desktop/ui'),path.resolve('desktop/windows-service-probe/composer-probe-init.js')],{cwd:dir,env,windowsHide:false,stdio:'ignore'});let editor=null;
 const state=async()=>JSON.parse(await readFile(status,'utf8'));
 function uia(op,name='',type='',match='exact',value='',automationId=''){
  const args=['-NoProfile','-STA','-File',driver,'-TargetPid',String(app.pid),'-Operation',op];
  if(name)args.push('-Name',name);if(type)args.push('-Type',type);if(match!=='exact')args.push('-Match',match);if(value)args.push('-Value',value);if(automationId)args.push('-AutomationId',automationId);
  const r=spawnSync(ps,args,{env,encoding:'utf8',timeout:15000,windowsHide:true});
  if(r.status!==0)throw Error('Native '+op+' '+name+': '+String(r.stderr||r.error).slice(-2000));
  return JSON.parse(r.stdout.trim().split(/\r?\n/).at(-1));
 }
 const controls=()=>uia('snapshot').controls;
 const found=(name,type='Button',match='exact',id='')=>controls().filter(x=>x.Enabled&&x.Type===type&&(!id||x.Id===id)&&(match==='contains'?x.Name.toLowerCase().includes(name.toLowerCase()):x.Name===name));
 async function click(name,type='Button',match='exact',id=''){await eventually(()=>found(name,type,match,id).length===1,'native unique '+name);const r=uia('click',name,type,match,'',id);assert(r.ok);return r;}
 async function type(name,value,id){await eventually(()=>found(name,'Edit','exact',id).length===1,'native unique edit '+name);const r=uia('type-checked',name,'Edit','exact',value,id);assert(r.ok&&r.method==='FocusedSendWaitFreshValue');}
 const timeout=op=>uia(op,'Task timeout','ComboBox','exact','300 seconds','timeout');
 try{
  await eventually(async()=>{let x=await state();return x.ready;},'exact real UI loaded',30000);
  await click('Select model','Button','exact','model-picker-toggle');await click('fixture-gateway/claude-fable-5-1@default','Button','contains');await click('Connect OpenCode','Button','exact','dialog-confirm');
  await eventually(async()=>{let x=await state();return x.configured&&!x.dialog;},'actual configured synthetic mock connection',30000);
  editor=spawn(editorExe,[editorFile],{cwd:dir,env,windowsHide:false,stdio:'ignore'});await eventually(async()=>await readFile(editorFile,'utf8')==='','actual unique native editor');
  await click('Task settings');await click('Background');
  await type('Your task','Synthetic unsupported PID test, no sharing allowed','prompt');await type('Application name','pid:12345','private-target');
  await eventually(async()=>{const x=await state();return x.promptInitial&&x.targetPid;},'actual initial prompt and PID marker');
  await click('Start','Button','exact','start-task');await eventually(async()=>{let x=await state();return x.pidRejected&&x.promptInitial&&!x.dialog&&x.starts===0;},'actual original PID rejection with retained draft');
  await type('Application name','FreefallCoreFixtureEditor.exe','private-target');await eventually(()=>found('Task timeout','ComboBox','exact','timeout').length===1,'exact timeout');
  const before=await state();assert.equal(before.timeoutCurrent,'60');assert(before.targetExact&&before.promptInitial&&before.starts===0);
  const beforeNative=timeout('timeout-evidence');console.log('Native timeout before '+operation+' '+JSON.stringify(beforeNative));
  let native=false,method=null,reason=null;
  try{const r=timeout(operation);native=r.ok===true&&r.selectedValue==='300 seconds';method=r.method??'original';}
  catch(e){reason=String(e).includes('Native collapsed timeout selected value could not be verified')?'old-readback-mismatch':String(e).includes('Fresh native collapsed timeout evidence mismatch')?'fresh-readback-mismatch':'native-selector-failure';if(operation==='select-checked')console.log('Checked native selector failure category '+String(e).slice(-1800));}
  await wait(800);
  const after=await state(),afterNative=timeout('timeout-evidence'),editorUnchanged=await readFile(editorFile,'utf8')==='';
  const result={operation,native,method,reason,domBefore:before.timeoutCurrent,domAfter:after.timeoutCurrent,changes:after.timeoutChanges-before.timeoutChanges,trusted:after.timeoutTrusted,editorUnchanged,starts:after.starts,beforeNative,afterNative};
  console.log('Actual native timeout A/B '+JSON.stringify(result));assert.equal(after.starts,0);
  if(operation==='select-checked'){
    assert(native&&after.timeout300&&after.timeoutChanges>before.timeoutChanges&&editorUnchanged,'Exact checked native timeout did not change actual DOM');
    const fresh=timeout('selected-fresh');assert(fresh.ok&&fresh.selectedValue==='300 seconds'&&fresh.timeoutDetails.expanded==='Collapsed');
    await type('Your task',expected,'prompt');await eventually(async()=>{const x=await state();return x.promptExact&&x.timeout300&&x.starts===0;},'actual task text and selected timeout');
    await click('Start','Button','exact','start-task');await eventually(async()=>{let x=await state();return x.dialog&&x.promptExact&&x.timeout300&&x.starts===0;},'valid actual draft reaches confirmation without starting');
    assert(controls().map(x=>x.Name).join(' ').replace(/\s+/g,' ').includes('Task timeout: 300 seconds'),'Native actual Start confirmation timeout mismatch');await click('Cancel');
  }
  return result;
 }finally{for(const p of [editor,app])if(p&&p.exitCode===null){p.kill();await Promise.race([once(p,'exit'),wait(5000)]);}}
}
const results=[];
for(const [i,mode] of ['select','select-checked','select','select-checked'].entries()){try{results.push(await round(mode,i));}catch(e){if(mode==='select-checked')throw e;console.log('Original native selector round incomplete before selection, index '+i);results.push({operation:mode,native:false,reason:'earlier-native-failure'});}}
assert.equal(results.filter(x=>x.operation==='select-checked'&&x.native&&x.domAfter==='300').length,2);
console.log('PASS actual fresh-profile WebView2 checked native exact timeout, separate original contrast '+JSON.stringify(results));
