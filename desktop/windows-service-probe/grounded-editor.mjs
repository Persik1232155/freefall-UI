const prefix='{"format":"freefall-conversation-v1","messages":';
function transcripts(text){
 const result=[];
 for(let start=text.indexOf(prefix);start>=0;start=text.indexOf(prefix,start+prefix.length)){
  let depth=0,quoted=false,escaped=false,end=-1;
  for(let i=start;i<text.length;i++){
   const c=text[i];
   if(quoted){if(escaped)escaped=false;else if(c==='\\')escaped=true;else if(c==='"')quoted=false;continue;}
   if(c==='"'){quoted=true;continue;}
   if(c==='{'||c==='[')depth++;
   else if(c==='}'||c===']'){depth--;if(depth===0){end=i+1;break;}}
  }
  if(end<0)continue;
  try{const item=JSON.parse(text.slice(start,end));if(item.format==='freefall-conversation-v1'&&Array.isArray(item.messages))result.push(item);}catch{}
 }
 return result;
}
export function groundedEditorField(body,bounds){
 if(!Array.isArray(body?.messages)||!Array.isArray(bounds)||bounds.length!==4||!bounds.every(Number.isInteger))throw Error('Synthetic editor grounding input invalid');
 const [left,top,right,bottom]=bounds;
 if(left<0||top<0||left>=right||top>=bottom)throw Error('Synthetic editor geometry invalid');
 const parts=body.messages.flatMap(m=>typeof m.content==='string'?[m.content]:Array.isArray(m.content)?m.content.filter(p=>p?.type==='text'&&typeof p.text==='string').map(p=>p.text):[]);
 const matches=new Map();
 for(const transcript of parts.flatMap(transcripts)){
  for(const message of transcript.messages){
   if(message?.role!=='user'||!Array.isArray(message.parts))continue;
   for(const p of message.parts){
    if(p?.type!=='text'||typeof p.text!=='string')continue;
    for(const m of p.text.matchAll(/^#([1-9]\d{0,8}) field "Freefall synthetic editor field" @(\d+),(\d+)\s*$/gm)){
     const id=Number(m[1]),x=Number(m[2]),y=Number(m[3]);
     if(Number.isSafeInteger(id)&&Number.isSafeInteger(x)&&Number.isSafeInteger(y))matches.set(id+':'+x+':'+y,{id,x,y});
    }
   }
  }
 }
 if(matches.size!==1)throw Error('Synthetic named editor field is not unique in the actual element table');
 const target=[...matches.values()][0];
 if(target.x<left||target.x>right||target.y<top||target.y>bottom)throw Error('Synthetic editor element geometry differs from verified image field');
 return target;
}
