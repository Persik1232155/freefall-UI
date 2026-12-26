const {chromium}=require('playwright');
const assert=require('node:assert/strict');
const path=require('node:path');
(async()=>{
 const browser=await chromium.launch({executablePath:process.env.FREEFALL_CHROME||'/usr/bin/chromium',headless:true,chromiumSandbox:true});
 try {
  for(const locale of ['en','ru','de','id','fr','pt-BR','es','vi','tr','it']){
   const context=await browser.newContext({viewport:{width:locale==='en'?1240:840,height:810}});
   const p=await context.newPage(),blocked=[],errors=[];
   await context.route('**/*',r=>{if(r.request().url().startsWith('file:')||r.request().url().startsWith('data:'))return r.continue();blocked.push(r.request().url());return r.abort()});
   p.on('pageerror',e=>errors.push(String(e)));
   await p.addInitScript(locale=>{
    const calls=[],events={};let next=0;
    window.fixture={calls,emit(name,payload){for(const callback of events[name]||[])callback({payload})}};
    localStorage.setItem('freefall.preferences',JSON.stringify({language:locale,retainHistory:true}));
    const settings={provider:'ollama',model:'synthetic-vision',baseUrl:'http://localhost:11434/v1',openCodeSync:false};
    window.__TAURI__={core:{invoke:async(name,args={})=>{calls.push({name,args});switch(name){case'provider_catalog':return[{id:'ollama',name:'Ollama',description:'Synthetic',defaultModel:'synthetic-vision',defaultBaseUrl:'http://localhost:11434/v1',auth:'optional',available:true}];case'provider_settings':return settings;case'engine_status':return{available:true,desktopBackgroundAvailable:true,desktopBackgroundReason:'ready',displayAvailable:true,running:false,version:'0.3.1',platform:'windows'};case'opencode_service_status':return{available:false,ready:false};case'preview_opencode_import':return{found:false,profiles:[],warnings:[]};case'start_task':return{runId:++next};case'answer_consent':return{};case'stop_task':return{};default:return{};}}},event:{listen:async(name,cb)=>{(events[name]??=[]).push(cb);return()=>{};},emit:async()=>{}}};
   },locale);
   await p.goto('file://'+path.resolve(__dirname,'ui/index.html'));
   await p.waitForFunction(()=>window.fixture.calls.some(x=>x.name==='engine_status')&&document.querySelector('#start-task')&&!document.querySelector('#start-task').disabled===false);
   const labels=require('./locales/'+locale+'.json');
   async function a11y(expected){const ids=['expense-task','expense-session'],keys=['Task cost (USD)','Session cost (USD)'];for(let i=0;i<ids.length;i++){const value=expected||await p.locator('#'+ids[i]).innerText(),group=p.getByRole('group',{name:labels[keys[i]],exact:true}),status=group.getByRole('status',{name:value,exact:true});assert.equal(await group.count(),1);assert.equal(await status.count(),1);assert.ok(await status.isVisible());assert.equal(await status.getAttribute('aria-live'),'off');assert.equal(await status.getAttribute('id'),ids[i]);assert.equal(await p.locator('#'+ids[i]).innerText(),value)}}
   const unknown=labels['Cost unavailable'];await a11y(unknown);
   const emit=(name,payload)=>p.evaluate(({name,payload})=>window.fixture.emit(name,payload),{name,payload});
   async function start(id){await p.locator('#prompt').fill('Synthetic expense task '+id);await p.locator('#start-task').click();await p.locator('#dialog-confirm').click();await p.waitForFunction(n=>window.fixture.calls.filter(x=>x.name==='start_task').length===n,id)}
   async function consent(id,challengeId,accept,n){await emit('freefall:consent',{runId:id,challengeId,question:'Synthetic local fixture disclosure'});await p.locator('#dialog[open]').waitFor();await p.locator(accept?'#dialog-confirm':'#dialog footer button[value=cancel]').click();await p.waitForFunction(n=>window.fixture.calls.filter(x=>x.name==='answer_consent').length===n,n);const actual=await p.evaluate(()=>window.fixture.calls.filter(x=>x.name==='answer_consent').at(-1).args);assert.deepEqual(actual,{runId:id,accepted:accept,challengeId})}
   await start(1);await consent(1,'desktop-background-v1',true,1);await consent(1,'freefall-core-v1',false,2);
   await emit('freefall:state',{runId:1,status:'stopped',exitCode:130});await p.locator('#start-task').waitFor();await a11y(unknown);
   await p.locator('.new-button').click();await a11y(unknown);
   await start(2);await consent(2,'desktop-background-v1',true,3);await consent(2,'freefall-core-v1',true,4);await emit('freefall:state',{runId:2,status:'running'});
   const pending={seq:1,reported:0,estimated:0,unknown:0,pending:1,reportedNano:0,estimatedNano:0};
   await emit('freefall:cost',{runId:2,snapshot:pending});await a11y(labels['Awaiting cost data']);
   const unpriced={seq:2,reported:0,estimated:0,unknown:1,pending:0,reportedNano:0,estimatedNano:0};
   await emit('freefall:cost',{runId:2,snapshot:unpriced});await a11y(unknown);
   await emit('freefall:state',{runId:2,status:'exited',exitCode:0,expense:{snapshot:unpriced,stdoutDrained:true}});await p.locator('#start-task').waitFor();await a11y(unknown);
   assert.deepEqual(errors,[]);assert.deepEqual(blocked,[]);
   assert.equal(await p.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false);
   console.log('PASS cost AX mock',locale,'distinct groups, initial/refusal/unpriced unknown, pending, no network');
   await context.close();
  }
 }finally{await browser.close()}
})().catch(err=>{console.error(err);process.exitCode=1});
