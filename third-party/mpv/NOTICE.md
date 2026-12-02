# Bundled mpv (M0, Windows x64 only)

Runtime: **mpv v0.42.0-38-gbcde6b93c**, built 2026-11-11; FFmpeg N-128766-gcd4e96eb3, libplacebo v7.391.0.

- Public upstream: https://github.com/mpv-player/mpv/tree/bcde6b93cc
- Binary builder: https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20261111 (listed by https://mpv.io/installation/).
- Exact archive: https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261111/mpv-x86_64-20261111-git-bcde6b93cc.7z
- Archive SHA-256: `f259b5fd4b5c395617c948a4fadcdf55bba1c5282fb7c13e88626b3f71072baf`
- Extracted mpv.exe SHA-256: `3ea89fe7a4284b25dff3c72e1bde83e27324c90cfc4a074fe679293d19ee7c85`

`scripts/setup-mpv.ps1` extracts **only mpv.exe** and stages it under this application's distinct `selecta-mpv` sidecar name. Never run the archive's registration/install/update scripts. mpv is bundled beside the app during Tauri builds; it is never resolved from PATH or another application. D3D/video support is outside M0; the archive's D3D DLL is not needed for the tested audio-only path.

The upstream `Copyright` and GPLv2-or-later text (`LICENSE.GPL`) are preserved here. This builder's default GPL-enabled mpv/FFmpeg aggregate is treated conservatively as **GPLv3-or-later** for distribution planning. The executable includes third-party components; a public distribution requires a complete component/license inventory and corresponding-source compliance, including the builder's exact dependency revisions/configuration. This M0 is a local internal build, with no installer, release or publication. These notices alone are not a claim of release readiness.
