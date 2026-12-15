# Changelog

Notable changes per release, newest first, in the [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) format.
Versions follow [Semantic Versioning](https://semver.org/): new features bump the minor version, fixes alone the patch.
Release downloads are on [GitHub Releases](https://github.com/pasteq7/selecta/releases).
Older releases, archived by minor version: [0.3.x](docs/changelog/0.3.md), [0.2.x](docs/changelog/0.2.md), [0.1.x](docs/changelog/0.1.md).

Each release groups its lines under `### Added`, `Changed`, `Deprecated`, `Removed`, `Fixed`, `Security`, in that order.
Leave out empty groups. One user-visible change per line, written for users; the why goes in the commit message.
`npm run docs:check` enforces the groups and the size limits.

## [Unreleased]

### Added

- Open albums can show which tracks are popular on Deezer: a flame on the top ones or a bar on all. Off by default, in Settings > Extras.
- Settings > Extras can score every album's popularity at once, so it shows as soon as you open one. Has its own switch.
- Smart playlists can pick top tracks or deep cuts and sort by popularity. New ideas: Hits I missed and Deep cuts I love.
- Play what your filters find without saving a playlist. Save it later from the queue if you like it.
- A mood can be combined with any other filter, such as calm and never played. Mood mixes can be edited.
- Change cover, in a playlist's right-click or More menu: pick a style, one of its album covers, or your own picture.
- Smart playlists can get their cover while you make them: click the cover in the window.
- Choose how all playlist covers look in Settings > Appearance: stack, colour sleeve, grid, colour strip or one cover.
- Smart playlists can pick several genres, artists, decades and source playlists at once, and have a length in time.

### Changed

- Settings has an Extras page: online lyrics, popular tracks, star ratings, scrobbling and yt-dlp. The Library page is shorter.
- Mood mixes and smart playlists are now made in one window, with every filter one click away over a live track list.
- Playlists show their first album cover whole with two more behind it, instead of a grid of four.
- Smart playlists have a cover of their own: their name and a shape for what they pick, in their albums' colours.
- Opening an album unfolds its panel with the cover already in place, instead of flying the cover over from the grid.

### Fixed

- Installing or updating yt-dlp shows what it is downloading and for how long, instead of looking stuck on one line.
- Installing or updating yt-dlp is no longer cut off after 5 minutes, and gives its real download size: up to 275 MB.
- WebP, GIF and BMP pictures now work as album artwork, instead of being refused after the picker offered them.
- Choosing a composer or conductor now narrows the Albums and Artists views too, instead of listing the whole library.
- Switching to an album in another row no longer shows the previous album's panel behind the new one.
- A long album's panel opens straight to its full height instead of jumping taller at the end.
- Scrolling just past an open album's title no longer shows its artist and year through the compact header.
- Opening Theater shows the cover, backdrop and album colours from the first frame, with no placeholder record fading through.

## [0.4.1] - 2026-12-15

### Changed

- Settings > Storage also shows how much space your music takes, in its own folders outside the profile.
- Settings > Storage opens at once with the last figures, and measures in a fraction of a second instead of several.
- Program runs import straight from their working folder, without a copy in Selecta's profile: faster, and less disk used.
- Next and Previous answer about three times faster: the library moves to the new track in under a second instead of nearly two.
- Jumping to the playing track cross-fades in place, and the scrollbar glides to its new position instead of vanishing.

### Fixed

- Stats no longer counts a CUE image's size once per track, which overstated the space your music takes on disk.
- Leftover copies of program runs no longer pile up under "Other" in Settings > Storage; Selecta clears old ones at startup.
- Scrolling the library with the mouse wheel or touchpad no longer stops short when more rows load.
- Changing track no longer sometimes sends the library back to the previous track for a moment.
- Changing track no longer flashes a horizontal scrollbar across the library.

## [0.4.0] - 2026-12-14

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

[Unreleased]: https://github.com/pasteq7/selecta/compare/v0.4.1...HEAD
[0.4.1]: https://github.com/pasteq7/selecta/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/pasteq7/selecta/compare/v0.3.2...v0.4.0
