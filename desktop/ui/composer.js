'use strict';
const Composer=(()=>{
 const media=matchMedia('(prefers-reduced-motion: reduce)');
 const prompt=()=>document.getElementById('prompt');
 let saved=null,mark=null,letter=null,composing=false,compositionTimer,frame=0,scrollX=0,scrollY=0;
 function hide(){if(letter)window.gsap?.killTweensOf(letter);if(mark)mark.hidden=true}
 function stop(){if(frame)cancelAnimationFrame(frame);frame=0;hide()}
 function before(){
  const el=prompt();stop();clearTimeout(compositionTimer);composing=false;
  if(!el)return false;
  saved={value:el.value,start:el.selectionStart,end:el.selectionEnd,direction:el.selectionDirection,scroll:el.scrollTop};
  return document.activeElement===el;
 }
 function sync(el){const measure=el.parentElement.querySelector('.composer-measure');measure.textContent=el.value+'\u200b';return measure}
 function mount(value,focused){
  const el=prompt();if(!el)return;
  mark=el.parentElement.querySelector('.typing-mark');letter=document.createElement('span');letter.className='typing-glyph';mark.append(letter);el.value=value;sync(el);
  if(saved?.value===value){
   if(focused&&!el.disabled)el.focus({preventScroll:true});
   el.setSelectionRange(saved.start,saved.end,saved.direction);el.scrollTop=saved.scroll;
  }
  saved=null;
  el.addEventListener('compositionstart',()=>{composing=true;stop()});
  el.addEventListener('compositionend',()=>{compositionTimer=setTimeout(()=>{composing=false},0)});
  el.addEventListener('scroll',()=>{if(el===prompt()&&!mark.hidden&&(el.scrollTop!==scrollY||el.scrollLeft!==scrollX))hide()});
  el.addEventListener('blur',stop);
  el.addEventListener('pointerdown',stop);
  el.addEventListener('keydown',stop);
 }
 function input(e){
  const el=e.target,measure=sync(el);stop();
  if(!Motion.enabled()||preferences.typingMotion!==true||composing||e.isComposing||e.inputType!=='insertText'||!e.isTrusted||!e.data||Array.from(e.data).length!==1||!e.data.trim()||/\p{Mark}/u.test(e.data)||el.selectionStart!==el.selectionEnd)return;
  const text=e.data,end=el.selectionEnd,start=end-text.length;if(start<0||el.value.slice(start,end)!==text)return;
  const play=()=>{
   frame=0;if(!el.isConnected||document.activeElement!==el||el.selectionStart!==end||el.selectionEnd!==end||!Motion.enabled()||preferences.typingMotion!==true)return;
   const range=document.createRange();range.setStart(measure.firstChild,start);range.setEnd(measure.firstChild,end);
   const glyph=range.getBoundingClientRect(),box=el.parentElement.getBoundingClientRect();
   const x=glyph.left-box.left-el.scrollLeft,y=glyph.top-box.top-el.scrollTop;
   if(glyph.width<1||glyph.height<1||x<0||y<0||y+glyph.height>el.clientHeight||x+glyph.width>el.clientWidth)return;
   Object.assign(mark.style,{left:x+'px',top:y+'px',width:glyph.width+'px',height:glyph.height+'px',lineHeight:glyph.height+'px'});
   const cell=mark,character=letter;scrollX=el.scrollLeft;scrollY=el.scrollTop;character.textContent=text;cell.hidden=false;
   window.gsap.fromTo(character,{y:9,opacity:.35,filter:'blur(2.5px)'},{y:0,opacity:1,filter:'blur(0px)',duration:.24,ease:'power3.out',overwrite:true,onComplete:()=>{cell.hidden=true}});
  };
  if(el.scrollHeight>el.clientHeight)frame=requestAnimationFrame(play);else play();
 }
 media.addEventListener('change',stop);window.addEventListener('resize',stop);document.addEventListener('visibilitychange',stop);
 return {before,mount,input,stop};
})();
