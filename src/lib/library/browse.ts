import { tick } from 'svelte';
import { invoke } from '@tauri-apps/api/core';
import {
  collectionDistance,
  fadeThrough,
  glide,
  glideSettled,
  revealCollection,
  slideHighlight,
} from '../collectionScroll';
import { libraryChanged, libraryWindow } from '../libraryPages';
import {
  align,
  anchorOf,
  followScrolling,
  loadedCount,
  measure,
  pageLimit,
  perRow,
  restoreAnchor,
  rowAt,
  scrolling,
  windowCount,
  type Anchor,
} from '../collectionSpace';
import { albumArrivals } from '../albumArrivals';
import { emptyFilter, message, type Filter, type Request, type Page, type Group, type GroupFilter } from '../types';
import { lib } from './store.svelte';
import { libraryScrolled, playlistScrolled, resetFocus } from './navigation';

const number = (value: string) => (value === '' ? null : Number(value));

const browseKeys = new Set(['ArrowUp', 'ArrowDown', 'PageUp', 'PageDown', 'Home', 'End']);

const browseQuiet = 8000;

export async function genrePage(reset = true, back = false) {
  const token = ++lib.genreToken;
  const at = reset ? 0 : Math.max(0, lib.genreOffset + (back ? -50 : 50));
  try {
    const values = await invoke<string[]>('library_facets', {
      request: { kind: 'genre', prefix: lib.genreFind, offset: at },
    });
    if (token !== lib.genreToken) return;
    lib.genreOffset = at;
    lib.genres = values;
    lib.genreMore = values.length === 50;
  } catch (e) {
    lib.error = message(e);
  }
}

export async function refreshGenres() {
  const token = ++lib.genreToken;
  try {
    const values = await invoke<string[]>('library_facets', {
      request: { kind: 'genre', prefix: lib.genreFind, offset: lib.genreOffset },
    });
    if (token !== lib.genreToken) return;
    lib.genres = values;
    lib.genreMore = values.length === 50;
  } catch (e) {
    lib.error = message(e);
  }
}

export function libRequest(patch: Partial<Filter>): Request {
  return {
    requestId: ++lib.requestId,
    filter: { ...emptyFilter(), ...patch },
    view: 'tracks',
    sort: patch.playlistId ? 'playlist' : 'album',
    descending: false,
    offset: 0,
    limit: 50,
    revision: null,
  };
}

const trackRow = (id: number) => document.querySelector<HTMLElement>(`.results [data-track-id="${id}"]`);
const albumContext = () => document.querySelector<HTMLElement>('.results .album-cover.expanded');

