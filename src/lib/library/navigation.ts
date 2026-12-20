import { tick } from 'svelte';
import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  emptyFilter,
  errorCode,
  message,
  type SideKind,
  type SideItem,
  type View,
  type Sort,
  type Request,
  type DiscoveryReference,
  type Session,
  type ViewMode,
} from '../types';
import { lib, type SidebarPosition } from './store.svelte';
import { expand, genrePage, load, reveal } from './browse';
import { playFilter } from './playback';
import { theaterMorph } from '../theaterMorph';
import { fadeThrough } from '../collectionScroll';
import { placedScroll } from '../collectionSpace';
import { lyricsView, setLyricsOpen } from '../lyrics.svelte';
import { savedLibrary, savedPlaylistPlaces, type LibraryPlace, type PlaylistPlace } from '../savedState';

const genrePositions = new Map<string, { offset: number; scroll: number; expanded: string | null }>();

// `from`: a cover to grow into Theater from, instead of the player bar's.
export function setViewMode(next: ViewMode, from?: HTMLElement | null) {
  const apply = () => (lib.viewMode = next);
  if ((next === 'theater') !== (lib.viewMode === 'theater')) theaterMorph(next === 'theater', apply, from);
  else apply();
}

/** Show artist / album / composer come from Theater too: leave it so the library they open is in view. */
function showLibraryView() {
  if (lib.viewMode === 'theater') setViewMode('full');
}

// Global "Toggle Theater" hotkey: Theater ↔ Full.
export function toggleTheater() {
  if (document.querySelector('dialog[open]')) return;
  setViewMode(lib.viewMode === 'theater' ? 'full' : 'theater');
}

// Global "Toggle Lyrics" hotkey and the track menu's "Show lyrics": lyrics live in Theater.
export function toggleLyrics() {
  if (document.querySelector('dialog[open]')) return;
  if (lib.viewMode !== 'theater') {
    setLyricsOpen(true);
    setViewMode('theater');
  } else setLyricsOpen(!lyricsView.open);
}

/** Applies a layout change around the collection and puts its scroll position back. */
async function keepingScroll(apply: () => void) {
  const scroller = document.querySelector<HTMLElement>('.results');
  const scroll = scroller?.scrollTop ?? 0;
  apply();
  await tick();
  await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
  if (scroller) scroller.scrollTop = scroll;
}

export async function setSidebar(visible: boolean) {
  const restore =
    !visible &&
    document.activeElement instanceof HTMLElement &&
    !!document.activeElement.closest('.genre-rail,.sidebar-resizer');
  await keepingScroll(() => {
    lib.sidebarVisible = visible;
    localStorage.setItem('selecta.sidebarVisible', String(visible));
  });
  if (restore) lib.sidebarButton?.focus();
}

export async function setSidebarPosition(position: SidebarPosition) {
  await keepingScroll(() => {
    lib.sidebarPosition = position;
    localStorage.setItem('selecta.sidebarPosition', position);
  });
}

export function openSettings() {
  lib.settingsOpen = true;
  lib.queueOpen = false;
}

export async function selectGenre(value: string, unknown = false) {
  resetFocus();
  lib.artist = '';
  lib.composer = '';
  lib.conductor = '';
  lib.navigating = false;
  lib.followRequest++;
  lib.inlineRequest++;
  lib.inlineLoading = false;
  const token = ++lib.genreNav;
  const scroller = document.querySelector('.results');
  genrePositions.set(`${lib.rootId}:${lib.unknownGenre}:${lib.genre}`, {
    offset: lib.offset,
    scroll: scroller?.scrollTop ?? 0,
    expanded: lib.expanded,
  });
  lib.genre = value;
  lib.unknownGenre = unknown;
  lib.screen = 'library';
  const saved = genrePositions.get(`${lib.rootId}:${lib.unknownGenre}:${lib.genre}`);
  lib.offset = saved?.offset ?? 0;
  await load(false, 'genre navigation');
  if (token !== lib.genreNav) return;
  lib.expanded = null;
  lib.inline = null;
  if (saved?.expanded) {
    const g = lib.page?.groups.find((g) => g.key === saved.expanded);
    if (g) await expand(g);
  }
  await tick();
  const next = document.querySelector('.results');
  if (next) next.scrollTop = saved?.scroll ?? 0;
}

