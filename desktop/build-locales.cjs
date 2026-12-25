const fs=require('node:fs');
const path=require('node:path');
const locales=['en','es','fr','pt-BR','ru','de','id','tr','vi','it'];
const dictionaries={};
const slots=s=>[...s.matchAll(/\{[a-zA-Z][a-zA-Z0-9]*\}/g)].map(x=>x[0]).sort().join('|');
for(const id of locales){
 const dictionary=JSON.parse(fs.readFileSync(path.join(__dirname,'locales',id+'.json'),'utf8'));
 if(id!=='en'){
  const source=dictionaries.en,keys=Object.keys(source);
  if(Object.keys(dictionary).length!==keys.length||keys.some(k=>typeof dictionary[k]!=='string'||!dictionary[k].trim()||slots(k)!==slots(dictionary[k])))throw Error('Incomplete or invalid locale: '+id);
 }
 dictionaries[id]=dictionary;
}
const out=path.join(__dirname,'ui','locales');
fs.mkdirSync(out,{recursive:true});
for(const id of locales)fs.writeFileSync(path.join(out,id+'.js'),'window.FreefallTranslations=window.FreefallTranslations||{};window.FreefallTranslations['+JSON.stringify(id)+']=Object.freeze('+JSON.stringify(dictionaries[id])+');\n');
