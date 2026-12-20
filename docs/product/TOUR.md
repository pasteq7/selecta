# Feature tour

What Selecta can do and where to find it. To install it, see the [README](../../README.md#install). For every rule and edge case, see the detailed notes in [FEATURES](FEATURES.md).

[Rediscover your library](#rediscover-your-library) · [Playlists](#playlists) · [Discover](#discover) · [Your phone](#your-phone) · [Make it yours](#make-it-yours) · [Queue and playback](#queue-and-playback) · [Sound](#sound) · [Theater and lyrics](#theater-and-lyrics) · [Stats](#stats) · [Looking after your files](#looking-after-your-files) · [What goes online](#what-goes-online)

## Rediscover your library

### See what's popular on each album

Turn on **Settings › Extras › Show popular tracks**. Open an album and its best-known tracks stand out, so you know where to start. Choose how they look under **Display**:

| Flame on top tracks | Bar on every track |
| --- | --- |
| ![The Dark Side of the Moon with a flame on three popular tracks](../images/popularity-flames-v2.jpg) | ![The same album with a popularity bar on every track](../images/popularity-bars-v2.jpg) |

Above, two of the three flames have no heart: popular tracks that haven't been liked yet.

### Turn them into a playlist

1. Turn on **Score the whole library**, just below. It works in the background, one album every two seconds or so.
2. Go to **Playlists › Smart playlist**.
3. Open **Ideas** and pick **Hits I missed**, or choose **Popularity › Top tracks** and **Favourites › Not liked** yourself.
4. **Play** it once, or **Save playlist** to keep one that updates itself.

![A saved smart playlist of popular tracks that are not liked yet: 1,429 tracks](../images/not-liked-popular.jpg)

### More ways back to forgotten music

- **Stats › Library › Gone quiet**: tracks you liked or played often, but not for 90 days
- **Stats › Library › Played often, not liked**: tracks that probably deserve a heart
- **Stats › Listening › Back again**: music you returned to after a long break
- **Liked only**, the hearts button beside Shuffle: skips tracks you haven't liked and leaves the queue as it is

## Playlists

![The Playlists page with stacked album covers](../images/playlists.jpg)

**Smart playlists** combine as many filters as you like: mood, genre, artist, years, words, playlist, favourites, plays, date added, popularity, quality and length. You see the matching tracks as you choose.

Ready-made ideas: Recently added, Forgotten favourites, On repeat, Never played, Hits I missed, Deep cuts I love and Easy evening.

- **Moods** such as Calm, Focus or Upbeat pick tracks by how they sound. The analysis runs on your PC.
- **Make a mix like this…** builds a playlist around a song you like. Right-click any track.
- **Covers** come in five styles: a stack, a colour sleeve, a grid, a colour strip or a single cover. You can also use your own image.
- **Turn into a playlist** keeps a smart playlist's tracks as they are now, so you can edit them. Right-click it.
- **Import and export** one playlist or all of them as M3U and M3U8 files. The ⋯ menu has both, and files can be dropped on the window.

## Discover

![Discover with suggestions based on Neo-Soul and one album open beside the grid](../images/discover.jpg)

| Tab | What it does | Uses AI |
| --- | --- | --- |
| **Search** | Finds artists and albums in an online catalog | No |
| **Following** | Shows new releases from artists you follow | No |
| **Describe** | Suggests music from a description you write | Yes |
| **From my library** | Suggests music close to a genre, playlist or folder you own | Yes |

- **Familiar, Further, Wild** set how far suggestions stray. Wild looks for artists you don't own, mostly in other genres.
- **Liked only** bases suggestions on the tracks you've hearted.
- **Previews** play clips from Deezer, Apple Music, Bandcamp or YouTube, when there is one.
- **Wishlist** keeps finds for later, and each release opens in the store you choose.

AI needs a provider, set in **Settings › AI providers**: Gemini, OpenAI, Anthropic, OpenRouter, Mistral, Groq, DeepSeek or xAI with your own key, or Ollama and LM Studio on your own PC.

## Your phone

Keep the music you choose on an Android phone, over its USB cable. Nothing to install on the phone.

![The Phone page: a connected phone with 2,206 songs chosen, 75 of them to add, and the liked tracks and playlists to tick beside it](../images/phone.jpg)

1. Plug the phone in, unlock it and choose **File transfer** in its USB notification. A **Phone** tab appears.
2. Tick **Liked tracks** and playlists. **Genre, artist or album** adds anything else, up to the entire library.
3. Click **Sync**.

Next time, Selecta works out what changed. **See changes** lists the songs to add, update and remove before you sync.

- **Format**: lossless music becomes Opus at 128 kbps unless you pick Ogg Vorbis, MP3, AAC or the original files. MP3s and other compressed files are copied as they are.
- **Storage and folder**: internal storage or SD card, in `Music/Selecta` or a folder you choose. Other files there are never touched.
- **Playlists** go along as M3U8 files, for music apps that read them.
- **Stop or unplug** whenever you like. The next sync continues where it left off.

Some phones take a few minutes over the first removal after being plugged in. Every detail is in the [phone notes](features/phone.md).

## Make it yours

**View options**, in the title bar, changes the library as you watch:

| | |
| --- | --- |
| ![Sidebar on the left](../images/layout-sidebar.jpg) | ![Genres in a top bar](../images/layout-top-bar.jpg) |
| ![Covers only](../images/layout-covers-only.jpg) | ![Light theme with round covers](../images/layout-light-round.jpg) |

- **View**: albums, artists, tracks or folders
- **Sidebar**: left, right, top bar, bottom bar or hidden (`Ctrl+B`)
- **Titles**: on the covers, below them, or artwork only
- **Covers**: size, spacing, and corners from square to round

### Themes

**Settings › Appearance › Browse themes** has 11 themes, dark and light. **Album colours** follows the playing track's cover, and **Custom** uses three colours of your own.

![The theme browser](../images/themes.jpg)

In **Appearance** you can also change the font and text size, show a waveform in the seek bar, and choose whether an open album takes the colours of its cover.

## Queue and playback

![The queue open beside the library, playing Hits I missed](../images/queue.jpg)

- **Queue**: reorder, remove, save it as a playlist, or pin it open beside the library.
- **Gapless playback** joins tracks with the same sample rate.
- **Where you left off**: the queue and position come back after a restart.
- **Mini player** stays on top of other windows. Its button is in the title bar.
- **Global hotkeys** work while Selecta is minimized. Turn them on in **Settings › Playback**.
- **Windows media controls** and keyboard media keys work too.

## Sound

- **Equalizer**: ten bands, or up to 16 parametric filters. **Paste AutoEQ…** imports a headphone profile.
- **Crossfeed** softens hard left and right stereo on headphones, in three strengths.
- **ReplayGain** evens out loudness. Selecta measures files that have no tags for it.
- **Exclusive mode** and **Direct output** keep other sounds and processing out of the way.
- **Signal path** shows what happens to the sound between the file and your device.
- **CUE sheets** split one long file into its tracks. **DSD** files play as high-rate PCM.

## Theater and lyrics

Click the arrows at the right of the player bar, or the open cover of the album that's playing.

![Theater with green smoke behind JGRREY's If Not Now?](../images/theater.webp)

Choose a background that reacts to the music: smoke, water, aurora, soft glow or starfield.

Press `L` for lyrics. Synced lines follow the song, and clicking one jumps to it.

![Theater with synced lyrics beside the cover](../images/theater-lyrics.jpg)

Lyrics come from `.lrc` files and tags. To look up missing ones, turn on **Settings › Extras › Find lyrics online**.

## Stats

![Listening stats for the last 30 days, with a heatmap and top lists](../images/stats-30-days.jpg)

- **Listening**: time, streaks, top artists, albums and tracks, and when you listen
- **Library**: how it grows, its file types, and how much of it you've played
- **Recaps**: cards you can save as images and share
- **Scrobbling** to ListenBrainz, in **Settings › Extras**

## Looking after your files

- **Quality checks** hint at lossless files that may come from a lossy source, or hi-res files that may be upsampled. They are hints, not proof.
- **Rip logs** from EAC and XLD show whether an album is AccurateRip verified.
- **Dynamic range** appears on each album once it has been measured.
- **Find duplicates…** in **Settings › Library** lists copies. It never moves or deletes anything.
- **Tag edits** are backed up and checked, and the original is restored if something fails. You can also keep edits in Selecta only.
- **Imports** check every copied file and never overwrite what's there.
- **Classical credits**: browse by composer or conductor, and search by work or performer.

## What goes online

Your library and playback work offline. These features go online:

| Feature | Contacts | What is sent |
| --- | --- | --- |
| Updates | GitHub | A check for a new version |
| Popular tracks | Deezer | Artist and title of the albums you open, or of every album if you score the whole library |
| Online lyrics | LRCLIB | Artist, title, album and length of the song |
| AI suggestions | Your AI provider | Artists, albums and tracks from what you picked, its name, other albums you own by those artists, your wishlist and rejected finds, or your description |
| Search, following, previews and covers | Music catalogs and stores | The artists, albums or tracks you look up |
| Scrobbling | ListenBrainz | Artist, title, album, length and time of each play |

Popular tracks, online lyrics and scrobbling are off until you turn them on. Audio, file names and folder paths are never sent.
