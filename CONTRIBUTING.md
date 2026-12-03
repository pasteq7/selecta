# Contributing

Thanks for looking. Selecta is a small project in a polish phase, so bug fixes, small quality-of-life changes and docs are the most useful contributions. For anything larger, open an issue first.

## Build from source

Built with Tauri 2, Svelte 5, TypeScript, Rust and SQLite, with a bundled [mpv](https://mpv.io) for playback.

Requirements:

- Windows 10/11 x64 with [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) (included in Windows 11)
- [Node.js](https://nodejs.org) 22.12 or newer
- [Rust](https://rustup.rs) via rustup (the repo pins the toolchain in `rust-toolchain.toml` and rustup installs it automatically)
- Visual Studio C++ Build Tools with a Windows SDK
- PowerShell and the Windows `tar` (it must handle `.7z`; Windows 11 does)

You do not need mpv, FFmpeg, Python or any music installed first.

```powershell
git clone https://github.com/pasteq7/selecta.git
cd selecta
npm ci
npm run doctor
npm run setup
npm run desktop:dev
```

`npm run doctor` is a read-only check that names anything missing (Node, Rust, the C++ Build Tools, WebView2, Windows `tar`) and how to fix it. `npm run setup` downloads the one pinned mpv build, checks its SHA-256 and stages it as the app's sidecar. `npm run desktop:dev` starts the app with a throwaway profile in `.local/profiles/dev`, so it never touches real data. The first Rust build takes several minutes.

Other builds:

- `npm run desktop:build`: optimised `src-tauri/target/release/selecta.exe` (no installer). Launch it with `npm run desktop:run`, which sets an isolated profile. A direct launch needs `SELECTA_PROFILE` set to an absolute, empty or app-owned directory.
- `npm run desktop:installer`: the per-user NSIS installer.
- `npm run desktop:portable`: the portable zip.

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
| `src-tauri/src/` | Rust backend: library scan and queries, playback session (`session/`), imports, discovery, credentials, updates |
| `src-tauri/capabilities/`, `permissions/` | Tauri permissions for each native command |
| `scripts/` | PowerShell and Node helpers for setup, running, packaging and verification |
| `third-party/mpv/` | mpv provenance, checksums and licenses |
| `docs/product/` | Feature behaviour, architecture and usage docs |

## Where things are

A screen is one `.svelte` file that owns its state and talks to Rust; its presentational parts are separate components next to it (for example Discover: `Discovery.svelte` composes `DiscoverySearch`, `DiscoveryTuning`, `ResultToolbar`, `RecordCard` and others). Types and pure helpers go in `src/lib/`. Parts opt into shared control styles with `import './discovery-shared.css'` and a `dsc` class on their root, which keeps those styles from leaking into other components. In Rust, a module that outgrows ~800 lines is split along its seams (for example `library/naming.rs` holds the folder and file-name parsing that `library/scan.rs` uses). Keep files under roughly 1000 lines.

## Before you open a pull request

Run the checks that match your change, once, when you are done editing:

| Change | Check |
| --- | --- |
| UI only (Svelte, TypeScript, CSS) | `npm run format:check` and `npm run build` |
| Rust | `npm run lint`, then `cargo test --locked --manifest-path src-tauri/Cargo.toml --features harness <module>` |
| Native calls, dependencies, Tauri config or capabilities | `npm run desktop:build` |
| Docs | `npm run docs:check` and links resolve |

`npm run format` fixes formatting.

## Ground rules

- **Music is read-only** outside explicit user imports. Imports stage, verify, then publish, and never overwrite.
- **Tests never touch a real profile, real music or real credentials.** Use generated profiles and music, stubbed networks and dummy secrets.
- **Keep native authority in Rust.** Indexed queries, the playback session, jobs and processes, credentials and filesystem validation stay there. The UI gets bounded, typed results and never secrets. Keep capabilities, the CSP and path scopes tight.
- **Pin dependencies** exactly, and build with `npm ci` and `--locked`.
- Do not commit `.env` files, keys, music, profiles, caches, build output or installers.
- Keep changes small and focused. Update the matching section of [FEATURES](docs/product/FEATURES.md) when behaviour changes.

## Keeping docs small

- **CHANGELOG** lists user-visible changes only: one short line each, under the release that ships it (or `Unreleased`). Do not log refactors, CI tweaks, test commands, "verified" or "not eyeballed" notes; those belong in the commit message or pull request.
- **FEATURES** describes current behaviour, and **ARCHITECTURE** describes current design. Rewrite a section when behaviour changes; do not append history.
- No planning notes, status files or session logs in the repository (`.local/` is ignored and is the place for those).
- `npm run docs:check` enforces a size limit per file (and a line length for the changelog) and runs in CI. When it fails, trim the doc rather than raising the limit.

More background: [ARCHITECTURE](docs/product/ARCHITECTURE.md), [GUIDE](docs/product/GUIDE.md) (longer usage notes) and the [CHANGELOG](CHANGELOG.md).
