import assert from 'node:assert/strict';
import {createServer} from 'vite';
import {mkdir,writeFile,appendFile,unlink} from 'node:fs/promises';
import path from 'node:path';

const root=path.resolve(import.meta.dirname,'..');
const probe=path.join(root,'src',`verify-watch-${process.pid}.ts`);
const privateProbe=path.join(root,'.local',`verify-watch-${process.pid}.txt`);
const errors=[],privateEvents=[];
let created=false,privateCreated=false;
const server=await createServer({root,envFile:false,server:{port:0,strictPort:false},logLevel:'error'});
server.watcher.on('error',error=>errors.push(error.message));
server.watcher.on('all',(_,file)=>{if(/[/\\]\.local[/\\]/.test(file))privateEvents.push(file);});
const waitFor=(event,file)=>new Promise((resolve,reject)=>{
 const timer=setTimeout(()=>{server.watcher.off(event,listener);reject(new Error(`Watcher did not emit ${event}`));},5000);
 const listener=seen=>{if(path.resolve(seen)===file){clearTimeout(timer);server.watcher.off(event,listener);resolve();}};
 server.watcher.on(event,listener);
});
try {
 await server.listen();
 await new Promise(resolve=>setTimeout(resolve,600));
 const watched=Object.keys(server.watcher.getWatched()).map(p=>p.replaceAll('\\','/'));
 assert(watched.some(p=>p.endsWith('/src')),'Frontend source is watched');
 assert(!watched.some(p=>/(^|\/)\.local(\/|$)/.test(p)),'Generated profiles must not be traversed');
 assert(!watched.some(p=>p.includes('/src-tauri')),'Rust is watched by Tauri only');
 const added=waitFor('add',probe);await writeFile(probe,'export {};\n',{flag:'wx'});created=true;await added;
 const changed=waitFor('change',probe);await appendFile(probe,'// verify HMR source watching\n');await changed;
 await mkdir(path.dirname(privateProbe),{recursive:true});await writeFile(privateProbe,'generated private test data',{flag:'wx'});privateCreated=true;
 const address=server.httpServer.address();assert(address&&typeof address==='object');
 const response=await fetch(`http://127.0.0.1:${address.port}/.local/${path.basename(privateProbe)}`);
 assert.equal(response.status,403,'Runtime files must not be served by Vite');
 assert.equal((await fetch(`http://127.0.0.1:${address.port}/`)).status,200);
 await new Promise(resolve=>setTimeout(resolve,300));
 assert.deepEqual(errors,[]);assert.deepEqual(privateEvents,[]);
 console.log(JSON.stringify({passed:true,watcherErrors:0,profilesExcluded:true,sourceAddAndChange:true,privateFilesHttpStatus:response.status,dependencyEntries:server.config.optimizeDeps.entries}));
} finally {
 await server.close();
 if(created)await unlink(probe);
 if(privateCreated)await unlink(privateProbe);
}
