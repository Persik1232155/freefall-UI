const {chromium}=require('playwright');
const assert=require('node:assert/strict');
const fs=require('node:fs'),path=require('node:path');
const languages=['en','es','fr','pt-BR','ru','de','id','tr','vi','it'];
const dictionaries=Object.fromEntries(languages.map(id=>[id,JSON.parse(fs.readFileSync(path.join(__dirname,'locales',id+'.json'),'utf8'))]));
(async()=>{
 const browser=await chromium.launch({executablePath:process.env.FREEFALL_CHROME||'/usr/bin/chromium',headless:true,chromiumSandbox:true});
 const p=await browser.newPage({viewport:{width:1240,height:810},locale:'en-US',reducedMotion:'reduce'}),errors=[];
 p.on('pageerror',e=>errors.push(String(e)));
 await p.addInitScript(()=>{
  const model={provider:'openai-compatible',model:'Assistant',baseUrl:'http://localhost:8000/v1',openCodeSync:false};
  const config={model,mode:'dry-run',scope:'screen',target:'',seconds:60,maxWidth:1280};
  localStorage.setItem('freefall.savedTasks',JSON.stringify([{id:'s1',text:'Assistant',name:'Preferences',config,created:'2026-12-15T12:00:00Z'}]));
  localStorage.setItem('freefall.preferences',JSON.stringify({...JSON.parse(localStorage.getItem('freefall.preferences')||'{}'),theme:'light',motion:false}));
  let running=false;const handlers={};window.__mock={calls:[],emit:(event,payload)=>(handlers[event]||[]).forEach(fn=>fn({payload}))};
  window.__TAURI__={core:{invoke:async(command,args={})=>{window.__mock.calls.push(command);switch(command){
   case 'provider_catalog':return [{id:'openai-compatible',name:'OpenAI compatible',description:'Raw provider description',defaultModel:'Assistant',defaultBaseUrl:model.baseUrl,auth:'optional',available:true}];
   case 'provider_settings':return model;
   case 'engine_status':return {available:true,running,platform:'linux',version:'0.3.1',message:'Assistant',displaySession:'x11'};
   case 'configure_shortcut':return {registered:false,message:'Preferences'};
   case 'start_task':running=true;return {runId:1};
   case 'answer_consent':running=false;return {};
   default:return {};
  }}},event:{listen:async(name,fn)=>{(handlers[name]??=[]).push(fn);return ()=>{}},emit:async(name,payload)=>window.__mock.emit(name,payload)}};
 });
 await p.goto('file://'+path.resolve('ui/index.html'));await p.waitForFunction(()=>document.querySelector('#rail-status')?.textContent==='Engine available');
 await p.locator('#prompt').fill('Assistant');
 const nav=async id=>p.locator('.nav [data-nav='+id+']').click();
 const value=selector=>p.locator(selector).textContent().then(s=>s.trim());
 const routes={task:'Assistant',activity:'Activity',saved:'Saved tasks',queue:'Queue',models:'Models & providers',opencode:'OpenCode sync',settings:'Preferences',data:'Data & storage',diagnostics:'Diagnostics'};
 for(const id of languages){
  await nav('settings');assert.deepEqual(await p.locator('#language option').evaluateAll(nodes=>nodes.map(x=>x.value)),languages);
  await p.locator('#language').selectOption(id);
  const d=dictionaries[id],tr=k=>d[k];
  assert.equal(await p.locator('html').getAttribute('lang'),id);
  assert.equal(await p.evaluate(()=>JSON.parse(localStorage.getItem('freefall.preferences')).language),id);
  assert.equal(await value('.nav [data-nav=task]'),tr('Assistant'));assert.equal(await value('.page-title'),tr('Make it yours'));
  assert.equal(await p.locator('#language').getAttribute('aria-label'),tr('Language'));
  for(const [route,title] of Object.entries(routes)){
   await nav(route);assert.equal(await value('.view-head h2'),tr(title),id+' / '+route);
   if(route==='task'){
    assert.equal(await p.locator('#prompt').inputValue(),'Assistant');assert.equal(await p.locator('#prompt').getAttribute('placeholder'),tr('Ask Freefall to do something…'));
    assert.equal(await value('.empty-task h1'),tr('What can I help you with?'));
   }
   if(route==='saved')assert.equal(await value('[data-flip-id=saved-s1] strong'),'Preferences');
   if(route==='models')assert.equal(await p.locator('#provider-model').inputValue(),'Assistant');
   if(route==='diagnostics')assert.equal((await p.locator('.standard-inner .setting-row p').first().textContent()).trim(),'Assistant');
  }
  await p.keyboard.press('Control+k');assert(await p.locator('#command-dialog').isVisible());
  await p.locator('#command-search').fill(tr('New task'));assert(await p.locator('#command-results button').count()>0);await p.keyboard.press('Escape');
 }
 await nav('settings');await p.locator('#language').selectOption('ru');await nav('task');
 await p.locator('#start-task').click();assert.equal(await value('#dialog-title'),dictionaries.ru['Start task?']);await p.locator('#dialog-confirm').click();
 await p.waitForFunction(()=>window.__mock.calls.includes('start_task'));
 await p.evaluate(()=>window.__mock.emit('freefall:consent',{runId:1,question:'Assistant'}));
 await p.waitForFunction(()=>document.querySelector('#dialog').open);assert.equal(await value('#dialog-title'),dictionaries.ru['Screen sharing consent']);assert.equal(await value('#dialog-body'),'Assistant');
 await p.locator('#dialog-confirm').click();await p.evaluate(()=>window.__mock.emit('freefall:output',{runId:1,text:'Preferences'}));assert.equal(await value('#run-output'),'Preferences');
 await p.evaluate(()=>window.__mock.emit('freefall:state',{runId:1,status:'error',message:'Assistant'}));assert.equal(await value('.run-message'),'Assistant');
 assert.equal(await p.evaluate(()=>JSON.parse(localStorage.getItem('freefall.preferences')).language),'ru');await p.reload();await p.waitForFunction(()=>document.documentElement.lang==='ru');assert.equal(await p.locator('html').getAttribute('lang'),'ru');
 for(const id of languages){
  const overlay=await browser.newPage({locale:'en-US',reducedMotion:'reduce'});
  await overlay.addInitScript(id=>{localStorage.setItem('freefall.preferences',JSON.stringify({language:id}));const handlers={};window.__mock={emit:(event,payload)=>(handlers[event]||[]).forEach(fn=>fn({payload}))};window.__TAURI__={core:{invoke:async()=>({running:true,phase:'awaiting-consent'})},event:{listen:async(name,fn)=>{(handlers[name]??=[]).push(fn);return ()=>{}}}}},id);
  await overlay.goto('file://'+path.resolve('ui/overlay.html'));await overlay.waitForFunction(()=>document.querySelector('.island').dataset.phase==='awaiting-consent');
  assert.equal(await overlay.locator('html').getAttribute('lang'),id);assert.equal(await overlay.locator('#session-status').textContent(),dictionaries[id]['Waiting for your consent']);assert.equal(await overlay.locator('#stop span').textContent(),dictionaries[id].Stop);
  await overlay.evaluate(()=>window.__mock.emit('freefall:language','es'));assert.equal(await overlay.locator('html').getAttribute('lang'),'es');assert.equal(await overlay.locator('#session-status').textContent(),dictionaries.es['Waiting for your consent']);await overlay.close();
 }
 for(const [locale,expected] of [['es-MX','es'],['pt-PT','pt-BR'],['ja-JP','en']]){
  const page=await browser.newPage({locale});await page.goto('file://'+path.resolve('ui/index.html'));await page.waitForFunction(id=>document.documentElement.lang===id,expected);assert.equal(await page.locator('html').getAttribute('lang'),expected);await page.close();
 }
 assert.deepEqual(errors,[]);await browser.close();console.log('10 locales: dynamic routes, static rail, language preference, overlay sync, local browser defaults, localized command search, exact prompt/model/output/consent/raw error preserved.');
})().catch(error=>{console.error(error);process.exit(1)});
