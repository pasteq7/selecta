# Changelog

Notable changes per release, newest first. Release downloads and notes are on [GitHub Releases](https://github.com/pasteq7/selecta/releases).

Keep entries short: one line per user-visible change, grouped under the release that ships it.
Test commands, verification notes and the reasoning behind a change belong in the commit message or pull request, not here (`npm run docs:check` enforces the size limits).
Older releases are archived by minor version: [0.1.x](docs/changelog/0.1.md).

## [Unreleased]

## [0.2.4] - 2026-12-09

- Rescanning a library where nothing changed is about two to three times faster, on a USB hard disk as well as an internal one.
- Selecta uses far less CPU in the background: music folders on local disks are no longer rechecked every 2 seconds, and neither the faded-out splash screen nor off-screen album covers keep redrawing the window.
- Stats shows how your library has grown since Selecta first scanned it: total tracks, albums, length and size over a quiet chart (by day, week or month). Hover or use the arrow keys to read each point.
- Stats has rediscovery cards: Back again shows tracks you returned to after three months or more, and Gone quiet shows favourites you haven't played in three months. Play any of them or save either list as a playlist.
- Stats is redesigned to be shorter and easier to read: Listening and Library tabs, a row of headline numbers, top artists, albums and tracks side by side, and history options in a ⋯ menu.
- Imports work with Music/Genre/… and Music/Artist/… layouts: Import review has a Genre field, filled only for genre folders, so artist folders no longer become genres. Blank keeps the files' own genres.
- Selecta uses much less CPU and memory while minimized or behind the mini player, and less CPU while playing: the seek bar now updates only when it would visibly move.

## [0.2.3] - 2026-12-07

- Import starts at once after a program run instead of pausing a few seconds, and large libraries (over 10,000 folders) no longer refuse every import.
- The open album's reflection under its cover is sharp instead of slightly blurred.
- Open any library artist's full discography from its right-click menu (Open discography). Artist pages in Discover › Search have a Follow button.
- Discover has a Following lane: new albums and EPs from artists you follow, checked twice a day, with a count on the Discover tab when something new arrives.
- Following can save new releases to your Wishlist, shows the date of releases not out yet, suggests artists from your library to follow, and has a Singles too switch on each followed artist's page.
- One artist menu everywhere (Show, Play, Mix, Follow, Open discography): right-click an artist, use Artist ▸ in album and track menus, or click the artist's name in an open album, the player or Theater.
- Track menus have Show album. Rows in Recent, the queue and Stats now have the same right-click menus as the Library.
- Stats genres and Recap cards (top artist, tracks, albums, genres) have right-click menus too, with Show genre; choosing Show artist or Show album from a Recap closes it on the way.
- The sidebar heading's × now also clears a filter set from elsewhere, such as Show artist while the sidebar lists genres.
- Recent has a Liked view: your liked tracks, most recently liked first, with a ♥ to unlike. Tracks liked before this update are listed under Earlier.
- When the Library follows playback to a far-off album, the old view cross-fades straight into the new one instead of passing through an empty list.
- Edit album metadata shows the genres already in your library under the Genre field: click one to use it, or type to narrow the list.
- Discover previews start sooner: a clip heard before plays at once, a click while one loads switches to the new one, and background lookups no longer delay it. The clip cache keeps three days, up to 150 MB.
- Discover from your library no longer suggests albums you own, or their tracks, as new finds.
- Discover sends the AI far less: album names for a genre, folder or artist; just the tracks for Liked only and playlists. The panel below Find says what is sent.
- The note that Apple Music is slow no longer blinks on and off while previews are found, so the results below stay still.

## [0.2.2] - 2026-12-05

- A program run's header shows the album and artist, with the link's site to open it in the browser.
- Appearance has an Open album colour setting: keep an opened album's band in the theme's colours instead of tinting it from the cover.
- A release sent from Discover to a program, or a Deezer or Apple Music album link in Run a URL, shows how many tracks to expect ("3 of 12 ready") and how many are missing when the run ends.
- MP3s whose audio starts with stray bytes are no longer shown as Unknown genre and Unknown artist; the next scan re-reads the library once to recover them.
- Playing a track from Recent, Stats or a recap, or an album, artist or playlist, no longer greys out the whole app for a moment while playback starts.

## [0.2.1] - 2026-12-05

- Activity › Runs can Retry a finished run until you import it, so the program fetches missing tracks and the whole album imports at once.
- Discover's Familiar / Further / Wild give clearly different picks; Albums or Tracks is on the Find button.
- Finding previews shows which find is being looked up and where, so a slow store is visible.
- Seek bars glide smoothly instead of jumping twice a second, and the playhead dot no longer pulses. Settings › Appearance › Seek bar motion switches back to Step.
- Activity › Runs' Overview no longer misses new files in working folders on network shares or USB drives.

## [0.2.0] - 2026-12-04

- After a verified import, Selecta can delete a program's output from its working folder (only unchanged files the run created). Import review options are remembered.
- Discover's release panel lets you switch the preview source (Deezer, Apple Music, Bandcamp, YouTube) and pick a store link beyond Amazon Music, showing which ones have a clip or an exact release page.
- Discover's release panel is redesigned: Play, Save and Open sit in a fixed header, tracks scroll beside the grid, and Send to program folds away. Fixes misplaced clicks and stuck scrolling; Esc closes it.
- yt-dlp auto-install detects the installed package without restarting Selecta, and failures show the installer's error and an exact manual command.
- Settings only shows yt-dlp's Update button when a newer version is available.
- Activity › Runs has a calm Overview beside the Terminal that ticks off each new music file in the run's working folder as it finishes. Programs are set up in Settings › External programs now.
- An open album shows each track's artist dimmed beside its title on compilations, and on any track whose artist differs from the album's ("feat. X" for guests).
- Albums copied into a music folder outside Selecta now appear in the library within seconds, without a rescan.
- While a Discover preview plays, the player bar is tinted and shows a "Discovery preview" tag; its × returns you to your music.
- A Discover card's ⋯ menu stays inside the window, opening upward when there's no room below.

[Unreleased]: https://github.com/pasteq7/selecta/compare/v0.2.4...HEAD
[0.2.4]: https://github.com/pasteq7/selecta/compare/v0.2.3...v0.2.4
[0.2.3]: https://github.com/pasteq7/selecta/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/pasteq7/selecta/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/pasteq7/selecta/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/pasteq7/selecta/compare/v0.1.9...v0.2.0
