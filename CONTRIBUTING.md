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

Last.fm scrobbling needs Selecta's Last.fm API account, read when the Rust code is built: set `SELECTA_LASTFM_API_KEY` and `SELECTA_LASTFM_SHARED_SECRET` first (from [last.fm/api/account/create](https://www.last.fm/api/account/create)). Without them the build shows Last.fm as unavailable. The Release workflow reads the repository variable `SELECTA_LASTFM_API_KEY` and the secret `SELECTA_LASTFM_SHARED_SECRET`.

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

A screen is one `.svelte` file that owns its state and talks to Rust; its presentational parts are separate components next to it (for example Discover: `Discovery.svelte` composes `DiscoverySearch`, `DiscoveryTuning`, `ResultToolbar`, `RecordCard` and others). Types and pure helpers go in `src/lib/`. Parts opt into shared control styles with `import './discovery-shared.css'` and a `dsc` class on their root, which keeps those styles from leaking into other components. In Rust, a module that nears ~800 lines is split along its seams (for example `library/naming.rs` holds the folder and file-name parsing that `library/scan.rs` uses). Keep any source file under about 1000 lines.

## Before you open a pull request

Run the checks that match your change before you push. CI runs them all:

| Change | Check |
| --- | --- |
| UI only (Svelte, TypeScript, CSS) | `npm run format:check` and `npm run build` |
| Rust | `npm run lint`, then `cargo test --locked --manifest-path src-tauri/Cargo.toml <module>` |
| Native calls, dependencies, Tauri config or capabilities | `npm run desktop:build` |
| Rust dependencies | `npm run deny` (advisories, yanked crates, licenses; install once with `cargo install cargo-deny --locked`) |
| Docs | `npm run docs:check` (it also checks that relative links resolve) |

`npm run format` fixes formatting.

## Releasing

Nothing ships from a merge to `main`. Users get an update only when a release is published.

1. Add one line per user-visible change under `## [Unreleased]` in `CHANGELOG.md` as you merge, in its `### Added`, `Changed`, `Deprecated`, `Removed`, `Fixed` or `Security` group.
2. Pick the version, in [Semantic Versioning](https://semver.org/) form: a major new feature, or a large batch of them, bumps the minor version (0.2.4 → 0.3.0). Fixes, changes and smaller additions bump the patch, so a patch release can have an `Added` group. In a commit of its own, `Release X.Y.Z`, bump the version in `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and both lockfiles, and rename `[Unreleased]` to `## [X.Y.Z] - date` and update the compare links at the bottom. Keep real changes out of it.
3. Tag it with an **annotated** tag whose message is the release's changelog section, `###` group headings included (they become the release notes and the updater notes). Put it in a scratch file outside the repo (for example `.local/notes.txt`), then tag from it and push the commit and the tag together. `--cleanup=whitespace` keeps the `###` lines, which git otherwise strips as comments:

   ```powershell
   git tag -a vX.Y.Z --cleanup=whitespace -F .local/notes.txt
   git push origin main vX.Y.Z
   ```

4. The Release workflow builds the installer and portable zip and signs them for the in-app updater (the minisign key, not Windows Authenticode, so SmartScreen still warns). Meanwhile CI runs on the same commit; once it passes, the workflow publishes the release, and installed copies update on quit. If the build or CI fails, nothing is published. The build reuses a cache that the Release cache workflow keeps on `main`.

To try a version before everyone gets it, tag it `vX.Y.Z-beta.N`: it is published as a pre-release, which installed copies skip.

Never move or re-push a tag once its release is published; ship a new patch version instead. If the workflow fails, delete the tag (`git push origin :refs/tags/vX.Y.Z` and `git tag -d vX.Y.Z`), fix it, and tag again.

## Ground rules

- **Music is read-only** outside explicit user imports. Imports stage, verify, then publish, and never overwrite.
- **Tests never touch a real profile, real music or real credentials.** Use generated profiles and music, stubbed networks and dummy secrets.
- **Keep native authority in Rust.** Indexed queries, the playback session, jobs and processes, credentials and filesystem validation stay there. The UI gets bounded, typed results and never secrets. Keep capabilities, the CSP and path scopes tight.
- **Pin dependencies** exactly, and build with `npm ci` and `--locked`.
- Do not commit `.env` files, keys, music, profiles, caches, build output or installers.
- Keep changes small and focused. Update the matching page of [FEATURES](docs/product/FEATURES.md) (one per area, in `docs/product/features/`) when behaviour changes.

## Keeping docs small

- **CHANGELOG** follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and lists user-visible changes only: one short line each (140 characters at most), under its group in the release that ships it (or `Unreleased`). Do not log refactors, CI tweaks, test commands, "verified" or "not eyeballed" notes; those belong in the commit message or pull request.
- When a new minor version ships (say 0.3.0), move the previous minor's sections and compare links (0.2.x) into `docs/changelog/0.2.md` and link it from the CHANGELOG intro. The Updates panel reads every file in `docs/changelog`, so no notes are lost; `docs:check` holds archives to the same groups and line length. If one minor version's notes outgrow the limit before then, that's the cue for a minor bump, not a higher limit.
- **FEATURES** describes current behaviour, and **ARCHITECTURE** describes current design. Rewrite a section when behaviour changes; do not append history. When a FEATURES area page outgrows its limit, split it into another page under `docs/product/features/` and list it in the FEATURES index.
- No planning notes, status files or session logs in the repository (`.local/` is ignored and is the place for those).
- `npm run docs:check` enforces a size limit per file (and a line length for the changelog) and runs in CI. When it fails, trim the doc rather than raising the limit.

More background: [ARCHITECTURE](docs/product/ARCHITECTURE.md), [GUIDE](docs/product/GUIDE.md) (longer usage notes) and the [CHANGELOG](CHANGELOG.md).
