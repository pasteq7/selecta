import { invoke } from '@tauri-apps/api/core';
import { message, type Filter, type Page, type Group, type GroupFilter, type Session } from '../types';
import { lib } from './store.svelte';
import { libRequest, request, scope } from './browse';

export function like(id: number, liked: boolean) {
  return setPersonal(id, { kind: 'like', id, liked });
}

/** Sets a track's rating: 1–5 stars, or 0 to clear it. */
export function rate(id: number, rating: number) {
  return setPersonal(id, { kind: 'rate', id, rating: Math.max(0, Math.min(5, Math.round(rating))) });
}

/** Saves a like or rating and patches the track in place wherever it is shown; false if it failed. */
async function setPersonal(id: number, action: Record<string, unknown>): Promise<boolean> {
  lib.liking++;
  lib.windowGeneration++;
  lib.loadingWindow = false;
  lib.movingWindow = false;
  lib.windowError = '';
  try {
    const result = await invoke<{ track: import('../types').Track; revision: number }>('collection_action', {
      action,
    });
    lib.playerToken++;
    if (lib.page) {
      lib.page = {
        ...lib.page,
        revision: result.revision === lib.page.revision + 1 ? result.revision : lib.page.revision,
        tracks: lib.page.tracks.map((track) => (track.id === id ? result.track : track)),
      };
    }
    if (lib.inline)
      lib.inline = {
        ...lib.inline,
        revision: result.revision === lib.inline.revision + 1 ? result.revision : lib.inline.revision,
        tracks: lib.inline.tracks.map((track) => (track.id === id ? result.track : track)),
      };
    lib.recent?.patch(result.track);
    return true;
  } catch (e) {
    lib.error = message(e);
    return false;
  } finally {
    lib.liking--;
    lib.pumpWindow?.();
  }
}

let playRequest = 0;

/** Like `play`, this doesn't lock the UI: a clicked track becomes current at once and the newest request wins. */
export function playFilter(
  patch: Partial<Filter>,
  label: string,
  options: { shuffle?: boolean; startId?: number | null } = {}
) {
  return playLabelled(label, options.startId ?? null, {
    request: libRequest(patch),
    shuffle: options.shuffle ?? false,
  });
}

/** Plays a Recent list as the screen shows it, from `startId`. */
export function playRecent(list: 'played' | 'liked', startId: number) {
  return playLabelled(list === 'played' ? 'Recently played' : 'Recently liked', startId, {
    request: libRequest({}),
    shuffle: false,
    recent: list,
  });
}

async function playLabelled(label: string, startId: number | null, args: Record<string, unknown>) {
  if (lib.busy) return;
  const mine = ++playRequest;
  const previous = lib.currentId;
  lib.error = '';
  if (startId !== null) lib.currentId = startId;
  try {
    const result = await invoke<Session>('play_library', { ...args, startId });
    if (mine !== playRequest) return;
    lib.currentId = result.current?.id ?? null;
    lib.playerModes = { shuffled: result.shuffled, repeat: result.repeat };
    lib.playerToken++;
    // A pick that joined the queue says nothing: the label and count would describe the album, not the queue.
    if (!result.queueKept)
      lib.notice = `${label} · ${result.selectionCount.toLocaleString()} ${result.selectionCount === 1 ? 'track' : 'tracks'}${result.shuffled ? ' · shuffled' : ''}.`;
  } catch (e) {
    if (mine !== playRequest) return;
    if (startId !== null) lib.currentId = previous;
    lib.error = message(e);
    lib.playerToken++;
  }
}

export async function enqueueFilter(patch: Partial<Filter>) {
  try {
    await invoke('enqueue_library', { request: libRequest(patch) });
    lib.playerToken++;
    lib.notice = 'Music added to your queue.';
  } catch (e) {
    lib.error = message(e);
  }
}

export async function revealFolder(id: number) {
  try {
    await invoke('collection_action', { action: { kind: 'reveal', id } });
  } catch (e) {
    lib.error = message(e);
  }
}

export async function revealGroupFolder(group: Group, albumScope = false) {
  try {
    const req = request(albumScope ? { kind: 'album', key: group.key } : scope(group), 0, null);
    req.view = 'tracks';
    req.limit = 1;
    const rows = await invoke<Page>('browse_library', { request: req });
    if (rows.tracks[0]) await revealFolder(rows.tracks[0].id);
  } catch (e) {
    lib.error = message(e);
  }
}

export async function enqueue(id: number | null = null, group: GroupFilter | null = null) {
  try {
    if (id !== null) await invoke('enqueue_track', { id });
    else await invoke('enqueue_library', { request: request(group, 0, null) });
    lib.playerToken++;
    lib.notice = 'Music added to your queue.';
  } catch (e) {
    lib.error = message(e);
  }
}

/** Starts playback without blocking the UI: the clicked track becomes current at once and the native side catches up. */
export async function play(shuffle = false, startId: number | null = null, group: GroupFilter | null = null) {
  const mine = ++playRequest;
  const previous = lib.currentId;
  lib.error = '';
  if (startId !== null) lib.currentId = startId;
  try {
    const result = await invoke<Session>('play_library', { request: request(group, 0, null), shuffle, startId });
    if (mine !== playRequest) return;
    lib.currentId = result.current?.id ?? null;
    lib.playerToken++;
    // Playback itself is the feedback; only confirm an explicit shuffle of the whole selection.
    if (shuffle && startId === null) lib.notice = `${result.selectionCount.toLocaleString()} matching tracks shuffled.`;
  } catch (e) {
    if (mine !== playRequest) return;
    if (startId !== null) lib.currentId = previous;
    lib.error = message(e);
    lib.playerToken++;
  }
}
