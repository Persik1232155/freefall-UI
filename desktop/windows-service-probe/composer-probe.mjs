import assert from 'node:assert/strict';
import {spawn,spawnSync} from 'node:child_process';
import {once} from 'node:events';
import {mkdir,readFile} from 'node:fs/promises';
import path from 'node:path';
import {terminalUiEvidence} from './terminal-ui-evidence.mjs';
assert.equal(process.platform,'win32');assert.equal(process.env.GITHUB_ACTIONS,'true');assert.equal(process.env.FREEFALL_CI_LOOPBACK_GUARD,'1');
const host=path.resolve(process.argv[2]),editorExe=path.resolve(process.argv[3]),root=path.resolve(process.argv[4]);await mkdir(root,{recursive:true});
const env={...process.env,GITHUB_ACTIONS:'true',FREEFALL_CI_LOOPBACK_GUARD:'1',FREEFALL_HOST_PROBE:'1',FREEFALL_FIXTURE_ROOT:root};
const status=path.join(root,'status.json'),editorFile=path.join(root,'editor-value.txt'),profile=path.join(root,'webview');
const sys=process.env.SystemRoot||'C:\\Windows',ps=path.join(sys,'System32','WindowsPowerShell','v1.0','powershell.exe'),driver=path.resolve('desktop/windows-service-probe/uia-driver.ps1');
const app=spawn(host,['composer-ui',profile,status,path.resolve('desktop/ui'),path.resolve('desktop/windows-service-probe/composer-probe-init.js')],{cwd:root,env,windowsHide:false,stdio:'ignore'});let editor=null;
const state=async()=>JSON.parse(await readFile(status,'utf8'));
const wait=ms=>new Promise(r=>setTimeout(r,ms));
async function eventually(fn,label,ms=20000){const t=Date.now()+ms;while(Date.now()<t){try{let v=await fn();if(v)return v;}catch{}await wait(150)}throw Error(label+' timed out');}
function uia(op,name='',type='',match='exact',value='',automationId=''){
 const args=['-NoProfile','-STA','-File',driver,'-TargetPid',String(app.pid),'-Operation',op];if(name)args.push('-Name',name);if(type)args.push('-Type',type);if(match!=='exact')args.push('-Match',match);if(value)args.push('-Value',value);if(automationId)args.push('-AutomationId',automationId);
 const r=spawnSync(ps,args,{env,encoding:'utf8',timeout:15000,windowsHide:true});if(r.status!==0)throw Error('Native '+op+' '+name+': '+String(r.stderr||r.error).slice(-600));
 return JSON.parse(r.stdout.trim().split(/\r?\n/).at(-1));
}
const snapshot=()=>uia('snapshot'),controls=()=>snapshot().controls;
const found=(name,type='Button',match='exact',id='')=>controls().filter(x=>x.Enabled&&x.Type===type&&(!id||x.Id===id)&&(match==='contains'?x.Name.toLowerCase().includes(name.toLowerCase()):x.Name===name));
async function click(name,type='Button',match='exact',id=''){await eventually(()=>found(name,type,match,id).length===1,'native unique '+name);const r=uia('click',name,type,match,'',id);assert(r.ok);return r;}
async function type(name,value,id){await eventually(()=>found(name,'Edit','exact',id).length===1,'native unique edit '+name);const r=uia('type-checked',name,'Edit','exact',value,id);assert(r.ok&&r.method==='FocusedSendWaitFreshValue');}
function projection(snap,dom){
 const [x,y,w,h]=snap.bounds,[vw,vh]=dom.viewport,scaleX=w/vw,scaleY=h/vh;
 function mapped(box){if(!box)return null;return [x+box[0]*scaleX,y+box[1]*scaleY,box[2]*scaleX,box[3]*scaleY].map(Math.round)}
 function overlap(a,b){if(!a||!b)return false;const ax=a[0]+a[2]/2,ay=a[1]+a[3]/2;return ax>=b[0]-8&&ax<=b[0]+b[2]+8&&ay>=b[1]-8&&ay<=b[1]+b[3]+8}
 const idle=name=>typeof name==='string'&&name.length<=32&&name.startsWith('Engine available')&&name.endsWith('idle');
 const footer=mapped(dom.footerRect),badge=mapped(dom.badgeRect),items=snap.controls.filter(v=>['Stopped','Error','Stopping','Running'].includes(v.Name)||idle(v.Name)||v.Id==='footer-status'||v.Id==='stop-task').map(v=>({name:v.Name,id:v.Id,type:v.Type,bounds:v.Bounds,enabled:v.Enabled,footerHit:overlap(v.Bounds,footer),badgeHit:overlap(v.Bounds,badge)}));
 const legacy=snap.controls.some(v=>v.Id==='footer-status'&&v.Name==='Stopped')&&snap.controls.some(v=>v.Id!=='footer-status'&&v.Name==='Stopped');
 const actualFooter=items.some(v=>(v.name===dom.footer||dom.footer==='Engine available · idle'&&idle(v.name))&&v.footerHit);
 const actualBadge=items.some(v=>v.name===dom.badge&&v.badgeHit);
 const nativeEvidence=terminalUiEvidence(snap,dom.mockTerminal.status);return {mockOnly:true,nativeEvidence,rootBounds:snap.bounds,viewport:dom.viewport,footer:dom.footer,footerRect:footer,badge:dom.badge,badgeRect:badge,items,legacyStoppedPredicate:legacy,actualFooter,actualBadge,terminal:dom.mockTerminal};
}
try{
 await eventually(async()=>{let x=await state();return x.ready;},'exact real UI loaded',30000);
 await click('Select model','Button','exact','model-picker-toggle');await click('fixture-gateway/claude-fable-5-1@default','Button','contains');await click('Connect OpenCode','Button','exact','dialog-confirm');
 await eventually(async()=>{let x=await state();return x.configured&&!x.dialog;},'actual configured synthetic mock connection',30000);
 editor=spawn(editorExe,[editorFile],{cwd:root,env,windowsHide:false,stdio:'ignore'});await eventually(async()=>await readFile(editorFile,'utf8')==='','actual unique native editor');
 await click('Task settings');await click('Background');await type('Application name','FreefallCoreFixtureEditor.exe','private-target');
 const selected=uia('select-checked','Task timeout','ComboBox','exact','300 seconds','timeout');assert(selected.ok&&selected.selectedValue==='300 seconds');
 for(const [index,outcome] of ['stopped','error'].entries()){
  if(index)await click('New task','Button');
  await type('Your task','Synthetic UI projection only, no engine or model.','prompt');
  await click('Start','Button','exact','start-task');await click('Start task','Button','exact','dialog-confirm');
  await eventually(async()=>{const x=await state();return x.mockRunning&&x.starts===index+1&&x.badge==='Running';},'mock native Running projection');
  await click('Stop','Button','exact','stop-task');
  const dom=await eventually(async()=>{const x=await state();return !x.mockRunning&&x.mockTerminal?.status===outcome&&x.badge===(outcome==='stopped'?'Stopped':'Error')?x:false;},'exact UI terminal projection');
  await wait(400);const result=projection(snapshot(),dom);console.log('Actual native WebView2 terminal projection '+JSON.stringify(result));assert(dom.mockOnly&&result.actualBadge&&result.actualFooter&&result.nativeEvidence.ok,'Exact independently rendered DOM status and footer not accessible by native geometry');assert.equal(await readFile(editorFile,'utf8'),'');
  if(outcome==='stopped')assert.equal(dom.footer,'Stopped');else assert.equal(dom.footer,'Engine available · idle');
 }
 console.log('PASS actual WebView2 terminal projection with synthetic native events only, no original engine, model or action; native status geometry observed independently');
}finally{for(const p of [editor,app])if(p&&p.exitCode===null){p.kill();await Promise.race([once(p,'exit'),wait(5000)]);}}
