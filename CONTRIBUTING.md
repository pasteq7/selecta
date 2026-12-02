# Contributing

Thanks for looking. Selecta is a small project in a polish phase, so bug fixes, small quality-of-life changes and docs are the most useful contributions. For anything larger, open an issue first.

## Setup

See [Build from source](README.md#build-from-source). In short: `npm ci`, `npm run doctor` (checks your toolchain), `npm run setup`, `npm run desktop:dev`.

## Where things are

A screen is one `.svelte` file that owns its state and talks to Rust; its presentational parts are separate components next to it (for example Discover: `Discovery.svelte` composes `DiscoverySearch`, `DiscoveryTuning`, `ResultToolbar`, `RecordCard` and others). Types and pure helpers go in `src/lib/`. Parts opt into shared control styles with `import './discovery-shared.css'` and a `dsc` class on their root, which keeps those styles from leaking into other components. In Rust, a module that outgrows ~800 lines is split along its seams (for example `library/naming.rs` holds the folder and file-name parsing that `library/scan.rs` uses). Keep files under roughly 1000 lines.

## Before you open a pull request

Run the checks that match your change, once, when you are done editing:

| Change | Check |
| --- | --- |
| UI only (Svelte, TypeScript, CSS) | `npm run format:check` and `npm run build` |
| Rust | `npm run lint`, then `cargo test --locked --manifest-path src-tauri/Cargo.toml --features harness <module>` |
| Native calls, dependencies, Tauri config or capabilities | `npm run desktop:build` |
| Docs | links resolve |

`npm run format` fixes formatting. The full table, and the opt-in native test harnesses, are in [docs/product/WORKFLOW.md](docs/product/WORKFLOW.md).

## Ground rules

- **Music is read-only** outside explicit user imports. Imports stage, verify, then publish, and never overwrite.
- **Tests never touch a real profile, real music or real credentials.** Use generated profiles and music, stubbed networks and dummy secrets.
- **Keep native authority in Rust.** Indexed queries, the playback session, jobs and processes, credentials and filesystem validation stay there. The UI gets bounded, typed results and never secrets. Keep capabilities, the CSP and path scopes tight.
- **Pin dependencies** exactly, and build with `npm ci` and `--locked`.
- Do not commit `.env` files, keys, music, profiles, caches, build output or installers.
- Keep changes small and focused. Update the matching section of [FEATURES](docs/product/FEATURES.md) when behaviour changes.

More background: [ARCHITECTURE](docs/product/ARCHITECTURE.md), [SCOPE](docs/product/SCOPE.md) and [STATUS](docs/product/STATUS.md).