// Returns false when the track is not in the current scope.
// `fresh`: the shown page belongs to another scope, so always load the track's window instead of reusing it.
export async function reveal(id: number, clear = false, ensureAlbum = false, fresh = false): Promise<boolean> {
  const token = ++lib.followRequest;
  lib.activeNavigation = token;
  lib.navigating = true;
  lib.windowGeneration++;
  lib.loadingWindow = false;
  lib.movingWindow = false;
  // An open playlist stays open: following playback (shuffled or not) never swaps it for the album grid.
  if (!clear && lib.playlistId !== null) ensureAlbum = false;
  if (ensureAlbum && lib.view !== 'albums') {
    lib.view = 'albums';
    lib.sort = 'album';
    lib.descending = false;
    lib.page = null;
  }
  if (clear) {
    resetFocus();
    lib.missingArtwork = false;
    lib.quality = '';
    lib.unknownGenre = false;
    lib.search = '';
    lib.genre = '';
    lib.artist = '';
    lib.composer = '';
    lib.conductor = '';
    lib.yearFrom = '';
    lib.yearTo = '';
    lib.minRating = 0;
    lib.rootId = null;
  }
  const req = request(null, 0, null);
  const current = () => token === lib.followRequest && lib.active;
  try {
    const at = await invoke<{ offset: number; groupKey: string | null; inlineOffset: number } | null>('locate_track', {
      request: req,
      id,
    });
    if (!current() || lib.view !== req.view || scopeIdentity() !== JSON.stringify(req.filter)) return true;
    if (at === null) {
      if (ensureAlbum && !clear) return await reveal(id, true, true);
      if (clear) lib.notice = 'The current track is no longer indexed.';
      return false;
    }
    const shown = lib.screen === 'library';
    lib.screen = 'library';
    const count = () => (lib.view === 'tracks' ? lib.page?.tracks.length : lib.page?.groups.length) ?? 0;
    const needsLoad = clear || fresh || !lib.page || at.offset < lib.offset || at.offset >= lib.offset + count();
    const group = at.groupKey ? lib.page?.groups.find((g) => g.key === at.groupKey) : undefined;
    const needsExpand =
      !!at.groupKey &&
      (fresh ||
        !group ||
        lib.expanded !== group.key ||
        !lib.inline ||
        at.inlineOffset < lib.inlineOffset ||
        at.inlineOffset >= lib.inlineOffset + lib.inline.tracks.length);
    const row = trackRow(id);
    const context = () => (lib.view === 'albums' ? albumContext() : null);
    // Close by and already on the page: a short nudge, with the highlight sliding along.
    if (shown && !needsLoad && !needsExpand && row && collectionDistance(row) <= 1.5) {
      revealCollection(row, context(), { nudge: true });
      return true;
    }
    // Far away: fade through instead of racing past rows or swapping windows in view.
    lib.jumping = true;
    await fadeThrough(shown ? document.querySelector<HTMLElement>('.results') : null, async () => {
      // The album's tracks are fetched alongside the window, not after it: locate already named the album. Only
      // its first rows are certain without the album's size, which arrives with the window.
      let early: { start: number; page: Promise<Page> } | undefined;
      // Folders open non-recursive, which is only set once the folder is found; they fetch as before.
      if (needsLoad && at.groupKey && at.inlineOffset < 100 && lib.view !== 'folders') {
        const page = albumTracks(at.groupKey, 0, () => !current());
        page.catch(() => {}); // Awaited by expand, or dropped when the jump moves on.
        early = { start: 0, page };
      }
      if (needsLoad) {
        if (fresh) {
          lib.expanded = null;
          lib.inline = null;
          lib.inlineRequest++;
        }
        // A third of the window before the track, so the rows just above it are already there.
        lib.offset = align(at.offset - Math.floor(windowCount() / 3));
        // The album opens with the window, not in a second pass with loading rows in between.
        const key = at.groupKey;
        const opening =
          early && key
            ? early.page.then(
                (tracks) => (page: Page) => {
                  if (!current() || !page.groups.some((g) => g.key === key)) return;
                  lib.inlineRequest++;
                  lib.recursive = false;
                  lib.expanded = key;
                  lib.inlineOffset = early.start;
                  lib.inline = tracks;
                  lib.inlineLoading = false;
                  lib.inlineError = '';
                },
                () => null
              )
            : undefined;
        await load(false, clear ? 'reveal current track' : 'follow playing track', performance.now(), {
          with: opening,
          settle: false,
        });
      }
      if (!current()) return;
      if (at.groupKey) {
        const target = lib.page?.groups.find((g) => g.key === at.groupKey);
        if (
          target &&
          (lib.expanded !== target.key ||
            !lib.inline ||
            at.inlineOffset < lib.inlineOffset ||
            at.inlineOffset >= lib.inlineOffset + lib.inline.tracks.length)
        ) {
          lib.recursive = false;
          await expand(target, at.inlineOffset, early);
        }
      }
      if (!current()) return;
      await tick();
      revealCollection(trackRow(id), null, { instant: true });
      // Settle while still faded out: a correction after the fade-in reads as a jolt, most often on short windows.
      await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      if (current()) revealCollection(trackRow(id), null, { instant: true });
    });
    // An opening album band is still growing (slide transition) when the jump measured it; settle on the track once it rests.
    if (needsExpand)
      window.setTimeout(() => {
        if (current() && lib.currentId === id) revealCollection(trackRow(id), null, { instant: true });
      }, 400);
    return true;
  } catch (e) {
    if (token === lib.followRequest) lib.error = message(e);
    return true;
  } finally {
    if (lib.activeNavigation === token) {
      lib.navigating = false;
      lib.jumping = false;
    }
    lib.pumpWindow?.();
  }
}

