// Times the release build's start on a profile: launch → first paint (the splash) and
// launch → library ready (App.svelte adds `ready` to #app once the first library view has
// painted). Reads both from the page over WebView2's local DevTools port, which this script
// turns on for its own launches only. Each run is stopped by ending its process tree.
// Usage: node scripts/measure-startup.mjs [profile=bench-20000] [runs=6]
import { spawn, execFileSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { join, resolve } from 'node:path';

const [profileName = 'bench-20000', runsArg = '6'] = process.argv.slice(2);
if (!/^[a-zA-Z0-9_-]{1,40}$/.test(profileName)) throw new Error('Use a simple profile name.');
const runs = Math.min(Math.max(Number(runsArg) || 6, 1), 20);
const repo = resolve(import.meta.dirname, '..');
const exe = join(repo, 'src-tauri/target/release/selecta.exe');
const profile = join(repo, '.local/profiles', profileName);
if (!existsSync(join(profile, '.selecta-profile'))) throw new Error(`No app profile at ${profile}.`);
const port = 9333;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function pageSocket(deadline) {
  while (Date.now() < deadline) {
    try {
      const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
      const page = targets.find((t) => t.type === 'page' && t.webSocketDebuggerUrl);
      if (page) return page.webSocketDebuggerUrl;
    } catch {}
    await sleep(10);
  }
  throw new Error('No WebView2 page within 30 s.');
}

function evaluator(url) {
  const ws = new WebSocket(url);
  let id = 0;
  const pending = new Map();
  ws.onmessage = (e) => {
    const m = JSON.parse(e.data);
    pending.get(m.id)?.(m.result?.result?.value);
    pending.delete(m.id);
  };
  const opened = new Promise((r) => (ws.onopen = r));
  return {
    opened,
    close: () => ws.close(),
    eval: (expression) =>
      new Promise((r) => {
        pending.set(++id, r);
        ws.send(JSON.stringify({ id, method: 'Runtime.evaluate', params: { expression, returnByValue: true } }));
      }),
  };
}

const probe = `(() => {
  const paint = performance.getEntriesByType('paint').find((p) => p.name === 'first-paint');
  return { origin: performance.timeOrigin, paint: paint ? paint.startTime : null,
           ready: !!document.querySelector('#app.ready'), now: performance.now() };
})()`;

const results = [];
for (let run = 1; run <= runs; run++) {
  const launched = performance.timeOrigin + performance.now();
  const child = spawn(exe, [], {
    cwd: repo,
    env: { ...process.env, SELECTA_PROFILE: profile, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}` },
    stdio: 'ignore',
  });
  const deadline = Date.now() + 30_000;
  const page = evaluator(await pageSocket(deadline));
  await page.opened;
  let firstPaint = null;
  let ready = null;
  while (ready === null) {
    if (Date.now() > deadline) throw new Error('The library was not ready within 30 s.');
    const s = await page.eval(probe);
    if (s && s.origin + 1 > launched) {
      if (s.paint !== null && firstPaint === null) firstPaint = s.origin + s.paint - launched;
      if (s.ready) ready = s.origin + s.now - launched;
    }
    if (ready === null) await sleep(10);
  }
  page.close();
  results.push({ firstPaint, ready });
  const paintText = firstPaint === null ? 'n/a' : `${Math.round(firstPaint)} ms`;
  console.log(`run ${run}: first paint ${paintText}, library ready ${Math.round(ready)} ms`);
  await sleep(3000);
  try {
    execFileSync('taskkill.exe', ['/PID', String(child.pid), '/T', '/F'], { stdio: 'ignore' });
  } catch {}
  await sleep(2000);
}
const median = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  return Math.round(s[Math.floor((s.length - 1) / 2)]);
};
console.log(
  `startup_ms first_paint median=${median(results.map((r) => r.firstPaint).filter((x) => x !== null))} ` +
    `library_ready median=${median(results.map((r) => r.ready))} ` +
    `min=${Math.round(Math.min(...results.map((r) => r.ready)))} max=${Math.round(Math.max(...results.map((r) => r.ready)))} runs=${runs}`,
);
