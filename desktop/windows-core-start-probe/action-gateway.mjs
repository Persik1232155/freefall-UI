import http from 'node:http';
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {readFile,writeFile} from 'node:fs/promises';
const [python,analyzer,editorFile,approvalFile,statusFile,mode]=process.argv.slice(2);
assert.equal(process.platform,'win32');assert.equal(process.env.GITHUB_ACTIONS,'true');assert.equal(process.env.FREEFALL_CI_LOOPBACK_GUARD,'1');
assert(['raw-negative','raw-visible','raw-occluded','element-occluded'].includes(mode));
const expected='FREEFALL TEST OK',wireID='fixture-vision-wire';
let calls=0,images=0,pre=0,issues=0,elementMatched=0,markerReached=false,stage='idle';
async function state(){await writeFile(statusFile,JSON.stringify({calls,images,pre,issues,elementMatched,markerReached,stage}));}
const server=http.createServer(async(req,res)=>{try{
 assert.equal(req.method,'POST');assert.equal(req.url,'/v1/chat/completions');
 if(await readFile(approvalFile,'utf8').catch(()=>null)!=='approved'){pre++;throw Error('pre-consent');}
 const n=++calls;stage='request';let raw='';for await(const chunk of req){raw+=chunk;if(raw.length>24*1024*1024)throw Error('bound');}
 const body=JSON.parse(raw);assert.equal(body.model,wireID);assert.equal(body.tools?.length??0,0);
 const parts=body.messages.flatMap(m=>Array.isArray(m.content)?m.content:[]).filter(p=>p.type==='image_url');const imageWire=parts.at(-1)?.image_url?.url;assert(/^data:image\/(?:png|jpeg);base64,/.test(imageWire||''));
 const p=spawnSync(python,['-I','-B',analyzer],{input:Buffer.from(imageWire.split(',')[1],'base64'),encoding:'utf8',timeout:12000,windowsHide:true,env:process.env});assert.equal(p.status,0);const location=JSON.parse(p.stdout);assert(Number.isInteger(location.x)&&Number.isInteger(location.y));images++;
 const value=await readFile(editorFile,'utf8');let response;
 if(n===1){
   assert.equal(value,'');
   if(mode==='element-occluded'){
     const texts=body.messages.flatMap(m=>typeof m.content==='string'?[m.content]:Array.isArray(m.content)?m.content.filter(p=>p.type==='text').map(p=>p.text):[]);
     const matches=[...new Set(texts.flatMap(t=>[...t.matchAll(/#(\d+)\s+[^\n#"]*"Freefall synthetic editor field"/g)].map(m=>m[1])))];
     assert.equal(matches.length,1,'unique named UIA field');elementMatched++;
     response='type #'+matches[0]+' "'+expected+'"\n';
   }else response='click '+location.x+' '+location.y+'\ntype "'+expected+'"\n';
 }else{markerReached=value===expected;if(!markerReached)assert(['raw-negative','raw-occluded'].includes(mode));response='done "Synthetic editor verified"\n';}
 res.writeHead(200,{'Content-Type':'text/event-stream'});const send=(delta,finish=null)=>res.write('data: '+JSON.stringify({id:'fixture',object:'chat.completion.chunk',created:0,model:wireID,choices:[{index:0,delta,finish_reason:finish}]})+'\n\n');
 send({role:'assistant',content:response});send({},'stop');res.write('data: '+JSON.stringify({id:'fixture',object:'chat.completion.chunk',created:0,model:wireID,choices:[],usage:{prompt_tokens:10,completion_tokens:2,total_tokens:12}})+'\n\n');res.end('data: [DONE]\n\n');stage='response-ended';await state();
}catch(e){issues++;stage='rejected';if(!res.headersSent)res.writeHead(400);res.end('fixture rejected');await state();}});
server.listen(0,'127.0.0.1',async()=>{await state();console.log(String(server.address().port));});