/** The reader is moving the collection: Follow leaves the view alone for a while. */
export function browsed() {
  lib.lastBrowse = Date.now();
}

export function browsing(e: Event) {
  if (e instanceof KeyboardEvent && !browseKeys.has(e.key)) return;
  if (e.type === 'pointerdown' && !(e.target instanceof Element && e.target.matches('.results'))) return;
  if (e.target instanceof Element && e.target.closest('.results')) browsed();
}

export function playing(id: number | null, follow: boolean, shuffled: boolean, skipped = false) {
  const from = document.querySelector('.results [data-track-id].playing');
  lib.currentId = id;
  lib.following = follow;
  lib.followShuffled = shuffled;
  if (id === null) return;
  void tick().then(() => slideHighlight(from, trackRow(id)));
  // Genre play moves the view to its own collection and reveals the track itself; following here would cancel
  // that reveal and place the track against the previous genre's page.
  if (lib.startingGenre !== undefined) return;
  // Shuffled playback reveals the current album even with follow off: the next track is anywhere in the library.
  // While the reader is browsing, the now-playing pill points the way instead of moving the list.
  if (lib.screen === 'library' && (follow || shuffled) && (skipped || Date.now() - lib.lastBrowse > browseQuiet))
    void reveal(id, false, shuffled);
}

// A like on the playing track must not reset the view (that collapsed the open album): refresh the retained window in place.
export async function favorited() {
  lib.playerToken++;
  await synchronizeCollection();
  await facets('genre');
  await facets('artist');
}

// An edit must not reset the view either (that collapsed the open album): refresh the retained window in place.
export async function saved() {
  lib.playerToken++;
  await showChanges('personal changes');
  await facets('genre');
  await facets('artist');
}

// Changes reach the view in place: scroll position, open album and filters stay. Only a view with nothing left to keep
// (never loaded, or its rows are gone from the library) starts over at the top.
export async function showChanges(action: string) {
  if (lib.page) await synchronizeCollection();
  const page = lib.page;
  if (!page || (lib.offset > 0 && !page.tracks.length && !page.groups.length)) await load(true, action);
}

export function scopeIdentity() {
  return JSON.stringify(request(null, 0, null).filter);
}

export function request(
  group: GroupFilter | null = null,
  at = lib.offset,
  revision: number | null = lib.page?.revision ?? null
): Request {
  return {
    requestId: ++lib.requestId,
    filter: {
      search: lib.search,
      rootId: lib.rootId,
      genre: lib.unknownGenre ? '' : lib.genre || null,
      artist: lib.artist || null,
      composer: lib.composer || null,
      conductor: lib.conductor || null,
      yearFrom: number(lib.yearFrom),
      yearTo: number(lib.yearTo),
      minRating: lib.minRating,
      group: group ?? (lib.albumKey ? { kind: 'album', key: lib.albumKey } : null),
      missingArtwork: lib.missingArtwork,
      quality: lib.quality || null,
      playlistId: lib.playlistId,
    },
    view: lib.view,
    sort: lib.sort,
    descending: lib.descending,
    offset: at,
    limit: 50,
    revision,
  };
}

