---
name: run-dev-app
description: Launch and drive the Selecta DEV build from C:\Dev\Selecta to see a change working. Never use C:\Selecta, the user's production install.
---

# Run the Selecta dev build

**Only ever run, drive or test the dev build from this repository (C:\Dev\Selecta).**
`C:\Selecta\Selecta.exe` is the user's production install. It has none of the dev changes and holds their
real library. Never launch it, click in it, screenshot-drive it or stop it, even if it is already open.

Both windows are titled "Selecta" and computer use sees them as the same app, so don't drive the app by
clicking windows. Drive the dev webview through its own debug port, which the production app never opens.

## Launch

Run in the background (the first Rust build takes a few minutes):

```bash
cd /c/Dev/Selecta && WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333 npm run desktop:dev > "$SCRATCH/dev.log" 2>&1
```

`desktop:dev` uses its own profile (`.local/profiles/dev`). Wait for the port, then check that the
dev page is served from the Vite dev server:

```bash
until curl -s http://127.0.0.1:9333/json/list | grep -q '127.0.0.1:1420'; do sleep 2; done
```

Optional: confirm the program that owns the port is under C:\Dev\Selecta (PowerShell):

```powershell
$p = (Get-NetTCPConnection -LocalPort 9333 -State Listen).OwningProcess
(Get-CimInstance Win32_Process -Filter "ProcessId=$((Get-CimInstance Win32_Process -Filter "ProcessId=$p").ParentProcessId)").ExecutablePath
```

## Drive

`scripts/cdp.mjs` evaluates a script in the dev page (only a page on `127.0.0.1:1420`) and can save a
screenshot:

```bash
node .claude/skills/run-dev-app/scripts/cdp.mjs 9333 step.js shot.png
```

`step.js` is the body of an async function; return what you want printed. App modules can be imported
from the Vite dev server, and they are the same instances the app uses, for example:

```js
const { lib } = await import('/src/lib/library/store.svelte.ts');
const nav = await import('/src/lib/library/navigation.ts');
nav.setView('tracks');
```

Look at every screenshot. If a test starts playback, pause it afterwards (`button[aria-label="Pause music"]`).

## Stop

Stop only the processes you started. Before stopping a Selecta process, check that its ExecutablePath is
under C:\Dev\Selecta. Stopping the background task leaves `selecta.exe`, `selecta-mpv.exe`, Vite and the
Tauri CLI running, so stop those by ID too.
