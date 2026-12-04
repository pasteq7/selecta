# Changelog

Notable changes per release, newest first. Release downloads and notes are on [GitHub Releases](https://github.com/pasteq7/selecta/releases).

Keep entries short: one line per user-visible change, grouped under the release that ships it.
Test commands, verification notes and the reasoning behind a change belong in the commit message or pull request, not here (`npm run docs:check` enforces the size limits).

## [Unreleased]

- Seek bars glide smoothly at a steady speed instead of jumping twice a second, and the playhead dot no longer seems to pulse as it moves. Settings › Appearance › Seek bar motion switches back to Step.

## [0.2.0] - 2026-12-04

- Importing a program's output can delete that output from the program's working folder once the import is verified; only files the run created and that are unchanged are deleted. Import review options are remembered between imports.
- Discover's release panel lets you switch the preview source (Deezer, Apple Music, Bandcamp, YouTube) and pick a store link beyond Amazon Music, showing which ones have a clip or an exact release page.
- Discover's release panel is redesigned: Play, Save and Open sit in a fixed header, tracks scroll beside the grid, and Send to program folds away. Fixes misplaced clicks and stuck scrolling; Esc closes it.
- yt-dlp auto-install detects the installed package without restarting Selecta, and failures show the installer's error and an exact manual command.
- Settings only shows yt-dlp's Update button when a newer version is available.
- Activity › Runs has a calm Overview beside the Terminal that ticks off each new music file in the run's working folder as it finishes. Programs are set up in Settings › External programs now.
- An open album shows each track's artist dimmed beside its title on compilations, and on any track whose artist differs from the album's ("feat. X" for guests).
- Albums copied into a music folder outside Selecta now appear in the library within seconds, without a rescan.
- While a Discover preview plays, the player bar is tinted and shows a "Discovery preview" tag; its × returns you to your music.
- A Discover card's ⋯ menu stays inside the window instead of running off its edge, and opens upward when there's no room below.

## [0.1.9] - 2026-12-04

- Discover's YouTube fallback can install yt-dlp for you: switch it on, confirm, and the app installs it with winget, with no admin prompt. If it can't, the option shows why and the manual command.
- Settings > External programs has a yt-dlp section: see the installed version, update it, or install or uninstall it with winget (each asks first).
- More AI providers for Discover: Anthropic, OpenRouter, Mistral, Groq, DeepSeek and xAI with your own key, and LM Studio running locally.
- An album opened on the Recent page now stays current: likes and track edits show straight away, and it closes cleanly if the album is renamed.
- Theater settings can keep the controls always shown, or turn off the spectrum that appears when they hide; without the spectrum the cover grows into its space.
- Theater settings have Cover size, Text size and Spectrum height sliders; text size also scales the lyrics.
- Theater's spectrum has three styles: Mirrored, From bottom and Wave. While you adjust it in Theater settings, it shows live in place of the controls.
- Theater settings fold into sections that show the current choice; open the ones you use and they stay open.
- Settings > Updates is clearer: one card says where Selecta stands with the one button to press next, and a normal progress bar shows the download in megabytes and percent.
- The empty library screen just asks for your music folder; the generated test fixtures and the Diagnostics screen are gone.

## [0.1.8] - 2026-12-04

- A quieter sidebar: a thin accent mark on the selected row, soft fades at the scroll edges, and the active filter in the heading with × to clear it (replacing the "All …" row). Play loading rings no longer wobble.
- Clicked buttons and tabs no longer grow a focus border when you press a key afterwards (Space to play, a shortcut, switching back to the app); the border shows only while you move around with Tab or the arrow keys.
- In Discover's From my library, changing Familiar / Further / Wild, Any / Albums / Tracks, Liked only, the direction or the record count no longer clears the page: finds and the album review stay put while the request updates.
- Discover picks how to discover from one switch: Search, Describe (AI) or From my library (AI), with a line saying what each does. Its genre, playlist and folder list now always fits above the player bar.
- The library reopens where you left it after restarting the app: same filters, view, sort, scroll position and open album. Leaving a playlist fades straight back to that spot, with the album still open.
- The Playlists tab comes back to the playlist you had open, at the same scroll position, after visiting other tabs or restarting the app; each playlist and the playlist grid keep their scroll position.
- Discover's default AI prompts are shorter and no longer steer away from well-known records: famous classics and deep cuts are judged on fit alone.
- Settings > Appearance is laid out like Playback: grouped into Theme, Text and Player bar, with each control lined up on the right and a larger font preview.
- Imports tag genre from the folder name and remove comment tags from copies by default.
- Discover's Liked only switch bases suggestions only on the tracks you liked in the chosen genre, folder or playlist.
- Discover can start from a playlist (plain, smart or mood mix): the AI sees its tracks in order.
- Discover's Any / Albums / Tracks switch asks only for albums or only for tracks; track finds show as a quiet list.
- During shuffled playback the library scrolls to the playing album again, also with "Jump to the playing track" off.
- Discover's genre picker lists each music folder once; single folders show up when you search.

## [0.1.7] - 2026-12-03

- Theater's spectrum sits lower and is larger.
- The player bar's seek bar can show the playing track's waveform (Settings > Appearance, or right-click the player bar).
- Opening an album flies its cover from the grid into the album panel, and a soft glow from the cover lights the panel.
- Track details is redesigned and always fits the window, with Save kept in reach at any text size.
- The library no longer shows the "1–6 of 6" count below the list.
- Release notes in Settings > Updates fold into one quiet line at the bottom of the page, opening into a compact list.
- Playing a genre from the sidebar always switches the library to that genre and shows the playing track, also with "Jump to the playing track" on.

## [0.1.6] - 2026-12-03

- The Windows media flyout shows the track's progress and lets you seek.
- The Windows media flyout no longer shows a second entry named after the file, and media keys always reach Selecta.
- ListenBrainz shows what you're playing now, not only finished listens.
- EAC rip logs in other languages now show their AccurateRip verdict.
- Lyrics: time-synced lyrics stored in MP3 tags are read, and CUE-sheet tracks pick up a `.lrc` named after the track.
- CUE sheets: cue sheets embedded in FLAC, APE and WavPack tags split the file, sheets naming several files work, and a hidden track before track 1 becomes its own track.
- Music added to USB, SD and network folders shows up on its own, without a rescan.
- Opus, APE and WavPack tracks now get loudness levelling, DR scores and quality checks.

## [0.1.5] - 2026-12-03

- Restarting after an update no longer sits on a blank screen: the library backup is made while the update downloads.
- Settings › Updates shows each step of an update and lets you read the notes of every release.
- Stats opens faster, shows a loading skeleton instead of a blank page, and shows your last numbers at once on later visits while they refresh.
- Albums view follows playback into the next album in one smooth move instead of jumping back and forth, most noticeably in small windows.

## [0.1.4] - 2026-12-03

- Settings switches change at once instead of dimming the whole panel while a save is in flight, and revert if the save fails.
- The first Play starts sooner: the playback engine is warmed up in the background shortly after launch.
- Picking a genre in Albums or Artists view no longer hitches, even on large libraries.
- Snappier library actions overall: database connections are reused instead of reopened on every call.
- Match search, artwork search and ListenBrainz token saving no longer tie up background workers while waiting on the network.
- Portable updates refresh the app icon in Explorer instead of keeping the old one.

## [0.1.3] - 2026-12-03

- Theater: the spectrum no longer overlaps the track title at higher display zoom.
- Refreshed app icon.
- Faster startup: the window appears as soon as the splash is drawn, startup reads run together, and the genre list no longer waits on a full read of the track table.

## [0.1.2] - 2026-12-03

- Genre play notice with Liked only now counts the liked tracks playback can actually reach, not the whole queue.
- The Library sidebar starts visible when no preference is saved; hiding it is still remembered.

## [0.1.1] - 2026-12-02

- Fixed a race where music copied in right after a folder watch started could be missed.

## [0.1.0] - 2026-12-02

First public release.

**Distribution**

- Per-user NSIS installer and a portable zip (`portable.txt` marks a portable copy).
- Signed in-app updates for installed builds; portable copies are notified and update themselves when their folder is writable. A profile backup is made before a new version first opens it.

**Library**

- Fast, batched scans that never block settings or likes. Folder watching picks up moves and newly copied music.
- Views for Albums, Artists, Tracks and Folders, a Recent page and Liked only. A View options panel replaces the old toolbar and Layout menu.
- CUE sheets, DSD, composer/work/conductor tags, split-album tools and tag writing (opt-in, off by default).
- Rip log verification (shown only when AccurateRip verified), DR scores and fake hi-res checks.
- Background mood analysis and a separate quality and loudness analysis, each with its own switch.

**Playback**

- Native mpv playback with gapless, fades between tracks, output device and audio buffer choice, ReplayGain, crossfeed, parametric EQ and a signal path view.
- Customizable control bar, repeat, queue panel and a Mood mix.
- Windows media controls (SMTC), global hotkeys, taskbar preview buttons, a tray icon and a mini player.
- Second launch brings the running window to the front.

**Theater and lyrics**

- Theater mode with visualizer effects and a cover morph.
- Lyrics from `.lrc` files and tags, with an opt-in LRCLIB online lookup that prefers timed lyrics.

**Playlists, Discover and imports**

- Playlists tab with covers, and smart playlists built from a sentence-style rule editor.
- Discover with previews and an editable AI prompt; ListenBrainz scrobbling.
- Faster, safer imports: staged, verified, then published, never overwriting.

**Look and feel**

- New Cuecut app icon; the title bar and taskbar icons follow the theme.
- Bundled fonts, app-wide tooltips and consistent switches.

[Unreleased]: https://github.com/pasteq7/selecta/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/pasteq7/selecta/compare/v0.1.9...v0.2.0
[0.1.9]: https://github.com/pasteq7/selecta/compare/v0.1.8...v0.1.9
[0.1.8]: https://github.com/pasteq7/selecta/compare/v0.1.7...v0.1.8
[0.1.7]: https://github.com/pasteq7/selecta/compare/v0.1.6...v0.1.7
[0.1.6]: https://github.com/pasteq7/selecta/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/pasteq7/selecta/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/pasteq7/selecta/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/pasteq7/selecta/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/pasteq7/selecta/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/pasteq7/selecta/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/pasteq7/selecta/releases/tag/v0.1.0
