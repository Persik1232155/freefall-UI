const {chromium}=require('playwright');
const assert=require('node:assert/strict');
const path=require('node:path');
(async()=>{
 const browser=await chromium.launch({executablePath:process.env.FREEFALL_CHROME||'/usr/bin/chromium',headless:true,chromiumSandbox:true});
 try{
 const page=await browser.newPage({viewport:{width:1240,height:810}});
 await page.addInitScript(()=>{
  const calls=[];let servicePrepared=false;
  const profiles=Array.from({length:110},(_,i)=>Array.from({length:60},(_,j)=>({id:'openai-compatible',name:'Gateway '+i,model:'model-'+j,originalProvider:'provider-'+i,originalModel:'alias-'+j,modelName:'Vision '+j,baseUrl:'https://gateway-'+i+'.example/v1',auth:'api-key',available:i!==109,vision:i!==109||j===58,unavailableReason:i===109&&j===58?'Unsupported provider protocol':i===109?'Image input required':null,listedLive:true,catalogOnly:false,reference:'provider-'+i+'/alias-'+j,serviceAvailable:i!==109,sources:['Installed OpenCode model list']}))).flat();
  profiles.push({id:'openai-compatible',name:'Invented public provider',model:'phantom',originalProvider:'public-only',originalModel:'phantom',catalogOnly:true,available:true});
  localStorage.setItem('freefall.modelProfiles',JSON.stringify([{id:'manual-saved',model:{provider:'openai-compatible',model:'saved-manual',baseUrl:'http://localhost:9000/v1',openCodeSync:false}}]));
  let settings={provider:'openai-compatible',model:'actual-current',baseUrl:'http://localhost:8000/v1',openCodeSync:false};window.calls=calls;
  window.__TAURI__={core:{invoke:async(name,args={})=>{calls.push({name,args});switch(name){case'opencode_service_status':return{available:true,ready:servicePrepared,version:servicePrepared?'2.6.7':null};case'prepare_opencode_service':if(args.approved!==true)throw Error('Missing explicit consent');servicePrepared=true;return{version:'2.6.7',found:true,source:'Installed OpenCode',profiles:profiles.filter(p=>!p.catalogOnly),warnings:[]};case'disconnect_opencode_service':servicePrepared=false;return{};case'select_opencode_service_profile':{const chosen=profiles.find(p=>p.reference===args.profile?.reference&&p.serviceAvailable);if(!chosen)throw Error('Unknown exact service model');return{reference:chosen.reference,modelId:chosen.model,providerId:chosen.originalProvider,package:'@fixture/gateway',recipient:chosen.baseUrl,version:'2.6.7',selectionId:'synthetic-'+chosen.reference};}case'provider_catalog':return [{id:'openai-compatible',name:'OpenAI compatible',description:'Mock local server',defaultModel:'test-vision',defaultBaseUrl:'http://localhost:8000/v1',auth:'optional',available:true}];case'provider_settings':return settings;case'save_provider_settings':return settings=args.settings;case'preview_opencode_import':return{found:true,source:'OpenCode model inventory',profiles,liveStatus:'Installed OpenCode model list read.',warnings:[]};case'apply_opencode_profile':return settings={provider:args.profile.id,model:args.profile.model,baseUrl:args.profile.baseUrl,openCodeSync:true};case'engine_status':return{available:true,running:false,version:'0.3.1',platform:'linux',displayAvailable:true};default:return{};}}},event:{listen:async()=>()=>{}}};
 });
 await page.goto('file://'+path.resolve('ui/index.html'));
 await page.waitForFunction(()=>window.calls.some(x=>x.name==='preview_opencode_import'));
 await page.locator('#prompt').fill('Draft must survive selection');await page.locator('#model-picker-toggle').click();await page.locator('#picker-search').fill('provider-109/alias-59');assert(await page.locator('.picker-row').isDisabled());assert.match(await page.locator('.picker-row').innerText(),/Image input required/);await page.locator('#picker-search').fill('provider-109/alias-58');assert(await page.locator('[data-picker-enable-service]').isEnabled());await page.keyboard.press('Escape');await page.locator('.nav [data-nav=opencode]').click();await page.locator('#opencode-sync').click();assert.match(await page.locator('#dialog-title').textContent(),/Connect OpenCode\?/);assert(!await page.evaluate(()=>window.calls.some(x=>x.name==='prepare_opencode_service')));await page.locator('#dialog-confirm').click();await page.waitForFunction(()=>document.querySelector('#opencode-sync')?.checked);assert.equal(await page.locator('#opencode-profile-list,#opencode-profile-search,.import-result,[data-import]').count(),0);await page.locator('.nav [data-nav=task]').click();
 await page.locator('#model-picker-toggle').click();await page.waitForFunction(()=>document.querySelectorAll('.picker-row').length===120);
 assert.equal(await page.locator('.nav [data-nav=task]').getAttribute('aria-current'),'page');
 await page.locator('#picker-search').fill('actual-current');assert.equal(await page.locator('.picker-row').count(),0);
 await page.locator('#picker-search').fill('saved-manual');assert.equal(await page.locator('.picker-row').count(),0);
 await page.locator('#picker-search').fill('public-only');assert.equal(await page.locator('.picker-row').count(),0);
 await page.locator('#picker-search').fill('provider-108/alias-59');assert.equal(await page.locator('.picker-row').count(),1);assert(!/Verified installed OpenCode service model/.test(await page.locator('.picker-row').innerText()));
 await page.locator('[data-picker-service]').click();await page.waitForFunction(()=>document.querySelector('#model-picker-toggle')?.textContent.includes('provider-108/alias-59'));
 assert.equal(await page.locator('.nav [data-nav=task]').getAttribute('aria-current'),'page');
 assert.equal(await page.locator('#prompt').inputValue(),'Draft must survive selection');
 assert.equal(await page.locator('#model-picker').count(),0);assert(!(await page.locator('#dialog').isVisible()));
 assert(!await page.evaluate(()=>window.calls.some(x=>x.name==='start_task'||x.name==='apply_opencode_profile')));
 await page.locator('#model-picker-toggle').click();await page.locator('#picker-search').fill('provider-109/alias-59');assert.equal(await page.locator('.picker-row').count(),0);
 await page.locator('#picker-search').fill('provider-109/alias-58');assert.equal(await page.locator('.picker-row').count(),0);
 await page.keyboard.press('Escape');assert.equal(await page.locator('#model-picker').count(),0);
 await page.locator('.nav [data-nav=models]').click();assert.equal(await page.locator('#opencode-profile-list,#opencode-profile-search,.import-result,[data-import],#opencode-live').count(),0);
 await page.locator('.nav [data-nav=opencode]').click();await page.locator('#opencode-sync').uncheck();await page.waitForFunction(()=>window.calls.some(x=>x.name==='disconnect_opencode_service'));assert(!await page.locator('#opencode-sync').isChecked());assert(!await page.evaluate(()=>window.calls.some(x=>x.name==='start_task')));
 console.log('110 providers and 6600 models, no manual or public-only rows, actual service catalog search and exact selection preserves draft, disabled reasons, one sync switch and disconnect without task passed.');
 }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