// Keeps the loaded window over what the reader sees. The spacers around it hold every other row's place, so a window
// can be swapped for any other without moving the view: scrolling on loads the rows ahead, and a drag or jump far
// away loads the rows where it lands once the scrollbar comes to rest.
export function lazyCollection(node: HTMLElement) {
  let frame = 0;
  let quiet = 0;
  // The scroll has rested since it last moved: a far window may load now.
  let settled = false;
  // How fast the view last moved, in pixels per millisecond.
  let speed = 0,
    top = node.scrollTop,
    at = 0;
  // Moving so fast that a window centred on the screen now would be out of sight once it is here.
  const outrunning = () => {
    const room = ((windowCount(node.clientHeight) / perRow()) * lib.pitch - node.clientHeight) / 2;
    return speed * 200 > room;
  };
  let anchor: Anchor | null = null;
  const pump = () => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      if (lib.screen !== 'library' || !lib.page) return;
      measure(node);
      if (!lib.movingWindow && !glide.active) anchor = anchorOf(node);
      if (
        glide.active ||
        lib.navigating ||
        lib.loading ||
        lib.loadingWindow ||
        lib.synchronizing ||
        lib.liking ||
        lib.windowError
      )
        return;
      const want = wantedWindow(node);
      clearTimeout(quiet);
      if (!want) return;
      // Far from the loaded rows (dragging the scrollbar, a hard throw): wait until the view slows down enough to see
      // the rows, or rests, instead of loading every place it passes.
      if (want.far && !settled && outrunning())
        quiet = window.setTimeout(() => {
          settled = true;
          pump();
        }, 90);
      else void fetchWindow(want.start, node);
    });
  };
  const scrolled = () => {
    const now = performance.now();
    speed = Math.abs(node.scrollTop - top) / Math.max(1, Math.min(50, now - at));
    top = node.scrollTop;
    at = now;
    settled = false;
    pump();
  };
  // Another scale, width or cover size changes every row's height and the spacers with it: the row at the top stays put.
  // While the reader scrolls, the anchor from the last frame is already out of date; App holds the rows against the
  // spacer change instead.
  const relayout = () => {
    const held = anchor;
    if (lib.screen !== 'library' || !lib.page || lib.movingWindow || glide.active) return pump();
    if (measure(node) && !scrolling()) void tick().then(() => restoreAnchor(node, held));
    pump();
  };
  lib.pumpWindow = pump;
  // Coming back from another tab: put the view back exactly where it was left, with no further movement.
  const target = lib.libraryScroll;
  let restoring = target > 0;
  node.scrollTop = target;
  let tries = 0;
  let back = 0;
  const settle = () => {
    if (Math.abs(node.scrollTop - target) > 1 && tries++ < 30) {
      measure(node);
      node.scrollTop = target;
      back = requestAnimationFrame(settle);
    } else restoring = false;
  };
  back = requestAnimationFrame(settle);
  const remember = () => {
    if (restoring || lib.screen !== 'library') return;
    lib.libraryScroll = node.scrollTop;
    if (lib.playlistId !== null) playlistScrolled();
    else libraryScrolled();
  };
  const unfollow = followScrolling(node);
  node.addEventListener('scroll', remember, { passive: true });
  node.addEventListener('scroll', scrolled, { passive: true });
  const observer = new ResizeObserver(relayout);
  observer.observe(node);
  const content = node.querySelector('.collection-list');
  if (content) observer.observe(content);
  pump();
  return {
    destroy() {
      unfollow();
      node.removeEventListener('scroll', remember);
      cancelAnimationFrame(back);
      cancelAnimationFrame(frame);
      clearTimeout(quiet);
      node.removeEventListener('scroll', scrolled);
      observer.disconnect();
      if (lib.pumpWindow === pump) lib.pumpWindow = undefined;
    },
  };
}

