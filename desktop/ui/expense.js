'use strict';
const Expense=(()=>{
 const keys=['seq','reported','estimated','unknown','pending','reportedNano','estimatedNano'],runs=new Map();
 function clean(s){if(!s||typeof s!=='object'||keys.some(k=>!Number.isSafeInteger(s[k])||s[k]<0)||s.seq<1||s.seq>2000000||['reported','estimated','unknown','pending'].some(k=>s[k]>1000000)||s.reportedNano>1e14||s.estimatedNano>1e14||s.seq!==2*(s.reported+s.estimated+s.unknown)+s.pending||!s.reported&&s.reportedNano||!s.estimated&&s.estimatedNano)return null;return Object.fromEntries(keys.map(k=>[k,s[k]]))}
 function start(id){runs.set(id,null)}
 function accept(id,raw){const s=clean(raw);if(!s||!runs.has(id))return null;const p=runs.get(id);if(p&&(s.seq<=p.seq||['reported','estimated','unknown','reportedNano','estimatedNano'].some(k=>s[k]<p[k])))return null;runs.set(id,s);return s}
 function aggregate(){const out={reported:0,estimated:0,unknown:0,pending:0,reportedNano:0,estimatedNano:0};for(const s of runs.values()){if(!s){out.unknown++;continue}for(const k of Object.keys(out))out[k]+=s[k]}return out}
 function money(n,locale){const dollars=n/1e9;if(n>0&&n<10)return '<$0.00000001';return new Intl.NumberFormat(locale,{style:'currency',currency:'USD',currencyDisplay:'narrowSymbol',minimumFractionDigits:n===0?2:4,maximumFractionDigits:8}).format(dollars)}
 function describe(s,active,locale,t){if(!s||!s.reported&&!s.estimated){return{s:active&&(!s||s.pending)?t('Awaiting cost data'):t('Cost unavailable'),detail:''}}const total=s.reportedNano+s.estimatedNano,partial=s.unknown>0||s.pending>0,estimate=s.estimated>0;let label=money(total,locale);if(estimate)label='≈ '+label;if(partial)label+=' · '+t('Incomplete cost');const detail=[s.reported?t('Provider-reported')+': '+money(s.reportedNano,locale):'',s.estimated?t('Estimated')+': '+money(s.estimatedNano,locale):'',partial?t('Some requests have no reported cost.'):t('API cost only; taxes, subscriptions and external charges are excluded.')].filter(Boolean).join(' · ');return {s:label,detail}}
 return Object.freeze({clean,start,accept,aggregate,money,describe});
})();
if(typeof module!=='undefined')module.exports=Expense;
