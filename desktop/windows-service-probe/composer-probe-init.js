(()=>{
 const profile={reference:'fixture-gateway/claude-fable-5-1@default',originalProvider:'fixture-gateway',originalModel:'claude-fable-5-1@default',modelName:'Synthetic Fable',id:'openai-compatible',model:'fixture-vision-wire',name:'Synthetic custom gateway',baseUrl:'http://127.0.0.1:8123/v1',available:true,vision:true,serviceAvailable:true,auth:'api-key',sources:[]};
 const catalog=[{id:'openai-compatible',name:'Local AI',description:'Synthetic provider',defaultModel:'fixture-vision-wire',defaultBaseUrl:'http://127.0.0.1:8123/v1',auth:'optional',available:true}];
 let ready=false,starts=0,events=0,promptEvents=0,lastTrusted=false,focusChanges=0,timeoutChanges=0,timeoutTrusted=false;
 let running=false,runId=0,lastTerminal=null,stops=0;const listeners={};const emit=(name,payload)=>{for(const cb of listeners[name]||[])cb({payload})};
 window.__TAURI__={core:{invoke:async(name,args={})=>{
   switch(name){
    case 'provider_catalog':return catalog;
    case 'provider_settings':return {provider:'',model:'',baseUrl:null,openCodeSync:false};
    case 'engine_status':return {available:true,running,runId:running?runId:null,lastTerminalRunId:lastTerminal?.id??null,lastTerminalStatus:lastTerminal?.status??null,version:'0.3.1',platform:'windows',displayAvailable:true,brainConnection:running?'reachable':'idle',message:'Synthetic UI projection only'};
    case 'configure_shortcut':return {registered:false,message:'Synthetic'};
    case 'opencode_service_status':return {available:true,ready,version:'2.3.0',portableAvailable:true};
    case 'preview_opencode_import':return {found:true,profiles:[profile],warnings:[],files:[]};
    case 'prepare_opencode_service':if(!args.approved)throw Error('Missing fixture consent');ready=true;return {version:'2.3.0',portableRequired:true,profiles:[profile]};
    case 'select_opencode_service_profile':if(args.profile.reference!==profile.reference||args.portableApproved!==true)throw Error('Invalid synthetic selection');return {reference:profile.reference,providerId:profile.originalProvider,modelId:profile.model,package:'@opencode/ai/providers/openai-compatible',recipient:'http://127.0.0.1:8123/v1',selectionId:'synthetic-owned-selection',version:'2.6.7',managedPortable:true};
    case 'start_task':{starts++;running=true;runId++;lastTerminal=null;const id=runId;emit('freefall:state',{runId:id,status:'starting',message:'Synthetic UI starting'});setTimeout(()=>emit('freefall:state',{runId:id,status:'running',message:'Synthetic UI running'}),150);return {runId:id};}
    case 'stop_task':{if(!running||args.runId!==runId)throw Error('Synthetic stale stop');const id=runId;stops++;emit('freefall:state',{runId:id,status:'stopping',message:'Synthetic UI stopping'});setTimeout(()=>{if(runId!==id||!running)return;running=false;const status=stops===1?'stopped':'error';lastTerminal={id,status};emit('freefall:state',{runId:id,status,message:status==='stopped'?'Stopped.':'Synthetic cleanup failed.',exitCode:status==='stopped'?130:null});},200);return {};}
    default:return {};
   }
 }},event:{listen:async(name,cb)=>{(listeners[name]??=[]).push(cb);return ()=>{}},emit:async()=>{}}};
 window.addEventListener('input',e=>{if(['prompt','private-target','timeout'].includes(e.target.id)){events++;if(e.target.id==='prompt'){promptEvents++;lastTrusted=e.isTrusted;}}},true);
 window.addEventListener('focusin',()=>focusChanges++,true);
 window.addEventListener('change',e=>{if(e.target.id==='timeout'){timeoutChanges++;timeoutTrusted=e.isTrusted;}},true);
 function measure(){const prompt=document.getElementById('prompt'),target=document.getElementById('private-target'),timeout=document.getElementById('timeout'),p=prompt?.value??'',t=target?.value??'',expected='Type exactly FREEFALL TEST OK into the open editor field. Finish when the text is present.';
 const id=document.activeElement?.id??'';
 const footer=document.getElementById('footer-status'),badge=document.querySelector('.transcript-header [role=status]');const rect=e=>{if(!e)return null;const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height].map(Math.round)};
 chrome.webview.postMessage(JSON.stringify({kind:'composer-probe',mockOnly:true,viewport:[innerWidth,innerHeight],footer:footer?.textContent??'',footerRect:rect(footer),badge:badge?.textContent??'',badgeRect:rect(badge),mockRunning:running,mockRun:runId,mockStops:stops,mockTerminal:lastTerminal,ready:document.getElementById('rail-status')?.textContent==='Engine available',configured:document.getElementById('model-picker-toggle')?.textContent.includes(profile.reference)===true,promptExact:p===expected,promptInitial:p==='Synthetic unsupported PID test, no sharing allowed',promptLength:p.length,targetExact:t==='FreefallCoreFixtureEditor.exe',targetPid:t==='pid:12345',timeout300:timeout?.value==='300',timeoutCurrent:['0','30','60','120','300'].includes(timeout?.value)?timeout.value:'unknown',timeoutChanges,timeoutTrusted,focus:['prompt','private-target','timeout','model-picker-toggle','start-task','dialog-confirm'].includes(id)?id:'other',hasSelection:prompt?.selectionStart!==prompt?.selectionEnd,events,promptEvents,lastTrusted,focusChanges,starts,pidRejected:document.getElementById('toast')?.textContent.includes('Use the app executable name on Windows, not a PID')===true,dialog:document.getElementById('dialog')?.open===true}));}
 window.addEventListener('DOMContentLoaded',()=>{setInterval(measure,100)});
})();
