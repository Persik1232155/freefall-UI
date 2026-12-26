const assert=require('node:assert/strict');
const E=require('./ui/expense.js');
const t=x=>x;
const before=E.describe(null,true,'en',t);assert.equal(before.s,'Awaiting cost data');
E.start('one');assert.equal(E.accept('other',{seq:1}),null);
const pending={seq:1,reported:0,estimated:0,unknown:0,pending:1,reportedNano:0,estimatedNano:0};
assert(E.accept('one',pending));assert.equal(E.accept('one',pending),null);
const exact={seq:2,reported:1,estimated:0,unknown:0,pending:0,reportedNano:1200000,estimatedNano:0};
assert(E.accept('one',exact));assert.equal(E.describe(exact,false,'en',t).s,'$0.0012 · Incomplete cost');assert.equal(E.start('one'),false);assert.equal(E.aggregate().reportedNano,1200000);assert.equal(E.accept('one',{...exact,seq:3,pending:1,reportedNano:1200001}),null);
E.start('two');assert(E.accept('two',{seq:2,reported:0,estimated:1,unknown:0,pending:0,reportedNano:0,estimatedNano:300000}));
assert.equal(E.describe(E.aggregate(),false,'en',t).s,'≈ $0.0015 · Incomplete cost');
assert.equal(E.accept('two',{seq:4,reported:0,estimated:1,unknown:1,pending:0,reportedNano:0,estimatedNano:200000}),null);
assert(E.accept('two',{seq:4,reported:0,estimated:1,unknown:1,pending:0,reportedNano:0,estimatedNano:300000}));
assert.match(E.describe(E.aggregate(),false,'en',t).s,/Incomplete cost/);
assert.equal(E.clean({...exact,reportedNano:-1}),null);
assert.equal(E.clean({...exact,seq:7}),null);
assert.equal(E.describe({...exact,reportedNano:0},false,'en',t).s,'$0.00 · Incomplete cost');
assert.equal(E.describe(null,false,'en',t).s,'Cost unavailable');
assert.equal(E.money(1,'en'),'<$0.00000001');
assert.equal(E.clean({...exact,unknownKey:true}),null);
assert.equal(E.start(''),false);assert.equal(E.start(null),false);
assert(E.start('transition'));
assert(E.accept('transition',{...pending,seq:5,pending:5}));
assert.equal(E.accept('transition',{...exact,seq:6,reported:3,reportedNano:1000}),null);
assert(E.accept('transition',{...exact,seq:6,reported:1,pending:4}));
assert.equal(E.accept('transition',{...exact,seq:7,reported:1,pending:5,reportedNano:1234567}),null);
assert.equal(E.describe(null,false,'en',t).s,'Cost unavailable');
const code=require('node:fs').readFileSync(require('node:path').join(__dirname,'ui/app.js'),'utf8');
const extract=(a,b)=>{const i=code.indexOf(a),j=code.indexOf(b,i+1);assert(i>=0&&j>i);return code.slice(i,j)};
const lifecycle=new Function('Expense',`let run=null,history=[],lastNativeRunId=0,writes=0,retained=null;
 const preferences={retainHistory:true},WORKSPACE_KEYS={history:'synthetic'};
 const cleanHistory=x=>x,recordContainsKey=()=>false,toast=()=>{throw Error('unexpected history error')};
 function putLocal(key,value){if(key!=='synthetic')throw Error('wrong history key');writes++;retained=JSON.parse(JSON.stringify(value));return true}
 const L={t:x=>x},refreshCostMeter=()=>{};
 ${extract('function recordCost(', 'function refreshCostMeter(')}
 ${extract('function bindNativeRun(', 'function flushPendingStop(')}
 ${extract('function storeHistory(', '\n')}
 ${extract('function finishRun(', '\n')}
 return {begin(id){run={id,active:true,config:{synthetic:true}};Expense.start(id)},bind(id){return bindNativeRun(run,id)},cost:recordCost,finish(id,s){if(s)recordCost(id,s);run.active=false;finishRun()},reset(){run=null},clear(){history=[];retained=[]},retain(v){preferences.retainHistory=v},read(){return {run,history,writes,retained}}};
`)(E);
const beforeLife=E.aggregate().reportedNano;
lifecycle.begin('life-a');assert(lifecycle.bind(101));assert(E.bind('life-a',101));assert.equal(E.bind('life-a',102),false);
assert(lifecycle.cost(101,exact));const terminal={...exact,seq:4,reported:2,reportedNano:1300000};
lifecycle.finish(101,terminal);assert.equal(lifecycle.read().retained[0].cost.seq,4);
assert.equal(lifecycle.cost(101,terminal),false);
lifecycle.reset();lifecycle.begin('life-b');assert.equal(lifecycle.bind(101),false);assert(lifecycle.bind(102));assert.equal(E.bind('life-b',101),false);
assert(lifecycle.cost(102,exact));const late={...terminal,seq:6,reported:3,reportedNano:1400000};
assert(lifecycle.cost(101,late));assert.equal(lifecycle.read().run.cost.seq,2);assert.equal(lifecycle.read().retained[0].cost.seq,6);
assert.equal(E.aggregate().reportedNano,beforeLife+2600000);assert.equal(lifecycle.cost(999,exact),false);
const writes=lifecycle.read().writes;lifecycle.retain(false);
assert(lifecycle.cost(101,{...late,seq:8,reported:4,reportedNano:1500000}));assert.equal(lifecycle.read().history[0].cost.seq,8);assert.equal(lifecycle.read().writes,writes);
lifecycle.clear();assert(lifecycle.cost(101,{...late,seq:10,reported:5,reportedNano:1600000}));assert.equal(lifecycle.read().history.length,0);assert.equal(lifecycle.read().retained.length,0);assert.equal(lifecycle.read().writes,writes);
for(let i=0;i<100;i++){assert(E.start('big'+i));assert(E.accept('big'+i,{...exact,reportedNano:1e14}));}
assert.deepEqual(E.aggregate(),{overflow:true});
assert.equal(E.describe(E.aggregate(),false,'en',t).s,'Cost unavailable');
assert.equal(E.money(Number.MAX_SAFE_INTEGER+1,'en'),'');
console.log('PASS expense UI reported/estimated/partial/unknown cumulative, actual reported zero, duplicate start/events, strict transitions, overflow');
