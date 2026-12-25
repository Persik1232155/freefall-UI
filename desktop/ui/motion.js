'use strict';
const Motion=(()=>{
 const g=window.gsap,F=window.Flip,media=matchMedia('(prefers-reduced-motion: reduce)');
 if(g&&F)g.registerPlugin(F);
 let lastPage='',lastProvider='',lastDrawer=false,lastRun='',indicator=null,ghost=null,rendering=false;
 const active=new Map();
 const q=(s,r=document)=>r.querySelector(s),all=(s,r=document)=>[...r.querySelectorAll(s)];
 const enabled=()=>!!g&&!media.matches&&!document.hidden&&typeof preferences!=='undefined'&&preferences.motion!==false;
 const rect=e=>e?.getBoundingClientRect();
 function release(e,clean=true){const t=active.get(e);if(t){t.kill();active.delete(e)}if(clean&&e?.isConnected)g.set(e,{clearProps:'transform,clipPath,opacity,willChange'})}
 function tween(e,from,to={},duration=.32){if(!enabled()||!e)return;release(e);g.set(e,{willChange:'transform,clip-path'});let t=g.fromTo(e,from,{...to,duration,ease:'power3.out',overwrite:'auto',onComplete:()=>{active.delete(e);g.set(e,{clearProps:'transform,clipPath,opacity,willChange'})}});active.set(e,t)}
 function removeGhost(){if(ghost){g?.killTweensOf(ghost);release(ghost,false);ghost.remove();ghost=null}}
 function stopAll(){if(!g)return;for(const e of [...active.keys()])release(e);removeGhost();if(F)F.killFlipsOf(all('[data-flip-id]'),true)}
 function navIndicator(animate){const parent=q('.rail-main'),button=q('.nav button.active');if(!g||!parent||!button)return;
  if(!enabled()){if(indicator){g.killTweensOf(indicator);indicator.remove();indicator=null}parent.classList.remove('motion-nav');return}
  const b=rect(button),p=rect(parent),next={x:b.left-p.left,y:b.top-p.top,width:b.width,height:b.height};if(!indicator){indicator=document.createElement('span');indicator.className='motion-selection';indicator.setAttribute('aria-hidden','true');parent.prepend(indicator);parent.classList.add('motion-nav');g.set(indicator,next);return}
  if(animate)g.to(indicator,{...next,duration:.32,ease:'power3.out',overwrite:true});else if(!g.isTweening(indicator))g.set(indicator,next);
 }
 function listState(scope=document){if(!enabled()||!F)return null;const rows=all('[data-flip-id]',scope).filter(e=>e.getClientRects().length);if(!rows.length)return null;return {keys:rows.map(e=>e.dataset.flipId).join('|'),state:F.getState(rows)}}
 function listAfter(before,scope=document){if(!before||!enabled()||!F)return;const rows=all('[data-flip-id]',scope).filter(e=>e.getClientRects().length);if(!rows.length||rows.map(e=>e.dataset.flipId).join('|')===before.keys)return;
  F.from(before.state,{targets:rows,duration:.38,ease:'power3.out',prune:true,absolute:false,scale:false,onEnter:elements=>{for(const e of elements)tween(e,{y:9,clipPath:'inset(0 0 65% 0)'},{y:0,clipPath:'inset(0 0 0 0)'},.24)}});
 }
 function before(page,drawer,provider,runId){rendering=true;const oldMain=q('#main'),split=q('.split'),drawerEl=q('#run-panel:not([hidden])'),changed=lastPage!==page,drawerChange=!changed&&lastDrawer!==drawer;
  const state={page:lastPage,provider:lastProvider,drawer:lastDrawer,run:lastRun,changed,drawerChange,layout:[],rows:null,closing:null};
  if(enabled()&&lastPage){
   if(drawerChange){for(const selector of ['.empty-task','.composer-wrap','.run-transcript']){const el=q(selector);if(el)state.layout.push({selector,box:rect(el)})}
    if(!drawer&&drawerEl&&split){state.closing=drawerEl.cloneNode(true);state.closing.removeAttribute('id');state.closing.querySelectorAll('[id]').forEach(x=>x.removeAttribute('id'));state.closing.setAttribute('aria-hidden','true');state.closing.inert=true;state.closing.classList.add('motion-drawer-exit')}
   }
   if(!changed&&!drawerChange&&['saved','queue','activity'].includes(page))state.rows=listState(oldMain);
  }
  for(const e of [...active.keys()])if(oldMain?.contains(e))release(e,false);
  removeGhost();lastPage=page;lastProvider=provider;lastDrawer=drawer;lastRun=runId||'';return state;
 }
 function reveal(e,direction=1,mask=true){if(!e)return;const inset=direction>0?'inset(0 0 0 14px)':'inset(0 14px 0 0)';tween(e,mask?{x:22*direction,clipPath:inset}:{x:22*direction},mask?{x:0,clipPath:'inset(0 0 0 0)'}:{x:0},.33)}
 function after(state,page,drawer,provider,runId,isActive){rendering=false;navIndicator(state.changed&&!!state.page);if(!enabled()||!state.page)return;
  const order=['task','activity','saved','queue','models','opencode','settings','data','diagnostics'];
  if(state.changed){const direction=order.indexOf(page)>=order.indexOf(state.page)?1:-1;const surface=page==='models'?q('.provider-detail'):page==='task'?(isActive?q('.transcript-prompt'):q('.empty-task')):q('.standard-scroll');reveal(surface,direction,page!=='task');return}
  if(state.drawerChange&&page==='task'){for(const item of state.layout){const e=q(item.selector),b=rect(e);if(!b)continue;const x=item.box.left-b.left,y=item.box.top-b.top;if(Math.abs(x)>1||Math.abs(y)>1)tween(e,{x,y},{x:0,y:0},.36)}
   if(drawer){const panel=q('#run-panel');q('.split').scrollLeft=0;tween(panel,{x:Math.min(280,panel.offsetWidth*.85)},{x:0},.38)}
   else if(state.closing){ghost=state.closing;q('.split')?.append(ghost);const e=ghost;g.to(e,{x:e.offsetWidth+20,duration:.24,ease:'power2.in',onComplete:()=>{e.remove();if(ghost===e)ghost=null}})}
   return;
  }
  if(page==='models'&&state.provider&&state.provider!==provider){reveal(q('.provider-detail'),1);return}
  if(page==='task'&&runId&&state.run!==runId){const prompt=q('.transcript-prompt');tween(prompt,{y:12,clipPath:'inset(50% 0 0 0 round 15px)'},{y:0,clipPath:'inset(0 0 0 0 round 15px)'},.28);return}
  if(state.rows)listAfter(state.rows,q('#main'));
 }
 function dialog(e){if(!enabled()||!e)return;tween(e,{y:-18,scale:.96,clipPath:'inset(0 3% 12% 3% round 21px)'},{y:0,scale:1,clipPath:'inset(0 0 0 0 round 21px)'},.31)}
 function settingsChanged(){stopAll();if(indicator&&g)g.killTweensOf(indicator);navIndicator(false)}
 media.addEventListener('change',settingsChanged);
 window.addEventListener('resize',()=>{if(indicator&&g)g.killTweensOf(indicator);navIndicator(false)});
 document.addEventListener('visibilitychange',settingsChanged);
 return {before,after,listState:scope=>rendering?null:listState(scope),listAfter:(state,scope)=>{if(!rendering)listAfter(state,scope)},dialog,settingsChanged,enabled};
})();
