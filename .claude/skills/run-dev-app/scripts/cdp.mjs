// Drives the Selecta dev webview over its debug port. Usage: node cdp.mjs <port> <script.js> [shot.png]
// The script's last expression is evaluated in the page (awaited); a screenshot is saved when a path is given.
import { readFileSync, writeFileSync } from 'node:fs';

const [port, scriptPath, shot] = process.argv.slice(2);
const pages = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const page = pages.find((p) => p.type === 'page' && p.url.startsWith('http://127.0.0.1:1420'));
if (!page) throw new Error('No dev page (127.0.0.1:1420) on this port');
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r, j) => ((ws.onopen = r), (ws.onerror = j)));
let id = 0;
const waiting = new Map();
ws.onmessage = (m) => {
  const msg = JSON.parse(m.data);
  if (msg.id && waiting.has(msg.id)) {
    waiting.get(msg.id)(msg);
    waiting.delete(msg.id);
  }
};
const send = (method, params = {}) =>
  new Promise((r) => {
    const n = ++id;
    waiting.set(n, r);
    ws.send(JSON.stringify({ id: n, method, params }));
  });

const code = readFileSync(scriptPath, 'utf8');
const res = await send('Runtime.evaluate', {
  expression: `(async () => { ${code} })()`,
  awaitPromise: true,
  returnByValue: true,
  userGesture: true,
});
console.log(JSON.stringify(res.result?.result?.value ?? res.result?.exceptionDetails ?? res, null, 2));
if (shot) {
  const s = await send('Page.captureScreenshot', { format: 'png' });
  writeFileSync(shot, Buffer.from(s.result.data, 'base64'));
  console.log('saved', shot);
}
ws.close();
