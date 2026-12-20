import { type Filter, type Group, type View } from '../types';
import { lib, type MenuItem } from './store.svelte';
import { lyricsView } from '../lyrics.svelte';
import { dismissToast, showToast } from '../toast.svelte';
import {
  playGenre,
  selectAlbum,
  selectGenre,
  selectArtist,
  selectComposer,
  selectConductor,
  selectPerson,
  setSidebar,
  setView,
  setViewMode,
  toggleLyrics,
  sidePlay,
  useReference,
} from './navigation';
import { followItems, isArtistName } from '../follow.svelte';
import { exportPlaylist } from './playlistFiles';
import { makePlain, moveItems, playlistMenu, removeFromPlaylist } from './playlists';
import { likeTrack, type Draft } from './recipe';
import { expand, libRequest, request, reveal, scope } from './browse';
import {
  enqueue,
  enqueueFilter,
  like,
  play,
  rate,
  playFilter,
  playRecent,
  revealFolder,
  revealGroupFolder,
} from './playback';

/** The playlist maker with this already chosen, open at the moods. */
const openMix = (start: Partial<Draft>) => (lib.maker = { start, menu: 'mood' });

/**
 * The one artist menu: the same items in the same order wherever an artist is right-clicked or clicked
 * (Artists view, sidebar, an open album's artist, the player, and "Artist ▸" in album and track menus).
 * `group` (Artists view) scopes play and queue to that exact artist group.
 */
export function artistActions(name: string, group?: Group): MenuItem[] {
  const patch: Partial<Filter> = group ? { group: { kind: 'artist', key: group.key } } : { artist: name };
  const items: MenuItem[] = [
    { label: 'Show artist', run: () => void selectArtist(name) },
    { label: 'Play artist', run: () => void playFilter(patch, name) },
    { label: 'Add to queue', run: () => void enqueueFilter(patch) },
    { label: 'Add to playlist', submenu: playlistMenu({ request: libRequest(patch) }) },
    { label: 'Make a mix…', run: () => openMix({ artists: [name] }) },
  ];
  if (group)
    items.push({
      label: 'Use as Discovery Reference',
      run: () => useReference({ kind: 'artist', key: group.key, label: name }),
    });
  const [follow, ...rest] = followItems(name);
  if (follow) items.push({ ...follow, separated: true }, ...rest);
  return items;
}

/** "Artist: X ▸" in album and track menus, opening the artist menu; none for "Various Artists" and the like. */
function artistEntry(name: string | null | undefined): MenuItem[] {
  const clean = name?.trim() ?? '';
  return isArtistName(clean) ? [{ label: `Artist: ${clean}`, submenu: artistActions(clean) }] : [];
}

export const starLabel = (n: number) => '★'.repeat(n) + '☆'.repeat(5 - n);

/** "Rate ▸" with five ratings and Clear; the entry itself shows the current rating when the row knows it. */
function rateEntry(id: number, rating: number | undefined): MenuItem {
  return {
    label: rating ? `Rating: ${starLabel(rating)}` : 'Rate track',
    submenu: [
      ...[5, 4, 3, 2, 1].map((n) => ({
        label: `${starLabel(n)}${n === rating ? '  ✓' : ''}`,
        run: () => void rate(id, n),
      })),
      ...(rating === 0 ? [] : [{ label: 'Clear rating', separated: true, run: () => void rate(id, 0) }]),
    ],
  };
}

let rateToast = 0;

/**
 * With Star ratings on, 0–5 with no modifier rate the focused track row, or else the playing track; 0 clears.
 * Text fields, sliders and open dialogs keep their digits.
 */
function rateKey(e: KeyboardEvent) {
  if (!lib.starRatings) return false;
  if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey || e.repeat || !/^[0-5]$/.test(e.key)) return false;
  const focus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  if (focus?.closest('input,textarea,select,[contenteditable="true"],[role="slider"]')) return false;
  if (lib.context || document.querySelector('dialog[open]')) return false;
  const row = focus?.closest<HTMLElement>('[data-track-id]');
  const id = row ? Number(row.dataset.trackId) : lib.currentId;
  if (!id || id <= 0) return false;
  e.preventDefault();
  const n = Number(e.key);
  const title =
    lib.page?.tracks.find((t) => t.id === id)?.title ??
    lib.inline?.tracks.find((t) => t.id === id)?.title ??
    row?.dataset.title;
  void rate(id, n).then((ok) => {
    if (!ok) return;
    dismissToast(rateToast);
    rateToast = showToast(`${n ? `Rated ${starLabel(n)}` : 'Rating cleared'}${title ? ` · ${title}` : ''}`);
  });
  return true;
}

