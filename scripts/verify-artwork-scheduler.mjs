// Admission/dedup/cancellation contracts; native verification covers real image decode.
import assert from 'node:assert/strict';
globalThis.window={__TAURI_INTERNALS__:{convertFileSrc:(p,scheme)=>`http://${scheme}.localhost/${encodeURIComponent(p)}`}};
const images=[];
class TestImage {
 constructor(){this.naturalWidth=0;this.naturalHeight=0;images.push(this);}
 decode(){this.naturalWidth=this.naturalHeight=Number(this.src.split('/').at(-1));return new Promise(resolve=>{this.finish=resolve;});}
}
globalThis.Image=TestImage;
const {thumbnail,artworkStats,artworkSize}=await import('../src/lib/thumbnails.ts');
const turn=async()=>{await new Promise(resolve=>setImmediate(resolve));};
const key=i=>i.toString(16).padStart(64,'0');
let delivered=0;
const cancel=thumbnail(key(1),192,1,()=>delivered++);
thumbnail(key(1),192,1,()=>delivered++);
await turn();assert.equal(images.length,1,'Identical pending requests share one decode');cancel();images[0].finish();await turn();assert.equal(delivered,1,'Unsubscribed consumers never receive stale results');
for(let i=2;i<8;i++)thumbnail(key(i),192,1,()=>{});
await turn();assert.equal(artworkStats().active,6);
const abandon=thumbnail(key(8),192,0,()=>{throw new Error('Abandoned prefetch delivered');});
thumbnail(key(10),192,0,()=>{});
thumbnail(key(9),192,1,()=>{});abandon();
images[1].finish();await turn();assert.equal(images.at(-1).src.split('/').at(-2),key(9),'Visible cover jumps ahead of obsolete queued prefetch');assert(!images.some(i=>i.src.includes(key(8))));
async function drain(){for(let n=0;n<100&&artworkStats().pending;n++){for(const image of images)image.finish?.();await turn();}assert.equal(artworkStats().pending,0);}
await drain();
for(let i=20;i<90;i++)thumbnail(key(i),192,1,()=>{});
await turn();assert.equal(artworkStats().active,6);await drain();
const count=images.length;thumbnail(key(20),192,1,()=>{});await turn();assert.equal(images.length,count,'Returning beyond 32 covers reuses completed cache');
for(let i=100;i<112;i++)thumbnail(key(i),1024,1,()=>{});
await turn();await drain();assert(artworkStats().decodedBytes<=64*1024*1024);assert(artworkStats().cached<=512);
assert.equal(artworkSize(130*2),384);assert.equal(artworkSize(340*1.6*2),1024);
console.log(JSON.stringify({passed:true,checks:['pending deduplication','consumer cancellation','visible priority','abandoned queue removal','six-worker admission','return beyond 32 covers','decoded cache budget','physical-pixel bucket selection'],stats:artworkStats()}));