// The window the view needs, or null when the loaded one covers the screen and one more screen on either side.
// A new window is centred on the screen; `far` when it shares no rows with the loaded one.
function wantedWindow(node: HTMLElement) {
  const page = lib.page;
  if (!page || lib.pitch <= 0) return null;
  const n = perRow();
  const rows = Math.ceil(page.total / n),
    first = Math.floor(lib.offset / n),
    loaded = Math.ceil(loadedCount() / n);
  const top = rowAt(node.scrollTop),
    bottom = rowAt(node.scrollTop + node.clientHeight);
  const margin = Math.ceil(node.clientHeight / lib.pitch);
  if (Math.max(0, top - margin) >= first && Math.min(rows - 1, bottom + margin) < first + loaded) return null;
  const span = windowCount(node.clientHeight) / n;
  const start = Math.max(0, Math.min(Math.round((top + bottom) / 2 - span / 2), rows - span));
  if (start === first && loaded >= Math.min(span, rows - first)) return null;
  return { start: start * n, far: start + span <= first || start >= first + loaded };
}

/** The album grid's column count changed: windows start at whole rows of the new count. */
export function setColumns(columns: number) {
  if (columns === lib.columns) return;
  lib.columns = columns;
  if (lib.view !== 'albums' || !lib.page || lib.loading) return;
  // Drop the albums before the first whole row; the loader brings them back with their row if the view needs them.
  const drop = (columns - (lib.offset % columns)) % columns;
  if (drop && drop < lib.page.groups.length) {
    lib.offset += drop;
    lib.page = { ...lib.page, groups: lib.page.groups.slice(drop) };
  }
  lib.pumpWindow?.();
}

/** Loads the window starting at `start`, keeping the rows it shares with the loaded one. */
export async function fetchWindow(start: number, node: HTMLElement) {
  if (!lib.page || lib.loadingWindow || lib.loading || lib.synchronizing) return;
  start = align(start);
  const end = Math.min(lib.page.total, start + windowCount(node.clientHeight));
  const from = lib.offset,
    to = lib.offset + loadedCount();
  if (start >= end) return;
  const generation = lib.windowGeneration;
  const stale = () => generation !== lib.windowGeneration || !lib.active || !lib.page;
  lib.loadingWindow = true;
  lib.windowError = '';
  // The open album's band height must be known before its row can leave the window.
  measure(node);
  try {
    const overlap = Math.max(start, from) < Math.min(end, to);
    const fetch = async (a: number, b: number) => {
      if (a >= b) return null;
      const req = request(null, a);
      req.limit = Math.min(pageLimit, b - a);
      return libraryWindow(req, b - a, stale);
    };
    const before = await fetch(start, overlap ? from : end);
    const after = overlap ? await fetch(to, end) : null;
    // Swap rows only at rest, so a reveal glide is never cut short.
    await glideSettled();
    if (stale() || !lib.page) return;
    const pick = (page: Page | null) => (!page ? [] : lib.view === 'tracks' ? page.tracks : page.groups);
    const kept = overlap ? pick(lib.page).slice(Math.max(start, from) - from, Math.min(end, to) - from) : [];
    const items = [...pick(before), ...kept, ...pick(after)];
    const next = after ?? before!;
    lib.movingWindow = true;
    lib.offset = start;
    lib.page = {
      ...next,
      tracks: lib.view === 'tracks' ? (items as Page['tracks']) : [],
      groups: lib.view === 'tracks' ? [] : (items as Page['groups']),
    };
    // The spacers hold every row in place; App keeps the top row still against any fraction the measured pitch missed.
    await tick();
    // The open album's place came round again without it: it is gone from the library, so it closes.
    const r = lib.reserved;
    if (
      r &&
      lib.expanded === r.key &&
      r.index >= start &&
      r.index < start + items.length &&
      !lib.page.groups.some((g) => g.key === r.key)
    ) {
      lib.expanded = null;
      lib.inline = null;
      lib.inlineRequest++;
      lib.reserved = null;
    }
    // The open album is back in the window with tracks from before a library change: bring them up to date.
    if (lib.inline && lib.page.groups.some((g) => g.key === lib.expanded) && lib.inline.revision !== lib.page.revision)
      setTimeout(() => void synchronizeCollection(), 0);
  } catch (e) {
    if (generation === lib.windowGeneration) {
      if (libraryChanged(e)) {
        lib.loadingWindow = false;
        await synchronizeCollection();
      } else lib.windowError = message(e);
    }
  } finally {
    if (generation === lib.windowGeneration) {
      lib.movingWindow = false;
      lib.loadingWindow = false;
      await tick();
      lib.pumpWindow?.();
    }
  }
}