export function shortcut(e: KeyboardEvent) {
  if (rateKey(e)) return;
  const viewKey = /^Digit([12])$/.exec(e.code)?.[1] ?? (['1', '2'].includes(e.key) ? e.key : '');
  if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && viewKey && !document.querySelector('dialog[open]')) {
    e.preventDefault();
    setViewMode((['full', 'theater'] as const)[Number(viewKey) - 1]);
    return;
  }
  // Alt+1–4 switch the library between Albums, Artists, Tracks and Folders.
  const collectionKey = /^Digit([1-4])$/.exec(e.code)?.[1];
  if (
    e.altKey &&
    !e.ctrlKey &&
    !e.metaKey &&
    !e.shiftKey &&
    collectionKey &&
    lib.screen === 'library' &&
    lib.playlistId === null &&
    !document.querySelector('dialog[open]')
  ) {
    e.preventDefault();
    setView((['albums', 'artists', 'tracks', 'folders'] as const)[Number(collectionKey) - 1]);
    return;
  }
  if (lib.context && e.key === 'Escape') {
    e.preventDefault();
    const origin = lib.context.origin;
    lib.context = null;
    origin.focus();
    return;
  }
  // Escape leaves the export or import view of the Playlists page, unless something above it is open.
  if (
    e.key === 'Escape' &&
    !e.defaultPrevented &&
    lib.playlistTask &&
    lib.screen === 'playlists' &&
    lib.viewMode === 'full' &&
    !lib.queueOpen &&
    !(e.target instanceof Element && e.target.closest('input,textarea,select')) &&
    !document.querySelector('dialog[open],.context-menu')
  ) {
    e.preventDefault();
    lib.playlistTask = null;
    return;
  }
  if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) {
    const origin = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    if (origin?.closest('[data-track-id],.album-cover,.group-open,[data-genre],[data-side]')) {
      e.preventDefault();
      const bounds = origin.getBoundingClientRect();
      origin.dispatchEvent(
        new MouseEvent('contextmenu', {
          bubbles: true,
          cancelable: true,
          clientX: bounds.left + 8,
          clientY: bounds.top + 8,
        })
      );
    }
    return;
  }
  // Ctrl+B shows or hides the Browse rail (library only; playlists have none).
  if (
    (e.ctrlKey || e.metaKey) &&
    !e.altKey &&
    !e.shiftKey &&
    e.key.toLowerCase() === 'b' &&
    lib.screen === 'library' &&
    lib.playlistId === null &&
    !document.querySelector('dialog[open]')
  ) {
    e.preventDefault();
    void setSidebar(!lib.sidebarVisible);
    return;
  }
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
    e.preventDefault();
    if (lib.librarySearch?.offsetParent === null) document.querySelector<HTMLElement>('.search-toggle')?.click();
    else lib.librarySearch?.focus();
  }
}

