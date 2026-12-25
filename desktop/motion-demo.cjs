const {chromium}=require('playwright');
const fs=require('node:fs');
const path=require('node:path');
(async()=>{
 const dir=path.resolve(process.env.FREEFALL_CAPTURE||'motion-capture');fs.mkdirSync(dir,{recursive:true});
 const browser=await chromium.launch({executablePath:process.env.FREEFALL_CHROME||'/usr/bin/chromium',headless:true,chromiumSandbox:true});
 const p=await browser.newPage({viewport:{width:1240,height:810}});
 await p.addInitScript(()=>{const model={provider:'openrouter',model:'test-vision',baseUrl:'https://openrouter.ai/api/v1',openCodeSync:false};const config={model,mode:'dry-run',scope:'screen',target:'',seconds:60,maxWidth:1280};localStorage.setItem('freefall.taskQueue',JSON.stringify(['Review the spreadsheet','Inspect the open application','Summarize the document'].map((text,i)=>({id:'demo-'+i,text,config,created:'2026-12-15T12:00:00Z'}))));localStorage.setItem('freefall.preferences',JSON.stringify({theme:'light',motion:true}))});
 await p.goto('file://'+path.resolve('ui/index.html'));await p.evaluate(()=>document.fonts.ready);
 const cdp=await p.context().newCDPSession(p),frames=[];
 cdp.on('Page.screencastFrame',async e=>{const name='frame-'+String(frames.length).padStart(4,'0')+'.jpg';const stamp=e.metadata.timestamp||Date.now()/1000;frames.push({name,stamp});fs.writeFileSync(path.join(dir,name),Buffer.from(e.data,'base64'));await cdp.send('Page.screencastFrameAck',{sessionId:e.sessionId}).catch(()=>{})});
 await cdp.send('Page.startScreencast',{format:'jpeg',quality:90,maxWidth:1240,maxHeight:810,everyNthFrame:1});
 const wait=ms=>p.waitForTimeout(ms),click=async s=>{await p.locator(s).click();await wait(850)};
 await wait(800);await click('.task-settings-button');await click('#run-panel [data-toggle-run-settings]');await click('.nav [data-nav=queue]');await click('[data-queue-down=demo-0]');await p.keyboard.press('Control+k');await wait(850);await p.keyboard.press('Escape');await wait(450);await click('.nav [data-nav=models]');await click('[data-provider=anthropic]');await wait(550);
 await cdp.send('Page.stopScreencast');await wait(100);
 const list=frames.map((f,i)=>"file '"+f.name+"'\nduration "+Math.max(.016,Math.min(1.5,(frames[i+1]?.stamp||f.stamp+.6)-f.stamp)).toFixed(4)).join('\n')+"\nfile '"+frames.at(-1).name+"'\n";fs.writeFileSync(path.join(dir,'frames.txt'),list);console.log(frames.length,'actual browser frames');await browser.close();
})().catch(e=>{console.error(e);process.exit(1)});
