# Selecta

**A fast, offline music player for your own collection on Windows.**
Gapless playback · instant search · your files stay untouched · no account, no tracking.

## ⬇️ Install

1. Download **`Selecta_<version>_x64-setup.exe`** from the [latest release](https://github.com/pasteq7/selecta/releases/latest).
2. Run it. No admin rights needed.
3. If SmartScreen appears: **More info › Run anyway** (the app isn't code-signed).

**Portable:** download the `.zip` from the same release, extract it, run `Selecta.exe`. Your data stays in the `profile` folder next to it.

**Updates** install themselves when you quit (**Settings › Updates**).

Requires Windows 10 or 11, 64-bit.

## ▶️ Get started

**Add music folder** → pick your music → play. New files show up on their own.

Plays FLAC, MP3, AAC/M4A, ALAC, Ogg, Opus, WAV, AIFF, APE and WavPack.

## ✨ Features

| | |
| --- | --- |
| 📚 **Library** | Albums, artists, tracks, folders · instant search and filters · cover art |
| 🎧 **Playback** | Gapless · ReplayGain · EQ · exclusive mode · global hotkeys · mini player |
| 🌌 **Theater** | Full-screen visuals that react to the music, coloured by the album art |
| 🎶 **Playlists** | Drag to reorder · M3U8 export · mood mixes (Calm, Focus, Upbeat…) |
| 🏷️ **Tags** | Likes, ratings and notes stay in the app · optional safe tag editing |
| 📊 **Stats** | History, top lists, heatmap, shareable recap cards · ListenBrainz scrobbling |
| 📥 **Import** | Drop folders or ZIPs: checked, then added, never overwriting |
| 🔍 **Discover** | Optional: search a catalog or ask your own AI provider for recommendations |
| 🎨 **Look** | Light/dark themes · album colours · text size · custom fonts |

Details: [FEATURES](docs/product/FEATURES.md).

## 🔒 Privacy

- 🎵 **Music is read-only.** Files change only when you import music, save a tag edit or choose to save covers.
- 💾 **Data stays local** in `%LOCALAPPDATA%\dev.selecta.a1e48c8e\profile` (portable: `profile` beside the app).
- 📴 **Offline by default.** It goes online only for updates and the online features you use. AI providers never get audio, file names or paths.
- 🔑 **API keys are encrypted** by Windows and never shown again.

## 🗑️ Uninstall

**Windows Settings › Apps › Selecta.** You choose whether to keep your Selecta data; music is never touched. Portable: delete the folder.

## ℹ️ Good to know

- Hotkeys work only while Selecta is running.
- USB, SD and network folders need a rescan to pick up new files.
- Gapless joins tracks with the same sample rate.

## 💬 Help

[Report a bug or request a feature](https://github.com/pasteq7/selecta/issues) · [Security](SECURITY.md) · [Build from source](CONTRIBUTING.md)

## License

[MIT](LICENSE). Includes [mpv](https://mpv.io) (GPL, see [NOTICE](third-party/mpv/NOTICE.md)).
