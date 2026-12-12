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
  const before = { offset: lib.offset, view: lib.view };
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
    const down =
      lib.view !== before.view || at.offset !== before.offset
        ? at.offset >= before.offset
        : (row?.getBoundingClientRect().top ?? Infinity) > 0;
    lib.jumping = true;
    await fadeThrough(shown ? document.querySelector<HTMLElement>('.results') : null, down, async () => {
      if (needsLoad) {
        if (fresh) {
          lib.expanded = null;
          lib.inline = null;
          lib.inlineRequest++;
        }
        lib.offset = at.offset;
        await load(false, clear ? 'reveal current track' : 'follow playing track');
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
          await expand(target, at.inlineOffset);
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

export function browsing(e: Event) {
  if (e instanceof KeyboardEvent && !browseKeys.has(e.key)) return;
  if (e.type === 'pointerdown' && !(e.target instanceof Element && e.target.matches('.results'))) return;
  if (e.target instanceof Element && e.target.closest('.results')) lib.lastBrowse = Date.now();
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

export function lazyCollection(node: HTMLElement) {
  let frame = 0;
  const pump = () => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      if (
        glide.active ||
        lib.navigating ||
        lib.loading ||
        lib.loadingWindow ||
        lib.liking ||
        lib.windowError ||
        lib.screen !== 'library' ||
        !lib.page
      )
        return;
      const count = lib.view === 'tracks' ? lib.page.tracks.length : lib.page.groups.length;
      if (lib.offset > 0 && node.scrollTop < 140) void fetchWindow(-1, node);
      else if (lib.offset + count < lib.page.total && node.scrollHeight - node.scrollTop - node.clientHeight < 350)
        void fetchWindow(1, node);
    });
  };
  lib.pumpWindow = pump;
  // Coming back from another tab: put the view back exactly where it was left, with no further movement.
  const target = lib.libraryScroll;
  let restoring = target > 0;
  node.scrollTop = target;
  let tries = 0;
  let back = 0;
  const settle = () => {
    if (Math.abs(node.scrollTop - target) > 1 && tries++ < 12) {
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
  node.addEventListener('scroll', remember, { passive: true });
  node.addEventListener('scroll', pump, { passive: true });
  const observer = new ResizeObserver(pump);
  observer.observe(node);
  pump();
  return {
    destroy() {
      node.removeEventListener('scroll', remember);
      cancelAnimationFrame(back);
      cancelAnimationFrame(frame);
      node.removeEventListener('scroll', pump);
      observer.disconnect();
      if (lib.pumpWindow === pump) lib.pumpWindow = undefined;
    },
  };
}

export async function fetchWindow(direction: number, node: HTMLElement) {
  if (!lib.page || lib.loadingWindow || lib.loading || lib.synchronizing) return;
  const count = lib.view === 'tracks' ? lib.page.tracks.length : lib.page.groups.length;
  const at = direction > 0 ? lib.offset + count : Math.max(0, lib.offset - 50);
  if ((direction > 0 && at >= lib.page.total) || (direction < 0 && lib.offset === 0)) return;
  const generation = lib.windowGeneration;
  const req = request(null, at);
  if (direction < 0) req.limit = lib.offset - at;
  lib.loadingWindow = true;
  lib.windowError = '';
  const selector = '.album-cover,.group-open,tr[data-track-id]';
  try {
    const next = await invoke<Page>('browse_library', { request: req });
    // Swap rows only at rest, and take the anchor then, so a reveal glide is never cut short.
    await glideSettled();
    if (generation !== lib.windowGeneration || !lib.active || !lib.page) return;
    const viewport = node.getBoundingClientRect();
    const anchor = Array.from(node.querySelectorAll<HTMLElement>(selector)).find((element) => {
      const rect = element.getBoundingClientRect();
      return rect.bottom > viewport.top + 1 && rect.top < viewport.bottom;
    });
    const key = anchor?.dataset.key ?? anchor?.dataset.trackId;
    const top = anchor?.getBoundingClientRect().top;
    const oldScroll = node.scrollTop;
    const glides = glide.count;
    lib.movingWindow = true;
    const tracks =
      lib.view === 'tracks'
        ? direction > 0
          ? [...lib.page.tracks, ...next.tracks]
          : [...next.tracks, ...lib.page.tracks]
        : [];
    const groups =
      lib.view !== 'tracks'
        ? direction > 0
          ? [...lib.page.groups, ...next.groups]
          : [...next.groups, ...lib.page.groups]
        : [];
    const rows = tracks.length || groups.length;
    let start = direction > 0 ? lib.offset : at;
    if (rows > 150) {
      if (direction > 0) {
        start += rows - 150;
        tracks.splice(0, Math.max(0, tracks.length - 150));
        groups.splice(0, Math.max(0, groups.length - 150));
      } else {
        tracks.splice(150);
        groups.splice(150);
      }
    }
    lib.offset = start;
    lib.page = { ...next, tracks, groups };
    if (lib.expanded && !groups.some((group) => group.key === lib.expanded) && lib.view !== 'tracks') {
      lib.expanded = null;
      lib.inline = null;
    }
    await tick();
    await new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
    const retained = Array.from(node.querySelectorAll<HTMLElement>(selector)).find(
      (element) => (element.dataset.key ?? element.dataset.trackId) === key
    );
    // A glide that began after the swap already measured the new layout; restoring would cancel it.
    if (retained && top !== undefined && glides === glide.count) {
      const scale = node.getBoundingClientRect().height / Math.max(1, node.clientHeight);
      node.scrollTop = oldScroll + (retained.getBoundingClientRect().top - top) / scale;
    }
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

export async function load(reset = false, action = 'browse', began = performance.now()) {
  lib.windowGeneration++;
  lib.loadingWindow = false;
  lib.movingWindow = false;
  lib.windowError = '';
  if (reset) {
    lib.offset = 0;
    lib.expanded = null;
    lib.inline = null;
    lib.inlineRequest++;
  }
  const req = request(null, lib.offset, reset ? null : (lib.page?.revision ?? null));
  const id = ++lib.browseEpoch;
  lib.loading = true;
  lib.error = '';
  try {
    let result: Page;
    try {
      result = await invoke<Page>('browse_library', { request: req });
    } catch (e) {
      if (req.revision === null || !libraryChanged(e)) throw e;
      if (!lib.active || id !== lib.browseEpoch) return;
      req.revision = null;
      result = await invoke<Page>('browse_library', { request: req });
    }

    if (!lib.active || id !== lib.browseEpoch) return;
    lib.page = result;
    lib.loading = false;
    await tick();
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
  const rows = lib.view === 'tracks' ? lib.page.tracks.length : lib.page.groups.length;
  // A window that reaches the end keeps reaching it, so an added album does not push the last one out of the grid.
  const count = lib.offset + rows >= lib.page.total ? 150 : rows;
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
        if (lib.expanded && !group && lib.view !== 'tracks') {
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
  return lib.view === 'folders'
    ? { kind: 'folder', id: Number(group.key), recursive: lib.recursive }
    : { kind: lib.view === 'artists' ? 'artist' : 'album', key: group.key };
}

export async function expand(group: Group, at = 0) {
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
      const req = request(scope(group), start, null);
      req.view = 'tracks';
      req.sort = 'album';
      const result = await libraryWindow(req, 150, () => !lib.active || id !== lib.inlineRequest);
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
