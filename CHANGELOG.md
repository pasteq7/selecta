# Changelog

Notable changes per release, newest first, in the [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) format.
Versions follow [Semantic Versioning](https://semver.org/): new features bump the minor version, fixes alone the patch.
Release downloads are on [GitHub Releases](https://github.com/pasteq7/selecta/releases).
Older releases are archived by minor version: [0.2.x](docs/changelog/0.2.md), [0.1.x](docs/changelog/0.1.md).

Each release groups its lines under `### Added`, `Changed`, `Deprecated`, `Removed`, `Fixed`, `Security`, in that order.
Leave out empty groups. One user-visible change per line, written for users; the why goes in the commit message.
`npm run docs:check` enforces the groups and the size limits.

## [Unreleased]

### Added

- Settings > Storage shows what takes space on disk. It opens the profile folder, clears the cache, compacts the library or removes backups.
- One cache limit, from 250 MB to 5 GB, keeps preview clips, spectrum analysis and the web cache in check.
- Reset settings, or reset everything, from Settings > Storage: Selecta keeps a copy of its databases in Backups and restarts to finish.
- Stats > Library counts your liked tracks and charts how your likes grew. A new list shows tracks you play often but haven't liked.

### Changed

- The collection's scrollbar covers the whole library: drag it, or press Home or End, to reach any album or track.
- An open album stays open when you scroll far away from it.
- When many files change in a music folder at once, Selecta's catch-up shows its progress and can be stopped instead of running unseen.
- Changing tracks no longer flashes an empty cover in the player bar, mini player or Theater: the old one fades into the new.
- The next and previous tracks' covers load ahead, so a skip changes cover, title and Theater's colours together.
- Loading shows placeholder rows and covers, or a sliding bar, instead of "Loading…" text, and only when it takes long enough to notice.

### Fixed

- Rescan works while Selecta is catching up on folder changes: it takes over instead of failing with "A library job is already running".
- A scan that stops unexpectedly no longer blocks every later rescan until Selecta restarts.
- An open album's cover follows a long tracklist to its last row; its reflection fades out instead of stopping the cover early.

## [0.3.2] - 2026-12-12

### Added

- Clicking the cover of an open album that's playing opens Theater view, and closing Theater shrinks the cover back into it.
- Star ratings (Settings > Library, off by default): rate from stars in track lists, the right-click menu, or the 1–5 keys.

### Changed

- Track Details sets the rating with stars instead of a dropdown.
- Themes are chosen from a gallery of live previews, filterable by dark and light, instead of a dropdown.
- In a narrow Theater view or beside the queue, Previous, Play and Next stay centred under the cover, volume and More at either side.

### Fixed

- An opened album's title and track list line up with the top of its cover again, instead of sitting lower.
- Saving a track's details keeps its album open and the library where it was, instead of closing the album.

## [0.3.1] - 2026-12-12

### Changed

- Scrolling an open album keeps the cover's reflection, and its title and close button stay in a compact header above the tracks.

### Fixed

- With Liked only on, the queue lists and counts only the tracks that will play, and updates when you switch the mode.
- Picking a track with Shuffle on starts the queue at that track, so the rest of the selection still plays after it.
- Clicking a track in Theater view's queue plays it.

## [0.3.0] - 2026-12-10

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

[Unreleased]: https://github.com/pasteq7/selecta/compare/v0.3.2...HEAD
[0.3.2]: https://github.com/pasteq7/selecta/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/pasteq7/selecta/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/pasteq7/selecta/compare/v0.2.4...v0.3.0
