import assert from 'node:assert/strict';
import {spawn,spawnSync} from 'node:child_process';
import {once} from 'node:events';
import {mkdir,readFile,rm,realpath} from 'node:fs/promises';
import path from 'node:path';
assert.equal(process.platform,'win32');assert.equal(process.env.GITHUB_ACTIONS,'true');assert.equal(process.env.FREEFALL_CI_LOOPBACK_GUARD,'1');
const host=path.resolve(process.argv[2]),editorExe=path.resolve(process.argv[3]),root=path.resolve(process.argv[4]);await mkdir(root,{recursive:true});
const status=path.join(root,'status.json'),editorFile=path.join(root,'editor-value.txt'),profile=path.join(root,'webview');
const sys=process.env.SystemRoot||'C:\\Windows',ps=path.join(sys,'System32','WindowsPowerShell','v1.0','powershell.exe'),driver=path.resolve('desktop/windows-service-probe/uia-driver.ps1');
const env={...process.env,GITHUB_ACTIONS:'true',FREEFALL_CI_LOOPBACK_GUARD:'1',FREEFALL_HOST_PROBE:'1',FREEFALL_FIXTURE_ROOT:root};
const wait=ms=>new Promise(r=>setTimeout(r,ms));
async function eventually(fn,label,ms=20000){const t=Date.now()+ms;while(Date.now()<t){try{let v=await fn();if(v)return v;}catch{}await wait(150)}throw Error(label+' timed out');}
const state=async()=>JSON.parse(await readFile(status,'utf8'));
const expected='Type exactly FREEFALL TEST OK into the open editor field. Finish when the text is present.';
const app=spawn(host,['composer-ui',profile,status,path.resolve('desktop/ui'),path.resolve('desktop/windows-service-probe/composer-probe-init.js')],{cwd:root,env,windowsHide:false,stdio:'ignore'});let editor=null;
function uia(operation,name='',type='',match='exact',value='',automationId=''){
 const args=['-NoProfile','-STA','-File',driver,'-TargetPid',String(app.pid),'-Operation',operation];
 if(name)args.push('-Name',name);if(type)args.push('-Type',type);if(match!=='exact')args.push('-Match',match);if(value)args.push('-Value',value);if(automationId)args.push('-AutomationId',automationId);
 const r=spawnSync(ps,args,{env,encoding:'utf8',timeout:15000,windowsHide:true});
 if(r.status!==0)throw Error('Native '+operation+' '+name+': '+String(r.stderr||r.error).slice(-600));
 return JSON.parse(r.stdout.trim().split(/\r?\n/).at(-1));
}
const controls=()=>uia('snapshot').controls;
const found=(name,type='Button',match='exact',id='')=>controls().filter(x=>x.Enabled&&x.Type===type&&(!id||x.Id===id)&&(match==='contains'?x.Name.toLowerCase().includes(name.toLowerCase()):x.Name===name));
async function click(name,type='Button',match='exact',id=''){await eventually(()=>found(name,type,match,id).length===1,'native unique '+name);const r=uia('click',name,type,match,'',id);assert(r.ok);return r;}
async function type(name,value,id,operation='type'){await eventually(()=>found(name,'Edit','exact',id).length===1,'native unique edit '+name);return uia(operation,name,'Edit','exact',value,id);}
async function startEditor(){if(editor&&editor.exitCode===null){editor.kill();await once(editor,'exit');}await rm(editorFile,{force:true});editor=spawn(editorExe,[editorFile],{cwd:root,env,windowsHide:false,stdio:'ignore'});await eventually(async()=>await readFile(editorFile,'utf8')==='','actual unique native editor');}
const results=[];
try{
 await eventually(async()=>{let x=await state();return x.ready;},'exact real UI loaded',30000);
 await click('Select model','Button','exact','model-picker-toggle');await click('fixture-gateway/claude-fable-5-1@default','Button','contains');await click('Connect OpenCode','Button','exact','dialog-confirm');
 await eventually(async()=>{let x=await state();return x.configured&&!x.dialog;},'actual configured synthetic mock connection',30000);
 for(const operation of ['type','type-checked','type','type-checked']){
   if(results.length){if((await state()).dialog)await click('Cancel');await click('New task','Button');}
   await startEditor();let stage='task-settings';
   try{
   await click('Task settings');await click('Background');
   stage='initial-prompt';await type('Your task','Synthetic unsupported PID test, no sharing allowed','prompt',operation);
   stage='initial-pid';await type('Application name','pid:12345','private-target',operation);
   await eventually(async()=>{const x=await state();return x.promptInitial&&x.targetPid;},'actual initial prompt and PID marker');
   stage='pid-rejection';await click('Start','Button','exact','start-task');await eventually(async()=>{let x=await state();return x.pidRejected&&x.promptInitial&&!x.dialog&&x.starts===0;},'actual original PID rejection with retained draft');
   stage='valid-exe';await type('Application name','FreefallCoreFixtureEditor.exe','private-target',operation);
   stage='timeout';await eventually(()=>found('Task timeout','ComboBox','exact','timeout').length===1,'exact timeout');
   const select=uia('select','Task timeout','ComboBox','exact','300 seconds','timeout');assert.equal(select.selectedValue,'300 seconds');
   await eventually(()=>uia('selected','Task timeout','ComboBox','exact','300 seconds','timeout').selectedValue==='300 seconds','actual collapsed 300');
   let before=await state();assert(before.targetExact&&before.timeout300&&before.promptInitial&&before.starts===0);
   stage='long-prompt';let native=false,reason=null;
   try{native=Boolean((await type('Your task',expected,'prompt',operation)).ok);}catch(e){reason=String(e).includes('Input value did not match synthetic typed text')?'old-readback-mismatch':String(e).includes('Fresh exact native edit readback mismatch')?'fresh-readback-mismatch':'focus-or-native-failure';}
   await wait(1000);let after=await state();
   const editorUnchanged=await readFile(editorFile,'utf8')==='';
   const nativeEvidence=uia('focus-evidence','Your task','Edit','exact',expected,'prompt');
   const result={operation,native,reason,nativeEvidence,domExact:after.promptExact,domLength:after.promptLength,expectedLength:expected.length,focus:after.focus,actualInputEvents:after.promptEvents-before.promptEvents,lastTrusted:after.lastTrusted,editorUnchanged,starts:after.starts};
   console.log('Actual native composer A/B '+JSON.stringify(result));results.push(result);
   assert.equal(after.starts,0,'Fixture unexpectedly invoked actual start');
   if(operation==='type-checked'){assert(native&&nativeEvidence.foreground&&nativeEvidence.focused&&nativeEvidence.valueSupported&&nativeEvidence.valueMatches&&after.promptExact&&after.focus==='prompt'&&after.lastTrusted&&editorUnchanged&&result.actualInputEvents>0,'Checked native type did not independently verify actual composer');await click('Start','Button','exact','start-task');await eventually(async()=>{const x=await state();return x.dialog&&x.promptExact&&x.starts===0;},'valid actual draft reaches confirmation without starting');await click('Cancel');}
   }catch(e){if(operation==='type-checked')throw e;const x=await state();assert.equal(x.starts,0);const result={operation,stage,reason:'original-earlier-failure',domExact:x.promptExact,domLength:x.promptLength,focus:x.focus,editorUnchanged:await readFile(editorFile,'utf8')===''};console.log('Actual original native sequence earlier failure '+JSON.stringify(result));results.push(result);}
 }
 console.log('PASS native exact shared WebView2 checked focus/readback, original contrast '+JSON.stringify(results));
}finally{for(const p of [editor,app])if(p&&p.exitCode===null){p.kill();await Promise.race([once(p,'exit'),wait(5000)]);}}
