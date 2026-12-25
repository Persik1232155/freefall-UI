const {chromium}=require('playwright');
const fs=require('node:fs');
const path=require('node:path');
(async()=>{
const browser=await chromium.launch({executablePath:process.env.FREEFALL_CHROME,headless:true,chromiumSandbox:true,ignoreDefaultArgs:['--hide-scrollbars']});
const phase=process.argv[2]||'localization',out=process.env.FREEFALL_AUDIT_DIR||path.resolve('screenshots',phase);fs.mkdirSync(out,{recursive:true});
const pages=['task','activity','saved','queue','models','opencode','settings','data','diagnostics'];
const reports=[];
const requested=process.env.FREEFALL_AUDIT_LOCALES?.split(',')||['en','es','fr','pt-BR','ru','de','id','tr','vi','it'];
for(const lang of requested)for(const [width,theme] of [[1240,'light'],[740,'dark']]){
 const p=await browser.newPage({viewport:{width,height:width===1240?810:580},deviceScaleFactor:1,reducedMotion:'reduce',locale:lang});
 const errors=[];p.on('pageerror',e=>errors.push(String(e))); await p.route('**/*',r=>r.request().url().startsWith('file:')?r.continue():r.abort());
 await p.addInitScript(({theme,lang})=>{
  const model={provider:'openrouter',model:'anthropic/claude-haiku-5.5',baseUrl:'https://openrouter.ai/api/v1',openCodeSync:false};
  const localModel={provider:'openai-compatible',model:'local/vision-workspace-model',baseUrl:'http://localhost:8000/v1',openCodeSync:false};
  const cfg={model,mode:'dry-run',scope:'screen',target:'',seconds:60,maxWidth:1280};
  const background={...cfg,model:localModel,mode:'background',scope:'app',target:'Quarterly planning spreadsheet and reconciliation workbook',seconds:120};
  const tasks=[{id:'one',name:'Review the quarterly planning spreadsheet',tag:'Office',pinned:true,text:'Review the quarterly planning spreadsheet and summarize the discrepancies.',config:background,created:'2026-12-24T11:35:00Z'},{id:'two',name:'Organize meeting notes into decisions and follow-up tasks',tag:'Planning',text:'Turn the meeting notes into a list of decisions and follow-up tasks.',config:cfg,created:'2026-12-24T10:25:00Z'},{id:'three',name:'Compare current invoice totals with the previous month',tag:'Finance',text:'Compare current invoice totals with the previous month.',config:cfg,created:'2026-12-23T09:10:00Z'}];
  for(const [key,val] of Object.entries({'freefall.preferences':{theme,language:lang,retainHistory:true,motion:false,hotkey:'ctrl-shift-space'},'freefall.savedTasks':tasks,'freefall.taskQueue':tasks,'freefall.taskHistory':tasks.map((x,i)=>({...x,status:['finished','error','finished'][i],durationMs:46000+i*20000,ended:x.created,exitCode:i===1?1:0})),'freefall.modelProfiles':[{id:'p1',model},{id:'p2',model:localModel}]})) localStorage.setItem(key,JSON.stringify(val));
  const profiles=[{id:'openrouter',name:'OpenRouter',model:'anthropic/claude-haiku-5.5',baseUrl:'https://openrouter.ai/api/v1',auth:'api-key',available:true},{id:'openai-compatible',name:'Local inference',model:'local/very-long-vision-capable-model-for-workspace-automation',baseUrl:'http://localhost:8000/v1',auth:'optional',available:true},{id:'gemini',name:'Gemini',model:'gemini-3.8-flash',baseUrl:'https://generativelanguage.googleapis.com/v1beta',auth:'api-key',available:true}];
  window.__TAURI__={core:{invoke:async(name,args={})=>{switch(name){case 'provider_catalog':return window.eval('defaultCatalog');case 'provider_settings':return model;case 'engine_status':return {available:true,running:false,version:'0.3.1',platform:'linux',displaySession:'x11',displayAvailable:true,brainConnection:'idle',message:'Mock bundled engine ready'};case 'configure_shortcut':return {registered:false,message:'Global shortcut cannot be registered on this mock display.'};case 'preview_opencode_import':return {found:true,source:'Synthetic local OpenCode configuration',profiles,warnings:[]};case 'verify_engine_integrity':return {available:true,message:'Synthetic integrity result'};default:return {};}}},event:{listen:async()=>()=>{},emit:async()=>{}}};
 },{theme,lang});
 await p.goto('file://'+path.resolve('ui/index.html'));await p.evaluate(()=>document.fonts.ready);await p.waitForTimeout(100);await p.waitForFunction(lang=>document.documentElement.lang===lang,lang);
 const langout=path.join(out,lang);fs.mkdirSync(langout,{recursive:true});
 for(const name of pages){
  await p.locator('.nav [data-nav='+name+']').click();await p.evaluate(()=>document.fonts.ready);await p.waitForTimeout(70);
  if(name==='opencode'){await p.locator('#opencode-profile-search').waitFor({state:'visible'});await p.waitForTimeout(100)}
  const report=await p.evaluate(()=>{
   const main=document.querySelector('#main'); const overflow=[];const outer=document.querySelector('.shell');
   for(const e of outer.querySelectorAll('.rail,.nav,.statusbar,.rail-foot,.new-button,.standard-scroll,.provider-detail,.provider-list,.task-space,.workspace-list,.workspace-row,.workspace-row-actions,.view-head,.head-actions,.setting-row,.field-inline,.import-result,.composer,.composer-bottom,.composer-controls,.group-bottom,.group-header,.discovery-tools,.statusbar,.palette-grid')){
    const r=e.getBoundingClientRect();if(!r.width||!r.height)continue;
    if(e.scrollWidth>e.clientWidth+2)overflow.push({el:e.className,w:e.clientWidth,scroll:e.scrollWidth,text:e.innerText?.trim().slice(0,55)});
   }
   const controls=[...outer.querySelectorAll('button,select')].filter(e=>e.getBoundingClientRect().width>0).map(e=>{const r=e.getBoundingClientRect(), parent=e.closest('.standard-scroll,.provider-detail,.provider-list,.task-space,.view-head');const a=parent?.getBoundingClientRect();return {el:e.id||e.className,text:e.innerText?.slice(0,80),left:Math.round(r.left),right:Math.round(r.right),parentLeft:Math.round(a?.left||0),parentRight:Math.round(a?.right||innerWidth),w:e.clientWidth,scroll:e.scrollWidth}}).filter(x=>x.left<x.parentLeft-2||x.right>x.parentRight+2||x.scroll>x.w+2);
   const selects=[...main.querySelectorAll('select')].map(e=>{const cs=getComputedStyle(e);return {id:e.id,appearance:cs.appearance,background:cs.backgroundColor,pr:cs.paddingRight,rect:e.getBoundingClientRect().toJSON()}});
   return {overflow,controls,selects,canvas:getComputedStyle(document.body).backgroundColor};
  });
  reports.push({lang,width,theme,name,...report});
  if(process.env.FREEFALL_AUDIT_SCREENSHOTS!=='0')await p.screenshot({path:`${langout}/${width}-${theme}-${name}.png`});
  if(['settings','models','data','diagnostics','opencode'].includes(name)){
    await p.evaluate(()=>{const e=document.querySelector('.standard-scroll,.provider-detail');if(e)e.scrollTop=e.scrollHeight});await p.waitForTimeout(50);if(process.env.FREEFALL_AUDIT_SCREENSHOTS!=='0')await p.screenshot({path:`${langout}/${width}-${theme}-${name}-bottom.png`});
  }
  if(name==='task'){await p.locator('.task-settings-button').click();await p.waitForTimeout(100);if(process.env.FREEFALL_AUDIT_SCREENSHOTS!=='0')await p.screenshot({path:`${langout}/${width}-${theme}-task-drawer.png`});await p.locator('.task-settings-button').click();}
 }
 reports.push({lang,width,theme,errors});console.log(lang,width,theme,'finished',errors.length,'page errors');await p.close();
}
fs.writeFileSync(path.join(out,'metrics.json'),JSON.stringify(reports,null,2));await browser.close();console.log('captured',reports.length,'report entries',out);
})().catch(e=>{console.error(e);process.exit(1)});