export async function playGenre(value: string | null) {
  if (lib.busy) return;
  lib.busy = 'Preparing genre playback';
  lib.startingGenre = value;
  lib.error = '';
  try {
    clearTimeout(lib.debounce);
    lib.followRequest++;
    lib.genreNav++;
    resetFocus();
    lib.missingArtwork = false;
    lib.quality = '';
    lib.rootId = null;
    lib.genre = value ?? '';
    lib.unknownGenre = value !== null && !value;
    lib.search = '';
    lib.artist = '';
    lib.composer = '';
    lib.conductor = '';
    lib.yearFrom = '';
    lib.yearTo = '';
    lib.minRating = 0;
    // Start playback first, then move the view once, straight to the playing album,
    // instead of showing the genre's first page and then jumping away from it.
    const req: Request = {
      requestId: ++lib.requestId,
      filter: { ...emptyFilter(), genre: value },
      view: 'tracks',
      sort: 'album',
      descending: false,
      offset: 0,
      limit: 50,
      revision: null,
    };
    let result: Session;
    try {
      result = await invoke<Session>('play_library', { request: req, shuffle: false, startId: null });
    } catch (e) {
      await showGenreCollection();
      if (errorCode(e) !== 'NOT_FOUND') throw e;
      return;
    }
    lib.currentId = result.current?.id ?? null;
    lib.playerModes = { shuffled: result.shuffled, repeat: result.repeat };
    lib.playerToken++;
    lib.notice = `${value === null ? 'All genres' : value || 'Unknown genre'} · ${(result.likedOnly ? result.playableCount : result.selectionCount).toLocaleString()} tracks${result.likedOnly ? ' · liked only' : ''}${result.shuffled ? ' · shuffled' : ''}.`;
    if (lib.view === 'albums') {
      lib.sort = 'album';
      lib.descending = false;
    }
    if (result.current) await reveal(result.current.id, false, true, true);
    else await showGenreCollection();
  } catch (e) {
    lib.error = message(e);
    lib.playerToken++;
  } finally {
    lib.busy = '';
    lib.startingGenre = undefined;
  }
}

async function showGenreCollection() {
  lib.view = 'albums';
  lib.sort = 'album';
  lib.descending = false;
  lib.screen = 'library';
  await load(true, 'genre playback collection');
}

export async function windowAction(action: 'minimize' | 'toggleMaximize' | 'close') {
  try {
    await getCurrentWindow()[action]();
  } catch (e) {
    lib.error = message(e);
  }
}

/** Opens Discover's catalog search on an artist's discography. */
export function openDiscography(name: string) {
  lib.discoveryArtist = name;
  lib.screen = 'discovery';
  lib.discoveryTab = 'discover';
}

export function useReference(reference: DiscoveryReference) {
  lib.discoveryReference = reference;
  lib.screen = 'discovery';
  lib.discoveryTab = 'discover';
}

// The filter lists albums, so turning it on from another view switches to Albums.
export function setMissingArtwork(on: boolean) {
  resetFocus();
  lib.missingArtwork = on;
  if (on && lib.view !== 'albums') {
    setView('albums');
    return;
  }
  lib.screen = 'library';
  void load(true, 'missing artwork');
}

/** Where each playlist was left (view, sort and scroll), so reopening it lands in the same spot, also after a restart. */
export type { PlaylistPlace };
export const playlistPlaces = new Map<number, PlaylistPlace>(savedPlaylistPlaces);
const placesKept = 200;

/** Writes the Playlists tab state to storage; called after every change and while scrolling (debounced). */
export function savePlaylists() {
  clearTimeout(saveTimer);
  try {
    localStorage.setItem(
      'selecta.playlists',
      JSON.stringify({
        grid: lib.playlistGrid,
        last: lib.lastPlaylistId,
        gridScroll: lib.playlistsScroll,
        order: lib.playlistOrder,
        // `spans`: the scroll counts from the top of the whole collection (see PlaylistPlace.relative).
        places: [...playlistPlaces].map(([id, { relative, ...place }]) => [
          id,
          relative ? place : { ...place, spans: true },
        ]),
      })
    );
  } catch {}
}
let saveTimer: ReturnType<typeof setTimeout> | undefined;

