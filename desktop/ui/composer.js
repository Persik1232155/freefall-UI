'use strict';
const Composer=(()=>{
 const media=matchMedia('(prefers-reduced-motion: reduce)');
 const prompt=()=>document.getElementById('prompt');
 const active=new Set();
 let saved=null,mark=null,base=null,previousValue='',serial=0,lastAt=0,cadence=175,composing=false,compositionTimer,frame=0,scrollX=0,scrollY=0;
 function prepare(cell){
  const id='typing-motion-'+(++serial);
  cell.innerHTML='<svg class="typing-filter" xmlns="http://www.w3.org/2000/svg" aria-hidden="true"><defs><filter id="'+id+'" x="-50%" y="-50%" width="200%" height="200%" color-interpolation-filters="sRGB"><feGaussianBlur stdDeviation="0 0"/></filter></defs></svg><span class="typing-glyph"></span>';
  const letter=cell.querySelector('.typing-glyph'),blur=cell.querySelector('feGaussianBlur');
  letter.style.filter='url(#'+id+')';
  return {cell,letter,blur};
 }
 function hide(item){
  window.gsap?.killTweensOf(item.letter);
  item.blur.setAttribute('stdDeviation','0 0');
  item.cell.hidden=true;active.delete(item);
  if(item!==base)item.cell.remove();
 }
 function stop(){if(frame)cancelAnimationFrame(frame);frame=0;for(const item of active)hide(item);lastAt=0;cadence=175}
 function before(){
  const el=prompt();stop();clearTimeout(compositionTimer);composing=false;
  if(!el)return false;
  saved={value:el.value,start:el.selectionStart,end:el.selectionEnd,direction:el.selectionDirection,scroll:el.scrollTop};
  return document.activeElement===el;
 }
 function sync(el){const measure=el.parentElement.querySelector('.composer-measure');measure.textContent=el.value+'\u200b';return measure}
 function mount(value,focused){
  const el=prompt();if(!el)return;
  mark=el.parentElement.querySelector('.typing-mark');base=prepare(mark);el.value=value;previousValue=value;sync(el);
  if(saved?.value===value){
   if(focused&&!el.disabled)el.focus({preventScroll:true});
   el.setSelectionRange(saved.start,saved.end,saved.direction);el.scrollTop=saved.scroll;
  }
  saved=null;
  el.addEventListener('compositionstart',()=>{composing=true;stop()});
  el.addEventListener('compositionend',()=>{compositionTimer=setTimeout(()=>{composing=false},0)});
  el.addEventListener('scroll',()=>{if(el===prompt()&&active.size&&(el.scrollTop!==scrollY||el.scrollLeft!==scrollX))align(el,el.parentElement.querySelector('.composer-measure'))});
  el.addEventListener('blur',stop);
  el.addEventListener('pointerdown',stop);
  el.addEventListener('keydown',e=>{if(e.ctrlKey||e.metaKey||e.altKey||(Array.from(e.key).length!==1&&e.key!=='Enter'))stop()});
 }
 function placement(el,measure,start,end){
  const range=document.createRange();range.setStart(measure.firstChild,start);range.setEnd(measure.firstChild,end);
  const glyph=range.getBoundingClientRect(),box=el.parentElement.getBoundingClientRect();
  return {x:glyph.left-box.left-el.scrollLeft,y:glyph.top-box.top-el.scrollTop,w:glyph.width,h:glyph.height};
 }
 function visible(el,{x,y,w,h}){return w>=1&&h>=1&&x>=0&&y>=0&&y+h<=el.clientHeight&&x+w<=el.clientWidth}
 function position(item,rect){
  const {x,y,w,h}=rect;
  Object.assign(item.cell.style,{left:x+'px',top:y+'px',width:w+'px',height:h+'px',lineHeight:h+'px'});
  item.rect=rect;
 }
 function align(el,measure){
  scrollX=el.scrollLeft;scrollY=el.scrollTop;
  for(const item of active){
   const next=placement(el,measure,item.start,item.end);
   if(!visible(el,next))hide(item);
   else if(Object.keys(next).some(k=>Math.abs(next[k]-item.rect[k])>.25))position(item,next);
  }
 }
 function input(e){
  const el=e.target,measure=sync(el),insertion=e.inputType==='insertLineBreak'?'\n':e.data,append=insertion&&el.value===previousValue+insertion;previousValue=el.value;
  if(frame)cancelAnimationFrame(frame);frame=0;
  if(!Motion.enabled()||preferences.typingMotion!==true||composing||e.isComposing||!e.isTrusted||!insertion||Array.from(insertion).length!==1||/\p{Mark}/u.test(insertion)||el.selectionStart!==el.selectionEnd||!['insertText','insertLineBreak'].includes(e.inputType)){stop();return}
  const text=insertion,end=el.selectionEnd,start=end-text.length;if(start<0||el.value.slice(start,end)!==text){stop();return}
  if(!append||end!==el.value.length)stop();else align(el,measure);
  const now=performance.now(),gap=lastAt?now-lastAt:Infinity;
  cadence=gap>350?175:cadence*.4+Math.min(175,Math.max(32,gap))*.6;
  lastAt=now;
  if(!text.trim())return;
  const pace=Math.max(0,Math.min(1,(cadence-60)/115));
  const distance=2.2+3.1*pace,opacity=.87-.15*pace,duration=.18+.10*pace,verticalBlur=.28+.27*pace;
  const play=()=>{
   frame=0;if(!el.isConnected||document.activeElement!==el||el.selectionStart!==end||el.selectionEnd!==end||!Motion.enabled()||preferences.typingMotion!==true)return;
   const rect=placement(el,measure,start,end);
   if(!visible(el,rect))return;
   if(active.size>=12)hide(active.values().next().value);
   let item=base;
   if(active.has(base)){
    const cell=mark.cloneNode(false);mark.parentElement.append(cell);item=prepare(cell);
   }
   const {cell,letter,blur}=item;
   position(item,rect);
   Object.assign(item,{start,end});cell.dataset.typingStart=String(start);scrollX=el.scrollLeft;scrollY=el.scrollTop;letter.textContent=text;blur.setAttribute('stdDeviation','.04 '+verticalBlur);cell.hidden=false;active.add(item);
   window.gsap.fromTo(letter,{y:distance,opacity},{y:0,opacity:1,duration,ease:'power2.out',overwrite:true,onUpdate:function(){const speed=(1-this.progress())**2;blur.setAttribute('stdDeviation',(.04*speed)+' '+(verticalBlur*speed))},onComplete:()=>hide(item)});
  };
  if(el.scrollHeight>el.clientHeight)frame=requestAnimationFrame(play);else play();
 }
 media.addEventListener('change',stop);window.addEventListener('resize',stop);document.addEventListener('visibilitychange',stop);
 return {before,mount,input,stop};
})();