// `with`: a jump's open album, applied in the same update as the window so the grid lays out once, already open.
// `settle: false`: the caller waits for the layout itself.
export async function load(
  reset = false,
  action = 'browse',
  began = performance.now(),
  { with: alongside, settle = true }: { with?: Promise<((page: Page) => void) | null>; settle?: boolean } = {}
) {
  lib.windowGeneration++;
  lib.loadingWindow = false;
  lib.movingWindow = false;
  lib.windowError = '';
  if (reset) {
    lib.offset = 0;
    lib.spaceShift = 0;
    lib.expanded = null;
    lib.inline = null;
    lib.inlineRequest++;
  }
  // A saved place, a reveal or another column count may leave the offset mid-row.
  lib.offset = align(lib.offset);
  const req = request(null, lib.offset, reset ? null : (lib.page?.revision ?? null));
  const count = windowCount();
  req.limit = Math.min(pageLimit, count);
  const id = ++lib.browseEpoch;
  const cancelled = () => !lib.active || id !== lib.browseEpoch;
  lib.loading = true;
  lib.error = '';
  try {
    let result: Page;
    try {
      result = await libraryWindow(req, count, cancelled);
    } catch (e) {
      if (req.revision === null || !libraryChanged(e)) throw e;
      if (cancelled()) return;
      req.revision = null;
      result = await libraryWindow(req, count, cancelled);
    }

    if (cancelled()) return;
    const open = alongside ? await alongside : null;
    if (cancelled()) return;
    lib.page = result;
    lib.loading = false;
    open?.(result);
    await tick();
    // Measured at once so the spacers are in place for whoever restores a scroll position next.
    const node = document.querySelector<HTMLElement>('.results');
    if (node) {
      measure(node);
      // The scroll area spans the whole collection: a new one starts at its top, not wherever the last one was.
      if (reset) node.scrollTop = lib.libraryScroll = 0;
      await tick();
    }
    if (settle)
      await new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
    lib.pumpWindow?.();
  } catch (e) {
    if (lib.active && id === lib.browseEpoch) {
      lib.page = null;
      lib.error = message(e);
      lib.loading = false;
    }
  }
}

export function changed(action = 'filter') {
  lib.navigating = false;
  lib.followRequest++;
  const began = performance.now();
  clearTimeout(lib.debounce);
  lib.loading = true;
  lib.debounce = setTimeout(() => void load(true, action, began), 120);
}

export async function facets(kind: 'genre' | 'artist', prefix = '') {
  try {
    const values = await invoke<string[]>('library_facets', { request: { kind, prefix, offset: 0 } });
    if (kind === 'genre') {
      lib.genres = values;
      lib.genreMore = values.length === 50;
    } else lib.artists = values;
  } catch (e) {
    lib.error = message(e);
  }
}

