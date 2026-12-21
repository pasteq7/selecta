# Changelog

Notable changes per release, newest first, in the [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) format.
Versions use the [Semantic Versioning](https://semver.org/) form: major features bump the minor version, the rest bumps the patch.
Release downloads are on [GitHub Releases](https://github.com/pasteq7/selecta/releases).
Older releases, archived by minor version:
[0.5.x](docs/changelog/0.5.md), [0.4.x](docs/changelog/0.4.md),
[0.3.x](docs/changelog/0.3.md), [0.2.x](docs/changelog/0.2.md), [0.1.x](docs/changelog/0.1.md).

Each release groups its lines under `### Added`, `Changed`, `Deprecated`, `Removed`, `Fixed`, `Security`, in that order.
Leave out empty groups. One user-visible change per line, written for users; the why goes in the commit message.
`npm run docs:check` enforces the groups and the size limits.

## [Unreleased]

## [0.6.2] - 2026-12-21

### Changed

- The Phone page says what a sync changes as soon as you plug the phone in, and Sync no longer waits for the phone to be read.
- After a sync, the phone's files are not read again.
- While it reads the phone, a sync shows how far it is. It says so when the phone needs minutes to update playlists.

### Fixed

- Stop no longer waits minutes for a phone that is being read or is deleting files.
- After a lost connection, the Phone page finds the phone again by itself. If that fails, Try again replaces the missing Sync button.
- An entire library with many thousands of songs no longer runs into the time limit for reading the phone.

## [0.6.1] - 2026-12-20

### Added

- Keep the entire library on a phone: tick it on the Phone page under Genre, artist or album.
- Export all your playlists at once, or the ones you choose: Export… in the ⋯ menu of the Playlists page.
- Import several playlist files at once, or drop them on the window. You see missing tracks and names in use first.
- Right-click a smart playlist to turn it into an ordinary playlist, with Undo. This replaces Keep these tracks.
- Sort the Playlists page by name, newest or most tracks.

### Changed

- Simpler Playlists page: Smart playlist and + are one click away, the rest is in the ⋯ menu.
- Click Smart playlist above an open one's title to edit its filters, refresh it or turn it into a playlist.
- The Phone page shows how much space is free, what Selecta and other files take, and the average size of a song.

### Fixed

- Importing a playlist finds tracks from CUE sheets, which were skipped because they share one file.
- Tooltips no longer keep showing old text, such as the last copied song on the Phone page after a sync is done.

## [0.6.0] - 2026-12-20

### Added

- Connect an Android phone by USB and a Phone page opens up, to keep liked tracks, playlists, genres, artists and single albums on it.
- A phone sync converts lossless music to a smaller format, copies what is new and removes what you no longer chose.
- Playlists synced to the phone show up in music apps that read M3U8 files.
- Right-click the title bar to choose which tabs show, and whether they are text, icons or both (also in Settings > Appearance).

[Unreleased]: https://github.com/pasteq7/selecta/compare/v0.6.2...HEAD
[0.6.2]: https://github.com/pasteq7/selecta/compare/v0.6.1...v0.6.2
[0.6.1]: https://github.com/pasteq7/selecta/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/pasteq7/selecta/compare/v0.5.5...v0.6.0
