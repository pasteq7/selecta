import { invoke } from '@tauri-apps/api/core';
import { message, type Root, type Job } from '../types';
import { lib } from './store.svelte';
import { facets, load, refreshGenres, synchronizeCollection } from './browse';
import { refreshPlaylists } from './playlists';

// New or changed files reach the view in place: scroll position, open album and filters stay. Only a view with nothing
// left to keep (never loaded, or its rows are gone from the library) starts over at the top.
async function showChanges(action: string) {
  if (lib.page) await synchronizeCollection();
  const page = lib.page;
  if (!page || (lib.offset > 0 && !page.tracks.length && !page.groups.length)) await load(true, action);
}

export function transferComplete() {
  lib.discoveryVersion++;
  void (async () => {
    try {
      await refreshRoots();
      await facets('genre');
      await facets('artist');
      await showChanges('import completed');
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

export async function startJob(kind: 'scan', root: number | null = null) {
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
    };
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
    const busy =
      lib.loading || lib.loadingWindow || lib.inlineLoading || lib.navigating || lib.liking || lib.synchronizing;
    // A change that lands while the view is busy is picked up once it settles; no push follows it.
    if (busy && lib.page?.revision !== revision) retry = setTimeout(() => void poll(), 700);
    if (lib.page && lib.page.revision !== revision && !busy) {
      await refreshRoots();
      await refreshPlaylists();
      await showChanges('library changed');
      await refreshGenres();
      await facets('artist');
      lib.playerToken++;
    }
    if (next.id && next.state !== 'running' && lib.finishedJob !== next.id) {
      lib.finishedJob = next.id;
      await refreshRoots();
      await facets('genre');
      await facets('artist');
      // The rows were brought up to date above, or will be by the retry when the view is busy.
      if (!lib.page && !lib.loading) await load(true, 'scan completed');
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
