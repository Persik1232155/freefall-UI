'use strict';
let queuedTasks=listLocal('freefall.taskQueue',cleanTask,50),queueDraftId=null;
let discovery=null,discoveryBusy=false,discoveryAttempt=0,discoveryFilter='';
let watchTimer=null,watchGeneration=0,watchBusy=false,watchPending=false,watchFingerprint=null,watchChecked='',watchStatus='Watch is off.';
function queueWrite(next){if(!putLocal('freefall.taskQueue',next)){toast(L.t("Could not update the local queue."));return false}queuedTasks=next;refreshChrome();return true}
async function enqueueDraft(){
 if(run?.active||trying)return;captureTaskDraft();const item=cleanTask({id:localId(),text:draft,config:snapshotConfig(),created:new Date().toISOString()});
 if(!item){toast(L.t("Enter a valid task and configure its model first."));return}
 if(recordContainsKey(item)){toast(L.t("Remove the configured credential from the task before queueing it."));return}
 if(queuedTasks.length>=50){toast(L.t("Queue is full. Remove an item first."));return}
 if(!await question(L.t("Add to queue?"),L.t("This prompt and its launch settings will be saved locally. Freefall will not start it automatically."),L.t("Add to queue")))return;
 if(queueWrite([...queuedTasks,item])){toast(L.t("Added to queue"));render()}
}
async function reviewQueue(id){
 if(run?.active||trying||configurationBusy)return;const item=queuedTasks.find(x=>x.id===id);if(!item)return;
 if(await reuseTask(item)){queueDraftId=item.id;render();$('#prompt')?.focus();toast(L.t("Queued task ready. Review and press Start when you are ready."))}
}
function moveQueue(id,delta){const i=queuedTasks.findIndex(x=>x.id===id),j=i+delta;if(i<0||j<0||j>=queuedTasks.length)return;const next=[...queuedTasks];[next[i],next[j]]=[next[j],next[i]];if(queueWrite(next))render()}
async function removeQueue(id){if(!queuedTasks.some(x=>x.id===id)||!await question(L.t("Remove queued task?"),L.t("This removes the pending entry, not any saved task or history."),L.t("Remove")))return;if(queueWrite(queuedTasks.filter(x=>x.id!==id))){if(queueDraftId===id)queueDraftId=null;render()}}
function consumeQueue(id){if(!id)return;if(queueWrite(queuedTasks.filter(x=>x.id!==id)))queueDraftId=null;else toast(L.t("Task started, but its queue entry could not be removed."))}
function renderQueue(){return '<div class="view">'+header(L.t("Queue"),'<button class="secondary" data-nav="task">'+icon('new')+(" "+L.h("New task")+"</button><button class=\"primary\" id=\"review-next\" ")+(!queuedTasks.length||run?.active?'disabled':'')+'>'+icon('arrow')+(" "+L.h("Review next")+"</button>"))+("<section class=\"standard-scroll\"><div class=\"standard-inner\"><h1 class=\"page-title\">"+L.h("Task queue")+"</h1><p class=\"page-description\">"+L.h("Arrange pending tasks and review each one before launch. The queue stays on this computer and never starts tasks automatically.")+"</p>")+(queuedTasks.length?'<div class="workspace-list">'+queuedTasks.map((x,i)=>'<article class="workspace-row queue-row" data-flip-id="queue-'+esc(x.id)+'"><span class="queue-index">'+(i+1)+'</span><div class="workspace-row-text"><strong>'+esc(recordTitle(x))+'</strong><small>'+esc(configLabel(x.config))+'</small></div><div class="workspace-row-actions"><button class="icon-button" data-queue-up="'+esc(x.id)+("\" aria-label=\""+L.h("Move task up")+"\" ")+(i===0?'disabled':'')+'>'+icon('arrow')+'</button><button class="icon-button queue-down" data-queue-down="'+esc(x.id)+("\" aria-label=\""+L.h("Move task down")+"\" ")+(i===queuedTasks.length-1?'disabled':'')+'>'+icon('arrow')+'</button><button class="secondary" data-review-queue="'+esc(x.id)+'" '+(run?.active?'disabled':'')+(">"+L.h("Review")+"</button><button class=\"icon-button\" data-remove-queue=\"")+esc(x.id)+("\" aria-label=\""+L.h("Remove queued task")+"\">")+icon('trash')+'</button></div></article>').join('')+'</div>':'<div class="workspace-empty">'+icon('queue')+("<strong>"+L.h("Queue is empty")+"</strong><p>"+L.h("Write a task in Assistant, then choose Add to queue.")+"</p></div>"))+'</div></section></div>'}
function resetDiscovery(){discovery=null;discoveryFilter='';discoveryBusy=false;discoveryAttempt++}
function invalidateDiscoveryUI(){if(!discovery&&!discoveryBusy)return;resetDiscovery();$('.discovery-result')?.remove();const button=$('#discover-models');if(button){button.disabled=Boolean(run?.active);button.innerHTML=icon('refresh')+(" "+L.h("Check catalog & load models"))}}
function discoveryKey(){return providerId+'|'+(formSettings.baseUrl||'').trim().replace(/\/+$/,'')}
function discoverySupported(p){return !['codex','access-token'].includes(p.auth)}
function renderDiscovery(p){
 if(!discoverySupported(p))return '<small>'+esc(p.auth==='codex'?L.t("Use Check status below for your Codex account."):L.t("Vertex uses a project-specific Google Cloud catalog. Enter the model ID manually."))+'</small>';
 const result=discovery?.key===discoveryKey()?discovery:null;
 return '<div class="discovery-tools"><button class="secondary" id="discover-models" '+(discoveryBusy||run?.active?'disabled':'')+'>'+icon('refresh')+' '+(discoveryBusy?L.h("Loading models…"):L.h("Check catalog & load models"))+("</button><small>"+L.h("Reads model metadata only. No inference, prompt or screenshot is sent.")+"</small></div>")+(result?'<div class="discovery-result"><p class="'+(result.error?'inline-error':'field-help')+'" role="status">'+esc(result.message)+'</p>'+(result.models?.length?'<label class="search-field model-search">'+icon('search')+("<input id=\"discovery-search\" aria-label=\""+L.h("Search available models")+"\" placeholder=\""+L.h("Search available models")+"\" value=\"")+esc(discoveryFilter)+'"></label><div id="discovery-model-list" class="discovery-model-list"></div>':'')+'</div>':'');
}
function filterDiscovery(){const list=$('#discovery-model-list');if(!list||!discovery?.models)return;const query=discoveryFilter.trim().toLowerCase();const found=discovery.models.map((x,i)=>({x,i})).filter(({x})=>(x.id+' '+(x.name||'')).toLowerCase().includes(query));
 list.innerHTML=found.slice(0,40).map(({x,i})=>'<button class="discovery-model" data-discovery-index="'+i+'"><div><strong>'+esc(x.id)+'</strong>'+(x.name&&x.name!==x.id?'<small>'+esc(x.name)+'</small>':'')+'</div>'+icon('chevron')+'</button>').join('')+'<p class="field-help">'+(found.length?L.h('Showing {shown} of {total} matching models. Check vision support before running.',{shown:Math.min(found.length,40),total:found.length}):L.h("No matching models."))+'</p>';
}
async function discoverModels(){
 if(!native){toast(L.t("Model catalog requires the installed desktop."));return}if(discoveryBusy||run?.active||configurationBusy)return;
 captureForm();const p=currentForm();if(!discoverySupported(p))return;const key=discoveryKey();const endpoint=formSettings.baseUrl?.trim()||p.defaultBaseUrl||'';
 if(!endpoint){toast(L.t("Enter the provider endpoint first."));return}
 const request={provider:p.id,model:formSettings.model?.trim()||'',baseUrl:endpoint,openCodeSync:false};
 const apiKey=sessionKey(p.id,formSettings.baseUrl)||null;
 if(!await question(L.t("Check provider catalog?"),p.name+'\n'+endpoint+("\n\n"+L.t("Send one metadata request to this provider using the entered credential, if supplied. No model generation, screen access or task starts.")),L.t("Check catalog")))return;
 if(discoveryKey()!==key)return;
 const attempt=++discoveryAttempt;discoveryBusy=true;discovery=null;discoveryFilter='';render();
 try{const response=await invoke('discover_models',{settings:request,apiKey});if(attempt!==discoveryAttempt||discoveryKey()!==key)return;const models=Array.isArray(response.models)?response.models.filter(x=>x&&typeof x.id==='string'&&x.id.length<=200&&/^[-_.:/@a-zA-Z0-9]+$/.test(x.id)).slice(0,1000):[];discovery={key,models,message:response.message||L.t("Catalog reached. Model capability and generation were not tested.")}}
 catch(e){if(attempt===discoveryAttempt&&discoveryKey()===key)discovery={key,models:[],error:true,message:(apiKey?String(e).split(apiKey).join('[redacted]'):String(e)).slice(0,240)}}
 finally{if(attempt===discoveryAttempt){discoveryBusy=false;if(page==='models'){captureForm();render()}}}
}
function chooseDiscovered(index){const item=discovery?.key===discoveryKey()?discovery.models?.[index]:null;if(!item)return;captureForm();formSettings.model=item.id;render();$('#provider-model')?.focus();toast(L.t("Model ID filled in. Save & select to use it."))}
function fingerprintImport(result){return JSON.stringify([Boolean(result?.found),(result?.profiles||[]).map(x=>[x.id,x.model,x.baseUrl||'',Boolean(x.available)]).sort((a,b)=>JSON.stringify(a).localeCompare(JSON.stringify(b)))])}
function renderWatcher(){return ("<div class=\"group-box\"><div class=\"group-header\"><h3>"+L.h("Watch OpenCode")+"</h3>")+(watchPending?("<span class=\"badge warm\">"+L.h("Changes found")+"</span>"):'')+("</div><div class=\"setting-row\"><div><h3>"+L.h("Watch local configuration")+"</h3><p>"+L.h("Checks every 15 seconds while this app is open. Changes require manual review; no keys, network or automatic model switches.")+"</p><p id=\"watch-status\" class=\"field-help\">")+L.h(watchStatus)+(watchChecked?' '+L.h('Last checked {time}.',{time:watchChecked}):'')+'</p></div><label class="toggle-option"><input id="watch-opencode" type="checkbox" '+(preferences.watchOpenCode?'checked':'')+' '+(!native?'disabled':'')+("><span>"+L.h("Watch")+"</span></label></div>")+(watchPending?("<div class=\"group-body\"><button class=\"secondary\" id=\"dismiss-opencode-change\">"+L.h("Mark reviewed")+"</button></div>"):'')+'</div>'}
function updateWatchUI(){refreshChrome();if(page==='opencode'&&!$('#dialog').open)render()}
async function watchOpenCodeOnce(generation=watchGeneration){
 if(!native||!preferences.watchOpenCode||watchBusy)return;
 watchBusy=true;
 try{const result=await invoke('preview_opencode_import');if(generation!==watchGeneration||!preferences.watchOpenCode)return;const next=fingerprintImport(result),changed=watchFingerprint!==null&&watchFingerprint!==next;watchFingerprint=next;watchChecked=new Date().toLocaleTimeString(L.language(), {hour:'2-digit',minute:'2-digit'});watchStatus=result.found?'Watching configuration.':'No OpenCode configuration found; watching for changes.';
 if(changed){watchPending=true;importPreview=result;if(!run?.active)toast(L.t("OpenCode configuration changed. Review before applying."))}
 if(!importPreview||page==='opencode')importPreview=result;
 updateWatchUI();
 }catch{if(generation===watchGeneration){watchStatus='Local scan failed. Use Rescan to retry.';updateWatchUI()}}
 finally{watchBusy=false}
}
function configureWatcher(){clearInterval(watchTimer);watchTimer=null;watchGeneration++;watchFingerprint=null;watchPending=false;watchChecked='';watchStatus=preferences.watchOpenCode?'Waiting for local scan…':'Watch is off.';if(native&&preferences.watchOpenCode){const generation=watchGeneration;watchTimer=setInterval(()=>watchOpenCodeOnce(generation),15000);watchOpenCodeOnce(generation)}updateWatchUI()}
function markWatchReviewed(){watchPending=false;updateWatchUI()}
function commandItems(){return [
 {name:L.t("New task"),hint:'Ctrl N',action:newTask},
 {name:L.t("Open Assistant"),hint:'',action:()=>nav('task')},
 {name:L.t("Review next queued task"),hint:'',action:()=>reviewQueue(queuedTasks[0]?.id),disabled:!queuedTasks.length||Boolean(run?.active)},
 {name:L.t("Open queue"),hint:'',action:()=>nav('queue')},
 {name:L.t("Saved tasks"),hint:'',action:()=>nav('saved')},
 {name:L.t("Search activity"),hint:'',action:()=>{nav('activity');$('#history-search')?.focus()}},
 {name:L.t("Models and providers"),hint:'',action:()=>nav('models')},
 {name:L.t("OpenCode sync"),hint:'',action:()=>nav('opencode')},
 {name:L.t("Task settings"),hint:'',action:()=>{nav('task');runSettingsOpen=true;render()}},
 {name:L.t("Preferences"),hint:'',action:()=>nav('settings')},
 {name:L.t("Toggle light / dark theme"),hint:'',action:()=>{preferences.theme=document.documentElement.dataset.theme==='dark'?'light':'dark';savePrefs();render()}},
 {name:L.t("Data & storage"),hint:'',action:()=>nav('data')},
 {name:L.t("Diagnostics"),hint:'',action:()=>nav('diagnostics')},
 {name:L.t("Copy diagnostics report"),hint:'',action:()=>copyText(diagnosticsText())},
 {name:L.t("Stop active task"),hint:'Esc × 2',action:stopTask,disabled:!run?.active}
 ]}
