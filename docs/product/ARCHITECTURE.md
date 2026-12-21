# Architecture

How Selecta is built today. When the design changes, rewrite the section; do not append history (see [CONTRIBUTING](../../CONTRIBUTING.md)).

## Shape

One Windows desktop app, one backend process, no network services and no plugin system.

| Layer | Owns |
| --- | --- |
| Svelte 5 + TypeScript + Vite (`src/`) | Presentation, dialogs, keyboard and focus, bounded view state |
| Tauri 2 (`src-tauri/`) | Windows integration, windows, permissions, lifecycle |
| Rust modules (`src-tauri/src/`) | Playback queue and session, library services, jobs, file validation, provider clients, credentials, process execution |
| SQLite | Indexed library queries, likes and annotations, playlists, settings, histories, import journals |
| mpv (sidecar) | Decoding, seeking, timing, ReplayGain, output device control |

## Identity and isolation

The app is named Selecta, with application ID `dev.selecta.a1e48c8e`. It starts empty and indexes only the music folders its user chooses. It has its own profile, settings and encrypted credentials, and shares nothing with other applications.

The profile (`library.sqlite3`, `preferences.sqlite3`, caches) lives in `%LOCALAPPDATA%\dev.selecta.a1e48c8e\profile`, or in `profile` beside the executable for a portable copy. `SELECTA_PROFILE` overrides it for development and tests, and must be an absolute path that is empty or app-owned.

Settings › Storage (`storage.rs`) measures the profile, keeps the rebuildable caches (preview clips, spectrum analysis, WebView2's cache) under one user-chosen limit, and resets settings or the whole profile. Work on files that are in use while Selecta runs (the web cache, the databases) is written to `storage-pending.json` and done by the next start, right after the profile lock is taken; a reset first zips the databases into `backups/before-reset-<time>/` and then restarts Selecta.

## Native boundary

- The UI calls typed Tauri commands and gets bounded, paged results, structured errors and credential-presence flags. It never gets arbitrary filesystem or process authority, raw mpv commands, filter expressions or stored secrets.
- Rust validates the calling window, inputs and canonical paths. Capabilities and the CSP are scoped narrowly per command (`src-tauri/capabilities/`, `permissions/`).
- Long work (scans, artwork resizing, analysis, imports, discovery) runs off the interactive path as jobs with progress, cancellation and bounded retries.
- Filtering, grouping, sorting and paging happen in indexed SQL, never by loading the catalog into the UI. Substring and Unicode search semantics are chosen on purpose, and query plans are checked. `library_tracks.search_text` holds each track's text as search compares it (`search::normalize`), and a trigram index covers it; changing the normalization needs a migration step that rebuilds it.

## Library (`library/`)

- Scanning is read-only: batched transactions in WAL mode, while browsing uses independent read snapshots, so settings and likes never wait on a scan.
- Tags are read with maintained libraries (lofty, Symphonia); there are no hand-written codec or tag parsers. Tag writing is opt-in and uses staged, identity-checked files.
- Albums are keyed by root, physical edition folder, normalized title and edition. Grouping handles per-disc folders, Various artists and CUE sheets.
- Volume and file identities let a background check reconnect renamed or moved folders without rescanning metadata.
- Artwork has a versioned master cache and persistent display-sized variants. A guarded local image protocol serves only content keys at allowlisted sizes. Cover selection ranks local and embedded fronts by resolution, and a background audit repairs older entries without downgrading quality.
- Likes, ratings, notes, playlists and mood or quality analysis live in SQLite, never in the music files.

## Playback (`session/`, `player.rs`, `equalizer.rs`)

- A pinned, checksummed mpv is bundled as a sidecar and talks to Rust over private local IPC. It is never resolved from `PATH`. See [NOTICE](../../third-party/mpv/NOTICE.md).
- Rust resolves track IDs to validated paths and owns the queue and session intent. It recovers from missing files, removed devices, sleep and resume, and mpv exiting.
- Output is shared by default; exclusive mode and device choice are explicit. Gapless needs matching sample rates. The app never claims bit-perfect playback because a mode is enabled.
- The equalizer is one app-labelled mpv filter graph that Rust builds from ten bounded gains. Other filters are left alone, and bypass removes only this graph.
- Position checkpoints use a zero-wait SQLite write; contention defers saving and never stops playback.
- Global hotkeys (`RegisterHotKey`), media controls (SMTC), the tray and taskbar buttons each have one native owner and clean up on exit.

## Imports and external programs (`transfer/`)

- Imports stage outside watched folders, verify copies, validate output, publish without overwriting and remove sources only after verified success. Program output is never copied into the profile: the import reads the files the run created straight from its working folder, checked against the hashes taken when the run finished, and removal takes only those files (hash-checked) and folders left empty. ZIP originals are kept. A journal records recovery state.
- Indexing after an import visits only verified publications and never prunes unvisited tracks.
- External commands launch directly, never through a shell: the command line is parsed with `CommandLineToArgvW`, executables are resolved to validated paths when saved, and runs are FIFO with bounded sanitized output, no stdin and process-tree cancellation.

## Phone sync (`device/`)

- `service` owns one worker that does everything touching a phone, so looking, comparing and syncing never overlap. The commands (`device_status`, `device_action`) only read or change its state; it emits `devices-changed` itself. A check gives way to anything more urgent between two groups of folders and continues afterwards; its review starts from `device_files` (`Listing::assume`) and is corrected by what is read.
- `select` turns the sources into one track list, `compare` plans without side effects, `convert` makes files in `<profile>/device-staging`, `sync` copies from several conversions at once through one device thread. `device_files` records each file before its copy starts, so a half-written file is known to be Selecta's. Its paths start at the storage, so files stay known after another folder is chosen. `lists` makes the playlist files, recorded in the same table under an id of 0 (liked tracks) or minus the playlist's.
- `wpd` holds the Windows portable device calls; `phone` runs them on their own thread with time limits and reconnects after any error. A call that was given up on keeps the phone busy, so new connections wait until it ends (`idle`). `watch` uses `CM_Register_Notification`.
- `Target` and `Ports` are the seams for tests, which sync to a plain folder. Checks with a real phone are the ignored tests in `phone_tests.rs`.

## Discover and privacy (`discovery/`)

- Network use is explicit and limited to fixed, allowlisted endpoints (catalog, lyrics and popularity lookups, updates, ListenBrainz, the user's chosen AI provider, loopback-only Ollama and LM Studio). Redirects and proxies are not followed.
- AI providers receive reviewed, metadata-only context, never audio, file names or paths.
- API keys are encrypted with Windows DPAPI for the current user, bound to the app, profile and provider, kept in `preferences.sqlite3` and never returned to the UI.
- Previews and catalog results are validated and cached with bounds and expiry. Remote content is never executed.

## Updates and releases

Installed copies update from signed GitHub releases (Tauri updater minisign signatures; the app is not Authenticode-signed). Portable copies verify the same signature. Before a new version first opens a profile, its databases are zipped into `backups/before-<version>/databases.zip` (newest two backups kept): while the update downloads, or on that first start when no finished backup exists. The steps are in [CONTRIBUTING](../../CONTRIBUTING.md#releasing).

## Verification

Tests use generated profiles and music, stubbed loopback networks and dummy credentials, and never touch a real profile, real music or real credentials.

## Further reading

[Tauri capabilities](https://v2.tauri.app/security/capabilities/) · [Tauri updater](https://v2.tauri.app/plugin/updater/) · [Svelte state](https://svelte.dev/docs/svelte/$state) · [mpv manual](https://mpv.io/manual/stable/)
