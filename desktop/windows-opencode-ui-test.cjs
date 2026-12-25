const {chromium}=require('playwright');
const assert=require('node:assert/strict');
const path=require('node:path');
(async()=>{
 const browser=await chromium.launch({executablePath:process.env.FREEFALL_CHROME||'/usr/bin/chromium',headless:true,chromiumSandbox:true});
 try{
 const page=await browser.newPage({viewport:{width:1240,height:810}});
 await page.addInitScript(()=>{
  localStorage.setItem('freefall.preferences',JSON.stringify({opencodeLive:true}));
  const calls=[];
  const profiles=Array.from({length:110},(_,i)=>Array.from({length:60},(_,j)=>({id:'openai-compatible',name:'Gateway '+i,model:'model-'+j,originalProvider:'provider-'+i,originalModel:'alias-'+j,modelName:'Vision '+j,baseUrl:'https://gateway-'+i+'.example/v1',auth:'api-key',available:i!==109,vision:i!==109,listedLive:true,catalogOnly:false,sources:['Installed OpenCode model list']}))).flat();
  let settings={provider:'openai-compatible',model:'',baseUrl:'http://localhost:8000/v1',openCodeSync:false};window.calls=calls;
  window.__TAURI__={core:{invoke:async(name,args={})=>{calls.push({name,args});switch(name){case'provider_catalog':return [{id:'openai-compatible',name:'OpenAI compatible',description:'Mock local server',defaultModel:'test-vision',defaultBaseUrl:'http://localhost:8000/v1',auth:'optional',available:true}];case'provider_settings':return settings;case'preview_opencode_import':return{found:true,source:'OpenCode model inventory',profiles,liveStatus:'Installed OpenCode model list read.',warnings:[]};case'apply_opencode_profile':return settings={provider:args.profile.id,model:args.profile.model,baseUrl:args.profile.baseUrl,openCodeSync:true};case'engine_status':return{available:true,running:false,version:'0.3.1',platform:'windows',displayAvailable:true};default:return{};}}},event:{listen:async()=>()=>{}}};
 });
 await page.goto('file://'+path.resolve('ui/index.html'));
 await page.waitForFunction(()=>window.calls.some(x=>x.name==='preview_opencode_import'));
 await page.locator('.nav [data-nav=models]').click();await page.waitForFunction(()=>document.querySelectorAll('.import-result').length===120);
 assert.match(await page.locator('#opencode-profile-count').innerText(),/110 providers.*6[6, ]*00/);
 await page.locator('#opencode-profile-search').fill('provider-108/alias-59');
 assert.equal(await page.locator('.import-result').count(),1);
 await page.locator('.import-result').click();
 assert(!(await page.locator('#dialog').isVisible()));
 await page.waitForFunction(()=>document.querySelector('#provider-model')?.value==='model-59');
 assert.equal(await page.locator('#provider-url').inputValue(),'https://gateway-108.example/v1');
 assert.equal(await page.locator('#provider-key').inputValue(),'');
 await page.locator('#opencode-profile-search').fill('provider-109/alias-59');assert(await page.locator('.import-result').isDisabled());
 assert(!await page.evaluate(()=>window.calls.some(x=>x.name==='preview_opencode_import'&&x.args.live)));
 assert.equal(await page.locator('#opencode-live').count(),0);
 assert.match(await page.locator('#opencode-inventory').innerText(),/Installed CLI sync is unavailable/);
 await page.locator('#import-opencode').click();await page.waitForFunction(()=>window.calls.filter(x=>x.name==='preview_opencode_import').length>=2);
 assert(!await page.evaluate(()=>window.calls.some(x=>x.name==='preview_opencode_import'&&x.args.live))); 
 assert(!await page.evaluate(()=>window.calls.some(x=>x.name==='start_task')));
 console.log('110 providers and 6600 models searchable, direct selection, unsupported image model, Windows CLI limitation hidden, stale preference ignored, no task passed.');
 }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
