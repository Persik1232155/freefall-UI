'use strict';
const $=s=>document.querySelector(s), native=Boolean(window.__TAURI__?.core?.invoke);
const paletteIDs=['blue','fern','iris','slate'];
function applyPalette(id){if(paletteIDs.includes(id))document.documentElement.dataset.palette=id}
const motionMedia=matchMedia('(prefers-reduced-motion: reduce)');let motionAllowed=true;
function readPalette(){try{const p=JSON.parse(localStorage.getItem('freefall.preferences')||'{}');applyPalette(p.palette);L.set(p.language);motionAllowed=p.motion!==false;if(!motionAllowed)clearMotion()}catch{}}
function clearMotion(){if(!window.gsap)return;gsap.killTweensOf(['#session-status','#state-dot']);gsap.set(['#session-status','#state-dot'],{clearProps:'transform,clipPath,willChange'})}
motionMedia.addEventListener('change',clearMotion);document.addEventListener('visibilitychange',clearMotion);
function phaseMotion(){if(!window.gsap||motionMedia.matches||!motionAllowed||document.hidden)return;clearMotion();gsap.fromTo('#session-status',{y:6,clipPath:'inset(0 0 75% 0)'},{y:0,clipPath:'inset(0 0 0 0)',duration:.26,ease:'power3.out',clearProps:'transform,clipPath'});gsap.fromTo('#state-dot',{scale:.65},{scale:1,duration:.28,ease:'power3.out',clearProps:'transform'})}
readPalette();window.addEventListener('storage',e=>{if(e.key==='freefall.preferences'){readPalette();display(phase)}});
let started=0,active=false,phase='idle';
const labels={'starting':'Starting local engine…','awaiting-consent':'Waiting for your consent','running':'Task in progress','stopping':'Stopping…','error':'Task failed · open details','exited':'Task finished','idle':'Waiting for a task'};
function display(status){const changed=phase!==status;phase=status;active=['starting','awaiting-consent','running','stopping'].includes(status);if(status==='starting'||(active&&!started))started=Date.now();if(!active)started=0;$('.island').dataset.phase=status;$('#session-status').textContent=L.t(labels[status]||'Task status updated');$('#state-dot').classList.toggle('active',active);$('#stop').disabled=!active;tick();if(changed)phaseMotion()}
function tick(){const s=started?Math.floor((Date.now()-started)/1000):0;$('#session-clock').textContent=String(Math.floor(s/60)).padStart(2,'0')+':'+String(s%60).padStart(2,'0')}
setInterval(tick,1000);
let escapeAt=0;document.addEventListener('keydown',e=>{if(e.key==='Escape'&&active&&!e.repeat){if(Date.now()-escapeAt<1000){$('#stop').click();escapeAt=0}else escapeAt=Date.now();e.preventDefault()}});
$('#open').onclick=()=>{if(native)window.__TAURI__.core.invoke('reveal_main').catch(()=>{});};
$('#stop').onclick=()=>{if(native&&active)window.__TAURI__.core.invoke('stop_active').catch(()=>{});else if(!native&&active)display('stopping');};
if(native){window.__TAURI__.event.listen('freefall:language',({payload})=>{L.set(payload);display(phase)});window.__TAURI__.event.listen('freefall:palette',({payload})=>applyPalette(payload));window.__TAURI__.event.listen('freefall:motion',({payload})=>{motionAllowed=payload!==false;if(!motionAllowed)clearMotion()});window.__TAURI__.event.listen('freefall:state',({payload})=>display(payload.status));
window.__TAURI__.core.invoke('engine_status').then(x=>display(x.running?(x.phase||'running'):'idle')).catch(()=>display('error'));
}else{const mock=new URLSearchParams(location.search).get('preview');display(mock==='working'?'running':'idle');if(mock==='working'){$('#session-title').textContent=L.t('Freefall · Preview');}}
