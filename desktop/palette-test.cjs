const {chromium}=require('playwright');
const assert=require('node:assert/strict');
const path=require('path');
(async()=>{
 const browser=await chromium.launch({executablePath:process.env.FREEFALL_CHROME||'/usr/bin/chromium',headless:true,chromiumSandbox:true});
 const p=await browser.newPage({viewport:{width:1240,height:810}});
 const errors=[];p.on('pageerror',e=>errors.push(String(e)));
 await p.goto('file://'+path.resolve('ui/index.html'));
 assert.equal(await p.locator('html').getAttribute('data-palette'),'blue');
 assert.equal(await p.locator('.titlebar-space').innerText(),'');assert.equal(await p.locator('.app-mark').count(),0);
 await p.locator('.nav [data-nav=settings]').click();
 assert.equal(await p.locator('.palette-option').count(),4);
 await p.locator('#theme').selectOption('dark');
 const names=['blue','fern','iris','slate'];
 const expected=['#DBF3FF','#E2F7EC','#F1E9FF','#F2F4F7'];
 for(let i=0;i<names.length;i++){
  await p.locator('[data-palette-switch='+names[i]+']').click();
  assert.equal(await p.locator('html').getAttribute('data-palette'),names[i]);
  assert.equal(await p.locator('html').evaluate(e=>getComputedStyle(e).getPropertyValue('--tone-100').trim()),expected[i]);
  assert.equal(await p.locator('html').evaluate(e=>getComputedStyle(e).backgroundColor),'rgb(0, 0, 0)');
  assert.equal(await p.locator('[data-palette-switch='+names[i]+']').getAttribute('aria-pressed'),'true');
  assert.equal(await p.locator('[data-swatches='+names[i]+'] i').count(),6);
  if(names[i]==='blue'){await p.waitForTimeout(180);await p.screenshot({path:'screenshots/palettes-dark.png'});}
  else{
   await p.locator('.nav [data-nav=task]').click();await p.waitForTimeout(180);await p.screenshot({path:'screenshots/palette-'+names[i]+'-dark.png'});
   await p.locator('.nav [data-nav=settings]').click();
  }
 }
 await p.reload();assert.equal(await p.locator('html').getAttribute('data-palette'),'slate');
 await p.locator('.nav [data-nav=settings]').click();await p.locator('#theme').selectOption('light');const backgrounds=[];
 for(const name of names){await p.locator('[data-palette-switch='+name+']').click();backgrounds.push(await p.locator('html').evaluate(e=>getComputedStyle(e).backgroundColor));}
 assert.equal(new Set(backgrounds).size,4);assert(backgrounds.every(x=>x!=='rgb(255, 255, 255)'&&x!=='rgb(0, 0, 0)'));
 await p.locator('.nav [data-nav=settings]').click();await p.locator('[data-palette-switch=blue]').click();await p.locator('#theme').selectOption('light');await p.waitForTimeout(180);await p.screenshot({path:'screenshots/palettes-light.png'});
 await p.locator('.nav [data-nav=task]').click();await p.waitForTimeout(180);await p.screenshot({path:'screenshots/assistant.png'});await p.locator('.nav [data-nav=settings]').click();await p.locator('#theme').selectOption('dark');await p.locator('.nav [data-nav=task]').click();await p.waitForTimeout(180);await p.screenshot({path:'screenshots/dark.png'});
 await p.locator('.task-settings-button').click();await p.waitForTimeout(180);await p.screenshot({path:'screenshots/dark-drawer.png'});
 await p.locator('[data-mode=background]').click();await p.locator('#private-target').fill('Synthetic app');assert((await p.locator('#scope-summary').innerText()).includes('Synthetic app'));await p.keyboard.press('Escape');assert(!await p.locator('#run-panel').isVisible());
 await p.locator('.nav [data-nav=models]').click();await p.waitForTimeout(180);await p.screenshot({path:'screenshots/dark-models.png'});
 await p.locator('.nav [data-nav=task]').click();await p.setViewportSize({width:820,height:650});await p.screenshot({path:'screenshots/dark-compact.png'});
 const overlay=await browser.newPage({viewport:{width:420,height:76},deviceScaleFactor:2});
 await overlay.addInitScript(()=>{const events={};window.__mockEvents=events;window.__TAURI__={event:{listen:async(name,fn)=>{events[name]=fn}},core:{invoke:async()=>({running:true,phase:'running'})}}});
 await overlay.goto('file://'+path.resolve('ui/overlay.html'));await overlay.waitForFunction(()=>window.__mockEvents['freefall:palette']);await overlay.evaluate(()=>window.__mockEvents['freefall:palette']({payload:'fern'}));assert.equal(await overlay.locator('html').getAttribute('data-palette'),'fern');await overlay.evaluate(()=>window.__mockEvents['freefall:palette']({payload:'invalid'}));assert.equal(await overlay.locator('html').getAttribute('data-palette'),'fern');await overlay.screenshot({path:'screenshots/palette-fern-overlay-preview.png'});
 assert.deepEqual(errors,[]);await browser.close();
 console.log('Four six-tone palettes, blue default, persistence, black background, drawer and overlay palette event passed.');
})().catch(e=>{console.error(e);process.exitCode=1});
