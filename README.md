# Selecta

A local-first music player and library manager for Windows. Point it at your music folders and it builds a fast, searchable library, plays it gaplessly through a bundled [mpv](https://mpv.io), and can suggest and import new music when you ask it to.

> **Status:** pre-release. The core is built and in daily polish, but there is no installer, updater or published release yet. You build it from source (below).

Built with Tauri 2, Svelte 5, TypeScript, Rust and SQLite. Windows 10/11 x64 only.

## Quick start

You need Windows 10/11 x64, [Node.js](https://nodejs.org) 22.12+ and [Rust](https://rustup.rs) (via rustup), plus the Visual Studio C++ Build Tools with a Windows SDK. Nothing else: mpv is downloaded for you, and no music has to be installed first.

```powershell
git clone <this repo's URL>
cd Crate
npm ci
npm run doctor
npm run setup
npm run desktop:dev
```

`npm run doctor` is a read-only check that tells you exactly what is missing (Node, Rust, the C++ Build Tools, WebView2, Windows `tar`) and how to fix it. The first Rust build takes several minutes. When the window opens, choose **Add music folder** and point it at some music. The dev app uses a throwaway profile in `.local/profiles/dev`, so it never touches real data.

Full requirements, an optimised build and common problems are under [Build from source](#build-from-source).

## Features

- **Library:** read-only scanning of several music folders; browse as Albums, Artists, Tracks or Folders; fast search with genre, artist, year, likes and rating filters; multi-disc and bonus-folder album grouping; cover art from tags and folders.
- **Playback:** one native queue with shuffle, repeat, "liked only" mode, gapless playback, ReplayGain, a graphic equalizer, output device choice and optional global hotkeys. Handles FLAC, MP3, AAC/M4A, ALAC, Ogg, Opus, WAV, AIFF, APE and WavPack through mpv.
- **Theater mode:** a full-window view with album-coloured, music-reactive backgrounds (smoke, aurora, water, starfield and more).
- **Playlists and mixes:** playlists with drag reordering and M3U8 export, plus "mood mixes" (Calm, Focus, Upbeat…) built from a gentle background analysis of your own files.
- **Stats and Recap:** listening history, top artists, albums and tracks, a listening heatmap, and monthly or yearly recap cards you can export as an image.
- **Imports:** drop in folders or ZIPs; files are staged, verified, then published without ever overwriting anything.
- **Discover and Wishlist** (optional): search a public catalog, or ask your own AI provider (Gemini, OpenAI or a local Ollama) for recommendations. Save finds to a Wishlist and send them to a program you choose.
- **Themes and fonts:** light and dark themes, adjustable text size, bundled fonts, or import your own.

Details for each area are in [docs/product/FEATURES.md](docs/product/FEATURES.md).

## Privacy and safety

- Your music is only modified by things you start: imports, tag edits you save (a switch in the edit dialogs and Library settings turns writing to files off; likes, ratings, tags and notes never touch files), and an opt-in setting to save downloaded covers.
- Everything else (database, thumbnails, settings) lives in the app's own profile folder.
- The app works fully offline. Network access happens only in Discover, cover search and optional AI features. When you use an AI provider, only your description, a taste summary and wishlist feedback are sent: no audio, file names or paths.
- API keys are encrypted with Windows DPAPI, are never shown again in the UI, and never leave the Rust side.
- The UI has no arbitrary file or process access; native work goes through a small set of typed commands. See [ARCHITECTURE](docs/product/ARCHITECTURE.md).

## Build from source

Requirements:

- Windows 10/11 x64 with [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) (included in Windows 11)
- [Node.js](https://nodejs.org) 22.12 or newer
- [Rust](https://rustup.rs) via rustup (the repo pins the toolchain in `rust-toolchain.toml` and rustup installs it automatically)
- Visual Studio C++ Build Tools with a Windows SDK
- PowerShell and the Windows `tar` (it must handle `.7z`; Windows 11 does)

You do not need mpv, FFmpeg, Python or any music installed first.

`npm run setup` downloads the one pinned mpv build, checks its SHA-256 and stages it as the app's own sidecar. `npm run desktop:dev` starts the app in development mode with a throwaway profile, so it never touches real data.

To produce an optimised executable (no installer):

```powershell
npm run desktop:build
```

The result is `src-tauri/target/release/selecta.exe`. Launch it through `npm run desktop:run`, which sets an isolated profile. A direct launch needs `SELECTA_PROFILE` set to an absolute, empty or app-owned directory; the app never guesses a data folder.

### Troubleshooting

| Symptom | Fix |
| --- | --- |
| Anything fails on a fresh checkout | Run `npm run doctor`; it names the missing tool and the fix. |
| `npm run setup` says Windows `tar` could not extract the archive | Use Windows 11, or a Windows 10 build whose `System32\tar.exe` can read `.7z`. (A Git-for-Windows `tar` earlier on `PATH` is ignored: setup calls the Windows one directly.) |
| Rust fails with `link.exe` or missing `windows.h` | Install the Visual Studio C++ Build Tools and pick a Windows SDK in the installer. |
| `Port 1420 is already in use` | Close the other dev instance, or whatever else holds port 1420. |
| The window opens blank | Install the [WebView2 runtime](https://developer.microsoft.com/microsoft-edge/webview2/). |
| PowerShell refuses to run a script | The npm scripts already pass `-ExecutionPolicy Bypass`; run them through `npm run`, not directly. |
| The release exe says to set `SELECTA_PROFILE`, or refuses a nonempty directory | Point `SELECTA_PROFILE` at a new or empty absolute path (or one the app created before), or use `npm run desktop:run`. |

## Project layout

| Path | What is there |
| --- | --- |
| `src/` | Svelte 5 + TypeScript UI: one `.svelte` file per screen or dialog (big screens such as Discover, Stats and Theater are split into small parts beside them), shared logic in `src/lib/` |
| `src-tauri/src/` | Rust backend: library scan and queries, playback session (`session/`), imports, discovery, credentials |
| `src-tauri/capabilities/`, `permissions/` | Tauri permissions for each native command |
| `scripts/` | PowerShell and Node helpers for setup, running and verification |
| `third-party/mpv/` | mpv provenance, checksums and licenses |
| `docs/product/` | Feature behaviour, architecture, scope and workflow docs ([index](docs/product/README.md)) |

## Contributing

Run `npm run format:check` and `npm run build` for UI changes, and `npm run lint` plus the relevant `cargo test` filter for Rust changes. [CONTRIBUTING.md](CONTRIBUTING.md) has the details, and [docs/product/WORKFLOW.md](docs/product/WORKFLOW.md) lists which check goes with which change. [STATUS](docs/product/STATUS.md) is the short current state; [CHANGELOG](CHANGELOG.md) is the development log; [GUIDE](docs/product/GUIDE.md) has longer usage and verification notes. Security reports: [SECURITY.md](SECURITY.md).

## License

Selecta's source is released under the [MIT License](LICENSE). The app bundles an mpv build (GPL; see [third-party/mpv/NOTICE.md](third-party/mpv/NOTICE.md)), so a distributed executable is subject to the GPL for that component. Dependencies keep their own licenses.
