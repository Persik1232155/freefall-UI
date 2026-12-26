'use strict';
const WORKSPACE_KEYS={tasks:'freefall.savedTasks',profiles:'freefall.modelProfiles',history:'freefall.taskHistory'};
const APP_VERSION='0.5.8';
function readLocal(key){try{const data=JSON.parse(localStorage.getItem(key)||'[]');return Array.isArray(data)?data:[]}catch{return []}}
function putLocal(key,items){try{localStorage.setItem(key,JSON.stringify(items));return true}catch{return false}}
function localId(){return globalThis.crypto?.randomUUID?.()||Date.now().toString(36)+'-'+Math.random().toString(36).slice(2)}
function cleanModel(raw){
 if(!raw||typeof raw.provider!=='string'||!/^[a-z0-9-]{1,40}$/.test(raw.provider)||typeof raw.model!=='string'||raw.model.length>200||(!raw.model&&raw.provider!=='chatgpt')||(raw.model&&!/^[-_.:/@a-zA-Z0-9]+$/.test(raw.model)))return null;
 let baseUrl=null;
 if(raw.baseUrl){if(typeof raw.baseUrl!=='string'||raw.baseUrl.length>512)return null;try{const u=new URL(raw.baseUrl);if(u.username||u.password||u.search||u.hash||!['https:','http:'].includes(u.protocol))return null;const host=u.hostname.toLowerCase().replace(/\.$/,'');if(u.protocol==='http:'&&host!=='localhost'&&host!=='[::1]'&&!/^127(?:\.\d{1,3}){3}$/.test(host))return null;baseUrl=raw.baseUrl}catch{return null}}
 return {provider:raw.provider,model:raw.model,baseUrl,openCodeSync:raw.openCodeSync===true};
}
function cleanConfig(raw){
 if(!raw)return null;const model=cleanModel(raw.model);
 if(!model||!['dry-run','guide','background'].includes(raw.mode)||!['screen','app'].includes(raw.scope)||!([0,30,60,120,300].includes(raw.seconds))||!([960,1280,1920].includes(raw.maxWidth))||typeof raw.target!=='string'||new TextEncoder().encode(raw.target).length>256||raw.desktopBackground===true&&(raw.mode!=='background'||raw.scope!=='screen'||raw.target!=='')||raw.mode==='background'&&raw.scope!=='app'&&raw.desktopBackground!==true)return null;
 return {model,mode:raw.mode,scope:raw.scope,target:raw.scope==='app'?raw.target:'',seconds:raw.seconds,maxWidth:raw.maxWidth,...(raw.desktopBackground===true?{desktopBackground:true}:{})};
}
function cleanTask(raw){
 if(!raw||typeof raw.id!=='string'||raw.id.length>120||typeof raw.text!=='string'||!raw.text.trim()||new TextEncoder().encode(raw.text).length>65536)return null;
 const config=cleanConfig(raw.config);if(!config)return null;
 return {id:raw.id,text:raw.text,config,created:typeof raw.created==='string'?raw.created.slice(0,40):'',name:typeof raw.name==='string'?raw.name.trim().slice(0,100):'',tag:typeof raw.tag==='string'?raw.tag.trim().slice(0,40):'',pinned:raw.pinned===true};
}
function cleanProfile(raw){if(!raw||typeof raw.id!=='string'||raw.id.length>120)return null;const model=cleanModel(raw.model);return model?{id:raw.id,model}:null}
function cleanHistory(raw){const task=cleanTask(raw);return task?{...task,status:typeof raw.status==='string'?raw.status.slice(0,40):'finished',active:false,output:'',stored:true,ended:validDate(raw.ended),exitCode:validExit(raw.exitCode),durationMs:validDuration(raw.durationMs),...(typeof Expense!=="undefined"&&Expense.clean(raw.cost)?{cost:Expense.clean(raw.cost)}:{})}:null}
function listLocal(key,clean,max){return readLocal(key).map(clean).filter(Boolean).slice(-max)}
function taskTitle(text){return text.trim().split(/\r?\n/)[0].slice(0,100)}
function formatWhen(value){const time=new Date(value);return Number.isNaN(time.getTime())?L.t("Previous session"):time.toLocaleString(L.language(), {month:'short',day:'numeric',hour:'2-digit',minute:'2-digit'})}

function validDate(value){return typeof value==='string'&&value.length<=40&&Number.isFinite(Date.parse(value))?value:null}
function validExit(value){return Number.isSafeInteger(value)&&value>=0&&value<=4294967295?value:null}
function validDuration(value){return Number.isFinite(value)&&value>=0&&value<86400000?Math.round(value):null}
function recordTitle(record){return record.name||taskTitle(record.text)}
function durationLabel(ms){if(validDuration(ms)===null)return '';const sec=Math.floor(ms/1000);return sec<60?sec+'s':Math.floor(sec/60)+'m '+sec%60+'s'}
