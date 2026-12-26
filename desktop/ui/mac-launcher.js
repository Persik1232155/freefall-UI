'use strict';
const $=s=>document.querySelector(s),native=Boolean(window.__TAURI__?.core?.invoke),invoke=(command,args={})=>window.__TAURI__.core.invoke(command,args),paletteIDs=['blue','fern','iris','slate'];
const motionMedia=matchMedia('(prefers-reduced-motion: reduce)');let motionAllowed=true,preferences={typingMotion:false,motion:true};const Motion={enabled:()=>motionAllowed&&!motionMedia.matches};
const pendingLabel='macOS verification pending',pendingReason='One-app background control is not verified on macOS yet. No task can start.';
let generation=null,closedThrough=0,lifecycle=0,dirty=false,seen=false,model='',active=false,lastRun=0,finishedRun=0,phase='idle',started=0,escapeAt=0,syncPending=false;
const labels={starting:'Starting local engine…','awaiting-consent':'Waiting for your consent',running:'Task in progress',stopping:'Stopping…'};
function applyPalette(id){if(paletteIDs.includes(id))document.documentElement.dataset.palette=id}
function readPalette(){try{const p=JSON.parse(localStorage.getItem('freefall.preferences')||'{}');preferences={...preferences,...p};applyPalette(p.palette);L.set(p.language);motionAllowed=p.motion!==false;if(!motionAllowed)Composer.stop()}catch{}}
function localize(){for(const [id,key] of Object.entries({open:'Preferences',close:'Close',stop:'Stop active task',send:'Start',model:'Configure model'})){const e=$('#'+id);e.title=L.t(key);e.setAttribute('aria-label',L.t(key))}$('#stop span').textContent=L.t('Stop');$('#prompt').setAttribute('aria-label',L.t('Your task'));$('#prompt').placeholder=L.t('Ask Freefall to do something…');$('#privacy').textContent=L.t('Screen access is off');$('#send').title=L.t(pendingReason);$('#send').setAttribute('aria-label',L.t('Start')+' · '+L.t(pendingReason));}
function tick(){const s=started?Math.floor((Date.now()-started)/1000):0;$('#session-clock').textContent=String(Math.floor(s/60)).padStart(2,'0')+':'+String(s%60).padStart(2,'0')}
function render(){const own=generation!==null;$('.island').dataset.phase=phase;$('#session-status').textContent=L.t(active?(labels[phase]||'Task status updated'):pendingLabel);$('#session-status').title=L.t(pendingReason);$('#state-dot').classList.toggle('active',active);$('#command').hidden=!own||active;$('#close').hidden=active;$('#open').disabled=!own||active;$('#model').disabled=!own||active;$('#model-label').textContent=model||L.t('Select model');$('#model').title=model||L.t('Select model');$('#model').setAttribute('aria-label',L.t('Configure model')+': '+(model||L.t('Select model')));$('#session-clock').hidden=!active;$('#stop').hidden=!active;$('#stop').disabled=phase==='stopping'||lastRun<1;$('#prompt').disabled=!own||active;$('#send').disabled=true;tick()}
function opened(g){if(!Number.isSafeInteger(g)||g<1||g<=closedThrough||generation!==null&&g<generation)return false;if(g!==generation){generation=g;++lifecycle;dirty=false;seen=false;model='';syncPending=false;$('#prompt').value='';Composer.stop();render();if(!active)$('#prompt').focus({preventScroll:true})}return true}
function closed(g){if(!Number.isSafeInteger(g)||g<1)return;closedThrough=Math.max(closedThrough,g);if(g!==generation)return;++lifecycle;generation=null;dirty=false;seen=false;model='';syncPending=false;$('#prompt').value='';Composer.stop();render()}
async function syncView(g){if(!native||g!==generation||seen||syncPending)return;syncPending=true;const before=lifecycle;try{await invoke('mac_launcher_sync')}finally{if(g===generation&&before===lifecycle)syncPending=false}}
function view(e){if(!e||e.generation!==generation||typeof e.model!=='string'||typeof e.draft!=='string')return;model=e.model.slice(0,512);if(!seen&&!dirty){$('#prompt').value=e.draft;Composer.stop()}seen=true;render()}
function display(status,id){if(!Number.isSafeInteger(id)||id<1||(!Object.hasOwn(labels,status)&&!['stopped','exited','error'].includes(status))||id<lastRun||id<=finishedRun&&!['stopped','exited','error'].includes(status))return;lastRun=id;if(['stopped','exited','error'].includes(status)){finishedRun=Math.max(finishedRun,id);active=false;started=0;phase='idle'}else if(Object.hasOwn(labels,status)){active=true;phase=status;if(!started)started=Date.now()}else{return}render()}
$('#prompt').addEventListener('input',e=>{dirty=true;Composer.input(e);render()});
$('#open').onclick=()=>{if(native&&!active&&generation!==null)void invoke('mac_launcher_open_main',{route:'settings',generation}).catch(()=>{})};
$('#model').onclick=()=>{if(native&&!active&&generation!==null)void invoke('mac_launcher_open_main',{route:'model',generation}).catch(()=>{})};
$('#close').onclick=()=>{if(native&&!active&&generation!==null)void invoke('mac_launcher_close',{generation}).catch(()=>{})};
$('#stop').onclick=()=>{if(native&&active&&phase!=='stopping'&&lastRun>0)void invoke('stop_task',{runId:lastRun}).catch(()=>{})};
document.addEventListener('keydown',e=>{if(e.key!=='Escape'||e.repeat)return;if(active){e.preventDefault();if(Date.now()-escapeAt<1000){escapeAt=0;$('#stop').click()}else escapeAt=Date.now();return}if(generation!==null){e.preventDefault();$('#close').click()}});
window.addEventListener('storage',e=>{if(e.key==='freefall.preferences'){readPalette();localize();render()}});
motionMedia.addEventListener('change',()=>Composer.stop());document.addEventListener('visibilitychange',()=>Composer.stop());
readPalette();localize();Composer.mount('',false);render();setInterval(tick,1000);
if(native){const listen=window.__TAURI__.event.listen;Promise.all([
 listen('freefall:language',({payload})=>{L.set(payload);localize();render()}),
 listen('freefall:palette',({payload})=>applyPalette(payload)),
 listen('freefall:motion',({payload})=>{motionAllowed=payload!==false;readPalette();if(!motionAllowed)Composer.stop()}),
 listen('freefall:state',({payload:e})=>{if(e)display(e.status,e.runId)}),
 listen('freefall:launcher-open',({payload:g})=>{if(opened(g))void syncView(g).catch(()=>{})}),
 listen('freefall:launcher-closed',({payload:g})=>closed(g)),
 listen('freefall:launcher-view',({payload:e})=>view(e))
]).then(async()=>{try{const before=lifecycle,g=await invoke('mac_launcher_sync');if(before===lifecycle&&g!==null&&opened(g))void syncView(g).catch(()=>{});const s=await invoke('engine_status');if(s?.running===true)display(s.phase,s.runId);else render()}catch{render()}})}