// Refresh the retained window atomically, without a loading state or a reveal.
export async function synchronizeCollection() {
  if (
    !lib.page ||
    lib.loading ||
    lib.loadingWindow ||
    lib.inlineLoading ||
    lib.navigating ||
    lib.liking ||
    lib.synchronizing
  )
    return;
  lib.synchronizing = true;
  const epoch = lib.browseEpoch,
    generation = lib.windowGeneration,
    opened = lib.inlineRequest;
  const stale = () =>
    !lib.active || epoch !== lib.browseEpoch || generation !== lib.windowGeneration || opened !== lib.inlineRequest;
  const rows = loadedCount();
  // A window that reaches the end keeps reaching it, so an added album does not push the last one out of the grid.
  const count = Math.max(1, lib.offset + rows >= lib.page.total ? windowCount() : rows);
  // An open album outside the window keeps its band's place; only one that was in it and is gone closes.
  const openShown = !!lib.expanded && lib.page.groups.some((g) => g.key === lib.expanded);
  const retained = (req: Request, count: number) => libraryWindow(req, count, stale);
  try {
    for (let attempt = 0; ; attempt++) {
      try {
        const next = await retained(request(null, lib.offset, null), count);
        let nextInline = lib.inline;
        const group = next.groups.find((g) => g.key === lib.expanded);
        if (group && lib.inline) {
          const req = request(scope(group), lib.inlineOffset, next.revision);
          req.view = 'tracks';
          if (lib.view === 'albums') req.sort = 'album';
          nextInline = await retained(req, lib.inline.tracks.length);
          if (nextInline.revision !== next.revision) throw new Error('Library changed; refresh this view');
        }
        await glideSettled();
        if (stale()) return;
        const node = document.querySelector<HTMLElement>('.results');
        const top = node?.scrollTop ?? 0;
        const edge = node?.getBoundingClientRect().top ?? 0;
        // Deep inside an open album its band is what the reader sees, so it holds still rather than the covers after it.
        const openBand = () => {
          const band = node?.querySelector<HTMLElement>('.album-band');
          const rect = band?.getBoundingClientRect();
          return band && rect && rect.top <= edge && rect.bottom > edge + 1 ? band : undefined;
        };
        const band = openBand();
        // At the very top with nothing open, stay there: albums added above show up instead of scrolling out of view.
        const pinned = lib.offset === 0 && top <= 1 && !lib.expanded;
        const anchor =
          node && !pinned
            ? (band ??
              Array.from(node.querySelectorAll<HTMLElement>('.album-cover,.group-open,tr[data-track-id]')).find(
                (el) => el.getBoundingClientRect().bottom > edge + 1
              ))
            : undefined;
        const key = anchor?.dataset.key ?? anchor?.dataset.trackId,
          position = anchor?.getBoundingClientRect().top;
        const glides = glide.count;
        const arrive = node && lib.view === 'albums' ? albumArrivals(node) : undefined;
        lib.page = next;
        lib.inline = nextInline;
        if (lib.expanded && !group && openShown && lib.view !== 'tracks') {
          lib.expanded = null;
          lib.inline = null;
        }
        await tick();
        if (stale() || !node || glides !== glide.count) break;
        const kept = band
          ? band.isConnected
            ? band
            : undefined
          : Array.from(node.querySelectorAll<HTMLElement>('.album-cover,.group-open,tr[data-track-id]')).find(
              (el) => (el.dataset.key ?? el.dataset.trackId) === key
            );
        const scale = node.getBoundingClientRect().height / Math.max(1, node.clientHeight);
        node.scrollTop =
          top + (kept && position !== undefined ? (kept.getBoundingClientRect().top - position) / scale : 0);
        arrive?.();
        break;
      } catch (e) {
        if (!stale() && libraryChanged(e) && attempt < 2) continue;
        throw e;
      }
    }
  } catch (e) {
    if (!stale() && !libraryChanged(e)) lib.error = message(e);
  } finally {
    lib.synchronizing = false;
    lib.pumpWindow?.();
  }
}

export function scope(group: Group): GroupFilter {
  return scopeOf(group.key);
}
const scopeOf = (key: string): GroupFilter =>
  lib.view === 'folders'
    ? { kind: 'folder', id: Number(key), recursive: lib.recursive }
    : { kind: lib.view === 'artists' ? 'artist' : 'album', key };
