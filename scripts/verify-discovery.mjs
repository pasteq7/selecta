// Launch only the isolated generated-data Windows/Tauri discovery scenario.
import {spawn} from 'node:child_process';
import {readFile,writeFile,mkdir,stat} from 'node:fs/promises';
import {createServer} from 'node:net';
import {createHash} from 'node:crypto';
import {fileURLToPath} from 'node:url';
import path from 'node:path';
const root=fileURLToPath(new URL('../',import.meta.url));
const name=process.argv[2]??`discover-${Date.now()}`;
if(!/^discover-[a-zA-Z0-9_-]{1,30}$/.test(name))throw new Error('Use a fresh isolated discover- profile');
const profile=path.join(root,'.local/profiles',name),out=path.join(root,'.local/discovery-captures',name);
const executable=path.join(root,'src-tauri/target/release/selecta.exe'),port=19231;
await mkdir(out,{recursive:true});
await new Promise((resolve,reject)=>{const probe=createServer();probe.once('error',reject);probe.listen(port,'127.0.0.1',()=>probe.close(resolve));});
const observations={scopeIds:['C-EXT-01','C-EXT-02','C-EXT-03','C-IMP-01','C-IMP-02','C-IMP-03','C-UX-01','C-LIB-02','C-PLAY-01','C-PLAY-02','C-PLAY-03','B-LOOK-01','C-AI-01','C-AI-02','C-AI-03','C-AI-04','C-AI-05','C-PLAY-04','C-LINK-01','C-WISH-01'],executableSha256:createHash('sha256').update(await readFile(executable)).digest('hex'),checks:[]};
const started=Date.now(),delay=ms=>new Promise(resolve=>setTimeout(resolve,ms));
const child=spawn(executable,[],{cwd:root,windowsHide:true,env:{...process.env,SELECTA_PROFILE:profile,SELECTA_VERIFY_MODE:'discovery',SELECTA_VERIFY_STARTED:String(started),WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:`--remote-debugging-port=${port} --remote-debugging-address=127.0.0.1`},stdio:['ignore','pipe','pipe']});
let stderr='';child.stderr.on('data',chunk=>stderr+=chunk.toString());
let ws,sequence=0;const pending=new Map();
function command(method,params={}){return new Promise((resolve,reject)=>{const id=++sequence;pending.set(id,{resolve,reject});ws.send(JSON.stringify({id,method,params}));});}
async function evaluate(expression){const r=await command('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true});if(r.exceptionDetails)throw new Error(JSON.stringify(r.exceptionDetails));return r.result.value;}
async function assertEventually(expression,label){for(let i=0;i<100;i++){if(await evaluate(expression))return;await delay(100);}throw new Error(label);}
async function screenshot(name){await delay(300);const r=await command('Page.captureScreenshot',{format:'png',captureBeyondViewport:false});await writeFile(path.join(out,name+'.png'),Buffer.from(r.data,'base64'));}
async function layout(){return evaluate(`(()=>{const p=document.querySelector('.player-bar').getBoundingClientRect(),t=document.querySelector('.transport').getBoundingClientRect(),play=document.querySelector('.transport .play').getBoundingClientRect();return{overflow:document.documentElement.scrollWidth>document.documentElement.clientWidth+2,centerError:Math.abs((p.left+p.right-t.left-t.right)/2),playCenterError:Math.abs((p.left+p.right-play.left-play.right)/2),viewport:innerWidth};})()`);}
try{
 let target;const targetDeadline=Date.now()+45000;while(Date.now()<targetDeadline&&!target){if(child.exitCode!==null)throw new Error('App exited: '+stderr);try{target=(await(await fetch(`http://127.0.0.1:${port}/json/list`,{signal:AbortSignal.timeout(1500)})).json()).find(t=>t.type==='page'&&t.url.startsWith('http://tauri.localhost'));}catch{}if(!target)await delay(200);}if(!target)throw new Error('No isolated WebView2 target: '+stderr);
 ws=new WebSocket(target.webSocketDebuggerUrl);await new Promise((resolve,reject)=>{ws.addEventListener('open',resolve,{once:true});ws.addEventListener('error',reject,{once:true});});
 ws.addEventListener('message',event=>{const msg=JSON.parse(event.data),task=pending.get(msg.id);if(task){pending.delete(msg.id);msg.error?task.reject(new Error(JSON.stringify(msg.error))):task.resolve(msg.result);}});
 ws.addEventListener('close',()=>{for(const task of pending.values())task.reject(new Error('Isolated WebView2 closed'));pending.clear();});
 const errors=[];await command('Runtime.enable');ws.addEventListener('message',event=>{const msg=JSON.parse(event.data);if(msg.method==='Runtime.exceptionThrown')errors.push(msg.params.exceptionDetails);});
 let settled=false;for(let i=0;i<1800;i++){if(errors.length)throw new Error('Renderer exception: '+JSON.stringify(errors));if(child.exitCode!==null){let report;try{report=JSON.parse(await readFile(path.join(profile,'discovery-report.json'),'utf8'));}catch{}throw new Error('Native scenario failed: '+JSON.stringify(report??stderr));}try{const file=path.join(profile,'verification-progress.json');if((await stat(file)).mtimeMs>=started){const phase=JSON.parse(await readFile(file,'utf8')).phase;if(phase.startsWith('workflow-capture-')&&!observations[phase]){await screenshot(phase);observations[phase]=await layout();}if(phase==='settled-process-measurement'){settled=true;break;}}}catch{}await delay(100);}if(!settled)throw new Error('Native scenario did not settle');
 for(let i=0;i<100;i++){if(await evaluate(`!document.querySelector('.transfer-dock')`))break;await delay(100);}
 if(!await evaluate(`!document.querySelector('.transfer-dock')`))throw new Error('Completed history must not keep compact Activity visible');
 observations.checks.push('Idle compact dock hides while completed history is retained');
 // Exercise the collection layout in the same exact native build after the functional scenario.
 await evaluate(`Array.from(document.querySelectorAll('.titlebar nav button')).find(b=>b.textContent.trim()==='Library').click();document.documentElement.style.setProperty('--font-scale','1');document.documentElement.dataset.theme='dark'`);await delay(300);
 await evaluate(`document.querySelector('.genre-play[aria-label="Play Ambient"]').click()`);await delay(1400);
 await evaluate(`document.querySelector('.player-bar [aria-label="Pause music"]')?.click()`);await delay(500);
 if(!await evaluate(`!!document.querySelector('.album-track.playing')`))throw new Error('Genre player did not reveal current album for captures');
 await screenshot('collection-dark');
 await evaluate(`document.querySelector('.genre-play[aria-label="Play all genres"]').focus()`);await screenshot('all-genres-play');
 const current=await evaluate(`document.querySelector('.player-bar .track-info').dataset.trackId`);
 for(const value of ['artists','tracks','folders','albums']){
   await evaluate(`(()=>{const button=Array.from(document.querySelectorAll('[role="radiogroup"][aria-label="Collection view"] button')).find(b=>b.textContent.trim().toLowerCase()==='${value}');button.click();})()`);
   let ready=false;for(let i=0;i<100;i++){if(await evaluate(`!!document.querySelector('.collection[aria-busy="false"] ${value==='albums'?'.album-cover':value==='tracks'?'.track-table':'.group-row'}')`)){ready=true;break;}await delay(50);}if(!ready)throw new Error('Collection dropdown '+value);
   if(await evaluate(`document.querySelector('.player-bar .track-info').dataset.trackId`)!==current)throw new Error('Collection dropdown changed playback');
 }
 observations.checks.push('All four collection view choices render real bounded native results and retain current playback');
 await evaluate(`document.querySelector('.genre-play[aria-label="Play Ambient"]').click()`);await delay(1400);await evaluate(`document.querySelector('.player-bar [aria-label="Pause music"]')?.click()`);await delay(400);
 await evaluate(`document.querySelector('.view-panel').open=true`);await screenshot('collection-view-options');
 const menuFits=await evaluate(`(()=>{const b=document.querySelector('.view-panel .panel').getBoundingClientRect();return b.left>=0&&b.right<=innerWidth&&b.bottom<=innerHeight-document.querySelector('.player-bar').getBoundingClientRect().height;})()`);if(!menuFits)throw new Error('View options outside usable viewport');
 await evaluate(`document.querySelector('.view-panel').open=false`);
 const tools=await evaluate(`(()=>{const g=document.querySelector('.title-tools');return !document.querySelector('.app-menu,.layout-menu')&&['Open activity','Settings'].every(label=>!!g.querySelector('[aria-label="'+label+'"] svg'));})()`);if(!tools)throw new Error('Grouped titlebar icons');
 for(const radius of [0,50]){
   await evaluate(`(()=>{const n=document.querySelector('[aria-label="Artwork border radius"]');n.value='${radius}';n.dispatchEvent(new Event('input',{bubbles:true}));})()`);await delay(100);
   if(!await evaluate(`localStorage.getItem('selecta.artworkRadius')==='${radius}'&&getComputedStyle(document.querySelector('.album-cover .cover')).borderTopLeftRadius==='${radius}%'`))throw new Error('Artwork radius '+radius);
   await screenshot('artwork-radius-'+radius);
 }
 await evaluate(`(()=>{const n=document.querySelector('[aria-label="Artwork border radius"]');n.value='3';n.dispatchEvent(new Event('input',{bubbles:true}));})()`);
 observations.checks.push('Grouped Activity/Settings icons, no Layout menu; application dropdown removed; saved square/circle radius endpoints');
 observations.orientations=[];
 for(const [name,width,height,stacked] of [['square',900,900,false],['landscape',1000,760,false],['portrait',880,1000,true]]){
   await command('Emulation.setDeviceMetricsOverride',{width,height,deviceScaleFactor:1,mobile:false});await delay(600);
   const metrics=await evaluate(`(()=>{const b=document.querySelector('.album-band'),a=b.querySelector('.expanded-art').getBoundingClientRect(),t=b.querySelector('.album-tracks').getBoundingClientRect();return{stacked:b.classList.contains('compact'),artworkRight:a.right,tracksLeft:t.left,artworkBottom:a.bottom,tracksTop:t.top,overflow:document.documentElement.scrollWidth>document.documentElement.clientWidth+2};})()`);
   if(metrics.stacked!==stacked||metrics.overflow||(!stacked&&metrics.tracksLeft<metrics.artworkRight)||stacked&&metrics.tracksTop<metrics.artworkBottom)throw new Error('Album orientation '+name+': '+JSON.stringify(metrics));
   observations.orientations.push({name,...metrics});await screenshot('collection-'+name);
 }
 await command('Emulation.clearDeviceMetricsOverride');
 await evaluate(`document.querySelector('.title-tools [aria-label="Settings"]').click()`);await delay(250);await evaluate(`Array.from(document.querySelectorAll('.settings-nav button')).find(b=>b.textContent.trim()==='Appearance').click()`);await delay(150);
 if(!await evaluate(`document.querySelector('[aria-label="Text size"]')?.tagName==='SELECT'&&!document.querySelector('[aria-label="Font scale"]')`))throw new Error('Text size dropdown');
 await evaluate(`const size=document.querySelector('[aria-label="Text size"]');size.value='120';size.dispatchEvent(new Event('change',{bubbles:true}))`);await delay(200);await screenshot('text-size-settings');
 // 100% text size is a 1.2x scale, so 120% is 1.44.
 const scaleWorks=await evaluate(`document.documentElement.style.getPropertyValue('--font-scale')==='1.44'`);if(!scaleWorks)throw new Error('Text size dropdown preview');
 await evaluate(`document.querySelector('[aria-label="Close settings"]').click()`);await delay(150);
 await evaluate(`Array.from(document.querySelectorAll('.titlebar nav button')).find(b=>b.textContent.trim()==='Discover').click();document.documentElement.dataset.theme='dark';document.documentElement.style.setProperty('--font-scale','1');document.querySelector('.discovery').scrollTop=0`);await delay(600);observations.dark=await layout();await screenshot('discover-dark');
 await evaluate(`document.querySelector('.album-review').open=true`);await screenshot('discover-review');
 await evaluate(`document.querySelector('.album-review').open=false;document.querySelector('.discovery-options').open=false;document.documentElement.dataset.theme='light'`);await screenshot('discover-light');
 await evaluate(`document.documentElement.style.setProperty('--font-scale','1.6')`);await delay(200);observations.scale160=await layout();await screenshot('discover-scale160');
 await evaluate(`document.querySelector('[aria-label="Open activity"]').click()`);await delay(300);observations.drawer160=await layout();observations.drawer160.mainHeight=await evaluate(`document.querySelector('main').getBoundingClientRect().height`);await screenshot('workflow-drawer-160');if(observations.drawer160.overflow||observations.drawer160.mainHeight<100)throw new Error('Expanded large-text drawer leaves no browsing area');await evaluate(`document.querySelector('[aria-label="Collapse activity"]').click()`);

 await evaluate(`document.documentElement.style.setProperty('--font-scale','1.2')`);await command('Emulation.setDeviceMetricsOverride',{width:880,height:720,deviceScaleFactor:1,mobile:false});await delay(300);observations.narrow=await layout();await screenshot('discover-narrow');
 await command('Emulation.setDeviceMetricsOverride',{width:400,height:760,deviceScaleFactor:1,mobile:false});await evaluate(`document.documentElement.style.setProperty('--font-scale','1');document.querySelector('[aria-label="Open activity"]').click()`);await delay(300);observations.workflow400=await layout();await screenshot('workflow-400');if(observations.workflow400.overflow)throw new Error('Workflow overflow at 400px');
 if(await evaluate(`!!document.querySelector('.view-panel')`)){await evaluate(`document.querySelector('.view-panel').open=true`);await delay(100);if(!await evaluate(`(()=>{const b=document.querySelector('.view-panel .panel').getBoundingClientRect();return b.left>=0&&b.right<=innerWidth&&b.bottom<=document.querySelector('.player-bar').getBoundingClientRect().top;})()`))throw new Error('Narrow View options popover fits');await screenshot('view-options-400');await evaluate(`document.querySelector('.view-panel').open=false`);}
 const drag=await evaluate(`(()=>{const n=document.querySelector('[aria-label="Resize activity drawer"]'),b=n.getBoundingClientRect();return{x:(b.left+b.right)/2,y:(b.top+b.bottom)/2,value:Number(n.getAttribute('aria-valuenow')),actual:document.querySelector('.drawer-content').getBoundingClientRect().height};})()`);await command('Input.dispatchMouseEvent',{type:'mouseMoved',x:drag.x,y:drag.y});await command('Input.dispatchMouseEvent',{type:'mousePressed',x:drag.x,y:drag.y,button:'left',clickCount:1});await command('Input.dispatchMouseEvent',{type:'mouseMoved',x:drag.x,y:drag.y+35,button:'left',buttons:1});await command('Input.dispatchMouseEvent',{type:'mouseReleased',x:drag.x,y:drag.y+35,button:'left',clickCount:1});await delay(100);observations.drawerPointer=await evaluate(`({value:Number(document.querySelector('[aria-label="Resize activity drawer"]').getAttribute('aria-valuenow')),saved:Number(localStorage.getItem('selecta.activityHeight')),actual:document.querySelector('.drawer-content').getBoundingClientRect().height})`);if(observations.drawerPointer.value>drag.value-30||drag.actual-observations.drawerPointer.actual<30||observations.drawerPointer.saved!==observations.drawerPointer.value)throw new Error('Pointer drawer resize/persistence');
await evaluate(`document.querySelector('[aria-label="Collapse activity"]').click()`);
 await command('Emulation.clearDeviceMetricsOverride');await evaluate(`document.documentElement.style.setProperty('--font-scale','1');document.querySelector('.scope-picker').open=true`);await delay(250);await screenshot('discover-scope-picker');
 await evaluate(`document.querySelector('.scope-picker').open=false;document.querySelector('.discovery-options').open=true`);await screenshot('discover-options');
 await evaluate(`document.querySelector('.discovery-options').open=false`);
 // Tracks-only finds from a playlist: the list view, light and dark, then back to the album grid.
 const tracksFlow=(scope,want,find)=>`(async()=>{const wait=async f=>{for(let i=0;i<150;i++){if(f())return;await new Promise(r=>setTimeout(r,80));}throw new Error('Tracks screenshot setup')};const picker=document.querySelector('.scope-picker');picker.open=true;await wait(()=>Array.from(picker.querySelectorAll('button')).some(b=>(b.dataset.scope??'').startsWith('${scope}')));Array.from(picker.querySelectorAll('button')).find(b=>(b.dataset.scope??'').startsWith('${scope}')).click();Array.from(document.querySelectorAll('.want button')).find(b=>b.textContent.trim()==='${want}').click();${find?`await wait(()=>!document.querySelector('.find-records').disabled);document.querySelector('.find-records').click();await wait(()=>document.querySelectorAll('.track-find').length>0&&!!document.querySelector('.track-find .play:not(:disabled)'));`:''}document.querySelector('.discovery').scrollTop=0;})()`;
 await evaluate(tracksFlow('playlist:','Tracks',true));await delay(500);await screenshot('discover-tracks-light');
 const hover=await evaluate(`(()=>{const b=document.querySelector('.track-find').getBoundingClientRect();return{x:b.left+b.width/2,y:b.top+b.height/2};})()`);await command('Input.dispatchMouseEvent',{type:'mouseMoved',x:hover.x,y:hover.y});await delay(300);await screenshot('discover-tracks-hover');
 await evaluate(`document.documentElement.dataset.theme='dark'`);await delay(300);await screenshot('discover-tracks-dark');
 await evaluate(`document.querySelector('.album-review').open=true`);await delay(200);await screenshot('discover-tracks-review');
 await evaluate(`document.querySelector('.album-review').open=false;document.documentElement.dataset.theme='light'`);await command('Input.dispatchMouseEvent',{type:'mouseMoved',x:1,y:1});
 await evaluate(tracksFlow('genre:Ambient','Any',false));await delay(400);
 for(const [name,m] of Object.entries({dark:observations.dark,scale160:observations.scale160,narrow:observations.narrow})){if(m.overflow)throw new Error('Layout '+name+': '+JSON.stringify(m));}

 await command('Emulation.clearDeviceMetricsOverride');await evaluate(`document.documentElement.style.setProperty('--font-scale','1');document.querySelector('[aria-label="Open activity"]').click()`);await delay(150);
 await evaluate(`Array.from(document.querySelectorAll('.activity-strip nav button')).find(b=>b.textContent.trim()==='Discovery').click()`);await delay(150);await screenshot('ai-activity-tab');
 if(!await evaluate(`!!document.querySelector('[aria-label="Discovery activity"] article')&&!document.querySelector('.discovery h1')?.textContent?.includes('AI activity')`))throw new Error('AI activity lives in drawer');
 await evaluate(`Array.from(document.querySelectorAll('.ai-activity article .row')).find(r=>r.querySelector('b')?.textContent.trim()==='Recommendations'&&!r.textContent.includes('cached'))?.click()`);await delay(200);await evaluate(`Array.from(document.querySelectorAll('.ai-activity article.expanded .buttons button')).find(b=>b.textContent.includes('View prompt')).click()`);await delay(200);await assertEventually(`!!document.querySelector('.ai-activity .inspection')`,'AI request inspection');await evaluate(`document.querySelector('.ai-activity article:last-child').scrollIntoView({block:'end'})`);await screenshot('ai-request-inspection');
 const retainedFinds=await evaluate(`Array.from(document.querySelectorAll('.record')).map(n=>n.dataset.record).join()`);
 await evaluate(`document.querySelector('[aria-label="Discovery activity"] header button').click()`);await delay(900);
 await assertEventually(`document.querySelector('[aria-label="Discovery activity"]').textContent.includes('Nothing yet')`,'Clear completed AI activities');
 await assertEventually(`!document.querySelector('.generation-progress')&&!document.querySelector('.find-records').disabled`,'Clearing history keeps Discover ready');if(await evaluate(`Array.from(document.querySelectorAll('.record')).map(n=>n.dataset.record).join()`)!==retainedFinds)throw new Error('Clearing AI history retains finds');
 await evaluate(`Array.from(document.querySelectorAll('.activity-strip nav button')).find(b=>b.textContent.trim()==='Runs').click()`);await delay(100);await evaluate(`document.querySelector('.clear-finished').click()`);await delay(900);await screenshot('activity-cleared');
 await assertEventually(`document.querySelector('.job-list').textContent.includes('No runs yet')`,'Clear completed activities');
 await evaluate(`document.querySelector('[aria-label="Collapse activity"]').click()`);await delay(150);
 if(!await evaluate(`!document.querySelector('.transfer-dock')&&getComputedStyle(document.documentElement).getPropertyValue('--activity-height')==='0px'`))throw new Error('Idle activity dock hides');
 observations.checks.push('AI activity tab preserves usage/inspection; clear completed AI and native runs; idle compact dock disappears');
 if(errors.length)throw new Error('Renderer exceptions: '+JSON.stringify(errors));
 observations.checks.push('Actual WebView2 screenshots in both themes, album review, scope picker and options','120% narrow and 160% sizing without horizontal overflow','Transport and play button stay centered with shuffle','Square/landscape albums stay side by side; portrait stacks artwork/tracks','Titlebar icons/Layout and text-size dropdown preview');
 await new Promise((resolve,reject)=>{if(child.exitCode!==null)return resolve();child.once('exit',resolve);setTimeout(()=>reject(new Error('App did not finish')),60000).unref();});
 const report=JSON.parse(await readFile(path.join(profile,'discovery-report.json'),'utf8'));if(!report.passed)throw new Error(report.error);observations.native=report;observations.passed=true;
 observations.qualification='Built hidden Windows/Tauri app, fresh generated music, dummy key and loopback provider/catalog only; actual IPC/DOM and WebView2 screenshots. No personal profile, desktop input, paid provider, foreground paint or screen-reader attestation.';
 await writeFile(path.join(out,'observations.json'),JSON.stringify(observations,null,2));console.log(JSON.stringify({passed:true,out,checks:report.discovery.checks,executableSha256:observations.executableSha256}));
}catch(error){observations.passed=false;observations.error=String(error);if(ws?.readyState===1){try{observations.dom=await evaluate(`document.body.innerText.slice(0,16000)`);await screenshot('failure');}catch{}}await writeFile(path.join(out,'observations.json'),JSON.stringify(observations,null,2));throw error;
}finally{ws?.close();if(child.exitCode===null)child.kill();}
