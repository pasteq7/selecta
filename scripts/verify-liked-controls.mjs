// Built Windows/Tauri evidence using fresh generated music and hidden WebView2 only.
import {spawn} from 'node:child_process';
import {readFile,writeFile,mkdir,stat} from 'node:fs/promises';
import {createServer} from 'node:net';
import {createHash} from 'node:crypto';
import {fileURLToPath} from 'node:url';
import path from 'node:path';
const root=fileURLToPath(new URL('../',import.meta.url)),name=process.argv[2],metadata=process.argv[3]==='metadata';
if(!/^liked-[a-zA-Z0-9_-]{1,30}$/.test(name??''))throw new Error('Choose a fresh liked- generated profile');
const profile=path.join(root,'.local/profiles',name),out=path.join(root,'.local/liked-captures',name),port=19233;
try{await stat(profile);throw new Error('Profile must be fresh');}catch(e){if(e.code!=='ENOENT')throw e;}
await mkdir(out,{recursive:true});
await new Promise((resolve,reject)=>{const probe=createServer();probe.once('error',reject);probe.listen(port,'127.0.0.1',()=>probe.close(resolve));});
const executable=path.join(root,'src-tauri/target/release/selecta.exe'),started=Date.now();
const observations={scopeIds:['C-LIB-02','C-LIB-03','C-LIB-04','C-PLAY-01','C-PLAY-02','C-UX-01'],executableSha256:createHash('sha256').update(await readFile(executable)).digest('hex'),checks:[]};
const child=spawn(executable,[],{cwd:root,windowsHide:true,env:{...process.env,SELECTA_PROFILE:profile,SELECTA_VERIFY_MODE:'collection',SELECTA_VERIFY_STARTED:String(started),WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:`--remote-debugging-port=${port} --remote-debugging-address=127.0.0.1`},stdio:['ignore','pipe','pipe']});
let reopened;let stderr='';child.stderr.on('data',data=>stderr+=data.toString());let ws,sequence=0;const pending=new Map(),delay=ms=>new Promise(resolve=>setTimeout(resolve,ms));
function command(method,params={}){return new Promise((resolve,reject)=>{const id=++sequence;pending.set(id,{resolve,reject});ws.send(JSON.stringify({id,method,params}));});}
async function evaluate(expression){const result=await command('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true});if(result.exceptionDetails)throw new Error(JSON.stringify(result.exceptionDetails));return result.result.value;}
async function until(expression,label){for(let i=0;i<150;i++){if(await evaluate(expression))return;await delay(60);}throw new Error(label);}
async function check(expression,label){if(!await evaluate(expression))throw new Error(label);observations.checks.push(label);}
async function capture(name){await delay(200);const result=await command('Page.captureScreenshot',{format:'png',captureBeyondViewport:false});await writeFile(path.join(out,name+'.png'),Buffer.from(result.data,'base64'));}
const ipc=(name,args={})=>evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(name)},${JSON.stringify(args)})`);
async function albumMetadata(){
 await evaluate(`document.documentElement.dataset.theme='dark'`);
 const key=await evaluate(`document.querySelector('.album-cover').dataset.key`);
 const filter={search:'',rootId:null,genre:null,artist:null,yearFrom:null,yearTo:null,favoritesOnly:false,minRating:0,group:{kind:'album',key}};
 const request={requestId:910,filter,view:'tracks',sort:'album',descending:false,offset:0,limit:50,revision:null};
 const first=await ipc('browse_library',{request});if(first.total!==180)throw new Error('Expected complete long-album fixture');
 const tracks=[...first.tracks];for(let offset=50;offset<first.total;offset+=50)tracks.push(...(await ipc('browse_library',{request:{...request,offset}})).tracks);
 const roots=await ipc('library_roots');const files=tracks.map(t=>path.resolve(roots.find(r=>r.id===t.rootId).path,t.relative));
 for(const file of files)if(!file.startsWith(path.join(profile,'generated')+path.sep))throw new Error('Metadata fixture escaped generated tree');
 const hashes=await Promise.all(files.map(async file=>createHash('sha256').update(await readFile(file)).digest('hex')));
 const preserved=await ipc('track_details',{id:tracks[0].id});
 await ipc('play_library',{request,shuffle:false,startId:tracks[0].id});await ipc('library_transport',{action:{kind:'pause'}});
 const before=await ipc('library_player');
 const open=async()=>{await until(`document.querySelector('.collection').getAttribute('aria-busy')==='false'`,'Collection ready for metadata context');await evaluate(`document.querySelector('.album-cover').dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true,clientX:400,clientY:300}));`);await until(`!!Array.from(document.querySelectorAll('.context-menu button')).find(b=>b.textContent==='Edit album metadata…')`,'Album metadata context action');await evaluate(`Array.from(document.querySelectorAll('.context-menu button')).find(b=>b.textContent==='Edit album metadata…').click()`);await until(`!!document.querySelector('[aria-label="Album genre"]')&&!document.querySelector('[aria-label="Album genre"]').disabled`,'Native album metadata ready');};
 await open();await check(`document.querySelector('#album-metadata-title').parentElement.parentElement.nextElementSibling.textContent.includes('180 tracks')`,'Album editor includes all 180 tracks beyond loaded window');
 // Cancel leaves the complete album unchanged.
 await evaluate(`(()=>{const i=document.querySelector('[aria-label="Album genre"]');i.value='Cancelled genre';i.dispatchEvent(new Event('input',{bubbles:true}));document.querySelector('[aria-label="Close album metadata"]').click();})()`);
 if((await ipc('track_details',{id:tracks[0].id})).track.genre!==preserved.track.genre)throw new Error('Cancel wrote metadata');
 await open();
 await evaluate(`(()=>{const i=document.querySelector('[aria-label="Album genre"]');i.value='Album metadata test';i.dispatchEvent(new Event('input',{bubbles:true}));})()`);
 await check(`document.querySelector('[aria-label="Apply genre to album"]').checked&&Array.from(document.querySelectorAll('dialog[open] input[type=checkbox]:checked')).length===1`,'Typing genre selects only that field');
 // Unrelated native revisions must not invalidate the open album review.
 await ipc('collection_action',{action:{kind:'like',id:tracks[0].id,liked:!preserved.edits.favorite}});
 await ipc('collection_action',{action:{kind:'like',id:tracks[0].id,liked:preserved.edits.favorite}});
 await evaluate(`(()=>{const y=document.querySelector('[aria-label="Album year"]');y.value='2026';y.dispatchEvent(new Event('input',{bubbles:true}));})()`);
 await capture('album-metadata-dark');await evaluate(`document.documentElement.dataset.theme='light';document.documentElement.style.setProperty('--font-scale','1.6')`);await capture('album-metadata-light-scale160');
 await command('Emulation.setDeviceMetricsOverride',{width:400,height:780,deviceScaleFactor:1,mobile:false});await evaluate(`document.documentElement.style.setProperty('--font-scale','1')`);
 await check(`(()=>{const d=document.querySelector('dialog[open]');return d.scrollWidth<=d.clientWidth+1&&d.getBoundingClientRect().right<=innerWidth;})()`,'Album editor fits 400px viewport');await capture('album-metadata-narrow');
 await command('Emulation.clearDeviceMetricsOverride');await evaluate(`document.documentElement.dataset.theme='dark';document.querySelector('dialog[open] form').requestSubmit()`);
 await until(`!document.querySelector('dialog[open]')`,'Album edit saved');
 const summary=await ipc('collection_action',{action:{kind:'albumMetadata',key}});if(summary.count!==180||summary.fields.genre.mixed||summary.fields.genre.value!=='Album metadata test')throw new Error('Full album genre did not update');
 const after=await ipc('library_player');if(after.current.genre!=='Album metadata test'||after.current.year!==2026||after.selectionId!==before.selectionId||after.selectionCount!==180||after.player.paused!==before.player.paused)throw new Error('Album edit changed playback session or failed to refresh current metadata');
 const edited=await ipc('track_details',{id:tracks[0].id});const otherEdits=({...e})=>{delete e.genre;delete e.year;return e;};if(JSON.stringify(otherEdits(edited.edits))!==JSON.stringify(otherEdits(preserved.edits)))throw new Error('Album edit replaced unrelated track fields');
 // A real same-field conflict still requires review, and Reload must keep the draft.
 await open();await evaluate(`(()=>{const i=document.querySelector('[aria-label="Album genre"]');i.value='Album metadata test';i.dispatchEvent(new Event('input',{bubbles:true}));})()`);
 await ipc('save_personal',{id:tracks[0].id,edits:{...edited.edits,genre:'Concurrent genre edit'}});
 await evaluate(`document.querySelector('dialog[open] form').requestSubmit()`);
 await until(`!!document.querySelector('dialog[open] [role="alert"]')`,'Real same-album field conflict is reported');
 await check(`document.querySelector('[aria-label="Album genre"]').value==='Album metadata test'`,'Conflict keeps the user draft');
 await evaluate(`Array.from(document.querySelectorAll('dialog[open] button')).find(b=>b.textContent==='Reload metadata').click()`);
 await until(`!document.querySelector('dialog[open] [role="alert"]')&&!document.querySelector('[aria-label="Album genre"]').disabled`,'Reload updates review');
 await check(`document.querySelector('[aria-label="Album genre"]').value==='Album metadata test'&&document.querySelector('[aria-label="Apply genre to album"]').checked`,'Reload preserves the selected draft');
 await evaluate(`document.querySelector('dialog[open] form').requestSubmit()`);await until(`!document.querySelector('dialog[open]')`,'Reviewed conflict saves successfully');
 await until(`document.querySelector('.collection').getAttribute('aria-busy')==='false'&&!!document.querySelector('.album-cover')`,'Saved album collection ready');
 // Race repeated real native revisions with album expansion, without replacing
 // Tauri's immutable IPC function. Wait for both the writer and UI to settle.
 await evaluate(`(()=>{window.__revisionBurstCount=0;window.__revisionBurst=(async()=>{for(let i=0;i<60;i++){await window.__TAURI_INTERNALS__.invoke('collection_action',{action:{kind:'like',id:${tracks[0].id},liked:${preserved.edits.favorite}}});window.__revisionBurstCount++;await new Promise(r=>setTimeout(r,8));}})();document.querySelector('[aria-label="Close album tracks"]')?.click();document.querySelector('.album-cover').click();})()`);
 await evaluate(`window.__revisionBurst`);
 await until(`window.__revisionBurstCount===60&&document.querySelectorAll('.album-track').length===150`,'Concurrent album writes recover automatically');
 await check(`!document.querySelector('.album-band').textContent.includes('Library changed')`,'Album paging has no stale Retry state');
 for(let index=0;index<files.length;index++)if(createHash('sha256').update(await readFile(files[index])).digest('hex')!==hashes[index])throw new Error('Album edit changed music bytes');
 // Race collection scrolling against another native revision burst.
 await evaluate(`(()=>{window.__revisionBurstCount=0;window.__revisionBurst=(async()=>{for(let i=0;i<60;i++){await window.__TAURI_INTERNALS__.invoke('collection_action',{action:{kind:'like',id:${tracks[0].id},liked:${preserved.edits.favorite}}});window.__revisionBurstCount++;await new Promise(r=>setTimeout(r,8));}})();const search=document.querySelector('[aria-label="Search library"]');search.value='';search.dispatchEvent(new Event('input',{bubbles:true}));})()`);
 await until(`document.querySelector('.collection').getAttribute('aria-busy')==='false'&&document.querySelectorAll('.album-cover').length>=50`,'Collection ready for concurrent paging');
 await evaluate(`(()=>{const r=document.querySelector('.results');r.scrollTop=r.scrollHeight;r.dispatchEvent(new Event('scroll'));})()`);
 await evaluate(`window.__revisionBurst`);
 await until(`window.__revisionBurstCount===60&&Number(document.querySelector('.results').dataset.loadedCount)>=100`,'Collection writes refresh and resume scrolling');
 const settledRevision=await ipc('collection_action',{action:{kind:'revision'}});
 await until(`Number(document.querySelector('.results').dataset.libraryRevision)===${settledRevision}`,'Collection reaches the final native revision');
 await check(`!document.querySelector('.scroll-edge [role="alert"]')&&document.querySelectorAll('.album-cover').length<=150`,'Collection paging recovers without stale Retry and stays bounded');
 observations.metadata={key,id:tracks[0].id,count:summary.count};observations.checks.push('Album editor: unrelated revisions accepted; real field conflict/reload retains draft; native revision bursts recover; 180-track save and source/session preservation');
}
async function layout(){return evaluate(`(()=>{const p=document.querySelector('.player-bar').getBoundingClientRect(),play=document.querySelector('.transport .play').getBoundingClientRect(),v=document.querySelector('.volume').getBoundingClientRect(),q=document.querySelector('.output .queue-toggle').getBoundingClientRect(),s=document.querySelector('.genre-rail').getBoundingClientRect();return{overflow:document.documentElement.scrollWidth>innerWidth+2,playCenterError:Math.abs((p.left+p.right-play.left-play.right)/2),outputFits:q.right<=p.right&&q.left>=v.right,sidebarWidth:s.width,scale:getComputedStyle(document.body).zoom};})()`);}
try{
 let target;for(let i=0;i<220&&!target;i++){if(child.exitCode!==null)throw new Error('Native app exited: '+stderr);try{target=(await(await fetch(`http://127.0.0.1:${port}/json/list`)).json()).find(t=>t.type==='page'&&t.url.startsWith('http://tauri.localhost'));}catch{}if(!target)await delay(150);}if(!target)throw new Error('No generated WebView2');
 ws=new WebSocket(target.webSocketDebuggerUrl);await new Promise((resolve,reject)=>{ws.addEventListener('open',resolve,{once:true});ws.addEventListener('error',reject,{once:true});});ws.addEventListener('message',event=>{const msg=JSON.parse(event.data),task=pending.get(msg.id);if(task){pending.delete(msg.id);msg.error?task.reject(new Error(JSON.stringify(msg.error))):task.resolve(msg.result);}});
 let ready=false;for(let i=0;i<2200;i++){if(child.exitCode!==null){const report=JSON.parse(await readFile(path.join(profile,'collection-report.json'),'utf8'));throw new Error(JSON.stringify(report));}try{const file=path.join(profile,'verification-progress.json');if((await stat(file)).mtimeMs>=started&&JSON.parse(await readFile(file,'utf8')).phase==='settled-process-measurement'){ready=true;break;}}catch{}await delay(100);}if(!ready)throw new Error('Native collection scenario did not settle');
 await evaluate(`(()=>{const s=document.querySelector('[aria-label="Show Browse sidebar"]');s.checked=true;s.dispatchEvent(new Event('change',{bubbles:true}));document.documentElement.style.setProperty('--font-scale','1');document.documentElement.dataset.theme='dark';Array.from(document.querySelectorAll('.genre-name')).find(button=>button.textContent==='All genres').click();const search=document.querySelector('[aria-label="Search library"]');search.value='Owned Horizon 000';search.dispatchEvent(new Event('input',{bubbles:true}));})()`);
 await delay(250);await until(`document.querySelector('.collection').getAttribute('aria-busy')==='false'&&!!document.querySelector('.album-cover')`,'Long album ready');
 await evaluate(`document.querySelector('.album-cover').click()`);await until(`document.querySelectorAll('.album-track').length===150`,'Full album automatic rows');await delay(700);
 const separator=await evaluate(`(()=>{const r=document.querySelector('.sidebar-resizer').getBoundingClientRect();return{x:r.left+r.width/2,y:r.top+Math.min(200,r.height/2)};})()`);
 const before=await evaluate(`document.querySelector('.genre-rail').getBoundingClientRect().width`);
 await command('Input.dispatchMouseEvent',{type:'mouseMoved',...separator});await command('Input.dispatchMouseEvent',{type:'mousePressed',...separator,button:'left',clickCount:1});await command('Input.dispatchMouseEvent',{type:'mouseMoved',x:separator.x+64,y:separator.y,button:'left',buttons:1});await command('Input.dispatchMouseEvent',{type:'mouseReleased',x:separator.x+64,y:separator.y,button:'left',clickCount:1});await delay(350);
 observations.drag=await evaluate(`({width:document.querySelector('.genre-rail').getBoundingClientRect().width,saved:Number(localStorage.getItem('selecta.sidebarWidth'))})`);
 if(Math.abs(observations.drag.width-before-64)>2||Math.abs(observations.drag.saved-observations.drag.width)>2)throw new Error('Pointer drag did not resize/save: '+JSON.stringify(observations.drag));observations.checks.push('Actual hidden-WebView2 pointer drag changes sidebar by 64px and saves width');
 await evaluate(`document.querySelector('.sidebar-resizer').dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowLeft',bubbles:true,cancelable:true}))`);await check(`Number(localStorage.getItem('selecta.sidebarWidth'))===${observations.drag.saved-10}`,'Keyboard resizing saves 10px adjustment');
 await capture('full-album-dark');observations.dark=await layout();
 await check(`document.querySelectorAll('.album-cover').length===1&&document.querySelector('.album-heading small').textContent.includes('4 discs')`,'Subtitled disc/volume folders form one four-disc album with corrected display order');
 const savedDiscScroll=await evaluate(`document.querySelector('.results').scrollTop`);
 await evaluate(`(()=>{const s=document.querySelector('.results'),n=document.querySelector('.disc-heading[data-disc="2"]');s.scrollTop+=(n.getBoundingClientRect().top-s.getBoundingClientRect().top)-s.clientHeight/3;s.dispatchEvent(new Event('scroll'));})()`);await delay(200);
 await check(`(()=>{const n=document.querySelector('.disc-heading[data-disc="2"]');return getComputedStyle(n).paddingTop==='20px'&&n.nextElementSibling.getBoundingClientRect().top-n.previousElementSibling.getBoundingClientRect().bottom>=43;})()`,'Disc 2 has a visible heading and 20px space between tracklists');await capture('disc-tracklist-gap');
 await evaluate(`document.querySelector('.results').scrollTop=${savedDiscScroll}`);await delay(150);

 await evaluate(`document.querySelector('.output .queue-toggle').click()`);await until(`!!document.querySelector('.queue-panel')`,'Queue panel');await check(`!document.querySelector('.titlebar .queue-toggle,.compact-queue')&&!document.querySelector('.output .queue-toggle').textContent.trim()`,'Queue icon only beside volume');await capture('queue-bottom');
 await evaluate(`document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}))`);await check(`document.activeElement===document.querySelector('.output .queue-toggle')&&!document.querySelector('.queue-panel')`,'Queue Escape restores bottom icon focus');
 await evaluate(`document.documentElement.dataset.theme='light'`);await capture('full-album-light');
 await evaluate(`document.documentElement.style.setProperty('--font-scale','1.6')`);await delay(350);observations.scale160=await layout();await capture('controls-scale160');
 await command('Emulation.setDeviceMetricsOverride',{width:880,height:720,deviceScaleFactor:1,mobile:false});await evaluate(`document.documentElement.style.setProperty('--font-scale','1.2')`);await delay(400);observations.narrow=await layout();await capture('controls-narrow');
 await command('Emulation.setDeviceMetricsOverride',{width:400,height:780,deviceScaleFactor:1,mobile:false});await evaluate(`document.documentElement.style.setProperty('--font-scale','1')`);await delay(300);observations.mobile=await layout();await check(`(()=>{const header=document.querySelector('.titlebar').getBoundingClientRect();return ['.collection-search','.title-tools','.window-controls'].every(selector=>{const r=document.querySelector(selector).getBoundingClientRect();return r.left>=0&&r.right<=innerWidth+1&&r.bottom<=header.bottom+1;});})()`,'400px titlebar search, tools and window controls stay visible');await capture('controls-mobile');
 for(const [key,value] of Object.entries({dark:observations.dark,scale160:observations.scale160,narrow:observations.narrow,mobile:observations.mobile}))if(value.overflow||!value.outputFits)throw new Error('Layout '+key+': '+JSON.stringify(value));
 await command('Emulation.clearDeviceMetricsOverride');await evaluate(`document.documentElement.style.setProperty('--font-scale','1')`);if(metadata)await albumMetadata();await evaluate(`const search=document.querySelector('[aria-label="Search library"]');search.value='';search.dispatchEvent(new Event('input',{bubbles:true}));document.querySelector('.liked-toggle').click()`);await delay(400);await capture('liked-only');
 await new Promise((resolve,reject)=>{if(child.exitCode!==null)return resolve();child.once('exit',resolve);setTimeout(()=>reject(new Error('App did not finish')),55000).unref();});
 const report=JSON.parse(await readFile(path.join(profile,'collection-report.json'),'utf8'));if(!report.passed)throw new Error(report.error);observations.native=report;
 // Reopen the same isolated profile to verify saved width against the real app.
 ws.close();const reopenStarted=Date.now();
 reopened=spawn(executable,[],{cwd:root,windowsHide:true,env:{...process.env,SELECTA_PROFILE:profile,SELECTA_VERIFY_MODE:'ui',SELECTA_VERIFY_STARTED:String(reopenStarted),WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:`--remote-debugging-port=${port} --remote-debugging-address=127.0.0.1`},stdio:'ignore'});
 let restored;for(let i=0;i<160&&!restored;i++){try{restored=(await(await fetch(`http://127.0.0.1:${port}/json/list`)).json()).find(t=>t.type==='page'&&t.url.startsWith('http://tauri.localhost'));}catch{}if(!restored)await delay(100);}if(!restored)throw new Error('No reopened generated WebView2');
 ws=new WebSocket(restored.webSocketDebuggerUrl);await new Promise((resolve,reject)=>{ws.addEventListener('open',resolve,{once:true});ws.addEventListener('error',reject,{once:true});});ws.addEventListener('message',event=>{const msg=JSON.parse(event.data),task=pending.get(msg.id);if(task){pending.delete(msg.id);msg.error?task.reject(new Error(JSON.stringify(msg.error))):task.resolve(msg.result);}});
 await until(`!!document.querySelector('.genre-rail')&&!document.querySelector('.genre-rail').hidden&&Math.abs(document.querySelector('.genre-rail').getBoundingClientRect().width-${observations.drag.saved-10})<2&&Number(localStorage.getItem('selecta.sidebarWidth'))===${observations.drag.saved-10}`,'Saved width present after reopening');
 observations.restoredWidth=await evaluate(`Number(localStorage.getItem('selecta.sidebarWidth'))`);
 if(metadata){const saved=await ipc('track_details',{id:observations.metadata.id});if(saved.track.genre!=='Album metadata test')throw new Error('Album metadata did not survive process restart');observations.checks.push('Album genre persists after a second native app launch');}
 await new Promise((resolve,reject)=>{if(reopened.exitCode!==null)return resolve();reopened.once('exit',resolve);setTimeout(()=>reject(new Error('Reopen did not finish')),95000).unref();});
 const restoredReport=JSON.parse(await readFile(path.join(profile,'ui-report.json'),'utf8'));if(!restoredReport.passed)throw new Error('Reopen: '+restoredReport.error);observations.reopened=restoredReport;observations.checks.push('Saved sidebar width restored on a separate native app run; existing UI/playback checks pass');observations.passed=true;
observations.qualification='Fresh generated 503-track Windows/Tauri profile, dummy settings, hidden WebView2 IPC/DOM/pointer input and actual captures. No personal profile, desktop input, paid network, hardware/foreground or screen-reader attestation.';
 await writeFile(path.join(out,'observations.json'),JSON.stringify(observations,null,2));console.log(JSON.stringify({passed:true,out,sha256:observations.executableSha256,checks:observations.native.collection.likedPlayback}));
}catch(error){observations.passed=false;observations.error=String(error);if(ws?.readyState===1)try{observations.dom=await evaluate(`document.body.innerText.slice(0,14000)`);await capture('failure');}catch{}await writeFile(path.join(out,'observations.json'),JSON.stringify(observations,null,2));throw error;}finally{ws?.close();if(child.exitCode===null)child.kill();if(reopened?.exitCode===null)reopened.kill();}
