import assert from 'node:assert/strict';
import {spawn,spawnSync} from 'node:child_process';
import {mkdir,readFile,rm} from 'node:fs/promises';
import {once} from 'node:events';
import path from 'node:path';
assert.equal(process.platform,'win32');assert.equal(process.env.GITHUB_ACTIONS,'true');
const root=path.resolve(process.env.RUNNER_TEMP,'freefall-editor-proof-'+process.pid),editorBinary=path.resolve(process.argv[2]),editorFile=path.join(root,'editor-value.txt');
assert.equal(path.basename(editorBinary),'FreefallCoreFixtureEditor.exe');await mkdir(root,{recursive:false});
const powershell=path.join(process.env.SystemRoot,'System32','WindowsPowerShell','v1.0','powershell.exe');
const source=await readFile('desktop/windows-service-probe/gui-start.mjs','utf8'),literal=source.match(/const verify=("(?:\\.|[^"\\])*");/);
assert(literal);const verify=JSON.parse(literal[1]);
const editor=spawn(editorBinary,[editorFile],{cwd:root,env:{...process.env,GITHUB_ACTIONS:'true',FREEFALL_CI_LOOPBACK_GUARD:'1',FREEFALL_FIXTURE_ROOT:root},windowsHide:false,stdio:'ignore'});
const env={...process.env,FREEFALL_EDITOR_PID:String(editor.pid),FREEFALL_EDITOR_PATH:editorBinary};
const invoke=cmd=>spawnSync(powershell,['-NoProfile','-NonInteractive','-Command',cmd],{encoding:'utf8',timeout:15000,windowsHide:true,env});
const wait=ms=>new Promise(r=>setTimeout(r,ms));
try{
 let ready=false;for(let i=0;i<30;i++){const q=invoke(verify);if(q.status===0&&q.stdout.trim()==='unique-visible-owned-editor'){try{ready=(await readFile(editorFile,'utf8'))==='';}catch{}if(ready)break;}if(editor.exitCode!==null)break;await wait(250);}
 assert(ready,'Exact visible owned editor identity or initial marker failed');
 const action="$ErrorActionPreference='Stop'; Add-Type -AssemblyName UIAutomationClient; Add-Type -AssemblyName UIAutomationTypes; $p=Get-Process -Id ([int]$env:FREEFALL_EDITOR_PID); $root=[System.Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle); if($root.Current.ProcessId -ne $p.Id -or $root.Current.IsOffscreen){throw 'Wrong editor root'}; $all=$root.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition); $edits=@($all|Where-Object {$_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Edit -and !$_.Current.IsOffscreen -and $_.Current.IsEnabled}); if($edits.Count -ne 1){throw 'Expected exactly one visible editor'}; $v=$null; if(!$edits[0].TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$v)){throw 'Native value pattern unavailable'}; ([System.Windows.Automation.ValuePattern]$v).SetValue('FREEFALL TEST OK')";
 const q=invoke(action);assert.equal(q.status,0,'Native editor ValuePattern action failed');
 let typed=false;for(let i=0;i<20;i++){if((await readFile(editorFile,'utf8'))==='FREEFALL TEST OK'){typed=true;break;}await wait(100);}
 assert(typed,'Independent editor marker mismatch');console.log('PASS exact final native synthetic editor identity and independent marker');
}finally{if(editor.exitCode===null){editor.kill();await Promise.race([once(editor,'exit'),wait(5000)]);}await rm(root,{recursive:true,force:true});}
