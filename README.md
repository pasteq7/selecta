<div align="center">

<img src="src-tauri/icon.svg" alt="Selecta logo" width="112" height="112">

# Selecta

**A fast, offline music player for your own collection on Windows.**

Gapless playback · instant search · your files stay untouched · no account, no tracking

[![Latest release](https://img.shields.io/github/v/release/pasteq7/selecta?label=release&color=5b7fd6)](https://github.com/pasteq7/selecta/releases/latest)
![Windows 10 | 11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4?logo=windows)
[![License: MIT](https://img.shields.io/badge/license-MIT-lightgrey)](LICENSE)

[**Download**](https://github.com/pasteq7/selecta/releases/latest) · [Features](docs/product/FEATURES.md) · [Report a bug](https://github.com/pasteq7/selecta/issues) · [Build from source](CONTRIBUTING.md)

<br>

<img src="docs/images/library-v2.jpg" alt="Selecta's library: an album cover grid with the genre sidebar and the now-playing bar" width="860">

</div>

<br>

## Install

1. Download **`Selecta_<version>_x64-setup.exe`** from the [latest release](https://github.com/pasteq7/selecta/releases/latest).
2. Run it. No admin rights needed.
3. If SmartScreen appears: **More info › Run anyway** (the app isn't code-signed).

> [!TIP]
> **Prefer portable?** Download the `.zip` from the same release, extract it and run `Selecta.exe`. Your data stays in the `profile` folder next to it.

Updates install themselves when you quit (**Settings › Updates**). Requires Windows 10 or 11, 64-bit.

## Get started

**Add music folder** → pick your music → play. New files show up on their own.

Plays **FLAC, MP3, AAC/M4A, ALAC, Ogg, Opus, WAV, AIFF, APE** and **WavPack**.

## Organising your folders

Any layout works, but this one gives the cleanest albums and covers:

```text
Music\                           ← add this folder
├─ Artist\
│  └─ Album (Year)\
│     ├─ 01 - Title.flac
│     ├─ 01 - Title.lrc          lyrics (optional)
│     ├─ 02 - Title.flac
│     ├─ cover.jpg
│     └─ Album.log               EAC/XLD rip log (optional)
└─ Artist\
   └─ Double Album (Year)\
      ├─ cover.jpg               used by every disc
      ├─ CD1\
      └─ CD2\
```

- **One folder per release.** Albums come from the album tag and the folder; two editions in two folders stay two albums.
- **Discs** go in numbered subfolders: `CD1`, `Disc 2`, `Vol. 3`… Unnumbered subfolders are never treated as discs.
- **Covers**: `cover`, `folder`, `front`, `album` or `artwork` as `.jpg`, `.jpeg` or `.png`. Embedded art works too; the larger image wins.
- **Lyrics**: a `.lrc` file with the same name as the track.
- Albums with mixed track artists show as **Various artists**. The **Folders** view mirrors your disk.

## Features

| | |
| --- | --- |
| 📚 **Library** | Albums, artists, tracks and folders, with instant search, filters and cover art |
| 🎧 **Playback** | Gapless, ReplayGain, EQ, exclusive mode, global hotkeys, mini player |
| 🌌 **Theater** | Full-screen visuals that react to the music, coloured by the album art |
| 🎶 **Playlists** | Drag to reorder, M3U8 export, mood mixes (Calm, Focus, Upbeat…) |
| 🏷️ **Tags** | Likes, ratings and notes stay in the app; optional safe tag editing |
| 📊 **Stats** | History, top lists, heatmap, shareable recap cards, ListenBrainz scrobbling |
| 📥 **Import** | Drop folders or ZIPs: checked, then added, never overwriting |
| 🔍 **Discover** | Optional: search a catalog or ask your own AI provider for recommendations |
| 🎨 **Look** | Light/dark themes, album colours, text size, custom fonts |

Full list: [FEATURES](docs/product/FEATURES.md).

<table>
<tr>
<td width="33%" align="center"><img src="docs/images/album.jpg" alt="An open album with its track list, tinted by the cover art"><br><sub><b>Albums</b>, tinted by their cover</sub></td>
<td width="33%" align="center"><img src="docs/images/theater-v2.jpg" alt="Theater view: full-window cover art and visuals"><br><sub><b>Theater</b>, full-screen visuals</sub></td>
<td width="33%" align="center"><img src="docs/images/stats.png" alt="Listening stats: listening time, plays per day, listening heatmap and top artists"><br><sub><b>Stats</b>, history and heatmap</sub></td>
</tr>
</table>

## Built with

| | |
| --- | --- |
| **Shell** | [Tauri 2](https://tauri.app) (Rust backend, WebView2 front end) |
| **UI** | [Svelte 5](https://svelte.dev), TypeScript, [Vite](https://vite.dev) |
| **Audio** | [mpv](https://mpv.io) for playback, [Symphonia](https://github.com/pdeljanov/Symphonia) for decoding |
| **Library** | SQLite ([rusqlite](https://github.com/rusqlite/rusqlite)), [lofty](https://github.com/Serial-ATA/lofty-rs) for tags |

## Privacy

| | |
| --- | --- |
| 🎵 **Music is read-only** | Files change only when you import music, save a tag edit or choose to save covers. |
| 💾 **Data stays local** | In `%LOCALAPPDATA%\dev.selecta.a1e48c8e\profile` (portable: `profile` beside the app). |
| 📴 **Offline by default** | Online only for updates and the online features you use. AI providers never get audio, file names or paths. |
| 🔑 **Keys are encrypted** | API keys are protected by Windows and never shown again. |

## Good to know

- Hotkeys work only while Selecta is running.
- USB, SD and network folders pick up new music within about half a minute; files deleted there leave the library on the next rescan or restart.
- Gapless joins tracks with the same sample rate.

## Uninstall

**Windows Settings › Apps › Selecta.** You choose whether to keep your Selecta data; music is never touched. Portable: delete the folder.

## Help

[Report a bug or request a feature](https://github.com/pasteq7/selecta/issues) · [Security](SECURITY.md) · [Build from source](CONTRIBUTING.md) · [Changelog](CHANGELOG.md)

## License

[MIT](LICENSE). Includes [mpv](https://mpv.io) (GPL, see [NOTICE](third-party/mpv/NOTICE.md)).
