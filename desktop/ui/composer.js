'use strict';
const Composer=(()=>{
 const media=matchMedia('(prefers-reduced-motion: reduce)');
 const prompt=()=>document.getElementById('prompt');
 let saved=null,mark=null,composing=false,compositionTimer;
 function stop(){if(mark){window.gsap?.killTweensOf(mark);mark.hidden=true}}
 function before(){
  const el=prompt();stop();clearTimeout(compositionTimer);composing=false;
  if(!el)return false;
  saved={value:el.value,start:el.selectionStart,end:el.selectionEnd,direction:el.selectionDirection,scroll:el.scrollTop};
  return document.activeElement===el;
 }
 function sync(el){const measure=el.parentElement.querySelector('.composer-measure');measure.textContent=el.value+'\u200b';return measure}
 function mount(value,focused){
  const el=prompt();if(!el)return;
  mark=el.parentElement.querySelector('.typing-mark');el.value=value;sync(el);
  if(saved?.value===value){
   if(focused&&!el.disabled)el.focus({preventScroll:true});
   el.setSelectionRange(saved.start,saved.end,saved.direction);el.scrollTop=saved.scroll;
  }
  saved=null;
  el.addEventListener('compositionstart',()=>{composing=true;stop()});
  el.addEventListener('compositionend',()=>{compositionTimer=setTimeout(()=>{composing=false},0)});
  el.addEventListener('scroll',stop);
  el.addEventListener('blur',stop);
 }
 function input(e){
  const el=e.target,measure=sync(el);stop();
  if(!Motion.enabled()||preferences.typingMotion!==true||composing||e.isComposing||e.inputType!=='insertText'||!e.isTrusted||!e.data||Array.from(e.data).length!==1||!e.data.trim()||el.selectionStart!==el.selectionEnd)return;
  const end=el.selectionEnd,start=end-e.data.length;if(start<0||el.value.slice(start,end)!==e.data)return;
  const range=document.createRange();range.setStart(measure.firstChild,start);range.setEnd(measure.firstChild,end);
  const glyph=range.getBoundingClientRect(),box=el.parentElement.getBoundingClientRect();
  const x=glyph.left-box.left-el.scrollLeft,y=glyph.bottom-box.top-el.scrollTop-1;
  if(glyph.width<1||x<0||y<0||y>el.clientHeight-2||x>=el.clientWidth)return;
  mark.style.left=x+'px';mark.style.top=y+'px';mark.style.width=Math.min(glyph.width,el.clientWidth-x)+'px';mark.hidden=false;
  window.gsap.fromTo(mark,{opacity:.72,scaleX:.55},{opacity:0,scaleX:1,duration:.16,ease:'power2.out',overwrite:true,onComplete:()=>{mark.hidden=true}});
 }
 media.addEventListener('change',stop);window.addEventListener('resize',stop);document.addEventListener('visibilitychange',stop);
 return {before,mount,input,stop};
})();
