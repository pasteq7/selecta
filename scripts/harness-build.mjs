// Release build with the scenario harness: the `harness` cargo feature (verification commands and
// their permissions) plus the in-app scenarios (src/verify*.ts). Plain `npm run desktop:build`
// leaves all of it out. Both write src-tauri/target/release/selecta.exe.
import { spawnSync } from 'node:child_process';
const result = spawnSync(
  'npx tauri build --no-bundle --config src-tauri/tauri.harness.conf.json -- --locked --features harness',
  { stdio: 'inherit', shell: true, env: { ...process.env, VITE_SELECTA_HARNESS: '1' } },
);
process.exit(result.status ?? 1);