export function openContext(event: MouseEvent) {
  const origin =
    event.target instanceof Element
      ? event.target.closest<HTMLElement>('[data-track-id],.album-cover,.group-open,[data-genre],[data-side]')
      : null;
  if (!origin) {
    // Hide the browser's own menu (Back, Print, Inspect…) except in text fields.
    const editable =
      event.target instanceof Element && event.target.closest('input,textarea,select,[contenteditable="true"]');
    if (!editable) event.preventDefault();
    return;
  }
  const trigger =
    event.target instanceof HTMLElement && event.target.matches('button,[tabindex]')
      ? event.target
      : (origin.querySelector<HTMLElement>('button') ?? origin);
  event.preventDefault();
  const id = Number(origin.dataset.trackId);
  const recentGroup =
    origin.dataset.key && !origin.dataset.side && lib.recent && origin.closest('.recent')
      ? lib.recent.groups.find((g) => g.key === origin.dataset.key)
      : undefined;
  const group = recentGroup ?? lib.page?.groups.find((g) => g.key === origin.dataset.key);
  const track =
    lib.page?.tracks.find((t) => t.id === id) ??
    lib.inline?.tracks.find((t) => t.id === id) ??
    lib.recent?.inline?.tracks.find((t) => t.id === id);
  let title = '';
  let actions: MenuItem[] = [];
  if (origin.dataset.side) {
    title = origin.dataset.label ?? '';
    actions = sideActions(origin);
  } else if (origin.dataset.genre !== undefined) {
    const name = origin.dataset.genre;
    title = name || 'Unknown genre';
    actions = [
      // The sidebar's genres show with a click; elsewhere (Stats, Recap) the menu offers it.
      ...(origin.classList.contains('genre-name')
        ? []
        : [{ label: 'Show genre', run: () => void selectGenre(name, !name) }]),
      { label: 'Play genre', run: () => void playGenre(name) },
      { label: 'Add to playlist', submenu: playlistMenu({ request: libRequest({ genre: name }) }) },
      { label: 'Use as Discovery Reference', run: () => useReference({ kind: 'genre', name, label: title }) },
      ...(name ? [{ label: 'Make a mix…', run: () => openMix({ genres: [name] }) }] : []),
    ];
  } else if (recentGroup) {
    const g = recentGroup;
    const patch: Partial<Filter> = { group: { kind: 'album', key: g.key } };
    title = g.label;
    actions = [
      { label: 'View tracks', run: () => lib.recent?.expand(g) },
      { label: 'Play album', run: () => void playFilter(patch, g.label) },
      { label: 'Add to queue', run: () => void enqueueFilter(patch) },
      { label: 'Add to playlist', submenu: playlistMenu({ request: libRequest(patch) }) },
      ...artistEntry(g.artist),
      { label: 'Use as Discovery Reference', run: () => useReference({ kind: 'album', key: g.key, label: g.label }) },
      { label: 'Edit album metadata…', run: () => (lib.editingAlbum = g) },
      { label: 'Match album online…', run: () => (lib.matchingAlbum = g) },
      {
        label: g.artKey ? 'Choose album artwork…' : 'Find missing artwork…',
        run: () => (lib.artworkAlbum = g),
      },
      { label: 'Open containing folder', run: () => void revealGroupFolder(g, true) },
    ];
  } else if (group && lib.view === 'artists') {
    title = group.label;
    actions = [
      { label: 'View tracks', run: () => void expand(group) },
      ...artistActions(group.label, group),
      { label: 'Open containing folder', separated: true, run: () => void revealGroupFolder(group) },
    ];
  } else if (group) {
    title = group.label;
    actions = [
      { label: 'View tracks', run: () => void expand(group) },
      { label: lib.view === 'albums' ? 'Play album' : 'Play folder', run: () => void play(false, null, scope(group)) },
      { label: 'Add to queue', run: () => void enqueue(null, scope(group)) },
      { label: 'Add to playlist', submenu: playlistMenu({ request: request(scope(group), 0, null) }) },
    ];
    if (lib.view === 'albums')
      actions.push(...artistEntry(group.artist), {
        label: 'Use as Discovery Reference',
        run: () => useReference({ kind: 'album', key: group.key, label: group.label }),
      });
    if (lib.view === 'albums')
      actions.push(
        { label: 'Edit album metadata…', run: () => (lib.editingAlbum = group) },
        { label: 'Match album online…', run: () => (lib.matchingAlbum = group) },
        {
          label: group.artKey ? 'Choose album artwork…' : 'Find missing artwork…',
          run: () => (lib.artworkAlbum = group),
        }
      );
    actions.push({ label: 'Open containing folder', run: () => void revealGroupFolder(group) });
  } else if (id > 0) {
    title = track?.title ?? origin.dataset.title ?? 'Current track';
    const artist = track?.artist ?? origin.dataset.artist;
    const albumKey = track?.albumKey ?? origin.dataset.albumKey;
    const albumName = track?.album ?? origin.dataset.album ?? '';
    // Rows outside the library (Recent, Stats, Queue) say what they know in data-* attributes.
    const liked = track?.favorite ?? (origin.dataset.liked === undefined ? undefined : origin.dataset.liked === 'true');
    const queued = origin.dataset.origin === 'queue';
    // A library row plays within the library's current selection, a Recent row within its list; any other row plays
    // its album from it.
    const recent =
      origin.dataset.recent === 'played' || origin.dataset.recent === 'liked' ? origin.dataset.recent : null;
    const playAlbum = () =>
      albumKey && void playFilter({ group: { kind: 'album', key: albumKey } }, albumName || title, { startId: id });
    const playTrack = () =>
      recent ? void playRecent(recent, id) : track || !albumKey ? void play(false, id) : playAlbum();
    const inCollection = lib.screen === 'library' && !!lib.page?.tracks.some((t) => t.id === id);
    actions = [
      // A queue row plays with a click; playing it from the library here would replace the queue.
      ...(queued ? [] : [{ label: 'Play track', run: playTrack }]),
      ...(recent && albumKey ? [{ label: 'Play album from here', run: playAlbum }] : []),
      { label: 'Add to queue', run: () => void enqueue(id) },
      { label: 'Add to playlist', submenu: playlistMenu({ ids: [id] }) },
      // Like / Unlike only when the row knows whether the track is liked.
      ...(liked === undefined
        ? []
        : [{ label: liked ? 'Unlike track' : 'Like track', run: () => void like(id, !liked) }]),
      ...(lib.starRatings
        ? [
            rateEntry(
              id,
              track?.rating ?? (origin.dataset.rating === undefined ? undefined : Number(origin.dataset.rating))
            ),
          ]
        : []),
      ...(albumKey
        ? [
            {
              label: albumName ? `Show album: ${albumName}` : 'Show album',
              separated: true,
              run: () => void selectAlbum(albumKey, albumName),
            },
          ]
        : []),
      ...artistEntry(artist),
      { label: 'Use as Discovery Reference', run: () => useReference({ kind: 'track', id, label: title }) },
      { label: 'Make a mix like this…', run: () => (lib.maker = { start: { mood: likeTrack(id) } }) },
      {
        label: 'Show lyrics',
        run: () => {
          // The playing track's lyrics follow along in Theater; any other track opens its details.
          if (id === lib.currentId && !(lib.viewMode === 'theater' && lyricsView.open)) toggleLyrics();
          else if (id !== lib.currentId) ((lib.editingLyrics = true), (lib.editing = id));
        },
      },
      { label: 'View / edit metadata', run: () => ((lib.editingLyrics = false), (lib.editing = id)) },
      ...(track?.composer
        ? [{ label: `Show composer: ${track.composer}`, run: () => void selectComposer(track.composer) }]
        : []),
      ...(track?.conductor
        ? [{ label: `Show conductor: ${track.conductor}`, run: () => void selectConductor(track.conductor) }]
        : []),
      { label: 'Open containing folder', run: () => void revealFolder(id) },
      ...(lib.playlistId !== null && !lib.openPlaylistRecord?.smart && inCollection
        ? [
            ...moveItems(id),
            { label: 'Remove from playlist', danger: true, separated: true, run: () => void removeFromPlaylist(id) },
          ]
        : []),
    ];
  }
  if (actions.length) lib.context = { x: event.clientX, y: event.clientY, title, origin: trigger, actions };
}