/** Records where the open playlist is, whether it is on screen or kept behind another tab. */
export function rememberPlaylist() {
  if (lib.playlistId === null) return;
  const scroller = lib.screen === 'library' ? document.querySelector<HTMLElement>('.results') : null;
  // Most recently left last, so the oldest drop off first.
  playlistPlaces.delete(lib.playlistId);
  playlistPlaces.set(lib.playlistId, {
    view: lib.view,
    sort: lib.sort,
    descending: lib.descending,
    offset: lib.offset,
    scroll: scroller?.scrollTop ?? lib.libraryScroll,
  });
  for (const id of playlistPlaces.keys()) {
    if (playlistPlaces.size <= placesKept) break;
    playlistPlaces.delete(id);
  }
  savePlaylists();
}

/** Scrolling the open playlist or the grid: save the position once the scrolling pauses. */
export function playlistScrolled() {
  clearTimeout(saveTimer);
  // An open playlist kept behind another tab still has its position in lib.libraryScroll.
  saveTimer = setTimeout(() => (lib.playlistId !== null ? rememberPlaylist() : savePlaylists()), 400);
}

export function leavePlaylist() {
  rememberPlaylist();
  const before = lib.playlistId !== null ? lib.beforePlaylist : null;
  lib.playlistId = null;
  lib.beforePlaylist = null;
  if (before) {
    lib.view = before.view;
    lib.sort = before.sort;
    lib.descending = before.descending;
  }
  if (lib.sort === 'playlist') lib.sort = 'album';
}

/** Library tab: leaves an open playlist and returns to exactly where the user was browsing. */
export async function showLibrary() {
  if (lib.playlistId === null) {
    lib.screen = 'library';
    return;
  }
  const before = lib.beforePlaylist;
  clearTimeout(lib.debounce);
  lib.followRequest++;
  const token = ++lib.genreNav;
  lib.navigating = false;
  // On screen, the playlist fades out and the library fades in already in place: the grid, its open album and
  // its scroll position are rebuilt while the list is invisible.
  const shown = lib.screen === 'library' ? document.querySelector<HTMLElement>('.results') : null;
  await fadeThrough(shown, async () => {
    if (token !== lib.genreNav) return;
    resetFocus();
    lib.screen = 'library';
    if (!before) await load(true, 'categories');
    else await restoreLibrary(before, token, 'categories');
  });
}

/** At launch: the library comes back where it was left (filters, view, open album, scroll). */
export async function resumeLibrary() {
  const place = savedLibrary;
  if (!place) return load(true, 'initial view');
  await restoreLibrary(place, lib.genreNav, 'initial view');
}

/** The saved library place for an open playlist's Library tab, checked against the folders that still exist. */
export function savedLibraryPlace(): LibraryPlace | null {
  const place = savedLibrary;
  if (!place) return null;
  return lib.roots.some((r) => r.id === place.rootId) ? place : { ...place, rootId: null };
}

// The album opens at once (no slide) and the grid does not glide to it: the saved scroll position places it.
// `jumping` tells the grid the library is placing the view, as when jumping to the playing track.
async function restoreLibrary(place: LibraryPlace, token: number, action: string) {
  lib.jumping = true;
  try {
    await placeLibrary(place, token, action);
    // Past the grid's reveal effect, which reads `jumping` when the album's tracks arrive.
    await tick();
    await new Promise((resolve) => requestAnimationFrame(resolve));
  } finally {
    lib.jumping = false;
  }
}

async function placeLibrary(place: LibraryPlace, token: number, action: string) {
  lib.view = place.view;
  lib.sort = place.sort;
  lib.descending = place.descending;
  lib.search = place.search;
  lib.genre = place.genre;
  lib.unknownGenre = place.unknownGenre;
  lib.artist = place.artist;
  lib.composer = place.composer;
  lib.conductor = place.conductor;
  lib.yearFrom = place.yearFrom;
  lib.yearTo = place.yearTo;
  lib.minRating = place.minRating;
  lib.rootId = lib.roots.some((r) => r.id === place.rootId) ? place.rootId : null;
  lib.missingArtwork = place.missingArtwork;
  lib.quality = place.quality;
  lib.albumKey = place.albumKey;
  lib.albumLabel = place.albumLabel;
  lib.offset = place.offset;
  lib.expanded = null;
  lib.inline = null;
  lib.inlineRequest++;
  lib.libraryScroll = place.scroll;
  await load(false, action);
  if (token !== lib.genreNav) return;
  const rows = lib.view === 'tracks' ? lib.page?.tracks.length : lib.page?.groups.length;
  // The library shrank past where it was left: start over at the top.
  if (lib.offset > 0 && rows === 0) {
    lib.libraryScroll = 0;
    await load(true, action);
    return;
  }
  if (place.expanded && lib.view === 'albums') {
    const group = lib.page?.groups.find((g) => g.key === place.expanded);
    if (group) await expand(group);
    if (token !== lib.genreNav) return;
  }
  await tick();
  const scroll = placedScroll(place);
  const scroller = document.querySelector('.results');
  if (scroller) scroller.scrollTop = scroll;
  lib.libraryScroll = scroll;
}

