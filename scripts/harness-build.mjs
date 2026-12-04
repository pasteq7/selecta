// Release build with the `harness` cargo feature: the Diagnostics fixture and playback-check commands
// and their permissions. Plain `npm run desktop:build` leaves them out. Both write
// src-tauri/target/release/selecta.exe.
import { spawnSync } from 'node:child_process';
const result = spawnSync(
  'npx tauri build --no-bundle --config src-tauri/tauri.harness.conf.json -- --locked --features harness',
  { stdio: 'inherit', shell: true }
);
process.exit(result.status ?? 1);
