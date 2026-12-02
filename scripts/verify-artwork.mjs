// Release Windows/WebView2 artwork evidence; generated music and no network.
import {spawn} from 'node:child_process';
import {readFile,writeFile,mkdir,stat,readdir} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {fileURLToPath} from 'node:url';
import path from 'node:path';
const root=fileURLToPath(new URL('../',import.meta.url)),name=process.argv[2];
const repair=process.argv[3]==='repair';
if(process.argv[3]&&!repair)throw new Error('Optional mode is repair');
if(!/^artwork-[a-zA-Z0-9_-]{1,30}$/.test(name??''))throw new Error('Choose a fresh artwork- profile');
const profile=path.join(root,'.local/profiles',name),out=path.join(root,'.local/artwork-captures',name),port=19245;
try{await stat(profile);throw new Error('Profile must be fresh');}catch(e){if(e.code!=='ENOENT')throw e;}
await mkdir(out,{recursive:true});
const executable=path.join(root,'src-tauri/target/release/selecta.exe');
const evidence={scopeIds:['C-LIB-02','C-LIB-03','Q-PERF-01','C-UX-01'],executableSha256:createHash('sha256').update(await readFile(executable)).digest('hex'),runs:[],checks:[]};
const delay=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function processMemory(pid){
 const script=`$ids=@(${pid});$rows=@();for($n=0;$n -lt $ids.Count;$n++){ $id=$ids[$n];$rows+=Get-Process -Id $id -ErrorAction Stop | Select-Object Id,ProcessName,WorkingSet64,PrivateMemorySize64,PeakWorkingSet64;$ids+=@(Get-CimInstance Win32_Process -Filter "ParentProcessId=$id" | Select-Object -ExpandProperty ProcessId) };ConvertTo-Json -InputObject @($rows) -Compress`;
 return new Promise((resolve,reject)=>{const p=spawn('powershell',['-NoProfile','-Command',script],{windowsHide:true,stdio:['ignore','pipe','pipe']});let stdout='',stderr='';p.stdout.on('data',d=>stdout+=d);p.stderr.on('data',d=>stderr+=d);p.on('error',reject);p.on('exit',code=>code===0?resolve(JSON.parse(stdout)):reject(new Error(stderr)));});
}
async function run(mode){
 const started=Date.now(),child=spawn(executable,[],{cwd:root,windowsHide:true,env:{...process.env,SELECTA_PROFILE:profile,SELECTA_VERIFY_MODE:mode,SELECTA_VERIFY_STARTED:String(started),WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:`--remote-debugging-port=${port} --remote-debugging-address=127.0.0.1`},stdio:['ignore','pipe','pipe']});
 let ws,stderr='',sequence=0;child.stderr.on('data',data=>stderr+=data.toString());const pending=new Map();
 function command(method,params={}){return new Promise((resolve,reject)=>{const id=++sequence;pending.set(id,{resolve,reject});ws.send(JSON.stringify({id,method,params}));});}
 async function evaluate(expression){const r=await command('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true});if(r.exceptionDetails)throw new Error(JSON.stringify(r.exceptionDetails));return r.result.value;}
 async function until(expression,label){for(let i=0;i<300;i++){if(await evaluate(expression))return;await delay(40);}throw new Error(label);}
 async function capture(label){await delay(150);const result=await command('Page.captureScreenshot',{format:'png',captureBeyondViewport:false});await writeFile(path.join(out,`${mode}-${label}.png`),Buffer.from(result.data,'base64'));}
 try{
  let target;for(let i=0;i<300&&!target;i++){if(child.exitCode!==null)throw new Error('Native exit: '+stderr);try{target=(await(await fetch(`http://127.0.0.1:${port}/json/list`)).json()).find(t=>t.type==='page'&&t.url.startsWith('http://tauri.localhost'));}catch{}if(!target)await delay(100);}
  if(!target)throw new Error('No generated WebView2');
  ws=new WebSocket(target.webSocketDebuggerUrl);await new Promise((resolve,reject)=>{ws.addEventListener('open',resolve,{once:true});ws.addEventListener('error',reject,{once:true});});
  ws.addEventListener('message',event=>{const m=JSON.parse(event.data),p=pending.get(m.id);if(p){pending.delete(m.id);m.error?p.reject(new Error(JSON.stringify(m.error))):p.resolve(m.result);}});
  const errors=[];await command('Runtime.enable');ws.addEventListener('message',event=>{const m=JSON.parse(event.data);if(m.method==='Runtime.exceptionThrown')errors.push(m.params.exceptionDetails.text);});
  let ready=false;for(let i=0;i<3000;i++){if(child.exitCode!==null)throw new Error('Verification failed: '+await readFile(path.join(profile,mode+'-report.json'),'utf8'));try{const f=path.join(profile,'verification-progress.json');if((await stat(f)).mtimeMs>=started&&JSON.parse(await readFile(f,'utf8')).phase==='artwork-capture-ready'){ready=true;break;}}catch{}await delay(100);}
  if(!ready)throw new Error('Artwork verification did not settle');
  const result={mode,errors,browser:await command('Browser.getVersion'),processMemory:await processMemory(child.pid)};
  await evaluate(`document.documentElement.dataset.theme='dark'`);await capture('dark');
  await evaluate(`document.documentElement.dataset.theme='light'`);await capture('light');
  await evaluate(`document.documentElement.dataset.theme='dark';document.documentElement.style.setProperty('--font-scale','1.6')`);await capture('scale160');
  await evaluate(`document.documentElement.style.setProperty('--font-scale','1')`);
  await command('Emulation.setDeviceMetricsOverride',{width:1100,height:850,deviceScaleFactor:2,mobile:false});
  await delay(150);await until(`(()=>{const i=document.querySelector('.expanded-art img');return i?.complete&&i.naturalWidth>=Math.min(1024,i.getBoundingClientRect().width*devicePixelRatio)})()`,'HiDPI expanded detail');
  result.hiDpi=await evaluate(`(()=>{const i=document.querySelector('.expanded-art img');return {dpr:devicePixelRatio,naturalWidth:i.naturalWidth,physicalWidth:i.getBoundingClientRect().width*devicePixelRatio,source:i.src}})()`);await capture('hidpi2');
  await command('Emulation.setDeviceMetricsOverride',{width:400,height:780,deviceScaleFactor:1,mobile:false});await delay(200);
  result.narrow=await evaluate(`({overflow:document.documentElement.scrollWidth>innerWidth+2,images:document.querySelectorAll('.album-cover img').length,covers:document.querySelectorAll('.album-cover').length})`);if(result.narrow.overflow)throw new Error('Narrow horizontal overflow');await capture('narrow');
  if(errors.length)throw new Error('Renderer exceptions: '+errors.join(', '));
  ws.close();ws=undefined;
  for(let i=0;child.exitCode===null&&i<450;i++)await delay(100);
  if(child.exitCode===null)throw new Error('App did not finish');
  result.report=JSON.parse(await readFile(path.join(profile,mode+'-report.json'),'utf8'));if(!result.report.passed)throw new Error(JSON.stringify(result.report));
  evidence.runs.push(result);
 }finally{ws?.close();if(child.exitCode===null)child.kill();}
}
async function manifest(dir){const result={};for(const entry of await readdir(dir,{withFileTypes:true})){const f=path.join(dir,entry.name);if(entry.isDirectory())Object.assign(result,await manifest(f));else if(entry.isFile()){const s=await stat(f);result[path.relative(profile,f)]={hash:createHash('sha256').update(await readFile(f)).digest('hex'),mtime:s.mtimeMs};}}return result;}
try{
 await run(repair?'artwork-repair':'artwork');const before=await manifest(path.join(profile,'generated'));await run(repair?'artwork-repair-restore':'artwork-restore');const after=await manifest(path.join(profile,'generated'));
 if(JSON.stringify(before)!==JSON.stringify(after))throw new Error('Source music/artwork changed during browsing');
 evidence.checks.push(...(repair?['Five original-source quality cases, including legacy 128px pointers and explicit selected artwork','Native background source repair invalidates both grid and expanded views without manual rescanning']:['Fresh 180-album high-detail generated cache and warm process reopen','Forward/reverse bounded collection loading and rapid genre switching']), 'CSS 160%, device pixel ratio 2 and 400px layouts','No source music/artwork hash or modification-time changes on reopen');
 const files=await readdir(path.join(profile,'thumbnails'));const masters=files.filter(f=>/^[a-f0-9]{64}\.png$/.test(f)),tiles=files.filter(f=>f.endsWith('.s192-v1.png'));
 evidence.cache={masters:masters.length,tiles192:tiles.length,masterBytes:(await Promise.all(masters.map(f=>stat(path.join(profile,'thumbnails',f))))).reduce((n,s)=>n+s.size,0),tile192Bytes:(await Promise.all(tiles.map(f=>stat(path.join(profile,'thumbnails',f))))).reduce((n,s)=>n+s.size,0)};
 evidence.passed=true;
} catch(e){evidence.passed=false;evidence.error=String(e);process.exitCode=1;}finally{await writeFile(path.join(out,'observations.json'),JSON.stringify(evidence,null,2));console.log(JSON.stringify({passed:evidence.passed,error:evidence.error,output:out,cache:evidence.cache,runs:evidence.runs.map(r=>({mode:r.mode,samples:r.report.artwork.samples,stats:r.report.artwork.stats,hiDpi:r.hiDpi}))},null,2));}
