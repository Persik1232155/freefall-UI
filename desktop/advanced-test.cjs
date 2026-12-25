const {chromium}=require('playwright');
const assert=require('node:assert/strict');
const path=require('path');
(async()=>{
 const browser=await chromium.launch({executablePath:process.env.FREEFALL_CHROME||'/usr/bin/chromium',headless:true,chromiumSandbox:true});
 try{
 const p=await browser.newPage({viewport:{width:1240,height:810}});
 await p.addInitScript(()=>{
  const events={},calls=[];let running=false,runId=0,variant='local-vision',servicePrepared=false;
  let settings={provider:'openai-compatible',model:'local-vision',baseUrl:'http://localhost:8000/v1',openCodeSync:false};
  const catalog=[{id:'openrouter',name:'OpenRouter',description:'Mock provider',defaultModel:'test-vision',defaultBaseUrl:'https://openrouter.ai/api/v1',auth:'api-key',available:true},{id:'openai-compatible',name:'Local AI',description:'Mock local server',defaultModel:'local-vision',defaultBaseUrl:'http://localhost:8000/v1',auth:'optional',available:true},{id:'chatgpt',name:'ChatGPT',description:'Mock Codex',defaultModel:'',defaultBaseUrl:null,auth:'codex',available:true}];
  const event=(name,payload)=>{if(name==='freefall:state'&&['error','exited'].includes(payload.status))running=false;for(const cb of events[name]||[])cb({payload})};
  window.__test={calls,event,getRunId:()=>runId,changeConfig:()=>{variant='new-vision'}};const assertApproved=args=>{if(args.approved!==true)throw Error('Missing explicit approval')};
  window.__TAURI__={core:{invoke:async(name,args={})=>{
   calls.push({name,model:args.settings?.model||null,hasKey:Boolean(args.apiKey),request:args.request?{mode:args.request.mode,seconds:args.request.seconds}:null});
   switch(name){
    case 'provider_catalog':return catalog;
    case 'opencode_service_status':return{available:true,ready:servicePrepared,version:servicePrepared?'2.6.7':null};
    case 'prepare_opencode_service':assertApproved(args);servicePrepared=true;return{version:'2.6.7',found:true,source:'Synthetic OpenCode',profiles:[{id:'openai-compatible',name:'Local AI',model:variant,reference:'local/'+variant,originalProvider:'local',originalModel:variant,serviceAvailable:true,vision:true}],warnings:[]};
    case 'disconnect_opencode_service':servicePrepared=false;return{};
    case 'provider_settings':return settings;
    case 'save_provider_settings':settings=args.settings;return settings;
    case 'discover_models':if(args.settings.provider==='openrouter')throw Error('Provider rejected access. Check the API key and account permissions.');return {models:[{id:'local-vision',name:'Local Vision'},{id:'local-text',name:'Local Text'},{id:'local-vision-pro',name:'Local Vision Pro'}],count:3,message:'Catalog endpoint reached. Image input capability still needs to be verified before running a task.'};
    case 'preview_opencode_import':return {found:true,source:'Synthetic OpenCode configuration',profiles:[{id:'openai-compatible',name:'Local AI',model:variant,baseUrl:'http://localhost:8000/v1',auth:'optional',available:true}],warnings:[]};
    case 'apply_opencode_profile':settings={provider:args.profile.id,model:args.profile.model,baseUrl:args.profile.baseUrl,openCodeSync:true};return settings;
    case 'engine_status':return {available:true,running,version:'0.3.1',platform:'linux',displaySession:'x11',displayAvailable:true,brainConnection:'idle',message:'Mock engine'};
    case 'configure_shortcut':return {registered:false,message:'Mock X11 shortcut'};
    case 'start_task':running=true;runId++;event('freefall:state',{runId,status:'starting',message:'Synthetic starting'});return {runId};
    case 'stop_task':running=false;event('freefall:state',{runId,status:'exited',message:'Synthetic stopped'});return {};
    default:return {};
   }
  }},event:{listen:async(name,cb)=>{(events[name]??=[]).push(cb);return ()=>{}},emit:async()=>{}}};
 });
 const errors=[];p.on('pageerror',e=>errors.push(String(e)));
 const nav=async name=>p.locator('.nav [data-nav='+name+']').click();
 const local=async key=>p.evaluate(k=>JSON.parse(localStorage.getItem(k)||'[]'),key);
 const calls=name=>p.evaluate(n=>window.__test.calls.filter(x=>x.name===n).length,name);
 const confirm=async()=>{await p.locator('#dialog-confirm').click();await p.waitForFunction(()=>!document.querySelector('#dialog').open);await p.waitForTimeout(120)};
 await p.goto('file://'+path.resolve('ui/index.html'));await p.waitForFunction(()=>document.querySelector('#rail-status').textContent==='Engine available');
 await nav('models');await p.locator('#provider-model').fill('');await p.locator('#discover-models').click();assert.equal(await calls('discover_models'),0);await confirm();await p.waitForSelector('[data-discovery-index]');assert.equal(await calls('discover_models'),1);assert.equal(await calls('start_task'),0);
 await p.locator('#discovery-search').fill('pro');assert.equal(await p.locator('[data-discovery-index]').count(),1);await p.waitForTimeout(200);await p.screenshot({path:'screenshots/model-discovery.png'});await p.locator('[data-discovery-index]').click();assert.equal(await p.locator('#provider-model').inputValue(),'local-vision-pro');await p.locator('#save-provider').click();
 await p.locator('[data-provider=openrouter]').click();await p.locator('#provider-key').fill('SYNTHETIC_KEY');await p.locator('#discover-models').click();await confirm();await p.waitForSelector('.discovery-result .inline-error');assert((await p.locator('.discovery-result').innerText()).includes('rejected access'));assert.equal(await calls('start_task'),0);
 await nav('opencode');await p.locator('#opencode-sync').waitFor({state:'visible'});assert.equal(await p.locator('#opencode-profile-search,.import-result,[data-import],#watch-opencode').count(),0);await p.locator('#opencode-sync').click();assert.match(await p.locator('#dialog-title').textContent(),/Connect OpenCode\?/);assert.equal(await calls('prepare_opencode_service'),0);await confirm();await p.waitForFunction(()=>document.querySelector('#opencode-sync')?.checked);assert.equal(await calls('prepare_opencode_service'),1);assert.equal(await calls('apply_opencode_profile'),0);await p.evaluate(()=>window.__test.changeConfig());assert.equal(await calls('apply_opencode_profile'),0);await p.locator('#opencode-sync').uncheck();await p.waitForFunction(()=>window.__test.calls.some(x=>x.name==='disconnect_opencode_service'));assert.equal(await calls('apply_opencode_profile'),0);await nav('models');await p.locator('#provider-model').fill('new-vision');await p.locator('#save-provider').click();assert.equal(await p.locator('#provider-model').inputValue(),'new-vision');
 await nav('task');await p.locator('#prompt').fill('First example task');await p.locator('#enqueue-draft').click();await confirm();assert.equal((await local('freefall.taskQueue')).length,1);await p.locator('.new-button').click();await p.locator('#prompt').fill('Second example task');await p.locator('#enqueue-draft').click();await confirm();assert.equal((await local('freefall.taskQueue')).length,2);
 await p.locator('.new-button').click();await nav('queue');await p.locator('[data-queue-up]').last().click();assert.equal((await local('freefall.taskQueue'))[0].text,'Second example task');await p.waitForTimeout(180);await p.screenshot({path:'screenshots/task-queue.png'});
 await p.locator('#review-next').click();await p.waitForFunction(()=>document.querySelector('#prompt')?.value==='Second example task');assert.equal(await calls('start_task'),0);assert(await p.locator('.queued-indicator').isVisible());await p.locator('#start-task').click();await p.locator('#dialog [value=cancel]').last().click();await p.waitForTimeout(150);assert.equal((await local('freefall.taskQueue')).length,2);
 await p.locator('#start-task').click();await confirm();await p.waitForFunction(()=>window.__test.getRunId()===1);assert.equal(await calls('start_task'),1);assert.equal((await local('freefall.taskQueue')).length,1);
 await nav('queue');assert(await p.locator('#review-next').isDisabled());await p.locator('#stop-global').click();await p.waitForFunction(()=>document.querySelector('#stop-global').classList.contains('hidden'));
 await p.keyboard.press('Control+k');assert(await p.locator('#command-dialog').isVisible());await p.locator('#command-search').fill('queue');await p.waitForTimeout(180);await p.screenshot({path:'screenshots/quick-commands.png'});await p.keyboard.press('ArrowDown');await p.keyboard.press('Enter');assert(!await p.locator('#command-dialog').isVisible());assert.equal(await calls('start_task'),1);
 await nav('queue');await p.reload();await p.waitForFunction(()=>document.querySelector('#rail-status').textContent==='Engine available');await nav('queue');assert.equal(await p.locator('[data-review-queue]').count(),1);assert.equal((await local('freefall.taskQueue'))[0].text,'First example task');
 await p.locator('[data-remove-queue]').click();await confirm();assert.equal((await local('freefall.taskQueue')).length,0);
 await nav('opencode');assert(!await p.locator('#opencode-sync').isChecked());assert.equal(await p.locator('#watch-opencode').count(),0);
 assert.deepEqual(errors,[]);
 console.log('Catalog request confirmation, model filter/selection/error, explicit service connect/disconnect and manual model configuration, queue ordering/persistence/manual consume, command palette, active lock and cancellation all passed.');
 }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
