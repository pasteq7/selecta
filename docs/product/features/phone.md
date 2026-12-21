# Phone

Keeps chosen music on an Android phone (or another MTP device) connected by USB. Selecta copies to the phone; nothing is read back into the library.

## The Phone tab

- The tab shows while a phone is connected or its page is open. Once a phone was connected with File transfer on, the title bar's right-click menu can also keep the tab while unplugged, or hide it. People without a phone never see any of this. Its badge counts the changes waiting, or says how far a sync is.
- Plugging in is noticed from a Windows notification, without polling. Only a phone that shows no storage (locked, or just charging) is looked at again every 3 seconds, because unlocking it sends no notification.
- Every storage (internal, SD card) has its own music, format, folder and record of what was copied. The page shows the one used last, unless only another one is connected.
- Music and format can be chosen without the phone. The page then says how much music that is; what changes on the phone is worked out when it is back.

## The page

- The phone is drawn in the middle, with a cable to the player. Its ring shows how full the storage will be after the sync: other files, Selecta's music, and what is added. Below it are the sizes of the other files and Selecta's music, and the space left free. During a sync it shows how far it is, and the cable moves. Without a phone its outline is dashed and the cable is out.
- The button at the bottom of the phone syncs, stops a sync, or is a check mark when everything is up to date. It is hidden when the music does not fit, and offers to try again when the phone could not be read.
- On the left are the storage (with when it was last synced, and Refresh), the format (with the average size of a song) and the folder. Each opens when clicked.
- On the right is the music: liked tracks and playlists to tick, the ones already ticked first. Genre, artist or album opens a search over all three, or lists one of them, liked and most played first. Entire library is there too, above them. What is ticked there joins the list. Unticked again, it stays there until the page is opened anew.
- See changes lists the songs a sync adds, moves, updates and removes. After a sync, See which songs lists the ones that could not be copied, and why.

## What is kept on the phone

- Sources are the entire library, liked tracks, playlists (smart ones and mood mixes too, refreshed as when opened), genres, artists and albums. A track in several sources is copied once and stays while any source has it.
- An album is remembered as one release. When its folder, year or edition changes, the albums with the same title and artist take its place, so it does not leave the phone.
- Lossless music is converted with the bundled mpv: Opus (default, 128 kbps), Ogg Vorbis, MP3 or AAC. Compressed files are copied as they are unless Convert compressed files too is on. Original files copies everything unchanged.
- Files go to `Artist/Album/01 - Title` in the chosen folder, with tags and cover from the library, including edits only Selecta has. The folder is made with the first copy, so looking writes nothing.

## The folder on the phone

- `Music/Selecta` unless another one is chosen on the page, by picking from the folders on the phone or typing a path. Without the phone only typing works. Android's own `Android` folder is refused.
- The folder may hold other music: those files are never changed or removed.
- After a change, See changes shows how many songs move. The next sync copies them to the new folder, then removes the old copies. Stopping halfway loses nothing.
- Artist and album folders left empty are removed, and so is `Music/Selecta`. A folder someone chose stays, even empty.

## Playlists on the phone

- Each ticked playlist, and Liked tracks, also gets a playlist file in a `Playlists` folder beside the artists' folders. Music apps that read M3U8 files show it as a playlist. The songs themselves are copied once, however many playlists they are in.
- A file lists its songs in playlist order, with paths relative to itself. Songs that are not on the phone are left out until they are.
- Changing, renaming or unticking a playlist updates or removes only its file. A playlist changed on the phone gets Selecta's version back with the next sync.
- The entire library, genres, artists and albums get no file: music apps find those in the tags.
- The music app must be allowed to look in the chosen folder.

## Syncing

- The page says what will be added, updated and removed before anything happens. When the music does not fit, the sync does not start and the page says how much is missing.
- Reading a phone takes about 10 ms per file after plugging it in. Until that is done, the page goes by what Selecta copied before, and Sync works already: it finishes the reading first. What a sync leaves on the phone is known, so nothing is read again after it.
- New music is copied first and deletions come last, unless the space is needed. Songs that cannot be converted are listed and the rest goes on.
- Stop, unplugging or closing Selecta loses only the file being copied; the next sync continues from there. The PC does not go to sleep during a sync.
- A song deleted on the phone comes back with the next sync while a source has it.
- Only files Selecta copied are ever replaced or removed. A name already used by another file gets a number.
- While a music folder is unavailable on the PC, what the phone has of it stays.
- Some phones take minutes to answer the first deletion after being plugged in. Replacing a playlist file needs one, so that comes after the songs and the new playlists. Every call has a time limit, and after an error the phone's real contents decide what is left to do.
- Stop does not wait for a deletion. The phone finishes it alone, and the next sync waits for that.
- A phone that is there but does not answer is asked again a few times, 3 seconds apart, before the page shows the error.