/** Where the library is, or was before the open playlist replaced it; null when unknown. */
function libraryPlace(): LibraryPlace | null {
  if (lib.playlistId !== null) return lib.beforePlaylist;
  const scroller = lib.screen === 'library' ? document.querySelector<HTMLElement>('.results') : null;
  return {
    view: lib.view,
    sort: lib.sort,
    descending: lib.descending,
    search: '',
    genre: lib.genre,
    unknownGenre: lib.unknownGenre,
    artist: lib.artist,
    composer: lib.composer,
    conductor: lib.conductor,
    yearFrom: lib.yearFrom,
    yearTo: lib.yearTo,
    minRating: lib.minRating,
    rootId: lib.rootId,
    missingArtwork: lib.missingArtwork,
    quality: lib.quality,
    albumKey: lib.albumKey,
    albumLabel: lib.albumLabel,
    offset: lib.offset,
    scroll: scroller?.scrollTop ?? lib.libraryScroll,
    expanded: lib.expanded,
  };
}

/** Writes the library place to storage, for the next launch. Reads reactive state, so an effect can drive it. */
export function saveLibrary() {
  clearTimeout(libraryTimer);
  const place = libraryPlace();
  if (!place) return;
  try {
    const { relative, ...kept } = place;
    localStorage.setItem(
      'selecta.library',
      JSON.stringify({ ...kept, search: undefined, spans: relative ? undefined : true })
    );
  } catch {}
}
let libraryTimer: ReturnType<typeof setTimeout> | undefined;

/** Scrolling the library: save the position once the scrolling pauses. */
export function libraryScrolled() {
  clearTimeout(libraryTimer);
  libraryTimer = setTimeout(saveLibrary, 400);
}

export function resetFocus() {
  lib.albumKey = '';
  lib.albumLabel = '';
  leavePlaylist();
}

export async function selectArtist(name: string) {
  clearTimeout(lib.debounce);
  lib.followRequest++;
  lib.genreNav++;
  lib.navigating = false;
  resetFocus();
  lib.genre = '';
  lib.unknownGenre = false;
  lib.artist = name;
  lib.composer = '';
  lib.conductor = '';
  lib.screen = 'library';
  showLibraryView();
  // In the Artists view the filter would leave a single card: show the artist's albums instead.
  if (lib.view === 'artists') {
    lib.view = 'albums';
    lib.sort = 'album';
  }
  await load(true, 'artist');
}

/** Filters the library to one composer or conductor, clearing the other person filters. */
export async function selectPerson(kind: 'composer' | 'conductor', name: string) {
  clearTimeout(lib.debounce);
  lib.followRequest++;
  lib.genreNav++;
  lib.navigating = false;
  resetFocus();
  lib.genre = '';
  lib.unknownGenre = false;
  lib.artist = '';
  lib.composer = kind === 'composer' ? name : '';
  lib.conductor = kind === 'conductor' ? name : '';
  lib.screen = 'library';
  showLibraryView();
  await load(true, kind);
}
export const selectComposer = (name: string) => selectPerson('composer', name);
export const selectConductor = (name: string) => selectPerson('conductor', name);

export async function selectAlbum(key: string, label = '') {
  clearTimeout(lib.debounce);
  lib.followRequest++;
  lib.genreNav++;
  lib.navigating = false;
  resetFocus();
  lib.genre = '';
  lib.unknownGenre = false;
  lib.artist = '';
  lib.composer = '';
  lib.conductor = '';
  lib.albumKey = key;
  lib.albumLabel = label;
  lib.screen = 'library';
  showLibraryView();
  await load(true, 'album');
  if (lib.view === 'albums') {
    const group = lib.page?.groups.find((g) => g.key === key);
    if (group) await expand(group);
  }
}

