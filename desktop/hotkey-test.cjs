const {chromium}=require('playwright');
const assert=require('node:assert/strict');
const path=require('node:path');
(async()=>{
 const browser=await chromium.launch({executablePath:process.env.FREEFALL_CHROME||'/usr/bin/chromium',headless:true,chromiumSandbox:true});
 const page=await browser.newPage({viewport:{width:1240,height:810}});
 const errors=[];page.on('pageerror',e=>errors.push(String(e)));
 await page.addInitScript(()=>{
  const calls=[],model={provider:'openrouter',model:'test-vision',baseUrl:'https://openrouter.ai/api/v1',openCodeSync:false};
  window.__testCalls=calls;window.__TAURI__={core:{invoke:async(name,args={})=>{
   calls.push({name,args});
   if(name==='provider_catalog')return [{id:'openrouter',name:'OpenRouter',description:'Mock provider',defaultModel:'test-vision',defaultBaseUrl:'https://openrouter.ai/api/v1',auth:'api-key',available:true}];
   if(name==='provider_settings')return model;
   if(name==='engine_status')return {available:true,running:false,version:'0.3.1',platform:'linux',displaySession:'wayland',displayAvailable:true,brainConnection:'idle'};
   if(name==='preview_opencode_import')return {found:false,profiles:[],warnings:[]};
   if(name==='configure_shortcut')return {binding:args.binding,hyprland:true,registered:args.allowHyprland&&args.binding!=='off',message:args.binding==='off'?'Global shortcut disabled.':args.allowHyprland?'Hyprland shortcut registered. Press again to stop an active task.':'Enable the shortcut for this Hyprland session.'};
   return {};
  }},event:{listen:async()=>()=>{}}};
 });
 try{
  await page.goto('file://'+path.resolve('ui/index.html'));
  await page.waitForFunction(()=>window.__testCalls.some(x=>x.name==='configure_shortcut'));
  const last=()=>page.evaluate(()=>window.__testCalls.filter(x=>x.name==='configure_shortcut').at(-1)?.args);
  assert.deepEqual(await last(),{binding:'ctrl-shift-space',allowHyprland:false});
  await page.locator('.nav [data-nav=settings]').click();
  await page.locator('#enable-hyprland-shortcut').click();
  await page.waitForFunction(()=>document.querySelector('#hotkey-status')?.textContent.includes('registered'));
  assert.deepEqual(await last(),{binding:'ctrl-shift-space',allowHyprland:true});
  await page.locator('#hotkey').selectOption('ctrl-space');
  await page.waitForFunction(()=>window.__testCalls.filter(x=>x.name==='configure_shortcut').at(-1)?.args.binding==='ctrl-space');
  assert.deepEqual(await last(),{binding:'ctrl-space',allowHyprland:true});
  await page.reload();await page.waitForFunction(()=>window.__testCalls.some(x=>x.name==='configure_shortcut'));
  assert.deepEqual(await last(),{binding:'ctrl-space',allowHyprland:true});
  await page.locator('.nav [data-nav=settings]').click();await page.locator('#use-hyprland-ctrl-shift-space').click();await page.waitForFunction(()=>window.__testCalls.filter(x=>x.name==='configure_shortcut').at(-1)?.args.binding==='ctrl-shift-space');assert.deepEqual(await last(),{binding:'ctrl-shift-space',allowHyprland:true});assert.equal(await page.locator('#use-hyprland-ctrl-shift-space').count(),0);
  await page.locator('#hotkey').selectOption('off');
  await page.waitForFunction(()=>document.querySelector('#hotkey-status')?.textContent.includes('disabled'));
  assert.deepEqual(await last(),{binding:'off',allowHyprland:false});
  assert.equal(await page.locator('#enable-hyprland-shortcut').count(),0);
  assert.deepEqual(errors,[]);
  console.log('Hyprland shortcut UI: default Ctrl+Shift+Space, explicit opt-in, existing Ctrl+Space choice retained on reload and explicit disable verified.');
 }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exit(1)});
