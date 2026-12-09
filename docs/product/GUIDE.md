# Using Selecta and verifying it

Build, run and native verification recipes. For a quick start see the [root README](../../README.md); for what each feature does and how to use it see [FEATURES](FEATURES.md). The `m1`–`m5` names in some scripts and profiles are historical identifiers and are kept as-is.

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

`npm run desktop:build` runs `npm run build` (including Svelte checks) before the locked Rust release build; separate frontend checks/builds are useful during iteration but need not be repeated immediately beforehand on unchanged code. The helper/process test above covers the import and external-program paths. For task-specific checks and native scenarios, see the checks table in [CONTRIBUTING](../../CONTRIBUTING.md).

The optimized internal build is `src-tauri/target/release/selecta.exe`, with its own `selecta-mpv.exe` sidecar and notices. The build produces no installer and does not modify an installed app.

For development use `npm run desktop:dev` (loopback port 1420, `.local/profiles/dev`). `npm run desktop:run` launches the default isolated verification profile. A direct executable launch requires **SELECTA_PROFILE** to name an explicit absolute isolated directory; it never guesses a production data directory. Startup rejects unmarked nonempty directories, junction/symlink profiles and concurrent use of a profile. Music references, SQLite, WebView2 data, thumbnails and reports stay in that profile.

After changing watcher settings, stop the dev terminal with Ctrl+C and run `npm run desktop:dev` again. Runtime profiles and generated junction fixtures are excluded from Vite/Tauri watches; do not delete music or profiles to resolve watcher errors. Provider credentials/preferences use `preferences.sqlite3` so they can save during a library scan. Existing settings are preserved automatically within this app's own profile.


## Verify without personal music

Run the app against a separate named profile (`npm run desktop:run`) and keep another explicit profile for your actual music. The Rust tests generate their own tagged, Unicode, multi-disc and untagged WAVs; no test requires a real collection, credentials or network providers.

All profiles, generated music, dependencies, caches, binaries and build outputs are Git-ignored. mpv provenance/checksums/licenses are in `third-party/mpv/`. Public distribution and complete component/source compliance remain future release work.

Playback behaviour and output limits: [Playback](features/playback.md). Gapless and bit-perfect playback are not claimed.

## Imports and external programs

**Imports** accepts native-selected/dropped folders and ZIPs. Choose a music root and a real destination directory, then review genre/comment options and source cleanup (your last choices are remembered). Import stages and verifies copies before no-overwrite publication. ZIP originals and failure/recovery output remain. **Activity** shows progress, errors, source/recovery locations and interrupted imports. Successful imports refresh their destination root.

**Settings › External programs** stores an explicitly chosen executable, literal arguments (one per line), custom/selected-root working directory and optional auto-open review. Use `{url}` or `{amazonUrl}`; otherwise the HTTP/HTTPS URL is inserted first. Runs execute directly without a shell, FIFO. **Stop process tree** terminates descendants. Only new output enters review; existing/modified/renamed existing files are excluded. Auto-open never imports: click **Import program output** explicitly. Its options can delete the program's output folder after a verified import (only what that run created, unchanged). Failed/stopped runs retain output and skip handoff. **Retry** reruns any finished run in place, with the program's current settings, until you import its output; new output is counted from the first attempt, so all attempts import as one album. **Start fresh…** lists what earlier attempts left in the working folder, deletes it once you confirm (anything that predates the run or changed since stays), then runs again from scratch with the program's current settings.

Import safety rules: [Imports](features/discovery.md#imports).

## Discovery and Wishlist

In **Settings**, save a provider/model and its separate API key (Gemini, OpenAI, Anthropic, OpenRouter, Mistral, Groq, DeepSeek or xAI), or choose a local Ollama or LM Studio origin. Model IDs start empty; **Check connection** lists available models without generating recommendations. Keys are protected by Windows DPAPI and never returned to the UI. Basic light/dark appearance and readable scaling are saved here.

In **Discover**, choose root/folder/genre, distance and direction, then **Review what is sent**. The review includes the complete deduplicated album corpus; no audio, filenames, absolute paths or keys. **Generate from this context** is explicit. **AI activity** exposes attempts, errors, reported token usage and paged prompt/raw inspection. **Verify catalog / previews** is a separate Apple lookup. Unknown and clip-less records remain in All records. Previews use the one native player; **Return to your music** restores the local session.

Save records to **Wishlist** or use **Less like this**. Wishlist supports grouping, selection, bulk removal, Undo and text/CSV export. Hidden feedback can be reviewed/restored. Explicit imports reconcile only newly owned matching releases. **Links / Run** shares one Amazon resolver for Copy/Open/Run: a user-confirmed exact edition URL or a labeled search fallback. YouTube browser search and verified provider links are separate actions. See [Discovery, Wishlist and programs](features/discovery.md).

The full native Rust tests, including the ignored long-running ones:

```powershell
cargo test --release --locked --manifest-path src-tauri/Cargo.toml -- --include-ignored --nocapture
```

Generate the format fixtures (`scripts/generate-m2-fixtures.ps1`) and the import helper using their documented scripts before full native tests. These checks do not establish foreground paint latency, bit-perfect playback or hardware gaplessness.

## Workspace cleanup

`npm run clean` previews removable test-profile caches (it deletes nothing); add `-- -Apply` to remove them.
