const {chromium}=require('playwright');
const assert=require('node:assert/strict');
const path=require('node:path');
(async()=>{
 const browser=await chromium.launch({executablePath:process.env.FREEFALL_CHROME||'/usr/bin/chromium',headless:true,chromiumSandbox:true});
 try{
 const fakeModel={provider:'openrouter',model:'test-vision',baseUrl:'https://openrouter.ai/api/v1',openCodeSync:true};
 async function fixture(settings){
  const p=await browser.newPage({viewport:{width:1240,height:810}});
  await p.addInitScript(settings=>{
   const events={},calls=[];let failNext=false;
   const event=(name,payload)=>{for(const cb of events[name]||[])cb({payload})};
   const catalog=[{id:'openrouter',name:'OpenRouter',description:'Mock API',defaultModel:'test-vision',defaultBaseUrl:'https://openrouter.ai/api/v1',auth:'api-key',available:true},{id:'chatgpt',name:'Codex',description:'Mock account',defaultModel:'',defaultBaseUrl:null,auth:'codex',available:true},{id:'vertex',name:'Vertex',description:'Mock token API',defaultModel:'vision',defaultBaseUrl:null,auth:'access-token',available:true},{id:'openai-compatible',name:'Local AI',description:'Mock unavailable',defaultModel:'vision',defaultBaseUrl:'http://localhost:8000/v1',auth:'optional',available:false},{id:'openai-compatible-key',name:'OpenAI compatible',description:'Mock authenticated gateway',defaultModel:'',defaultBaseUrl:null,auth:'api-key',available:true}];
   window.__mock={calls,event,failNext:()=>{failNext=true},settings:()=>settings};
   window.__TAURI__={core:{invoke:async(name,args={})=>{calls.push({name,accepted:args.accepted,hasKey:!!args.request?.apiKey});switch(name){case'provider_catalog':return catalog;case'provider_settings':return settings;case'engine_status':return{available:true,running:false,version:'0.3.1',platform:'linux',displayAvailable:true};case'preview_opencode_import':return{found:true,source:'Mock OpenCode',profiles:[],warnings:[]};case'save_provider_settings':settings=args.settings;return settings;case'start_task':if(failNext){failNext=false;throw Error('Mock authentication rejected');}event('freefall:state',{runId:1,status:'starting',message:'Mock start'});return{runId:1};case'answer_consent':return{};default:return{};}}},event:{listen:async(name,cb)=>{(events[name]??=[]).push(cb);return()=>{};}}};
  },settings);
  await p.goto('file://'+path.resolve('ui/index.html'));
  await p.waitForFunction(()=>window.__mock.calls.some(x=>x.name==='preview_opencode_import'));
  return p;
 }
 const noCalls=p=>p.evaluate(()=>!window.__mock.calls.some(x=>x.name==='start_task'||x.name==='answer_consent'));
 async function blocked(p,reason){
  await p.locator('#prompt').fill('Keep this draft');
  await p.locator('#start-task').click();
  assert.equal(await p.locator('.nav [data-nav=task]').getAttribute('aria-current'),'page');
  assert.equal(await p.locator('#prompt').inputValue(),'Keep this draft');
  assert.match(await p.locator('#composer-model-note').innerText(),reason);
  assert.equal(await p.evaluate(()=>document.activeElement?.id),'composer-model-note');
  assert(!(await p.locator('#dialog').isVisible()));
  assert(await noCalls(p));
 }
 const imported=await fixture({provider:'openai-compatible-key',model:'deepseek/custom-vision',baseUrl:'https://gateway.example/openai/v1',openCodeSync:true});
 await blocked(imported,/API key/i);
 await imported.locator('#composer-model-note button').click();
 assert.equal(await imported.locator('[data-provider="openai-compatible-key"]').count(),1);
 assert.equal(await imported.locator('[data-provider="openai-compatible"]').count(),0);
 await imported.close();
 for(const [settings,reason] of [[{...fakeModel,model:''},/Enter a model ID/],[{...fakeModel,provider:'not-installed'},/Select a valid model first/],[{...fakeModel,provider:'openai-compatible'},/Provider unavailable on this platform/],[{provider:'vertex',model:'vision',baseUrl:null},/Enter a model API endpoint/],[{provider:'vertex',model:'vision',baseUrl:'https://example.test/v1'},/Paste access token/],[{provider:'chatgpt',model:'',baseUrl:null},/Sign in to Codex before starting/]]){
  const p=await fixture(settings);await blocked(p,reason);await p.close();
 }
 const p=await fixture(fakeModel);const errors=[];p.on('pageerror',e=>errors.push(String(e)));
 await blocked(p,/Paste your API key/);
 assert.equal(await p.locator('#model-picker-toggle').innerText(),'test-vision');
 assert.deepEqual(await p.evaluate(()=>window.__mock.settings()),fakeModel);
 await p.locator('#composer-model-note button').click();
 assert.equal(await p.locator('.nav [data-nav=models]').getAttribute('aria-current'),'page');
 await p.locator('#provider-key').fill('x'.repeat(8193));await p.locator('#save-provider').click();
 await p.locator('.nav [data-nav=task]').click();await blocked(p,/Credential format is invalid/);
 await p.locator('#composer-model-note button').click();await p.locator('#provider-key').fill('SYNTHETIC_TEST_KEY');await p.locator('#save-provider').click();
 await p.locator('.nav [data-nav=task]').click();assert.equal(await p.locator('#prompt').inputValue(),'Keep this draft');assert.equal(await p.locator('#composer-model-note').count(),0);
 await p.evaluate(()=>window.__mock.failNext());await p.locator('#start-task').click();assert(await p.locator('#dialog').isVisible());await p.locator('#dialog-confirm').click();
 await p.waitForFunction(()=>document.querySelector('.run-message')?.textContent.includes('Mock authentication rejected'));
 assert.equal(await p.locator('.nav [data-nav=task]').getAttribute('aria-current'),'page');assert.equal(await p.locator('#prompt').inputValue(),'Keep this draft');assert.deepEqual(await p.evaluate(()=>window.__mock.settings()),fakeModel);
 assert(!await p.evaluate(()=>window.__mock.calls.some(x=>x.name==='answer_consent')));
 await p.locator('#start-task').click();assert(await p.locator('#dialog').isVisible());await p.locator('#dialog-confirm').click();
 await p.waitForFunction(()=>window.__mock.calls.filter(x=>x.name==='start_task').length===2);
 assert.equal(await p.locator('.nav [data-nav=task]').getAttribute('aria-current'),'page');assert(!await p.evaluate(()=>window.__mock.calls.some(x=>x.name==='answer_consent')));
 await p.evaluate(()=>window.__mock.event('freefall:consent',{runId:1,question:'Synthetic exact ownership and disclosure. No screen capture.'}));
 await p.waitForFunction(()=>document.querySelector('#dialog').open);await p.locator('#dialog-confirm').click();await p.waitForFunction(()=>window.__mock.calls.some(x=>x.name==='answer_consent'&&x.accepted));
 assert.deepEqual(errors,[]);assert(!JSON.stringify(await p.evaluate(()=>({...localStorage}))).includes('SYNTHETIC_TEST_KEY'));
 console.log('Start stays in chat for missing model/provider/endpoint/API key/token/Codex login, malformed credential and native rejection; draft and selection retained, explicit configuration action only, valid launch and screen consent remain separate.');
 }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