// The tracks of an album about to open, from `start`: one shape for expand and for a jump that fetches them early.
function albumTracks(key: string, start: number, cancelled: () => boolean) {
  const req = request(scopeOf(key), start, null);
  req.view = 'tracks';
  req.sort = 'album';
  return libraryWindow(req, 150, cancelled);
}

// `early`: the album's tracks already asked for (a jump fetches them alongside the window), used when from the same row.
export async function expand(group: Group, at = 0, early?: { start: number; page: Promise<Page> }) {
  if (lib.view === 'albums') {
    const id = ++lib.inlineRequest;
    const previous = lib.expanded === group.key ? lib.inline : null;
    // Switching from another open album: wait briefly for the tracks so the grid changes once, already at its final size.
    const switching = !previous && lib.expanded !== null && !!lib.inline;
    const show = () => {
      if (!lib.active || id !== lib.inlineRequest || lib.expanded === group.key) return;
      lib.expanded = group.key;
      lib.inline = null;
      lib.inlineLoading = true;
    };
    const hold = switching ? window.setTimeout(show, 120) : 0;
    lib.inlineError = '';
    if (!switching) {
      lib.expanded = group.key;
      lib.inlineLoading = true;
      if (!previous) lib.inline = null;
    }
    const start = group.count <= 150 ? 0 : Math.max(0, Math.floor((at - 50) / 50) * 50);
    try {
      const result = await (early?.start === start
        ? early.page
        : albumTracks(group.key, start, () => !lib.active || id !== lib.inlineRequest));
      const tracks = result.tracks;
      clearTimeout(hold);
      if (lib.active && id === lib.inlineRequest) {
        lib.expanded = group.key;
        lib.inlineOffset = start;
        lib.inline = { ...result, tracks };
      }
    } catch (e) {
      clearTimeout(hold);
      show();
      if (lib.active && id === lib.inlineRequest) {
        if (libraryChanged(e))
          setTimeout(() => {
            if (lib.active && id === lib.inlineRequest && lib.expanded === group.key) void expand(group, at);
          }, 350);
        else lib.inlineError = message(e);
      }
    } finally {
      if (lib.active && id === lib.inlineRequest) lib.inlineLoading = false;
    }
    return;
  }
  const previous = lib.expanded === group.key ? lib.inline : null;
  const previousOffset = lib.inlineOffset;
  const append = !!previous && at === lib.inlineOffset + previous.tracks.length;
  const prepend = !!previous && at < lib.inlineOffset;
  const id = ++lib.inlineRequest;
  lib.expanded = group.key;
  lib.inlineLoading = true;
  lib.inlineError = '';
  if (!append && !prepend) {
    lib.inline = null;
    lib.inlineOffset = at;
  }
  try {
    const req = request(scope(group), at, null);
    if (prepend) req.limit = Math.min(50, previousOffset - at);
    req.view = 'tracks';
    req.sort = 'album';
    const result = await invoke<Page>('browse_library', { request: req });
    if (lib.active && id === lib.inlineRequest) {
      let tracks = result.tracks;
      if (append && previous && previous.revision === result.revision) tracks = [...previous.tracks, ...tracks];
      if (prepend && previous && previous.revision === result.revision) tracks = [...tracks, ...previous.tracks];
      lib.inlineOffset = append && previous?.revision === result.revision ? previousOffset : at;
      if (tracks.length > 150) {
        if (append) {
          lib.inlineOffset += tracks.length - 150;
          tracks = tracks.slice(-150);
        } else tracks = tracks.slice(0, 150);
      }
      lib.inline = { ...result, tracks };
    }
  } catch (e) {
    if (lib.active && id === lib.inlineRequest) lib.inlineError = message(e);
  } finally {
    if (lib.active && id === lib.inlineRequest) lib.inlineLoading = false;
  }
}

export function toggle(group: Group) {
  if (lib.expanded === group.key) {
    lib.expanded = null;
    lib.inline = null;
    lib.inlineRequest++;
  } else void expand(group);
}
