# Using Selecta and verifying it

Detailed usage notes and the full native verification recipes. For a quick start see the [root README](../../README.md); for what each feature does see [FEATURES](FEATURES.md). "M1"–"M5" below are the project's internal milestone names.

M1 adds read-only multi-root scanning, collection groups, thumbnails and indexed substring search with combined filters. M2 adds the native queue, personal metadata, paused restore, transport/modes and audio settings. M3 adds staged verified folder/ZIP imports, recovery records and a FIFO external-program queue with explicit output-to-import review. Library and queue pages contain at most 50 rows; complete selections stay in Rust. M4 adds optional Gemini/OpenAI/Ollama discovery, private context review, verified Apple previews, Wishlist and shared record links. M5 adds generated native integration, restart and scale verification.

## Build and run on Windows

Prerequisites: Node.js 22.12+ (tested 22.18.0 / npm 10.9.3), Rust MSVC 1.100.0 with rustfmt/Clippy (pinned), Visual Studio C++ Build Tools + Windows SDK, WebView2 Evergreen, PowerShell and Windows tar with 7z support. No installed mpv, FFmpeg, Python or music collection is needed.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/setup-mpv.ps1
npm ci
cargo clippy --locked --manifest-path src-tauri/Cargo.toml -- -D warnings
powershell -NoProfile -File scripts/setup-m3-helper.ps1
cargo test --release --locked --manifest-path src-tauri/Cargo.toml transfer::tests::m3_ -- --include-ignored --nocapture
npm run desktop:build
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/run.ps1 -Profile m3-verification
```

`npm run desktop:build` runs `npm run build` (including Svelte checks) before the locked Rust release build; separate frontend checks/builds are useful during iteration but need not be repeated immediately beforehand on unchanged code. The helper/process test above is for M3 verification. For task-specific checks and native scenarios, use the [verification map](WORKFLOW.md#checks); start implementation tasks from the [current product handoff](STATUS.md).

The optimized internal build is `src-tauri/target/release/selecta.exe`, with its own `selecta-mpv.exe` sidecar and notices. The build produces no installer and does not modify an installed app.

For development use `npm run desktop:dev` (loopback port 1420, `.local/profiles/dev`). `npm run desktop:run` launches the default isolated verification profile. A direct executable launch requires **SELECTA_PROFILE** to name an explicit absolute isolated directory; it never guesses a production data directory. Startup rejects unmarked nonempty directories, junction/symlink profiles and concurrent use of a profile. Music references, SQLite, WebView2 data, thumbnails and reports stay in that profile.

After changing watcher settings, stop the dev terminal with Ctrl+C and run `npm run desktop:dev` again. Runtime profiles and generated junction fixtures are excluded from Vite/Tauri watches; do not delete music or profiles to resolve watcher errors. Provider credentials/preferences use `preferences.sqlite3` so they can save during a library scan. Existing settings are preserved automatically within this app's own profile.


## Use the library and player

1. Choose **Add music folder** through the native picker. Choose additional distinct, non-overlapping roots as needed. Scanning reads metadata and leaves source audio untouched.
2. Browse Albums, Artists, Tracks or Folders. Expand a group inline; folder groups can include subfolders. Root paths distinguish equal folder names.
3. Search across titles, artists, albums, tags, notes and relative paths. Genre/artist exact filters, year bounds, favorites and minimum rating combine. **Edit** on a row or **Details** in the player opens personal annotations and virtual fields; music files remain unchanged.
4. Use **Play all matches** / **Shuffle all matches**, select a track/group, or **Enqueue** music. **Queue** offers reorder/remove/clear upcoming. **Sound** contains ReplayGain, device requests, follow and paused restore preferences. Clicking current artwork reveals the track. Space/media keys operate transport while this window has focus without taking text-field keys. Device changes pause; use Play afterward.
5. Rescan explicitly after file changes. Unchanged files skip metadata parsing. Complete walks prune deleted files from browsing; offline roots retain their index. Errors and incomplete/cancelled walks stay visible. Root watching/removal and moved-file recovery are outside M1.

## Verify without personal music

Use a separate named profile, then open **Diagnostics**. **Generate small fixture library** creates two roots containing tagged, Unicode, multi-disc and untagged WAVs. **Run complete M1 verification** creates 50,000 tagged WAV files / 5,000 albums / 500 artists with PNG artwork, tests edge cases in a separate generated validation database, scans and hashes the files, records query plans/timings and exercises complete native Play/Shuffle selections. It can take several minutes, uses disk space and briefly plays quiet test tones. Generated media is retained.

Fixture jobs refuse profiles containing personal roots; adding personal roots to a generated profile is also refused. Use another explicit profile for your actual music. No test requires a real collection, credentials or network providers.

The native report is `m1-report.json` inside the selected profile. **Measure 24 UI interactions** records bounded browsing/search traces, including debounce and DOM update, to `m1-ui-trace.json`. **Run M0 regression check** verifies the original native WAV transport and synthetic query foundation.

All profiles, generated music, dependencies, caches, binaries and build outputs are Git-ignored. mpv provenance/checksums/licenses are in `third-party/mpv/`. One low build-only deepmerge advisory remains documented; npm currently offers no fix. Public distribution and complete component/source compliance remain future release work.

Playback behaviour and output limits: [FEATURES](FEATURES.md#playback). Gapless and bit-perfect playback are not claimed. M4 connects the native preview interface to validated, cached official Apple clips.

## Imports and external programs

**Imports** accepts native-selected/dropped folders and ZIPs. Choose a music root and a real destination directory, then review genre/comment options and source cleanup (all initially off). Import stages and verifies copies before no-overwrite publication. ZIP originals and failure/recovery output remain. **Activity** shows progress, errors, source/recovery locations and interrupted imports. Successful imports refresh their destination root.

**Programs** stores an explicitly chosen executable, literal arguments (one per line), custom/selected-root working directory and optional auto-open review. Use `{url}` or `{amazonUrl}`; otherwise the HTTP/HTTPS URL is inserted first. Runs execute directly without a shell, FIFO. **Stop process tree** terminates descendants. Only new output enters review; existing/modified/renamed existing files are excluded. Auto-open never imports: click **Import program output** explicitly. Failed/stopped runs retain output and skip handoff.

For a small generated Windows scenario, build the helper above and choose **Prepare M3 import / program fixtures** in Diagnostics. Use a separate generated-only profile. The helper makes no network request. Import safety rules: [FEATURES](FEATURES.md#imports).

## Discovery and Wishlist

In **Settings**, save a provider/model and its separate API key, or choose a local Ollama origin. Model IDs start empty; **Check connection** lists available models without generating recommendations. Keys are protected by Windows DPAPI and never returned to the UI. Basic light/dark appearance and readable scaling are saved here.

In **Discover**, choose root/folder/genre, distance and direction, then **Review what is sent**. The review includes the complete deduplicated album corpus; no audio, filenames, absolute paths or keys. **Generate from this context** is explicit. **AI activity** exposes attempts, errors, reported token usage and paged prompt/raw inspection. **Verify catalog / previews** is a separate Apple lookup. Unknown and clip-less records remain in All records. Previews use the one native player; **Return to your music** restores the local session.

Save records to **Wishlist** or use **Less like this**. Wishlist supports grouping, selection, bulk removal, Undo and text/CSV export. Hidden feedback can be reviewed/restored. Explicit imports reconcile only newly owned matching releases. **Links / Run** shares one Amazon resolver for Copy/Open/Run: a user-confirmed exact edition URL or a labeled search fallback. YouTube browser search and verified provider links are separate actions. See [FEATURES](FEATURES.md#discovery-wishlist-and-programs).

The opt-in native harness runs a hidden Tauri window without desktop input:

```powershell
powershell -NoProfile -File scripts/verify-native.ps1 -Mode journey -Profile fresh-generated-journey
powershell -NoProfile -File scripts/verify-native.ps1 -Mode restore -Profile fresh-generated-journey
powershell -NoProfile -File scripts/verify-native.ps1 -Mode scale -Profile m1-verification
cargo test --release --locked --manifest-path src-tauri/Cargo.toml -- --include-ignored --nocapture
```

Generate M2 format fixtures and the M3 helper using their documented scripts before full native tests. Journey requires a fresh profile and uses only generated music, loopback stubs and dummy secrets. Scale reuses or creates the 50,000 physical WAV corpus; an additional 100k SQLite scenario is explicitly metadata-only. These checks do not establish foreground paint latency, bit-perfect playback or hardware gaplessness.

[STATUS.md](STATUS.md) is the continuation checkpoint and source of actual verification results.

## Workspace cleanup

`npm run clean` previews removable test-profile caches (it deletes nothing); add `-- -Apply` to remove them. Options and retention rules: [workspace maintenance](WORKFLOW.md#workspace-maintenance).
