# Changelog

Notable changes per release, newest first, in the [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) format.
Versions follow [Semantic Versioning](https://semver.org/): new features bump the minor version, fixes alone the patch.
Release downloads are on [GitHub Releases](https://github.com/pasteq7/selecta/releases).
Older releases are archived by minor version: [0.1.x](docs/changelog/0.1.md).

Each release groups its lines under `### Added`, `Changed`, `Deprecated`, `Removed`, `Fixed`, `Security`, in that order.
Leave out empty groups. One user-visible change per line, written for users; the why goes in the commit message.
`npm run docs:check` enforces the groups and the size limits.

## [Unreleased]

### Added

- Playlists › Import makes a playlist from an M3U or M3U8 file, in its order, from the tracks found in your library.
- Activity › Start fresh… deletes what a stopped or failed program run left in its working folder, then runs it again.

### Changed

- The cover of an open album stays in view as you scroll its tracks, with the title and a close button under it.
- Closing an album from deep in its tracks fades back to its cover in the grid, briefly outlined, instead of gliding there.
- Albums added by a scan or import fade into the Library where you are, instead of reloading it from the top.
- The collapsed Activity bar shows the latest output line of the running program instead of "1 running".
- Retrying a program run uses the program's current settings, so a fixed command line applies without starting a new run.
- An album's track list names only the guest artists beside a track, in square brackets, not the album's own artist again.
- Player bar, Theater view, queue, track table, Stats, Recap and Recent show "Lead [Guest, Guest]", not "Lead; Guest; Guest".
- Release notes in Settings › Updates list the 0.1.x versions by Added, Changed and Fixed, like newer ones.

### Fixed

- Titles over covers: the blur behind the text works with rounded covers, reaches the title and ends at the cover's edge.
- Untagged tracks no longer show "Unknown artist" in albums, the track table, playback views, Stats, Recap and Recent.
- Stats and Recap no longer rank "Unknown artist" among the top artists.
- Stats, Recap and Recent credit an album with changing guests to its album artist, not "Various artists".

## [0.2.4] - 2026-12-09

### Added

- Stats › Library charts how your library has grown: tracks, albums, length and size, by day, week or month.
- Stats rediscovery cards: Back again (tracks you returned to) and Gone quiet (favourites unplayed for three months).
- Import review has a Genre field for Music/Genre/… folder layouts. Blank keeps the files' own genres.

### Changed

- Stats is redesigned: Listening and Library tabs, headline numbers, and top artists, albums and tracks side by side.
- Rescanning an unchanged library is two to three times faster, on internal and USB disks.
- Much lower CPU use in the background, while minimized or in the mini player, and during playback.

### Fixed

- Artist folders in Music/Artist/… layouts are no longer imported as genres.
- Libraries on an internal disk were rechecked every 2 seconds, as if their folder had moved.
- The splash screen's loading bar kept animating out of sight, redrawing the window 60 times a second.
- Covers just off screen showed a loading animation that never stopped.

## [0.2.3] - 2026-12-07

### Added

- Discover › Following: new albums and EPs from artists you follow, with a count on the Discover tab.
- Following can save new releases to your Wishlist, shows upcoming release dates and suggests artists to follow.
- Open discography in any library artist's right-click menu. Discover › Search artist pages have Follow.
- Recent › Liked lists your liked tracks, newest first, with a ♥ to unlike.
- Track menus have Show album. Stats genres and Recap cards have right-click menus, with Show genre.
- Edit album metadata suggests the genres already in your library.

### Changed

- One artist menu everywhere (Show, Play, Mix, Follow, Open discography), also under Artist ▸ and on artist names.
- Rows in Recent, the queue and Stats have the same right-click menus as the Library.
- Import starts at once after a program run.
- Discover previews start sooner, and clips heard in the last three days play at once.
- Discover sends the AI far less about your library; the panel below Find says what is sent.
- The sidebar heading's × also clears a filter set from elsewhere, such as Show artist.
- Following playback to a far-off album cross-fades instead of passing through an empty list.

### Fixed

- Imports no longer fail on libraries with over 10,000 folders.
- The open album's cover reflection is sharp instead of slightly blurred.
- Discover from your library no longer suggests albums you already own.
- The note that Apple Music is slow no longer blinks while previews are found.

## [0.2.2] - 2026-12-05

### Added

- Appearance › Open album colour keeps an opened album's band in the theme's colours instead of the cover's.
- Runs from Discover or a Deezer or Apple Music link show how many tracks are ready and how many are missing.

### Changed

- A program run's header shows the album and artist, with a link to the source site.

### Fixed

- MP3s with stray bytes before the audio no longer show as Unknown genre and artist (the next scan recovers them).
- Starting playback from Recent, Stats, a recap, an album, artist or playlist no longer greys out the app.

## [0.2.1] - 2026-12-05

### Added

- Activity › Runs can Retry a finished run before import, so the program fetches missing tracks.
- Settings › Appearance › Seek bar motion chooses between Smooth and Step.

### Changed

- Discover's Familiar / Further / Wild give clearly different picks; Albums or Tracks is on the Find button.
- Finding previews shows which find is being looked up and where.
- Seek bars glide smoothly instead of jumping twice a second, and the playhead dot no longer pulses.

### Fixed

- Activity › Runs' Overview no longer misses new files on network shares or USB drives.

## [0.2.0] - 2026-12-04

### Added

- After a verified import, Selecta can delete the run's unchanged files from the program's working folder.
- Discover's release panel can switch the preview source (Deezer, Apple Music, Bandcamp, YouTube) and store link.
- Activity › Runs has an Overview beside the Terminal that ticks off each music file as it finishes.
- Albums copied into a music folder outside Selecta appear within seconds, without a rescan.
- Compilations and guest tracks show each track's artist beside its title ("feat. X" for guests).
- A playing Discover preview tints the player bar with a "Discovery preview" tag; its × returns to your music.

### Changed

- Discover's release panel is redesigned: Play, Save and Open in a fixed header, and Send to program folds away.
- Import review options are remembered.
- External programs are set up in Settings › External programs.
- yt-dlp's Update button only shows when a newer version is available.

### Fixed

- yt-dlp auto-install finds the package without a restart, and failures show the error and a manual command.
- Discover's release panel no longer misplaces clicks or gets stuck scrolling, and Esc closes it.
- A Discover card's ⋯ menu stays inside the window.

[Unreleased]: https://github.com/pasteq7/selecta/compare/v0.2.4...HEAD
[0.2.4]: https://github.com/pasteq7/selecta/compare/v0.2.3...v0.2.4
[0.2.3]: https://github.com/pasteq7/selecta/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/pasteq7/selecta/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/pasteq7/selecta/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/pasteq7/selecta/compare/v0.1.9...v0.2.0
