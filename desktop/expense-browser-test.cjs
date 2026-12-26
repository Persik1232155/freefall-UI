const {chromium}=require('playwright');
const assert=require('node:assert/strict');
const path=require('node:path');
(async()=>{
 const browser=await chromium.launch({executablePath:process.env.FREEFALL_CHROME||'/usr/bin/chromium',headless:true,chromiumSandbox:true});
 try {
  for(const locale of ['en','ru']){
   const context=await browser.newContext({viewport:{width:locale==='en'?1240:840,height:810}});
   const p=await context.newPage(),blocked=[],errors=[];
   await context.route('**/*',r=>{if(r.request().url().startsWith('file:')||r.request().url().startsWith('data:'))return r.continue();blocked.push(r.request().url());return r.abort()});
   p.on('pageerror',e=>errors.push(String(e)));
   await p.addInitScript(locale=>{
    const calls=[],events={};let next=0;
    window.fixture={calls,emit(name,payload){for(const callback of events[name]||[])callback({payload})}};
    localStorage.setItem('freefall.preferences',JSON.stringify({language:locale,retainHistory:true}));
    const settings={provider:'ollama',model:'synthetic-vision',baseUrl:'http://localhost:11434/v1',openCodeSync:false};
    window.__TAURI__={core:{invoke:async(name,args={})=>{calls.push({name,args});switch(name){case'provider_catalog':return[{id:'ollama',name:'Ollama',description:'Synthetic',defaultModel:'synthetic-vision',defaultBaseUrl:'http://localhost:11434/v1',auth:'optional',available:true}];case'provider_settings':return settings;case'engine_status':return{available:true,desktopBackgroundAvailable:true,running:false,version:'0.3.1',platform:'linux'};case'opencode_service_status':return{available:false,ready:false};case'preview_opencode_import':return{found:false,profiles:[],warnings:[]};case'start_task':return{runId:++next};case'answer_consent':return{};case'stop_task':return{};default:return{};}}},event:{listen:async(name,cb)=>{(events[name]??=[]).push(cb);return()=>{};},emit:async()=>{}}};
   },locale);
   await p.goto('file://'+path.resolve(__dirname,'ui/index.html'));
   await p.waitForFunction(()=>window.fixture.calls.some(x=>x.name==='engine_status')&&document.querySelector('#start-task')&&!document.querySelector('#start-task').disabled===false);
   async function start(id){await p.locator('#prompt').fill('Synthetic expense task '+id);await p.locator('#start-task').click();await p.locator('#dialog-confirm').click();await p.waitForFunction(n=>window.fixture.calls.filter(x=>x.name==='start_task').length===n,id);await p.waitForSelector('#expense-task');await p.evaluate(id=>window.fixture.emit('freefall:state',{runId:id,status:'running'}),id)}
   async function cost(id,snapshot){await p.evaluate(({id,snapshot})=>window.fixture.emit('freefall:cost',{runId:id,snapshot}),{id,snapshot})}
   await start(1);const expected=locale==='en'?'Task cost (USD)':'Расходы задачи (USD)';assert.ok((await p.locator('#expense-strip').innerText()).includes(expected));
   const pending={seq:1,reported:0,estimated:0,unknown:0,pending:1,reportedNano:0,estimatedNano:0};
   await cost(1,pending);assert.match(await p.locator('#expense-task').innerText(),locale==='en'?/Awaiting/:/Ожидание/);
   const exact={seq:2,reported:1,estimated:0,unknown:0,pending:0,reportedNano:1200000,estimatedNano:0};
   await cost(1,exact);const first=await p.locator('#expense-task').innerText();assert.match(first,locale==='en'?/\$0\.0012/:/0,0012/);
   await cost(99,{...exact,reportedNano:990000000});assert.equal(await p.locator('#expense-task').innerText(),first);
   await cost(1,{seq:4,reported:1,estimated:1,unknown:0,pending:0,reportedNano:1200000,estimatedNano:300000});
   assert.match(await p.locator('#expense-task').innerText(),locale==='en'?/≈ \$0\.0015/:/≈.*0,0015/);
   await cost(1,{seq:6,reported:1,estimated:1,unknown:1,pending:0,reportedNano:1200000,estimatedNano:300000});
   assert.match(await p.locator('#expense-task').innerText(),locale==='en'?/Incomplete cost/:/Неполная стоимость/);
   const terminal={seq:8,reported:2,estimated:1,unknown:1,pending:0,reportedNano:1300000,estimatedNano:300000};
   await p.evaluate(snapshot=>window.fixture.emit('freefall:state',{runId:1,status:'exited',exitCode:0,expense:{snapshot,stdoutDrained:true}}),terminal);
   await p.waitForFunction(()=>document.querySelector('#start-task'));
   assert.match(await p.locator('#expense-task').innerText(),locale==='en'?/0\.0016/:/0,0016/);
   await p.locator('.new-button').click();
   assert.match(await p.locator('#expense-session').innerText(),locale==='en'?/0\.0016/:/0,0016/);
   await start(2);await cost(2,{seq:2,reported:1,estimated:0,unknown:0,pending:0,reportedNano:200000,estimatedNano:0});
   assert.match(await p.locator('#expense-session').innerText(),locale==='en'?/0\.0018/:/0,0018/);
   const late={...terminal,seq:10,reported:3,reportedNano:1400000};
   await cost(1,late);await cost(1,late);await cost(1,terminal);
   assert.match(await p.locator('#expense-session').innerText(),locale==='en'?/0\.0019/:/0,0019/);
   assert.equal(await p.evaluate(()=>JSON.parse(localStorage.getItem('freefall.taskHistory'))[0].cost.seq),10);
   assert.match(await p.locator('#expense-task').innerText(),locale==='en'?/0\.0002/:/0,0002/);
   assert.deepEqual(errors,[]);assert.deepEqual(blocked,[]);
   assert.equal(await p.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false);
   if(process.env.EXPENSE_SCREENSHOT_DIR)await p.screenshot({path:path.join(process.env.EXPENSE_SCREENSHOT_DIR,locale+'.png')});
   console.log('PASS actual Chromium mock',locale,'task + session spend, estimate, unknown, stale run and layout');
   await context.close();
  }
 }finally{await browser.close()}
})().catch(err=>{console.error(err);process.exitCode=1});
