const {chromium}=require('playwright');
const assert=require('node:assert/strict');
const path=require('node:path');
(async()=>{
 const browser=await chromium.launch({executablePath:process.env.FREEFALL_CHROME||'/usr/bin/chromium',headless:true,chromiumSandbox:process.env.FREEFALL_TEST_NO_SANDBOX!=='1'});
 try{
 const page=await browser.newPage({viewport:{width:1240,height:810}});
 const errors=[];page.on('pageerror',e=>errors.push(String(e)));
 await page.addInitScript(()=>{
  localStorage.setItem('freefall.preferences',JSON.stringify({language:'en',theme:'light',motion:false}));
  let settings={provider:'',model:'',baseUrl:null,openCodeSync:false},prepared=false;
  const calls=[],handlers={};window.__mock={calls,getSettings:()=>settings};
  const providers=[
   {id:'openai',name:'OpenAI API',description:'Responses API',defaultBaseUrl:'https://api.openai.com/v1',auth:'api-key'},
   {id:'openrouter',name:'OpenRouter',description:'Hosted router',defaultBaseUrl:'https://openrouter.ai/api/v1',auth:'api-key'},
   {id:'openai-compatible',name:'OpenAI compatible',description:'Local endpoint',defaultBaseUrl:'http://localhost:8000/v1',auth:'optional'}
  ].map(p=>({...p,available:true,defaultModel:'unverified-stale-default'}));
  const actual={id:'openai-compatible',name:'Fixture',model:'actual-wire',originalProvider:'fixture',originalModel:'actual-alias',reference:'fixture/actual-alias',baseUrl:'http://localhost:8000/v1',vision:true,available:true,serviceAvailable:true,listedLive:true,catalogOnly:false};
  const publicOnly={...actual,originalProvider:'public-only',originalModel:'phantom',reference:'public-only/phantom',catalogOnly:true};
  const noIdentity={...actual,name:'Missing identity',model:'fabricated-id',originalProvider:null,originalModel:null,reference:'missing/identity'};
  const wrongIdentity={...actual,reference:'wrong/alias',originalModel:'other'};
  window.__TAURI__={core:{invoke:async(name,args={})=>{calls.push({name,args});switch(name){
   case 'provider_catalog':return providers;
   case 'provider_settings':return settings;
   case 'engine_status':return{available:true,running:false,platform:'linux',version:'0.3.1',displayAvailable:true,displaySession:'x11'};
   case 'opencode_service_status':return{available:true,ready:prepared,version:prepared?'2.6.7':null};
   case 'preview_opencode_import':return{found:true,source:'Synthetic actual inventory',profiles:[actual,publicOnly,noIdentity],warnings:[]};
   case 'prepare_opencode_service':assertApproved(args);prepared=true;return{version:'2.6.7',found:true,source:'Synthetic installed OpenCode',profiles:[actual,publicOnly,noIdentity,wrongIdentity],warnings:[]};
   case 'save_provider_settings':settings=args.settings;return settings;
   case 'select_opencode_service_profile':if(args.profile.reference!==actual.reference)throw Error('wrong identity');return{reference:actual.reference,modelId:actual.model,providerId:actual.originalProvider,package:'@fixture/local',recipient:actual.baseUrl,version:'2.6.7',selectionId:'synthetic-fixture'};
   default:return {};
  }}},event:{listen:async(name,cb)=>{(handlers[name]??=[]).push(cb);return()=>{}},emit:async()=>{}}};
  function assertApproved(args){if(args.approved!==true)throw Error('Missing explicit consent')}
 });
 await page.goto('file://'+path.join(__dirname,'ui','index.html'));
 await page.waitForFunction(()=>window.__mock.calls.some(x=>x.name==='engine_status'));
 assert.equal(await page.locator('#footer-provider').textContent(),'Model not connected');
 assert.equal(await page.locator('#model-picker-toggle').innerText(),'Select model');
 await page.locator('#prompt').fill('Synthetic draft must remain');
 await page.locator('#start-task').click();
 assert(!await page.evaluate(()=>window.__mock.calls.some(x=>x.name==='start_task'||x.name==='save_provider_settings')));
 assert.equal(await page.locator('#prompt').inputValue(),'Synthetic draft must remain');
 if(await page.locator('#model-picker').isVisible())await page.keyboard.press('Escape');
 await page.locator('.nav [data-nav=models]').click();
 for(const id of ['openai','openrouter','openai-compatible']){
  await page.locator('[data-provider="'+id+'"]').click();
  assert.equal(await page.locator('#provider-model').inputValue(),'');
  assert.equal(await page.locator('#provider-model').getAttribute('placeholder'),'Enter a model ID');
  assert(!await page.locator('body').innerText().then(x=>x.includes('unverified-stale-default')));
 }
 await page.locator('#save-provider').click();
 assert(!await page.evaluate(()=>window.__mock.calls.some(x=>x.name==='save_provider_settings')));
 await page.locator('#provider-model').fill('explicitly-configured-local');
 await page.locator('#save-provider').click();
 await page.waitForFunction(()=>window.__mock.calls.some(x=>x.name==='save_provider_settings'));
 assert.equal(await page.evaluate(()=>window.__mock.getSettings().model),'explicitly-configured-local');
 await page.locator('.nav [data-nav=task]').click();
 await page.locator('#model-picker-toggle').click();
 await page.waitForFunction(()=>document.querySelectorAll('.picker-row').length===1);
 assert.match(await page.locator('.picker-row').innerText(),/actual-alias/);
 for(const q of ['public-only','fabricated-id','explicitly-configured-local','unverified-stale-default']){
  await page.locator('#picker-search').fill(q);assert.equal(await page.locator('.picker-row').count(),0);
 }
 await page.keyboard.press('Escape');
 await page.locator('.nav [data-nav=opencode]').click();
 await page.locator('#opencode-sync').click();
 await page.locator('#dialog-confirm').click();
 await page.waitForFunction(()=>document.querySelector('#opencode-sync')?.checked);
 await page.locator('.nav [data-nav=task]').click();await page.locator('#model-picker-toggle').click();
 assert.equal(await page.locator('.picker-row').count(),1);
 await page.locator('[data-picker-service]').click();
 await page.waitForFunction(()=>document.querySelector('#model-picker-toggle')?.textContent.includes('fixture/actual-alias'));
 assert.equal(await page.locator('#prompt').inputValue(),'Synthetic draft must remain');
 assert(!await page.evaluate(()=>window.__mock.calls.some(x=>x.name==='start_task')));
 assert.deepEqual(errors,[]);
 console.log('Actual Chromium: blank startup route; no launch/save without explicit ID; stale catalog defaults ignored; explicit direct model saved; actual-only OpenCode static/service rows, exact selected identity, no manual/public/missing/mismatched rows, draft preserved, no task executed PASS');
 }finally{await browser.close()}
})().catch(err=>{console.error(err);process.exit(1)});
