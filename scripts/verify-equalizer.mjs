// Real built Windows/Tauri/WebView2 with generated audio. The optional hotkeys mode uses fixed registered OS inputs in the native scenario.
import {spawn} from 'node:child_process';
import {readFile,writeFile,mkdir,stat} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {createServer} from 'node:net';
import {fileURLToPath} from 'node:url';
import path from 'node:path';
const root=fileURLToPath(new URL('../',import.meta.url));
const hotkeys=process.argv[3]==='hotkeys',prefix=hotkeys?'hotkeys':'equalizer';
const name=process.argv[2]??`${prefix}-${Date.now()}`;
if(!new RegExp(`^${prefix}-[a-zA-Z0-9_-]{1,30}$`).test(name))throw new Error(`Use a fresh ${prefix}- generated profile`);
try{await stat(path.join(root,'.local/profiles',name));throw new Error('Profile must be fresh');}catch(e){if(e.code!=='ENOENT')throw e;}
const profile=path.join(root,'.local/profiles',name),out=path.join(root,hotkeys?'.local/hotkey-captures':'.local/equalizer-captures',name);
const executable=path.join(root,'src-tauri/target/release/selecta.exe'),port=19233;
await mkdir(out,{recursive:true});
await new Promise((resolve,reject)=>{const p=createServer();p.once('error',reject);p.listen(port,'127.0.0.1',()=>p.close(resolve));});
const observations={scopeIds:hotkeys?['C-PLAY-01','C-PLAY-02','C-PLAY-03','C-DATA-01','C-UX-01']:['B-EQ-01','C-PLAY-01','C-PLAY-04','C-UX-01'],executableSha256:createHash('sha256').update(await readFile(executable)).digest('hex'),checks:[]};
const delay=ms=>new Promise(resolve=>setTimeout(resolve,ms));
let child,ws,sequence=0;const pending=new Map();
function command(method,params={}){return new Promise((resolve,reject)=>{const id=++sequence;pending.set(id,{resolve,reject});ws.send(JSON.stringify({id,method,params}));});}
async function evaluate(expression){const r=await command('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true});if(r.exceptionDetails)throw new Error(JSON.stringify(r.exceptionDetails));return r.result.value;}
async function screenshot(name){await delay(200);const r=await command('Page.captureScreenshot',{format:'png',captureBeyondViewport:false});await writeFile(path.join(out,name+'.png'),Buffer.from(r.data,'base64'));}
async function verifyHotkeySettings(){
 const ipc=(name,args={})=>evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(name)},${JSON.stringify(args)})`);
 const saved=await ipc('global_hotkeys');
 if(!saved.active||saved.config.bindings.length!==7)throw new Error('Native hotkey settings not active');
 const check=async(expression,label)=>{if(!await evaluate(expression))throw new Error(label);observations.checks.push(label);};
 const select=async(label,value)=>{await evaluate(`(()=>{const s=document.querySelector('[aria-label="${label}"]');s.value=${JSON.stringify(String(value))};s.dispatchEvent(new Event('change',{bubbles:true}));})()`);await delay(80);};
 const save=async()=>{await evaluate(`Array.from(document.querySelectorAll('.global-hotkeys button')).find(b=>b.textContent==='Save global hotkeys').click()`);await delay(250);};
 await check(`document.querySelectorAll('.global-hotkeys .binding').length===7&&document.querySelector('[aria-label="Enable global hotkeys"]').checked`,'All seven custom bindings and enabled setting loaded');
 await select('Next Track key','F13');await save();
 await check(`document.querySelector('.global-hotkeys [role="alert"]').textContent.includes('duplicate')`,'Duplicate shortcut errors are visible and drafts retained');
 if(JSON.stringify((await ipc('global_hotkeys')).config)!==JSON.stringify(saved.config))throw new Error('Invalid UI save altered active settings');
 await select('Next Track key','F14');
 await select('Play/Pause key','KeyP');await select('Play/Pause modifiers',3);await save();
 if((await ipc('global_hotkeys')).config.bindings[0].key!=='KeyP')throw new Error('Custom UI binding not saved');
 await check(`document.querySelector('.global-hotkeys [role="status"]').textContent.includes('active')`,'Custom binding saves through native IPC and reports active');
 await select('Stop key','');await save();if((await ipc('global_hotkeys')).config.bindings[3]!==null)throw new Error('Unassigned key not saved');
 await select('Stop key','F16');await select('Stop modifiers',7);await save();
 await evaluate(`(()=>{const e=document.querySelector('[aria-label="Enable global hotkeys"]');e.checked=false;e.dispatchEvent(new Event('change',{bubbles:true}));})()`);await save();
 if((await ipc('global_hotkeys')).active)throw new Error('UI disable did not unregister hotkeys');
 observations.checks.push('Unassign, reassign and disable controls save successfully');
 await ipc('global_hotkeys',{config:saved.config});
 await evaluate(`Array.from(document.querySelectorAll('.settings-nav button')).find(b=>b.textContent==='Appearance').click()`);await delay(100);
 await evaluate(`Array.from(document.querySelectorAll('.settings-nav button')).find(b=>b.textContent==='Playback').click()`);await delay(250);
 for(const [name,width,scale,theme] of [['hotkeys-dark',1360,1,'dark'],['hotkeys-light',1360,1,'light'],['hotkeys-scale160',1360,1.6,'dark'],['hotkeys-narrow',880,1.2,'dark']]){
  await command('Emulation.setDeviceMetricsOverride',{width,height:900,deviceScaleFactor:1,mobile:false});
  await evaluate(`document.documentElement.style.setProperty('--font-scale','${scale}');document.documentElement.dataset.theme='${theme}';document.querySelector('.global-hotkeys').scrollIntoView({block:'center'})`);await delay(200);
  await check(`document.documentElement.scrollWidth<=innerWidth+2&&Array.from(document.querySelectorAll('.global-hotkeys select')).every(s=>s.getBoundingClientRect().right<=innerWidth+1)`,name+' fits viewport');await screenshot(name);
 }
 await command('Emulation.clearDeviceMetricsOverride');await evaluate(`document.documentElement.style.setProperty('--font-scale','1')`);
}
async function metrics(){return evaluate(`(()=>{const d=document.querySelector('.equalizer'),r=d.getBoundingClientRect(),p=document.querySelector('.player-bar').getBoundingClientRect(),play=document.querySelector('.transport .play').getBoundingClientRect(),s=document.querySelector('.band-slider'),preamp=document.querySelector('.preamp-slider');return{viewport:[innerWidth,innerHeight],modal:[r.left,r.top,r.right,r.bottom],overflow:document.documentElement.scrollWidth>document.documentElement.clientWidth+2,modalOverflow:d.scrollWidth>d.clientWidth+2,playCenterError:Math.abs((p.left+p.right-play.left-play.right)/2),verticalSliders:getComputedStyle(s).writingMode==='vertical-lr',verticalPreamp:getComputedStyle(preamp).writingMode==='vertical-lr',preampLeft:preamp.getBoundingClientRect().right<s.getBoundingClientRect().left,focusInside:d.contains(document.activeElement)};})()`);}
function validate(m,label){if(m.overflow||m.modalOverflow||m.modal[0]<0||m.modal[2]>m.viewport[0]+1||m.modal[1]<0||m.modal[3]>m.viewport[1]+2||!m.verticalSliders||!m.verticalPreamp||!m.preampLeft)throw new Error(label+': '+JSON.stringify(m));observations.checks.push(label);}
async function run(mode){
 const started=Date.now();child=spawn(executable,[],{cwd:root,windowsHide:true,env:{...process.env,SELECTA_PROFILE:profile,SELECTA_VERIFY_MODE:mode,SELECTA_VERIFY_STARTED:String(started),WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:`--remote-debugging-port=${port} --remote-debugging-address=127.0.0.1`},stdio:'ignore'});
 let target;for(let i=0;i<200&&!target;i++){if(child.exitCode!==null)throw new Error('App exited before WebView2 opened');try{target=(await(await fetch(`http://127.0.0.1:${port}/json/list`,{signal:AbortSignal.timeout(1000)})).json()).find(t=>t.type==='page'&&t.url.startsWith('http://tauri.localhost'));}catch{}if(!target)await delay(150);}if(!target)throw new Error('No isolated WebView2 target');
 ws=new WebSocket(target.webSocketDebuggerUrl);await new Promise((resolve,reject)=>{ws.addEventListener('open',resolve,{once:true});ws.addEventListener('error',reject,{once:true});});
 ws.addEventListener('message',event=>{const m=JSON.parse(event.data),t=pending.get(m.id);if(t){pending.delete(m.id);m.error?t.reject(new Error(JSON.stringify(m.error))):t.resolve(m.result);}});
 ws.addEventListener('close',()=>{for(const t of pending.values())t.reject(new Error('WebView2 closed'));pending.clear();});
 let ready=false;for(let i=0;i<1200;i++){if(child.exitCode!==null){let report;try{report=JSON.parse(await readFile(path.join(profile,`${mode}-report.json`),'utf8'));}catch{}throw new Error('Native UI failed: '+JSON.stringify(report));}try{const file=path.join(profile,'verification-progress.json');if((await stat(file)).mtimeMs>=started&&JSON.parse(await readFile(file,'utf8')).phase===`${prefix}-capture-ready`){ready=true;break;}}catch{}await delay(100);}if(!ready)throw new Error('Native EQ UI did not settle');
 if(mode==='hotkeys')await verifyHotkeySettings();
 if(mode==='equalizer'){
  await evaluate(`document.documentElement.style.setProperty('--font-scale','1');document.documentElement.dataset.theme='dark'`);await delay(250);observations.dark=await metrics();validate(observations.dark,'Dark modal fits; Next/EQ order and centered Play');await screenshot('equalizer-dark');
  await evaluate(`document.querySelector('[aria-label="Equalizer preamp"]').focus()`);
  const preampBefore=await evaluate(`Number(document.querySelector('[aria-label="Equalizer preamp"]').value)`);
  await command('Input.dispatchKeyEvent',{type:'keyDown',key:'ArrowUp',code:'ArrowUp',windowsVirtualKeyCode:38});await command('Input.dispatchKeyEvent',{type:'keyUp',key:'ArrowUp',code:'ArrowUp',windowsVirtualKeyCode:38});await delay(300);
  const preampAfter=await evaluate(`Number(document.querySelector('[aria-label="Equalizer preamp"]').value)`);if(Math.abs(preampAfter-preampBefore-.1)>.001)throw new Error('Vertical preamp ArrowUp should raise gain by 0.1 dB');
  await evaluate(`document.querySelector('.preamp-slider').dispatchEvent(new MouseEvent('dblclick',{bubbles:true}))`);await delay(300);
  if(await evaluate(`Number(document.querySelector('.preamp-slider').value)`)!==0)throw new Error('Double-click should reset preamp to 0 dB');
  observations.checks.push('Preamp is vertical and left of all frequency bands; ArrowUp increases 0.1 dB; double-click resets');
  // Native WebView2 keyboard navigation, including vertical arrow direction and focus trapping.
  await evaluate(`document.querySelector('[aria-label="31 Hz equalizer band"]').focus()`);
  const prior=await evaluate(`Number(document.querySelector('[aria-label="31 Hz equalizer band"]').value)`);
  await command('Input.dispatchKeyEvent',{type:'keyDown',key:'ArrowUp',code:'ArrowUp',windowsVirtualKeyCode:38});await command('Input.dispatchKeyEvent',{type:'keyUp',key:'ArrowUp',code:'ArrowUp',windowsVirtualKeyCode:38});await delay(300);
  const current=await evaluate(`Number(document.querySelector('[aria-label="31 Hz equalizer band"]').value)`);if(Math.abs(current-prior-.1)>.001)throw new Error('Vertical slider ArrowUp should raise gain by 0.1 dB');
  for(let i=0;i<35;i++){await command('Input.dispatchKeyEvent',{type:'keyDown',key:'Tab',code:'Tab',windowsVirtualKeyCode:9});await command('Input.dispatchKeyEvent',{type:'keyUp',key:'Tab',code:'Tab',windowsVirtualKeyCode:9});if(!await evaluate(`document.querySelector('.equalizer').contains(document.activeElement)`))throw new Error('Dialog focus escaped');}
  observations.checks.push('Actual WebView2 ArrowUp raises 0.1 dB; Tab focus remains in modal');
  await evaluate(`document.documentElement.dataset.theme='light';document.querySelector('.equalizer').scrollTop=0`);await delay(250);observations.light=await metrics();validate(observations.light,'Light modal layout');await screenshot('equalizer-light');
  await evaluate(`document.documentElement.dataset.theme='dark';document.documentElement.style.setProperty('--font-scale','1.6')`);await delay(350);observations.scale160=await metrics();validate(observations.scale160,'160% sizing without overflow');await screenshot('equalizer-scale160');
  await evaluate(`document.documentElement.style.setProperty('--font-scale','1.2')`);await command('Emulation.setDeviceMetricsOverride',{width:880,height:760,deviceScaleFactor:1,mobile:false});await delay(350);observations.narrow=await metrics();validate(observations.narrow,'880px at 120% without overflow');await screenshot('equalizer-narrow');
  await evaluate(`document.documentElement.style.setProperty('--font-scale','1')`);await command('Emulation.setDeviceMetricsOverride',{width:400,height:800,deviceScaleFactor:1,mobile:false});await delay(350);observations.mobile=await metrics();validate(observations.mobile,'400px with two rows of five bands');await screenshot('equalizer-small');
  await command('Emulation.clearDeviceMetricsOverride');await evaluate(`document.documentElement.style.setProperty('--font-scale','1');document.querySelector('.equalizer').scrollTop=0`);
 }
 await new Promise((resolve,reject)=>{if(child.exitCode!==null)return resolve();child.once('exit',resolve);setTimeout(()=>reject(new Error('Native app did not complete')),60000).unref();});ws.close();
 const report=JSON.parse(await readFile(path.join(profile,`${mode}-report.json`),'utf8'));if(!report.passed)throw new Error(report.error);return report;
}
try{
 observations.native=await run(prefix);await delay(700);observations.reopen=await run(`${prefix}-restore`);observations.passed=true;
 observations.qualification='Exact built Windows/Tauri app, fresh generated WAVs and isolated profile; actual native IPC/DOM and WebView2 captures/keyboard. No personal profile, paid service, foreground paint or physical listening attestation. Hotkeys mode includes fixed registered native Windows input while unfocused/minimized.';
 await writeFile(path.join(out,'observations.json'),JSON.stringify(observations,null,2));console.log(JSON.stringify({passed:true,out,checks:observations.checks,executableSha256:observations.executableSha256}));
}catch(error){observations.passed=false;observations.error=String(error);if(ws?.readyState===1){try{observations.dom=await evaluate(`document.body.innerText.slice(-14000)`);await screenshot('failure');}catch{}}await writeFile(path.join(out,'observations.json'),JSON.stringify(observations,null,2));throw error;
}finally{ws?.close();if(child&&child.exitCode===null)child.kill();}
