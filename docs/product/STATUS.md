# Status

Updated 2026-12-02.

## State

Core app implemented (library, playback, imports, AI discovery, Wishlist, external programs, Theater, mood mixes, stats). Phase: polish, QoL and small additions. Name: Selecta, app ID `dev.selecta.a1e48c8e` (renamed from the provisional Crate on 2026-12-02; profiles made before the rename do not open). Version 0.1.2; published releases: [v0.1.0, v0.1.1](https://github.com/pasteq7/selecta/releases). Installed release builds update themselves (Settings › Updates; installs on quit; profile databases backed up to `backups/before-<version>/` on version change); portable release copies swap in the new files on quit (or only say a version is out when their folder is read-only); local builds don't check. `npm run desktop:installer` builds a per-user NSIS installer (data in `%LOCALAPPDATA%\dev.selecta.a1e48c8e\profile`); `npm run desktop:portable` makes a portable zip (its `portable.txt` keeps data in `profile` beside the exe). A `vX.Y.Z` tag drafts a GitHub release with the signed installer, `latest.json` and the zip (`.github/workflows/release.yml`; needs the signing secrets and `SELECTA_UPDATER_PUBKEY` variable); publishing stays manual. MIT-licensed source; the bundled mpv is GPL (see [NOTICE](../../third-party/mpv/NOTICE.md)).

Per-change notes and what was and wasn't verified live in the [CHANGELOG](../../CHANGELOG.md); new entries go there, newest first.

## Known limits

- Global hotkeys need Selecta running; chords Windows reserves or another app holds need a different binding.
- Folder watching covers roots on fixed internal disks only; roots on USB/SD drives or network shares are checked every 2 s for moves, and copies there need a rescan. While Selecta runs, a folder *above* a watched root cannot be renamed (the root and everything in it can).
- Not claimed: physical audio-device or listening tests, bit-perfect output, screen-reader checks. Gapless joins only same-sample-rate tracks; a liked/unliked change in the last 20 s of a track may not affect what plays next.

## Next

Whatever the user asks for next. Before the first public push: add screenshots to the README and register the Selecta domain/GitHub names. Optional: gate the native `verification_*` commands behind a Cargo feature (the UI harness is already out of release builds; `npm run harness:build` includes it). Release is not scheduled. Before the first release: generate the updater signing key (`npx tauri signer generate`) and add the repo secrets/variable. Update plan, rest of phase 3 (waiting on the public repo): Scoop/winget manifests. No Authenticode code signing for now (decided 2026-12-02): Windows SmartScreen warns on first run.