export function sideActions(origin: HTMLElement): MenuItem[] {
  const side = origin.dataset.side;
  const label = origin.dataset.label ?? '';
  const key = origin.dataset.key ?? '';
  const id = Number(origin.dataset.id);
  if (side === 'playlist') {
    const target = lib.playlists.find((p) => p.id === id);
    return [
      { label: 'Play', run: () => void playFilter({ playlistId: id }, label) },
      { label: 'Shuffle', run: () => void playFilter({ playlistId: id }, label, { shuffle: true }) },
      { label: 'Add to queue', run: () => void enqueueFilter({ playlistId: id }) },
      { label: 'Make a mix…', run: () => openMix({ playlistIds: [id] }) },
      { label: 'Export…', run: () => void exportPlaylist(id, label) },
      ...(target?.smart || target?.mix
        ? [
            { label: 'Edit filters…', separated: true, run: () => (lib.maker = { playlist: target }) },
            { label: 'Turn into a playlist', run: () => void makePlain(target) },
          ]
        : []),
      { label: 'Rename…', separated: true, run: () => (lib.playlistDialog = { mode: 'rename', playlist: target }) },
      { label: 'Change cover…', run: () => (lib.coverPlaylist = target ?? null) },
      { label: 'Delete…', danger: true, run: () => (lib.playlistDialog = { mode: 'delete', playlist: target }) },
    ];
  }
  if (side === 'artist') return artistActions(label);
  if (side === 'composer' || side === 'conductor') {
    const patch: Partial<Filter> = { [side]: label };
    return [
      { label: `Play ${side}`, run: () => void playFilter(patch, label) },
      { label: 'Add to queue', run: () => void enqueueFilter(patch) },
      { label: 'Add to playlist', submenu: playlistMenu({ request: libRequest(patch) }) },
      { label: 'Make a mix…', run: () => openMix({ more: patch }) },
      { label: `Show ${side}`, separated: true, run: () => void selectPerson(side, label) },
    ];
  }
  if (side === 'album') {
    const patch: Partial<Filter> = { group: { kind: 'album', key } };
    return [
      { label: 'Play album', run: () => void playFilter(patch, label) },
      { label: 'Add to queue', run: () => void enqueueFilter(patch) },
      { label: 'Add to playlist', submenu: playlistMenu({ request: libRequest(patch) }) },
      { label: 'Show album', separated: true, run: () => void selectAlbum(key, label) },
      ...artistEntry(origin.dataset.artist),
      { label: 'Use as Discovery Reference', run: () => useReference({ kind: 'album', key, label }) },
    ];
  }
  return [
    { label: 'Play song', run: () => sidePlay('track', { key, label, detail: '', id, album: origin.dataset.album }) },
    { label: 'Add to queue', run: () => void enqueue(id) },
    { label: 'Add to playlist', submenu: playlistMenu({ ids: [id] }) },
    { label: 'Show in library', separated: true, run: () => void reveal(id, true, true) },
  ];
}
