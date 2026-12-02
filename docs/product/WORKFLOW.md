# Workflow

## Checks

<a id="verification-map"></a>

Pick the row for what changed. Run the listed checks once, after all edits are done — never while still editing.

| Change | Checks |
| --- | --- |
| Docs only | Relative links resolve. Nothing else. |
| Frontend only (UI, CSS, view state) | `npm run build` (includes Svelte check). |
| Frontend that changes native calls, data writes or playback | `npm run desktop:build`. |
| Rust | `npm run lint`, then `cargo test --locked --manifest-path src-tauri/Cargo.toml --features harness <filter>` for the touched module. |
| Dependencies / Tauri config / capabilities | `npm run desktop:build`. |

`npm run desktop:build` is a 2–6 minute release build. Run it at most once per task; a second run needs the user's OK. It already runs the frontend build and Svelte check — don't run them separately before it. For Rust, lint and tests already compile the code; skip `desktop:build` unless the row asks for it or the user wants to run the app. A filtered `cargo test` that reports 0 tests ran checked nothing; fix the filter.

The user tries changes in the app themselves. Don't launch the app or take screenshots to eyeball UI unless asked; say "not eyeballed" in the report instead.

### Harnesses

Don't run a native scenario harness for normal tasks. Run one only when the user asks, or for a release. `npm run desktop:build` leaves the in-app harness (`src/verify*.ts`) out, so build with `npm run harness:build` first (it enables the `harness` cargo feature, which adds the verification commands and their capability; release builds contain neither) (same exe path); a later `desktop:build` replaces it with the clean app. Harnesses check behaviour and overflow, not exact pixel positions — don't add pixel-exact assertions.

If a harness fails on something unrelated to the change, report the failing line and stop. Don't edit the harness and rebuild in a loop.

| Area | Harness |
| --- | --- |
| Artwork | `node scripts/verify-artwork-scheduler.mjs`; `node scripts/verify-artwork.mjs <new-profile> [repair]` |
| Discovery / Wishlist | `node scripts/verify-discovery.mjs <new-profile>` |
| Relinking / removal | `node scripts/verify-reliability.mjs <new-profile>` |
| Likes / tracklist | `node scripts/verify-liked-controls.mjs <new-profile>` |
| Equalizer | `node scripts/verify-equalizer.mjs <new-profile>` |
| Expanded album | `node scripts/verify-expanded-album.mjs <new-profile>` |
| Collection / hotkeys / journey | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/verify-native.ps1 -Mode <collection\|hotkeys\|journey\|restore> -Profile <new-profile>` |

Harnesses use a fixed debugging port: run them one at a time. Full regression (`verify-native.ps1 -Mode journey`, `restore`, `scale`) is for releases only.

### Native test setup

Some Rust tests are `#[ignore]` because they need generated audio or a helper. Set them up once:

```powershell
powershell -NoProfile -File scripts/setup-m2-encoder.ps1
powershell -NoProfile -File scripts/generate-m2-fixtures.ps1 -Mac .cache\m2-tools\mac\MAC.exe
powershell -NoProfile -File scripts/setup-m3-helper.ps1
cargo test --release --locked --manifest-path src-tauri/Cargo.toml -- --include-ignored
```

The encoders are test-only and live in ignored `.cache/`.

## Logs

```powershell
npm run desktop:build *> .local/build.log; if ($LASTEXITCODE) { Get-Content .local/build.log -Tail 40 }
```

Report exit status and the failing lines, not the whole log.

## Searching

- `rg -n --max-columns 240 'symbol' src src-tauri/src` — several Svelte files have very long lines, so always cap columns.
- Read bounded ranges of large files (`App.svelte`, `Discovery.svelte`, `session/mod.rs`) rather than whole files.

## Handoff

[STATUS](STATUS.md) stays short (current state, open limits, next action); per-task notes go at the top of [CHANGELOG](../../CHANGELOG.md). When behaviour changes, update the matching section of [FEATURES](FEATURES.md). Don't add new docs, reports or evidence files.

## Workspace maintenance

`npm run clean` previews removable caches from old test profiles; it deletes nothing. `npm run clean -- -Apply` removes them. Add `-BuildCaches -Downloads -Fixtures` for compiler output, duplicate mpv downloads and named generated fixture trees (next native build will be slower). `dev`, `verification`, active and the three newest successful profiles are kept; `-KeepProfile <name>` protects another. `npm run clean -- -Inventory` prints sizes. Not a routine step; don't run it during builds. Safety tests for the script: `scripts/verify-cleanup.ps1`.
