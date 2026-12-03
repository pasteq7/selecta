# Bundled mpv

Selecta is MIT-licensed ([LICENSE](../../LICENSE)). The mpv executable it bundles as a separate sidecar program is a different work under the **GPL**. Selecta starts it as its own process and does not link against it.

## What is bundled

- mpv v0.42.0-38-gbcde6b93c, built 2026-11-11 (FFmpeg N-128766-gcd4e96eb3, libplacebo v7.391.0), Windows x64.
- mpv source: https://github.com/mpv-player/mpv/tree/bcde6b93cc
- Builder: https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20261111
- Archive: https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261111/mpv-x86_64-20261111-git-bcde6b93cc.7z
- Archive SHA-256: `f259b5fd4b5c395617c948a4fadcdf55bba1c5282fb7c13e88626b3f71072baf`
- mpv.exe SHA-256: `3ea89fe7a4284b25dff3c72e1bde83e27324c90cfc4a074fe679293d19ee7c85`

`scripts/setup-mpv.ps1` verifies both hashes, extracts only `mpv.exe` and stages it as the `selecta-mpv` sidecar. The app never resolves mpv from `PATH`.

## Licensing

This builder's GPL-enabled mpv and FFmpeg build is treated conservatively as **GPLv3-or-later**. `Copyright` and `LICENSE.GPL` (GPLv2-or-later) from upstream are kept in this folder and shipped with every installer and portable zip (`licenses/mpv` in the portable zip).

## Corresponding source

The source for the bundled binary is the mpv commit and the builder release linked above; the builder's release lists the exact revisions of the libraries compiled into it. To get the source for any Selecta release, open an issue at https://github.com/pasteq7/selecta/issues and it will be provided or linked.

## Open item

The builder publishes no per-library license inventory for this build. Until one is added here, the list of third-party components inside `mpv.exe` is the one in the builder's repository.
