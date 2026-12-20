# Changelog

Notable changes per release, newest first, in the [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) format.
Versions use the [Semantic Versioning](https://semver.org/) form: major features bump the minor version, the rest bumps the patch.
Release downloads are on [GitHub Releases](https://github.com/pasteq7/selecta/releases).
Older releases, archived by minor version:
[0.4.x](docs/changelog/0.4.md), [0.3.x](docs/changelog/0.3.md), [0.2.x](docs/changelog/0.2.md), [0.1.x](docs/changelog/0.1.md).

Each release groups its lines under `### Added`, `Changed`, `Deprecated`, `Removed`, `Fixed`, `Security`, in that order.
Leave out empty groups. One user-visible change per line, written for users; the why goes in the commit message.
`npm run docs:check` enforces the groups and the size limits.

## [Unreleased]

### Added

- Connect an Android phone by USB and a Phone page opens up, to keep liked tracks, playlists, genres, artists and single albums on it.
- A phone sync converts lossless music to a smaller format, copies what is new and removes what you no longer chose.
- Playlists synced to the phone show up in music apps that read M3U8 files.
- Right-click the title bar to choose which tabs show, and whether they are text, icons or both (also in Settings > Appearance).

## [0.5.5] - 2026-12-19

### Added

- A track's Add to playlist menu ticks the playlists it is already in.
- Smart playlists can leave out genres, artists, playlists and words such as live or remix: open the filter and switch from ✓ to ⊘.

### Fixed

- The smart playlist window no longer moves or grows when the list has a track with a long title.
- In Following, Save new releases to Wishlist is now a switch on the same line as Check now.
- Show in library after an import no longer switches your library order to Recently added, reversed.

## [0.5.4] - 2026-12-18

### Added

- Library search shows how many tracks it finds, highlights the matching words, and clears with × or Esc.
- In library search, Enter plays the results, Shift+Enter queues them, and ↓ moves to the first one.
- A library search that finds nothing suggests a way out: search everything, leave a word out, or try the online catalog.
- The release panel in Discover marks a release's popular tracks, as Show popular tracks does for library albums.

### Changed

- Album covers and track titles in the library show a tooltip only when their name is cut off.
- A track picked in Recently played or Recently liked plays on through that list. Right-click › Play album from here plays its album.

### Fixed

- With Shuffle on, picking another track from the album that's playing plays it at once and keeps the shuffled order, without reshuffling.
- With Shuffle on, picking another track from the playlist or list that's playing keeps the shuffled order too.
- Music deleted from a music folder while Selecta is open leaves the library within seconds, not at the next restart or Rescan.
- A Wishlist album that was imported and then deleted goes back to the Wishlist, instead of showing "In library" in Discover for good.
- Time played muted or at volume 0 no longer counts toward a play, so a queue left muted adds no plays and scrobbles nothing.

## [0.5.3] - 2026-12-16

### Added

- Drag the library with the mouse to scroll or throw it, further in a larger one. Off by default: View options > Scrolling.

### Changed

- Saving album or track metadata is much faster, above all on hard drives: most edits no longer rewrite the whole audio file.
- The album artwork picker stays usable while it searches online, and shows each source's covers as they arrive.
- The loading screen at startup shows the app's logo with its record spinning, in your theme's colours.
- Search finds each word on its own, in any order and field, and ignores accents: "marias real life" finds Real Life by The Marías.
- Finding a genre, artist, composer or conductor works the same way, so "marias" finds The Marías.

### Fixed

- Saving metadata keeps the file's other tags. It used to drop the label, total tracks, custom tags and covers in APE files.
- Popular tracks also show when Deezer only has another edition of the album. Albums without scores are looked up again.
- Reordering a playlist also works when you press the middle of the drag handle.
- Scrolling far away from an open album no longer makes the collection jump.

## [0.5.2] - 2026-12-16

### Added

- The library sidebar can sit on the left or right, or be a bar at the top or bottom: View options > Sidebar position.
- As a bar, the sidebar can be one to four rows high: drag its edge.
- Drag the sidebar's list with the mouse to scroll it.

### Changed

- Backups made before updates and resets are compressed, so they take about a third of the space.
- Theater is lighter to draw: the glow around the cover is blurred once instead of on every frame, and the spectrum rests while paused.
- The like effect draws a thinner border on the player bar's cover.

### Fixed

- Picking a custom theme colour is no longer sluggish: the app takes the new colour once you close the colour picker.
- Liking the playing track from the player bar now also plays the like effect on its row and open album cover.
- Unliking from the player bar no longer sometimes plays the like effect, and liking there no longer plays it twice.
- On a new profile, Theater's backdrop starts slightly blurred, as intended, instead of sharp.

## [0.5.1] - 2026-12-15

### Added

- Smart playlists can pick tracks you have not liked, and any number of stars, unrated included.

### Changed

- Playing another track of the playing album keeps your shuffle or playlist, which continues after it.
- Smart playlists only offer star filters while Star ratings is on in Settings > Extras.
- The last opened playlist no longer has a border on the Playlists tab.
- Stacked playlist covers fill the same square as every other cover style, and line up with the name and track count.

### Fixed

- Change cover now saves what you pick for a playlist. Use this cover closed the window without changing anything.
- In a long library, the Now playing button and Jump to the playing track no longer miss albums just past the loaded rows.
- Popular tracks also show on albums of several CDs when Deezer only has some of the discs, or names the edition differently.
- Popular tracks find many more soundtracks and compilations, also when Deezer has another artist or translated titles.

## [0.5.0] - 2026-12-15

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

[Unreleased]: https://github.com/pasteq7/selecta/compare/v0.5.5...HEAD
[0.5.5]: https://github.com/pasteq7/selecta/compare/v0.5.4...v0.5.5
[0.5.4]: https://github.com/pasteq7/selecta/compare/v0.5.3...v0.5.4
[0.5.3]: https://github.com/pasteq7/selecta/compare/v0.5.2...v0.5.3
[0.5.2]: https://github.com/pasteq7/selecta/compare/v0.5.1...v0.5.2
[0.5.1]: https://github.com/pasteq7/selecta/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/pasteq7/selecta/compare/v0.4.1...v0.5.0