let matchingCommands=[],commandIndex=0;
function renderCommands(reset=false){const input=$('#command-search'),list=$('#command-results');if(!input||!list)return;const query=input.value.toLowerCase().trim();matchingCommands=commandItems().filter(x=>!x.disabled&&x.name.toLowerCase().includes(query));if(reset)commandIndex=0;commandIndex=Math.max(0,Math.min(commandIndex,matchingCommands.length-1));list.innerHTML=matchingCommands.map((x,i)=>'<button class="command-result '+(i===commandIndex?'selected':'')+'" id="cmd-'+i+'" role="option" aria-selected="'+(i===commandIndex)+'" data-command-index="'+i+'"><span>'+esc(x.name)+'</span>'+(x.hint?'<kbd>'+esc(x.hint)+'</kbd>':'')+'</button>').join('')+(matchingCommands.length?'':("<p class=\"field-help command-empty\">"+L.h("No matching commands.")+"</p>"));if(matchingCommands.length)input.setAttribute('aria-activedescendant','cmd-'+commandIndex);else input.removeAttribute('aria-activedescendant');$('#cmd-'+commandIndex)?.scrollIntoView({block:'nearest'})}
function openCommands(){const dialog=$('#command-dialog');if($('#dialog').open)return;if(dialog.open){dialog.close();return}$('#command-search').value='';dialog.showModal();renderCommands(true);Motion.dialog(dialog);$('#command-search').focus()}
async function selectCommand(index){const command=matchingCommands[index];if(!command)return;$('#command-dialog').close();await command.action()}
