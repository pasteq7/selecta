// Real built Windows/WebView2 check. Use only an existing generated collection fixture.
import {spawn} from 'node:child_process';
import {readFile,writeFile,mkdir,stat} from 'node:fs/promises';
import {createServer} from 'node:net';
import {createHash} from 'node:crypto';
import {fileURLToPath} from 'node:url';
import path from 'node:path';
const root=fileURLToPath(new URL('../',import.meta.url));
const name=process.argv[2]??'collection-workflows-c';
if(!/^[a-zA-Z0-9_-]{1,40}$/.test(name))throw new Error('Use an isolated generated profile name');
const profile=path.join(root,'.local/profiles',name),out=path.join(root,'.local/expanded-album-captures');
const executable=path.join(root,'src-tauri/target/release/selecta.exe'),port=19229;
await mkdir(out,{recursive:true});
await new Promise((resolve,reject)=>{const probe=createServer();probe.once('error',reject);probe.listen(port,'127.0.0.1',()=>probe.close(resolve));});
const observations={scopeIds:['C-UX-01','C-LIB-02','C-PLAY-01'],executableSha256:createHash('sha256').update(await readFile(executable)).digest('hex'),checks:[]};
const started=Date.now();
const child=spawn(executable,[],{cwd:root,windowsHide:true,env:{...process.env,SELECTA_PROFILE:profile,SELECTA_VERIFY_MODE:'ui',SELECTA_VERIFY_STARTED:String(started),WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:`--remote-debugging-port=${port} --remote-debugging-address=127.0.0.1`},stdio:'ignore'});
const delay=ms=>new Promise(resolve=>setTimeout(resolve,ms));
let ws,sequence=0;const pending=new Map();
function command(method,params={}){return new Promise((resolve,reject)=>{const id=++sequence;pending.set(id,{resolve,reject});ws.send(JSON.stringify({id,method,params}));});}
async function evaluate(expression){const r=await command('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true});if(r.exceptionDetails)throw new Error(JSON.stringify(r.exceptionDetails));return r.result.value;}
async function check(expression,label){if(!await evaluate(expression))throw new Error(label);observations.checks.push(label);}
async function until(expression,label,attempts=100){for(let i=0;i<attempts;i++){if(await evaluate(expression))return;await delay(80);}throw new Error(label);}
async function screenshot(name){await delay(200);const r=await command('Page.captureScreenshot',{format:'png',captureBeyondViewport:false});await writeFile(path.join(out,name+'.png'),Buffer.from(r.data,'base64'));}
async function metrics(){return evaluate(`(()=>{const band=document.querySelector('.album-band'),art=band.querySelector('.expanded-art'),rows=band.querySelector('.track-rows');return{viewport:innerWidth,scale:getComputedStyle(document.body).zoom,artwork:art.offsetHeight,rows:rows.offsetHeight,reflection:band.dataset.reflection,reflectionHeight:parseFloat(band.style.getPropertyValue('--reflection-height')),overflow:document.documentElement.scrollWidth>document.documentElement.clientWidth+2,compact:band.classList.contains('compact')};})()`);}
async function frame(){await delay(700);await evaluate(`document.querySelector('.album-band').scrollIntoView({block:'start',behavior:'instant'})`);await delay(150);}
try{
 let target;for(let i=0;i<100&&!target;i++){try{target=(await(await fetch(`http://127.0.0.1:${port}/json/list`)).json()).find(t=>t.type==='page'&&t.url.startsWith('http://tauri.localhost'));}catch{}if(!target)await delay(200);}if(!target)throw new Error('No isolated WebView2 target');
 ws=new WebSocket(target.webSocketDebuggerUrl);await new Promise((resolve,reject)=>{ws.addEventListener('open',resolve,{once:true});ws.addEventListener('error',reject,{once:true});});
 ws.addEventListener('message',event=>{const msg=JSON.parse(event.data),task=pending.get(msg.id);if(task){pending.delete(msg.id);msg.error?task.reject(new Error(JSON.stringify(msg.error))):task.resolve(msg.result);}});
 ws.addEventListener('close',()=>{for(const task of pending.values())task.reject(new Error('Isolated WebView2 connection closed'));pending.clear();});
 let settled=false;for(let i=0;i<700;i++){if(child.exitCode!==null)throw new Error('Native harness exited early');try{const file=path.join(profile,'verification-progress.json');if((await stat(file)).mtimeMs>=started&&JSON.parse(await readFile(file,'utf8')).phase==='settled-process-measurement'){settled=true;break;}}catch{}await delay(100);}if(!settled)throw new Error('Native harness did not settle');
 await evaluate(`(()=>{for(const label of ['Show Browse sidebar']){const input=document.querySelector('[aria-label="'+label+'"]');input.checked=true;input.dispatchEvent(new Event('change',{bubbles:true}));}document.documentElement.dataset.theme='dark';document.querySelector('.album-cover').click();})()`);
 await until(`!!document.querySelector('.album-track')&&!!document.querySelector('.expanded-art img')`,'Album with native artwork');await delay(500);
 await check(`(()=>{const b=document.querySelector('.album-band'),h=b.querySelector('.album-heading');return h.querySelector('h2')&&h.querySelector('p')&&h.getBoundingClientRect().bottom<=b.querySelector('.track-rows').getBoundingClientRect().top&&!b.querySelector('.album-actions,[aria-label="Previous album"],[aria-label="Next album"],[aria-label^="Enqueue"],[aria-label^="Details for"]');})()`,'Title/artist above tracks; removed controls absent');
 await check(`document.querySelector('.expanded-art').offsetWidth>=220`,'Larger artwork');
 await check(`!document.querySelector('.show-more,.track-pages')`,'Tracklist has no manual disclosure');await until(`document.querySelector('.album-band').dataset.reflection==='true'`,'Long-list reflection');
 await frame();observations.darkLong=await metrics();await screenshot('expanded-album-dark');
 await check(`(()=>{const r=document.querySelector('.art-reflection'),s=getComputedStyle(r);return r.getAttribute('aria-hidden')==='true'&&s.pointerEvents==='none'&&s.maskImage.includes('linear-gradient')&&Number(s.opacity)>0&&r.offsetHeight<=document.querySelector('.expanded-art').offsetHeight*.61;})()`,'Reflection is faint, masked, bounded and decorative');
 await evaluate(`document.documentElement.dataset.theme='light'`);await delay(250);await screenshot('expanded-album-light');
 // Resolve CSS colors through canvas, including color-mix, for the current and extreme palettes.
 observations.contrast=await evaluate(`(()=>{const b=document.querySelector('.album-band'),saved=b.style.getPropertyValue('--album-color'),theme=document.documentElement.dataset.theme,results=[];const c=document.createElement('canvas').getContext('2d');function rgb(value){c.clearRect(0,0,1,1);c.fillStyle=value;c.fillRect(0,0,1,1);return [...c.getImageData(0,0,1,1).data].slice(0,3);}function lum(v){return v.map(n=>{n/=255;return n<=.04045?n/12.92:((n+.055)/1.055)**2.4;}).reduce((s,v,i)=>s+v*[.2126,.7152,.0722][i],0);}for(const mode of ['dark','light'])for(const palette of [saved,'#ffffff','#000000','#ff0000','#00ff00','#0000ff']){document.documentElement.dataset.theme=mode;b.style.setProperty('--album-color',palette);const p=document.createElement('span');p.style.color='color-mix(in srgb,var(--album-color) 10%,var(--album-surface))';b.append(p);const bg=lum(rgb(getComputedStyle(p).color));p.remove();for(const selector of ['h2','.album-heading p','.album-heading small','.track-name','.track-duration']){const fg=lum(rgb(getComputedStyle(b.querySelector(selector)).color));results.push({mode,palette,selector,ratio:(Math.max(bg,fg)+.05)/(Math.min(bg,fg)+.05)});}}b.style.setProperty('--album-color',saved);document.documentElement.dataset.theme=theme;return{minimum:Math.min(...results.map(r=>r.ratio)),results};})()`);
 if(observations.contrast.minimum<4.5)throw new Error('Text contrast below 4.5: '+JSON.stringify(observations.contrast.results.toSorted((a,b)=>a.ratio-b.ratio).slice(0,3)));
 observations.checks.push('Current artwork and extreme palettes: text contrast >= 4.5 in both themes');
 await evaluate(`document.documentElement.style.setProperty('--font-scale','1.6')`);await delay(400);observations.scale160=await metrics();if(observations.scale160.overflow)throw new Error('160% overflow');await frame();await screenshot('expanded-album-scale160');
 await evaluate(`document.documentElement.style.setProperty('--font-scale','1.2')`);await command('Emulation.setDeviceMetricsOverride',{width:880,height:720,deviceScaleFactor:1,mobile:false});await delay(450);observations.narrow=await metrics();if(observations.narrow.overflow||observations.narrow.compact)throw new Error('Narrow layout / reflection');await frame();await screenshot('expanded-album-narrow');
 observations.checks.push('120% landscape layout stays side by side and 160% text has no horizontal overflow');
 await command('Emulation.clearDeviceMetricsOverride');await delay(300);
 await evaluate(`document.querySelectorAll('.album-cover')[1].click()`);await until(`document.querySelectorAll('.album-track').length===1&&document.querySelector('.album-band').dataset.reflection==='false'`,'Short-list reflection hidden');await frame();observations.short=await metrics();await screenshot('expanded-album-short');observations.checks.push('One-track album: no reflection');
 await evaluate(`document.querySelector('[aria-label="Close album tracks"]').click()`);await until(`!document.querySelector('.album-band')`,'Close album');await check(`document.activeElement===document.querySelectorAll('.album-cover')[1]`,'Close restores selected cover focus');
 await new Promise((resolve,reject)=>{if(child.exitCode!==null)return resolve();child.once('exit',resolve);setTimeout(()=>reject(new Error('App did not finish')),30000).unref();});
 const report=JSON.parse(await readFile(path.join(profile,'ui-report.json'),'utf8'));if(!report.passed)throw new Error(report.error);observations.nativeUiPassed=true;observations.passed=true;
 observations.qualification='Built hidden Windows/Tauri app, generated music/artwork and dummy settings; loopback DevTools screenshots and viewport emulation. No personal profile, desktop input, foreground paint or screen-reader attestation.';
 await writeFile(path.join(out,'observations.json'),JSON.stringify(observations,null,2));console.log(JSON.stringify({passed:true,out,checks:observations.checks,minimumContrast:observations.contrast.minimum,executableSha256:observations.executableSha256}));
}catch(error){observations.passed=false;observations.error=String(error);await writeFile(path.join(out,'observations.json'),JSON.stringify(observations,null,2));throw error;
}finally{ws?.close();if(child.exitCode===null)child.kill();}
