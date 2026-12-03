import { invoke } from '@tauri-apps/api/core';
import { message, type Root, type View, type Job, type Trace } from '../types';
import { lib } from './store.svelte';
import { facets, load, refreshGenres, synchronizeCollection } from './browse';
import { refreshPlaylists } from './playlists';

export function transferComplete() {
  lib.discoveryVersion++;
  void (async () => {
    try {
      await refreshRoots();
      await facets('genre');
      await facets('artist');
      await load(true, 'import completed');
      lib.playerToken++;
    } catch (e) {
      lib.error = message(e);
    }
  })();
}

export async function refreshRoots() {
  lib.roots = await invoke<Root[]>('library_roots');
}

export async function addRoot() {
  lib.busy = 'Choosing music root';
  lib.error = '';
  try {
    const added = await invoke<Root | null>('choose_music_root');
    if (added) {
      await refreshRoots();
      lib.rootId = added.id;
      await startJob('scan', added.id);
    }
  } catch (e) {
    lib.error = message(e);
  } finally {
    lib.busy = '';
  }
}

export async function startJob(kind: 'scan' | 'demo' | 'verify', root: number | null = null) {
  lib.error = '';
  lib.notice = '';
  try {
    const id = await invoke<number>('start_library_job', { kind, rootId: root });
    lib.job = {
      id,
      kind,
      state: 'running',
      phase: kind,
      visited: 0,
      parsed: 0,
      unchanged: 0,
      removed: 0,
      skipped: 0,
      elapsedMs: 0,
      errors: [],
      report: null,
    };
    if (kind === 'verify') lib.playerToken++;
  } catch (e) {
    lib.error = message(e);
  }
}

// A scan cut short by closing the app is picked up again automatically; unchanged files are skipped, so it is quick.
export async function resumeInterrupted() {
  if (lib.running || !lib.roots.some((r) => r.status === 'interrupted')) return;
  const todo = lib.roots.filter((r) => r.status === 'interrupted');
  await startJob('scan', todo.length === 1 ? todo[0].id : null);
  if (lib.running) lib.notice = 'Resuming the scan that was interrupted when Selecta closed.';
}

export async function cancelJob() {
  if (!lib.job) return;
  try {
    await invoke('cancel_library_job', { id: lib.job.id });
    lib.notice = 'Cancelling; an incomplete walk will retain existing entries.';
  } catch (e) {
    lib.error = message(e);
  }
}

let pollAgain = false;
let retry: ReturnType<typeof setTimeout> | undefined;
/** Reads the library job and revision. Runs when Rust pushes `library-changed` (and on show); a call
 * that arrives while one is in flight runs once more afterwards, so the last change is never missed. */
export async function poll() {
  if (!lib.active) return;
  if (lib.pollInFlight) {
    pollAgain = true;
    return;
  }
  lib.pollInFlight = true;
  pollAgain = false;
  clearTimeout(retry);
  try {
    const { revision, ...next } = await invoke<Job & { revision: number }>('library_job');
    if (!lib.active) return;
    lib.job = next;
    const busy = lib.loading || lib.loadingWindow || lib.inlineLoading || lib.navigating || lib.liking;
    // A change that lands while the view is busy is picked up once it settles; no push follows it.
    if (lib.page && lib.page.revision !== revision && busy) retry = setTimeout(() => void poll(), 700);
    if (lib.page && lib.page.revision !== revision && !busy) {
      await refreshRoots();
      await refreshPlaylists();
      await synchronizeCollection();
      await refreshGenres();
      await facets('artist');
      lib.playerToken++;
    }
    if (next.id && next.state !== 'running' && lib.finishedJob !== next.id) {
      lib.finishedJob = next.id;
      await refreshRoots();
      await facets('genre');
      await facets('artist');
      await load(true, 'scan completed');
      lib.playerToken++;
      if (next.state === 'failed') lib.error = next.errors.at(-1) || 'Library job failed';
      else lib.notice = next.state === 'cancelled' ? 'Scan cancelled. Existing entries retained.' : 'Library updated.';
    }
  } catch (e) {
    if (lib.active) lib.error = message(e);
  } finally {
    lib.pollInFlight = false;
    if (pollAgain && lib.active) void poll();
  }
}

export async function measure() {
  lib.measuring = true;
  lib.screen = 'library';
  const saved = {
    search: lib.search,
    genre: lib.genre,
    artist: lib.artist,
    yearFrom: lib.yearFrom,
    yearTo: lib.yearTo,
    minRating: lib.minRating,
    view: lib.view,
    rootId: lib.rootId,
    sort: lib.sort,
    descending: lib.descending,
  };
  lib.traces = [];
  lib.search = '';
  lib.genre = '';
  lib.artist = '';
  lib.composer = '';
  lib.conductor = '';
  lib.yearFrom = '';
  lib.yearTo = '';
  lib.minRating = 0;
  lib.sort = 'album';
  lib.descending = false;
  lib.rootId = lib.roots.find((r) => r.label === 'Benchmark 50000')?.id ?? lib.rootId;
  try {
    for (let i = 0; i < 24 && lib.active; i++) {
      lib.view = (['tracks', 'albums', 'artists', 'folders'] as View[])[i % 4];
      lib.sort = lib.view === 'artists' ? 'artist' : lib.view === 'folders' ? 'path' : 'album';
      lib.search = i % 8 === 0 ? 'gnal 003' : '';
      const began = performance.now();
      await new Promise((resolve) => setTimeout(resolve, 120));
      await load(true, `measured ${lib.view}${lib.search ? ' search' : ''}`, began);
      if (lib.error) throw new Error(lib.error);
    }
    await invoke('record_library_trace', { samples: lib.traces });
    lib.notice =
      '24 real UI interactions measured, including 120 ms debounce and rendering. Trace saved in this profile.';
  } catch (e) {
    lib.error = message(e);
  } finally {
    const failure = lib.error;
    ({
      search: lib.search,
      genre: lib.genre,
      artist: lib.artist,
      yearFrom: lib.yearFrom,
      yearTo: lib.yearTo,
      minRating: lib.minRating,
      view: lib.view,
      rootId: lib.rootId,
      sort: lib.sort,
      descending: lib.descending,
    } = saved);
    lib.measuring = false;
    lib.screen = 'diagnostics';
    await load(true, 'restore view');
    if (failure) lib.error = failure;
  }
}

export async function prepareImportFixtures() {
  try {
    await invoke('transfer_action', { action: { kind: 'prepareFixtures' } });
    await refreshRoots();
    lib.activityOpen = true;
    lib.transferTab = 'imports';
  } catch (e) {
    lib.error = message(e);
  }
}

export async function checkFoundation() {
  lib.busy = 'Checking playback regression';
  lib.checkingPlayback = true;
  lib.error = '';
  try {
    lib.foundationReport = await invoke('verify_m0');
    lib.playerToken++;
  } catch (e) {
    lib.error = message(e);
  } finally {
    lib.busy = '';
    lib.checkingPlayback = false;
  }
}
