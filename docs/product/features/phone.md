# Phone

Keeps chosen music on an Android phone (or another MTP device) connected by USB. Selecta copies to the phone; nothing is read back into the library.

## The Phone tab

- The tab shows while a phone is connected or its page is open. Once a phone was connected with File transfer on, the title bar's right-click menu can also keep the tab while unplugged, or hide it. People without a phone never see any of this. Its badge counts the changes waiting, or says how far a sync is.
- Plugging in is noticed from a Windows notification, without polling. Only a phone that shows no storage (locked, or just charging) is looked at again every 3 seconds, because unlocking it sends no notification.
- Every storage (internal, SD card) has its own music, format, folder and record of what was copied. The page shows the one used last, unless only another one is connected.
- Music and format can be chosen without the phone. The page then says how much music that is; what changes on the phone is worked out when it is back.

## What is kept on the phone

- Sources are liked tracks, playlists (smart ones and mood mixes too, refreshed as when opened), genres and artists. A track in several sources is copied once and stays while any source has it.
- Lossless music is converted with the bundled mpv: Opus (default, 128 kbps), Ogg Vorbis, MP3 or AAC. Compressed files are copied as they are unless Convert compressed files too is on. Original files copies everything unchanged.
- Files go to `Artist/Album/01 - Title` in the chosen folder, with tags and cover from the library, including edits only Selecta has. The folder is made with the first copy, so looking writes nothing.

## The folder on the phone

- `Music/Selecta` unless another one is chosen with Change folder, by picking from the folders on the phone or typing a path. Without the phone only typing works. Android's own `Android` folder is refused.
- The folder may hold other music: those files are never changed or removed.
- After a change, the summary shows how many songs move. The next sync copies them to the new folder, then removes the old copies. Stopping halfway loses nothing.
- Artist and album folders left empty are removed, and so is `Music/Selecta`. A folder someone chose stays, even empty.

## Playlists on the phone

- Each ticked playlist, and Liked tracks, also gets a playlist file in a `Playlists` folder beside the artists' folders. Music apps that read M3U8 files show it as a playlist. The songs themselves are copied once, however many playlists they are in.
- A file lists its songs in playlist order, with paths relative to itself. Songs that are not on the phone are left out until they are.
- Changing, renaming or unticking a playlist updates or removes only its file. A playlist changed on the phone gets Selecta's version back with the next sync.
- Genres and artists get no file: music apps find those in the tags.
- The music app must be allowed to look in the chosen folder.

## Syncing

- The summary lists what will be added, updated and removed before anything happens. When the music does not fit, the sync does not start and the page says how much is missing.
- New music is copied first and deletions come last, unless the space is needed. Songs that cannot be converted are listed and the rest goes on.
- Stop, unplugging or closing Selecta loses only the file being copied; the next sync continues from there. The PC does not go to sleep during a sync.
- A song deleted on the phone comes back with the next sync while a source has it.
- Only files Selecta copied are ever replaced or removed. A name already used by another file gets a number.
- While a music folder is unavailable on the PC, what the phone has of it stays.
- Some phones take minutes to answer the first deletion after being plugged in. Every call has a time limit, and after an error the phone's real contents decide what is left to do.
