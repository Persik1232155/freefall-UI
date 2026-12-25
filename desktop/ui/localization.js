'use strict';
const L=(()=>{
 const languages=Object.freeze({'en':'English','es':'Español','fr':'Français','pt-BR':'Português (Brasil)','ru':'Русский','de':'Deutsch','id':'Bahasa Indonesia','tr':'Türkçe','vi':'Tiếng Việt','it':'Italiano'});
 let current='en',captured=false;
 const nodes=[],attributes=[];
 const dictionaries=window.FreefallTranslations||{};
 const owns=(obj,key)=>Object.prototype.hasOwnProperty.call(obj,key);
 function normalize(value){if(typeof value!=='string')return null;const code=value.toLowerCase().replace(/_/g,'-');return Object.keys(languages).find(x=>x.toLowerCase()===code)||({pt:'pt-BR'}[code.split('-')[0]])||Object.keys(languages).find(x=>x.toLowerCase()===code.split('-')[0])||null}
 function resolve(value){return normalize(value)||(navigator.languages||[navigator.language]).map(normalize).find(Boolean)||'en'}
 function t(key,values={}){if(typeof key!=='string')return key;const dict=dictionaries[current]||{};const text=owns(dict,key)&&typeof dict[key]==='string'?dict[key]:key;return text.replace(/\{([a-zA-Z][a-zA-Z0-9]*)\}/g,(match,name)=>owns(values,name)?String(values[name]):match)}
 function h(key,values){return String(t(key,values)).replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]))}
 const known=key=>typeof key==='string'&&owns(dictionaries.en||{},key);
 function capture(){
  if(captured)return;captured=true;
  const walker=document.createTreeWalker(document.documentElement,NodeFilter.SHOW_TEXT,{acceptNode(node){return node.parentElement?.closest('svg,script,style,textarea')||!known(node.data.trim())?NodeFilter.FILTER_REJECT:NodeFilter.FILTER_ACCEPT}});
  for(let node=walker.nextNode();node;node=walker.nextNode())nodes.push([node,node.data]);
  for(const el of document.querySelectorAll('[title],[aria-label],[placeholder],[alt]'))for(const name of ['title','aria-label','placeholder','alt']){const value=el.getAttribute(name);if(known(value))attributes.push([el,name,value])}
 }
 function set(value){capture();current=resolve(value);document.documentElement.lang=current;
  for(const [node,original] of nodes)if(node.isConnected){const key=original.trim(),at=original.indexOf(key);node.data=original.slice(0,at)+t(key)+original.slice(at+key.length)}
  for(const [el,name,original] of attributes)if(el.isConnected)el.setAttribute(name,t(original));
  return current
 }
 return {languages,normalize,resolve,t,h,set,language:()=>current};
})();
let initialLanguage;
try{initialLanguage=JSON.parse(localStorage.getItem('freefall.preferences')||'{}').language}catch{}
L.set(initialLanguage);