export function sidePick(kind: SideKind, item: SideItem | string) {
  if (kind === 'genre') {
    const value = item as string;
    void selectGenre(value, !value);
    return;
  }
  const entry = item as SideItem;
  if (kind === 'artist') void selectArtist(entry.label);
  else if (kind === 'composer' || kind === 'conductor') void selectPerson(kind, entry.label);
  else if (kind === 'album') void selectAlbum(entry.key, entry.label);
  else if (entry.id !== undefined) void reveal(entry.id, true, true);
}

export function sidePlay(kind: SideKind, item: SideItem | string | null) {
  if (kind === 'genre') {
    void playGenre(item as string | null);
    return;
  }
  const entry = item as SideItem;
  if (kind === 'artist') void playFilter({ artist: entry.label }, entry.label);
  else if (kind === 'composer' || kind === 'conductor') void playFilter({ [kind]: entry.label }, entry.label);
  else if (kind === 'album') void playFilter({ group: { kind: 'album', key: entry.key } }, entry.label);
  else
    void playFilter(entry.album ? { group: { kind: 'album', key: entry.album } } : {}, entry.label, {
      startId: entry.id ?? null,
    });
}

export async function sideAll(kind: SideKind) {
  if (kind === 'genre') {
    await selectGenre('');
    return;
  }
  if (kind === 'track') {
    clearFilters();
    setView('tracks');
    return;
  }
  clearTimeout(lib.debounce);
  lib.followRequest++;
  resetFocus();
  if (kind === 'artist') lib.artist = '';
  if (kind === 'composer') lib.composer = '';
  if (kind === 'conductor') lib.conductor = '';
  lib.screen = 'library';
  await load(true, 'all');
}

export function findGenre() {
  clearTimeout(lib.genreTimer);
  lib.genreTimer = setTimeout(() => void genrePage(true), 150);
}

export function setQuality(value: string) {
  resetFocus();
  lib.quality = value;
  lib.screen = 'library';
  void load(true, 'quality filter');
}

export type FilterField =
  'genre' | 'artist' | 'composer' | 'conductor' | 'album' | 'quality' | 'root' | 'years' | 'rating' | 'artwork';

/** Removes one filter, keeping the others. */
export function clearFilter(field: FilterField) {
  clearTimeout(lib.debounce);
  lib.followRequest++;
  if (field === 'genre') {
    lib.genre = '';
    lib.unknownGenre = false;
  } else if (field === 'artist') lib.artist = '';
  else if (field === 'composer') lib.composer = '';
  else if (field === 'conductor') lib.conductor = '';
  else if (field === 'album') {
    lib.albumKey = '';
    lib.albumLabel = '';
  } else if (field === 'quality') lib.quality = '';
  else if (field === 'root') lib.rootId = null;
  else if (field === 'years') {
    lib.yearFrom = '';
    lib.yearTo = '';
  } else if (field === 'rating') lib.minRating = 0;
  else lib.missingArtwork = false;
  lib.screen = 'library';
  void load(true, `clear ${field}`);
}

export function clearFilters() {
  resetFocus();
  lib.missingArtwork = false;
  lib.quality = '';
  lib.rootId = null;
  lib.unknownGenre = false;
  lib.search = '';
  lib.genre = '';
  lib.artist = '';
  lib.composer = '';
  lib.conductor = '';
  lib.yearFrom = '';
  lib.yearTo = '';
  lib.minRating = 0;
  void load(true, 'clear filters');
}

export function setView(next: View) {
  lib.followRequest++;
  lib.screen = 'library';
  lib.view = next;
  lib.sort =
    next === 'tracks' && lib.playlistId !== null
      ? 'playlist'
      : next === 'artists'
        ? 'artist'
        : next === 'folders'
          ? 'path'
          : 'album';
  void load(true, next);
}

export function changeSort(next: Sort) {
  lib.sort = next;
  if (
    next === 'added' ||
    next === 'plays' ||
    next === 'lastPlayed' ||
    next === 'quality' ||
    next === 'bitrate' ||
    next === 'dr'
  )
    lib.descending = true;
  void load(true, 'sort');
}

export function changeDirection(reversed: boolean) {
  lib.descending = reversed;
  void load(true, 'reverse sort');
}
