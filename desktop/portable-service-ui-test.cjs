const {chromium}=require('playwright');
const assert=require('node:assert/strict');
const path=require('node:path');
const exact='google-vertex/claude-fable-5-1@default';
(async()=>{
 const browser=await chromium.launch({executablePath:process.env.FREEFALL_CHROME||'/usr/bin/chromium',headless:true,chromiumSandbox:true});
 try{
  async function fixture(managedPortable=true){
   const p=await browser.newPage({viewport:{width:1240,height:810}});
   const errors=[];p.on('pageerror',e=>errors.push(String(e)));
   await p.addInitScript(({managedPortable,exact})=>{
    const events={},calls=[];let prepared=false,next=0;
    const emit=(name,payload)=>{for(const cb of events[name]||[])cb({payload})};window.fixture={calls,emit};
    const settings={provider:'openrouter',model:'fixture/vision',baseUrl:'https://openrouter.ai/v1',openCodeSync:true};
    const imported={id:'google-vertex',name:'Google Vertex',model:'claude-fable-5-1@default',originalProvider:'google-vertex',originalModel:'claude-fable-5-1@default',modelName:'Claude Fable',available:false,vision:true};
    const profile={...imported,reference:exact,serviceAvailable:true};
    window.__TAURI__={core:{invoke:async(name,args={})=>{calls.push({name,args});switch(name){
     case'provider_catalog':return[{id:'openrouter',name:'OpenRouter',description:'Synthetic',defaultModel:'fixture/vision',defaultBaseUrl:'https://openrouter.ai/v1',auth:'api-key',available:true}];
     case'provider_settings':return settings;
     case'opencode_bridge_status':return{available:false};
     case'opencode_service_status':return{available:true,ready:prepared,version:'2.3.0',portableAvailable:true};
     case'engine_status':return{available:true,running:false,version:'0.3.1',platform:'linux'};
     case'preview_opencode_import':return{found:true,source:'Synthetic',profiles:[imported],warnings:[]};
     case'prepare_opencode_service':if(args.approved!==true)throw Error('Missing approval');prepared=true;return{version:'2.3.0',portableRequired:true,profiles:[profile]};
     case'select_opencode_service_profile':if(!prepared||args.portableApproved!==true||args.profile?.reference!==exact)throw Error('Missing portable approval or model mismatch');return{reference:exact,modelId:'claude-fable-5-1',providerId:'google-vertex',package:'@fixture/vertex',recipient:'https://fixture.invalid/model',version:'2.6.7',managedPortable,selectionId:'synthetic-portable-selection'};
     case'disconnect_opencode_service':prepared=false;return{};
     case'start_task':return{runId:++next};
     case'answer_consent':return{};
     default:return{};
    }}},event:{listen:async(name,cb)=>{(events[name]??=[]).push(cb);return()=>{};}}};
   },{managedPortable,exact});
   await p.goto('file://'+path.resolve('ui/index.html'));
   await p.waitForFunction(()=>window.fixture.calls.some(x=>x.name==='preview_opencode_import'));
   return {p,errors};
  }
  const count=(p,name)=>p.evaluate(name=>window.fixture.calls.filter(x=>x.name===name).length,name);
  async function connect(p){
   await p.locator('#prompt').fill('Keep my portable task');
   await p.locator('.nav [data-nav=opencode]').click();
   await p.locator('#opencode-sync').click();
   assert.match(await p.locator('#dialog-title').textContent(),/Connect OpenCode\?/);
   const disclosure=await p.locator('#dialog-body').textContent();
   assert.match(disclosure,/private temporary copy of only the connection settings and chosen saved key for the model you select/i);
   assert.match(disclosure,/installed OpenCode and files are unchanged, no chat history is copied/i);
   assert.match(disclosure,/temporary copy is deleted when synchronization is disabled or the app closes/i);
   assert.match(disclosure,/No task starts until separate approval/i);
   assert.equal(await count(p,'prepare_opencode_service'),0);assert.equal(await count(p,'select_opencode_service_profile'),0);
   await p.locator('#dialog .dialog-actions [value=cancel]').click();
   assert.equal(await p.locator('#opencode-sync').isChecked(),false);
   assert.equal(await count(p,'prepare_opencode_service'),0);assert.equal(await count(p,'select_opencode_service_profile'),0);
   await p.locator('#opencode-sync').click();await p.locator('#dialog-confirm').click();
   await p.waitForFunction(()=>document.querySelector('#opencode-sync')?.checked);
   assert.match(await p.locator('#opencode-service-status').textContent(),/compatible runtime will be prepared when you choose a model/i);
   assert.equal(await count(p,'prepare_opencode_service'),1);assert.equal(await count(p,'select_opencode_service_profile'),0);assert.equal(await count(p,'start_task'),0);
   assert.equal(await p.locator('#opencode-profile-list,#opencode-profile-search,.import-result,[data-sync-service],[data-import]').count(),0);
   await p.locator('.nav [data-nav=task]').click();assert.equal(await p.locator('#prompt').inputValue(),'Keep my portable task');
   await p.locator('#model-picker-toggle').click();await p.locator('#picker-search').fill(exact);assert.equal(await p.locator('[data-picker-service]').count(),1);
   await p.locator('[data-picker-service]').click();await p.waitForFunction(()=>window.fixture.calls.some(x=>x.name==='select_opencode_service_profile'));
   const selection=await p.evaluate(()=>window.fixture.calls.find(x=>x.name==='select_opencode_service_profile').args);
   assert.equal(selection.profile.reference,exact);assert.equal(selection.portableApproved,true);assert.equal(await count(p,'select_opencode_service_profile'),1);
   assert.equal(await p.locator('#dialog').evaluate(e=>e.open),false);
  }
  const good=await fixture();const p=good.p;await connect(p);
  await p.waitForFunction(exact=>document.querySelector('#model-picker-toggle')?.textContent.includes(exact),exact);
  assert.equal(await p.locator('#prompt').inputValue(),'Keep my portable task');assert.equal(await p.locator('#use-opencode-key').count(),0);
  assert.equal(await count(p,'save_provider_settings'),0);assert.equal(await count(p,'apply_opencode_profile'),0);assert.equal(await count(p,'start_task'),0);
  await p.locator('#start-task').click();assert.match(await p.locator('#dialog-title').textContent(),/Start task\?/);
  const taskDisclosure=await p.locator('#dialog-body').textContent();
  assert.ok(taskDisclosure.includes(exact));assert.match(taskDisclosure,/https:\/\/fixture.invalid\/model/);assert.match(taskDisclosure,/private compatible OpenCode runtime/);assert.match(taskDisclosure,/only the approved temporary connection copy/);assert.match(taskDisclosure,/separate native screen-sharing consent/);
  assert.equal(await count(p,'start_task'),0);await p.locator('#dialog .dialog-actions [value=cancel]').click();assert.equal(await count(p,'start_task'),0);
  await p.locator('#start-task').click();await p.locator('#dialog-confirm').click();await p.waitForFunction(()=>window.fixture.calls.some(x=>x.name==='start_task'));
  const req=await p.evaluate(()=>window.fixture.calls.find(x=>x.name==='start_task').args.request);
  assert.equal(req.openCodeServiceSelectionId,'synthetic-portable-selection');assert.equal(req.apiKey,null);assert.equal(req.useOpenCodeKey,false);assert.equal(req.text,'Keep my portable task');
  const remote='Synthetic recipient '+exact+' https://fixture.invalid/model';
  await p.evaluate(remote=>window.fixture.emit('freefall:consent',{runId:1,challengeId:'opencode-service-remote-v1',question:remote}),remote);
  await p.waitForFunction(()=>document.querySelector('#dialog').open);assert.match(await p.locator('#dialog-title').textContent(),/OpenCode service remote consent/);assert.equal(await p.locator('#dialog-body').textContent(),remote);assert.equal(await count(p,'answer_consent'),0);
  await p.locator('#dialog-confirm').click();await p.waitForFunction(()=>window.fixture.calls.some(x=>x.name==='answer_consent'&&x.args.challengeId==='opencode-service-remote-v1'&&x.args.accepted));
  await p.evaluate(()=>window.fixture.emit('freefall:consent',{runId:1,challengeId:'freefall-core-v1',question:'Synthetic original core disclosure.'}));
  await p.waitForFunction(()=>document.querySelector('#dialog').open);assert.equal(await p.locator('#dialog-body').textContent(),'Synthetic original core disclosure.');assert.equal(await count(p,'answer_consent'),1);
  await p.locator('#dialog .dialog-actions [value=cancel]').click();await p.waitForFunction(()=>window.fixture.calls.some(x=>x.name==='answer_consent'&&x.args.challengeId==='freefall-core-v1'&&x.args.accepted===false));
  await p.evaluate(()=>window.fixture.emit('freefall:state',{runId:1,status:'exited',exitCode:0}));await p.waitForFunction(()=>document.querySelector('#start-task'));
  await p.locator('.nav [data-nav=opencode]').click();await p.locator('#opencode-sync').uncheck();await p.waitForFunction(()=>window.fixture.calls.some(x=>x.name==='disconnect_opencode_service'));
  assert.equal(await p.locator('#opencode-sync').isChecked(),false);await p.locator('.nav [data-nav=task]').click();assert.equal(await p.locator('#prompt').inputValue(),'Keep my portable task');
  assert.ok(!(await p.locator('#model-picker-toggle').textContent()).includes(exact));await p.locator('#start-task').click();assert.equal(await count(p,'start_task'),1);assert.equal(await count(p,'select_opencode_service_profile'),1);assert.equal(await count(p,'prepare_opencode_service'),1);assert.deepEqual(good.errors,[]);await p.close();
  const wrong=await fixture(false);const q=wrong.p;await connect(q);await q.locator('.nav [data-nav=opencode]').click();assert.match(await q.locator('#opencode-service-status').textContent(),/OpenCode connection failed/i);await q.locator('.nav [data-nav=task]').click();assert.ok(!(await q.locator('#model-picker-toggle').textContent()).includes(exact));await q.locator('#start-task').click();assert.equal(await count(q,'start_task'),0);assert.equal(await count(q,'select_opencode_service_profile'),1);assert.equal(await count(q,'save_provider_settings'),0);assert.deepEqual(wrong.errors,[]);await q.close();
  console.log('Mock portable service: separate conditional connection consent, metadata before selection, exact model and runtime approval, rejects unmanaged return, no manual fallback, separately approved task and remote/core consent, disconnect clears selection.');
 }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
