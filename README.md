<div align="center">

<img src="src-tauri/icon.svg" alt="Selecta logo" width="112" height="112">

# Selecta

**Rediscover the music you already own.**

A fast, offline music player for your own collection on Windows.<br>
Gapless playback · instant search · no account, no tracking

[![Latest release](https://img.shields.io/github/v/release/pasteq7/selecta?label=release&color=5b7fd6)](https://github.com/pasteq7/selecta/releases/latest)
![Windows 10 | 11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4?logo=windows)
[![License: MIT](https://img.shields.io/badge/license-MIT-lightgrey)](LICENSE)

[**Download**](https://github.com/pasteq7/selecta/releases/latest) · [Website](https://selectaplayer.pages.dev/) · [Feature tour](docs/product/TOUR.md) · [Install](#install) · [Report a bug](https://github.com/pasteq7/selecta/issues)

<br>

<img src="docs/images/hero.jpg" alt="Selecta's library with Massive Attack's Mezzanine open: the album page takes the colours of its cover, and flames mark the most popular tracks" width="900">

</div>

<br>

## Find the hits you missed

Big collections hide good music. Selecta can mark the popular tracks of every album, then build a playlist from the ones you never played. In the 20,000-track library pictured here, **Hits I missed** found 1,536 of them.

<div align="center">
<img src="docs/images/hits-i-missed.jpg" alt="The smart playlist window with the idea Hits I missed: never played, top tracks, most popular first" width="760">
</div>

Start from an idea or combine your own filters: mood, genre, years, plays, likes, popularity, quality and more.

- **Popular but not liked**: well-known tracks you own and haven't hearted yet
- **Forgotten favourites**: liked, but quiet for three months
- **Deep cuts I love**: liked, and among the least popular on their album

<sub>Popularity is optional and off by default. The scores come from Deezer, which receives the artist and title of your albums.</sub>

## Discover what to hear next

Pick a genre, playlist or folder you own and get albums in the same spirit, from **Familiar** to **Wild**. Listen to previews, save finds to your wishlist, or open them in your usual store. You can also search a catalog and follow artists for new releases, with no AI at all.

<div align="center">
<img src="docs/images/discover.jpg" alt="Discover: album suggestions based on the Neo-Soul genre, with one album open beside the grid" width="860">
</div>

<sub>AI suggestions use your own provider, or a local model with Ollama or LM Studio. The page shows what will be sent before you ask.</sub>

## Take it with you

Plug in an Android phone and tick what you want on it: liked tracks, playlists, or any genre, artist or album. One click copies it, and the next sync only adds what's new and removes what you no longer want.

<div align="center">
<img src="docs/images/phone.jpg" alt="The Phone page: a connected phone with 2,206 songs chosen, 75 of them to add, and the liked tracks and playlists to tick beside it" width="860">
</div>

Lossless files can be converted on the way to take less space, and your playlists show up in music apps that read M3U8 files. Selecta only ever changes or removes files it copied itself. [More about phone sync](docs/product/TOUR.md#your-phone)

## Make it yours

The same library, four ways. Move the sidebar to any side or hide it, choose how titles show, and set the size, spacing and corners of the covers.

<table>
<tr>
<td width="50%" align="center"><img src="docs/images/layout-sidebar.jpg" alt="Edge-to-edge covers with the genre list on the left"><br><sub>Sidebar, titles on the covers</sub></td>
<td width="50%" align="center"><img src="docs/images/layout-top-bar.jpg" alt="Spaced covers with titles below and the genres in a bar at the top"><br><sub>Genres as a top bar, titles below</sub></td>
</tr>
<tr>
<td width="50%" align="center"><img src="docs/images/layout-covers-only.jpg" alt="A wall of album covers with no sidebar and no titles"><br><sub>Nothing but covers</sub></td>
<td width="50%" align="center"><img src="docs/images/layout-light-round.jpg" alt="A light theme with round covers and the genre list on the right"><br><sub>Light theme, round covers, sidebar on the right</sub></td>
</tr>
</table>

Pick one of [11 themes](docs/product/TOUR.md#themes), make your own, or let the app follow the colours of the playing album.

## Sit back with Theater

Full-screen visuals that move with the music, in the colours of the cover, with [synced lyrics](docs/product/TOUR.md#theater-and-lyrics) when you want them.

<div align="center">
<img src="docs/images/theater.webp" alt="Theater view: JGRREY's If Not Now? with green smoke and a spectrum moving to the music" width="760">
</div>

## Little things you'll like

- **Liked only** skips everything you haven't hearted, without touching your queue
- **Gone quiet** lists the favourites you stopped playing
- **Quality checks** flag possible fake hi-res files and read AccurateRip results from your rip logs
- **Headphone tools**: paste an AutoEQ profile, add crossfeed
- **Waveform seek bar**, mini player and global hotkeys
- **CUE sheets and DSD files** just play
- **Duplicate finder** that only lists, and never deletes
- **Stats** with a listening heatmap and recap cards you can share

See them all in the [feature tour](docs/product/TOUR.md).

## Install

1. Download **`Selecta_<version>_x64-setup.exe`** from the [latest release](https://github.com/pasteq7/selecta/releases/latest).
2. Run it. No admin rights needed.
3. If SmartScreen appears: **More info › Run anyway** (the app isn't code-signed).
4. Click **Choose music folder** and play. New files show up on their own.

Requires Windows 10 or 11, 64-bit. Plays FLAC, MP3, AAC/M4A, ALAC, Ogg, Opus, WAV, AIFF, APE, WavPack and DSD. Updates install when you quit.

> [!TIP]
> **Prefer portable?** Download the `.zip` from the same release, extract it and run `Selecta.exe`. Your data stays in the `profile` folder next to it.

To uninstall, use **Windows Settings › Apps**, or delete the portable folder. Your music is never touched.

## Fast on big libraries

With 20,200 tracks on a USB hard disk, the library is on screen in 1.1 s and search takes 38 ms per keystroke. Minimized, Selecta uses 30–45 MB of memory. [How it was measured](docs/product/PERFORMANCE.md).

## Private by design

- **Your music files** change only when you import music, save a tag edit or choose to save covers.
- **Your data** stays on your PC, and API keys are encrypted by Windows.
- **Offline by default**: Selecta goes online only for updates and the online features you use. AI providers never get audio, file names or paths.

## Help and contributing

[Report a bug or request a feature](https://github.com/pasteq7/selecta/issues) · [Build from source](CONTRIBUTING.md) · [Security](SECURITY.md) · [Changelog](CHANGELOG.md)

Built with [Tauri 2](https://tauri.app), [Svelte 5](https://svelte.dev), Rust, SQLite and [mpv](https://mpv.io).

## License

[MIT](LICENSE). Includes mpv (GPL, see [NOTICE](third-party/mpv/NOTICE.md)).
