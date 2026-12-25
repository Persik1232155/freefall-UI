'use strict';
(()=>{
 const root=document.documentElement,palettes=new Set(['blue','fern','iris','slate']),phases=new Set(['hidden','preview','planned','applied']),media=matchMedia('(prefers-reduced-motion: reduce)'),events=window.__TAURI__?.event;
 let preferred=true;
 const palette=id=>{if(palettes.has(id))root.dataset.palette=id};
 const motion=()=>{const allowed=preferred&&!media.matches;root.dataset.motion=allowed?'on':'off';events?.emit('freefall:ghost-motion',allowed).catch(()=>{})};
 const read=()=>{try{const p=JSON.parse(localStorage.getItem('freefall.preferences')||'{}');palette(p.palette);preferred=p.motion!==false}catch{preferred=false}motion()};
 const phase=value=>{if(phases.has(value))root.dataset.phase=value};
 read();media.addEventListener('change',motion);window.addEventListener('storage',e=>{if(e.key==='freefall.preferences')read()});
 if(events){events.listen('freefall:ghost-phase',({payload})=>phase(payload));events.listen('freefall:palette',({payload})=>palette(payload));events.listen('freefall:motion',({payload})=>{preferred=payload!==false;motion()})}
})();
