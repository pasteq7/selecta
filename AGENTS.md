# Selecta: agent instructions

Independent Windows music app: Tauri 2, Svelte 5, TypeScript, Rust, SQLite, bundled mpv. The core is done; current work is polish, QoL and small additions.

## Start here

1. Read [STATUS](docs/product/STATUS.md) (short). Read other docs only when the task touches them — the [docs index](docs/product/README.md) says which are current and which are history.
2. Find the affected code with a search, read only the relevant sections, make the smallest coherent change.
3. Run the checks for that kind of change ([WORKFLOW](docs/product/WORKFLOW.md#checks)). Stop when they pass.
4. Add one or two lines per task to the top of [CHANGELOG](CHANGELOG.md) (what changed, what was verified). Touch STATUS only if the state, limits or next action changed.

## Rules that always apply

- Music stays read-only except explicit user imports and explicit tag edits (Library > Tag edits switch, on by default: only edited fields, backed up, written in place, verified, restored on failure). Nothing else writes to music. Imports stage, verify, then publish; never overwrite; keep ZIP originals and failure/recovery output.
- Tests use isolated generated profiles, generated music, stubbed networks and dummy secrets. Never touch a real profile, real music or real credentials.
- Indexed queries, the playback session, native jobs/processes, credentials and filesystem validation live in Rust. The UI gets bounded typed results; no secrets or arbitrary native authority. Remote content gets no native privileges; keep capabilities/CSP/path scopes tight.
- Own identity only: unique app ID, data directory, credentials and release repository. No migration from or compatibility with another app.
- Pin deliberate dependencies; `npm ci` and `--locked` Rust builds.
- Never commit `.env`, keys, music, profiles, caches, build output or installers. Never publish releases or replace tags without explicit approval.

## Keep it cheap

- Do what was asked. No unrelated audits, refactors, new harnesses, reports or documents.
- Run each required check once on final code. Do not rerun passing checks on unchanged code, and do not re-verify old milestones.
- At most one `npm run desktop:build` per task. No harnesses, app launches or screenshots unless the user asks; the user tries changes in the app. If an unrelated check fails, report it and stop — don't fix-and-rebuild in a loop.
- Do not record SHA256 hashes, screenshots or evidence JSON unless the user asks or it is a release.
- Long logs go to ignored `.local/`; report only exit status, test counts and the failing lines.
- Don't read evidence JSON, PNGs, lockfiles, archived docs or `.local/` unless a specific question needs them.
- If unsure whether something is in scope, ask instead of investigating broadly.
