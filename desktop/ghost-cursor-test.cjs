const {chromium}=require('playwright');
const assert=require('node:assert/strict');
const path=require('node:path');
(async()=>{
 const browser=await chromium.launch({executablePath:process.env.FREEFALL_CHROME||'/usr/bin/chromium',headless:true,chromiumSandbox:true});
 try{
  const page=await browser.newPage({viewport:{width:48,height:48},deviceScaleFactor:1});
  const errors=[];page.on('pageerror',e=>errors.push(String(e)));
  await page.addInitScript(()=>{const listeners={},sent=[];window.__ghostFixture={listeners,sent};window.__TAURI__={event:{listen:async(name,cb)=>{listeners[name]=cb;return()=>{}},emit:async(name,payload)=>{sent.push({name,payload})}}}});
  await page.goto('file://'+path.resolve('ui/ghost-cursor.html'));
  await page.waitForFunction(()=>window.__ghostFixture.listeners['freefall:ghost-phase']);
  const call=(name,payload)=>page.evaluate(([n,p])=>window.__ghostFixture.listeners[n]({payload:p}),[name,payload]);
  assert.equal(await page.locator('svg').evaluate(e=>getComputedStyle(e).visibility),'hidden');
  await call('freefall:ghost-phase','preview');
  assert.equal(await page.locator('svg').evaluate(e=>getComputedStyle(e).visibility),'visible');
  assert.equal(await page.locator('svg').evaluate(e=>getComputedStyle(e).pointerEvents),'none');
  assert.equal(await page.locator('.ghost-shape').evaluate(e=>e.getAttribute('d').slice(0,4)),'M8 8');
  await page.waitForTimeout(140);assert.equal(await page.locator('.ghost-shape').evaluate(e=>getComputedStyle(e).opacity),'0.83');
  await call('freefall:ghost-phase','applied');await page.waitForTimeout(140);
  const colors={blue:'rgb(133, 173, 205)',fern:'rgb(142, 189, 164)',iris:'rgb(185, 164, 223)',slate:'rgb(173, 183, 195)'};
  for(const [palette,color] of Object.entries(colors)){await call('freefall:palette',palette);await page.waitForTimeout(150);assert.equal(await page.locator('.ghost-shape').evaluate(e=>getComputedStyle(e).fill),color);if(process.env.FREEFALL_GHOST_SHOTS)await page.screenshot({path:path.join(process.env.FREEFALL_GHOST_SHOTS,`${palette}-applied.png`),omitBackground:true})}
  await call('freefall:palette','invalid');assert.equal(await page.locator('html').getAttribute('data-palette'),'slate');
  await call('freefall:ghost-phase','invalid');assert.equal(await page.locator('html').getAttribute('data-phase'),'applied');
  await page.emulateMedia({reducedMotion:'reduce'});await page.waitForFunction(()=>window.__ghostFixture.sent.some(x=>x.name==='freefall:ghost-motion'&&x.payload===false));assert.equal(await page.locator('.ghost-shape').evaluate(e=>getComputedStyle(e).transitionDuration),'0s');
  await call('freefall:ghost-phase','hidden');assert.equal(await page.locator('svg').evaluate(e=>getComputedStyle(e).visibility),'hidden');
  assert.deepEqual(errors,[]);console.log('PASS: independent arrow hotspot, palette, display-only pointer events, hidden by default/clear, invalid event rejection and reduced motion. Synthetic DOM event fixture, not native proof.');
 }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exit(1)});
