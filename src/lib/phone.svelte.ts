// The Phone page's state. Rust finds the phone and does the work (src-tauri/src/device/service.rs); this reads its
// status once at the start and again whenever it says something changed.
import { invoke } from '@tauri-apps/api/core';
import { lib } from './library/store.svelte';
import { DEVICES_CHANGED, onPush } from './push';
import { plural } from './statsFormat';
import { showToast } from './toast.svelte';
import { message } from './types';

export type Source =
  | { kind: 'library' }
  | { kind: 'liked' }
  | { kind: 'playlist'; id: number }
  | { kind: 'genre' | 'artist'; name: string }
  | { kind: 'album'; key: string; name: string; artist: string };
export const sourceKey = (s: Source) =>
  s.kind === 'library' || s.kind === 'liked'
    ? s.kind
    : `${s.kind}:${s.kind === 'playlist' ? s.id : s.kind === 'album' ? s.key : s.name.toLowerCase()}`;
export const sourceName = (s: Source) =>
  s.kind === 'library'
    ? 'Entire library'
    : s.kind === 'liked'
      ? 'Liked tracks'
      : s.kind === 'playlist'
        ? (lib.playlists.find((p) => p.id === s.id)?.name ?? 'Deleted playlist')
        : s.name || `Unknown ${s.kind}`;
/** What tells a genre, artist or album apart from a playlist of the same name. */
export const sourceTag = (s: Source) =>
  s.kind === 'genre' ? 'Genre' : s.kind === 'artist' ? 'Artist' : s.kind === 'album' ? `Album by ${s.artist}` : '';
export type Format = 'opus' | 'vorbis' | 'mp3' | 'aac' | 'original';
export type Settings = { sources: Source[]; format: Format; kbps: number; convertLossy: boolean; folder: string };
/** As `device::FOLDER` in Rust. */
export const DEFAULT_FOLDER = 'Music/Selecta';
export type Changes = {
  add: number;
  /** Whole already, but in the folder chosen before. */
  move: number;
  replace: number;
  remove: number;
  /** Playlist files to write or remove. */
  lists: number;
  keep: number;
  unavailable: number;
  needed: number;
  freed: number;
  short: number;
  used: number;
  free: number;
};
/** The counts of `Changes` that have a list of songs behind them. */
export type Change = 'add' | 'move' | 'replace' | 'remove' | 'lists';
export type Review = {
  /** Not final yet. Until the phone was read, `changes` come from what was copied before. */
  checking: boolean;
  error: string | null;
  tracks: number;
  bytes: number;
  changes: Changes | null;
};
/** One storage of a phone that was connected at least once. */
export type Place = {
  id: number;
  phone: string;
  label: string;
  settings: Settings;
  synced: number;
  files: number;
  /** Set while it is connected. */
  storage: { name: string; free: number; capacity: number } | null;
  review: Review | null;
};
export type SyncJob = {
  target: number;
  state: 'running' | 'stopping' | 'done' | 'cancelled' | 'failed';
  started: number;
  error: string | null;
  phase: 'comparing' | 'waiting' | 'copying' | 'lists' | 'removing';
  /** Folders read, and to read, while comparing. */
  read: number;
  toRead: number;
  last: string;
  copied: number;
  toCopy: number;
  removed: number;
  toRemove: number;
  /** Old copies among those to remove, of songs the sync copies again. */
  old: number;
  /** Playlist files written or removed. */
  lists: number;
  bytes: number;
  total: number;
  failed: [string, string][];
};
type Status = { targets: Place[]; locked: string[]; looking: boolean; job: SyncJob | null };

export const phone = $state<{ status: Status | null; unsaved: { id: number; settings: Settings } | null }>({
  status: null,
  unsaved: null,
});

export const syncing = (job: SyncJob | null | undefined) => job?.state === 'running' || job?.state === 'stopping';
export const pending = (c: Changes | null | undefined) => (c ? c.add + c.move + c.replace + c.remove + c.lists : 0);

export const act = <T = null>(kind: string, data: object = {}) =>
  invoke<T>('device_action', { action: { kind, ...data } });
/** Runs an action; what goes wrong is shown as a message. */
export const attempt = (kind: string, data: object = {}) =>
  act(kind, data).catch((e) => void showToast(message(e), 'warning'));

/** Whether a phone is plugged in, also while it is locked, or a sync is still winding down. */
export const connected = () =>
  !!phone.status &&
  (phone.status.targets.some((t) => t.storage) || phone.status.locked.length > 0 || syncing(phone.status.job));

/** What the tab shows beside its name: how far a sync is, or how many changes wait. */
export function badge(): string {
  const status = phone.status;
  if (!status) return '';
  if (syncing(status.job)) return `${Math.floor(progress(status.job!) * 100)}%`;
  // A storage nothing was ever chosen for has nothing waiting.
  const waiting = status.targets.reduce((n, t) => n + pending(t.storage && t.review?.changes), 0);
  return waiting > 999 ? '999+' : waiting ? String(waiting) : '';
}

/** How far a sync is, from 0 to 1. */
export function progress(job: SyncJob): number {
  const steps = job.toCopy + job.toRemove;
  return steps ? Math.min(1, (job.copied + job.removed + job.failed.length) / steps) : 0;
}

/** What a finished sync did, in one line. */
export function outcome(job: SyncJob): string {
  const did = [
    job.copied && `${plural(job.copied, 'song')} copied`,
    job.removed > job.old && `${plural(job.removed - job.old, 'song')} removed`,
    job.lists && `${plural(job.lists, 'playlist')} updated`,
    job.failed.length && `${job.failed.length.toLocaleString()} could not be copied`,
  ].filter(Boolean);
  if (job.state === 'failed') return job.error ?? 'The sync failed.';
  if (job.state === 'cancelled') return `Stopped${did.length ? `: ${did.join(', ')}` : ''}. Sync again to continue.`;
  return did.length ? `${did.join(', ')}.` : 'Everything was already up to date.';
}

let reading = false;
let again = false;
export async function readPhone() {
  if (reading) {
    again = true;
    return;
  }
  reading = true;
  try {
    do {
      again = false;
      const before = phone.status?.job;
      const next = await invoke<Status>('device_status');
      phone.status = next;
      if (syncing(before) && next.job && !syncing(next.job) && lib.screen !== 'phone')
        showToast(
          `${next.targets.find((t) => t.id === next.job!.target)?.phone ?? 'Phone'}: ${outcome(next.job)}`,
          next.job.state === 'failed' ? 'warning' : 'success'
        );
    } while (again);
  } catch {
    // The page says it has no status; the next push reads again.
  } finally {
    reading = false;
  }
}

/** Saves a storage's choice. The page shows it at once; saves go one after the other, so the last one wins. */
let saving: Promise<void> = Promise.resolve();
export function savePhone(id: number, settings: Settings) {
  const mine = { id, settings };
  phone.unsaved = mine;
  // The proxy, not `mine`, is what the state holds.
  const held = phone.unsaved;
  saving = saving.then(async () => {
    if (phone.unsaved !== held) return;
    await attempt('save', { target: id, settings });
    await readPhone();
    if (phone.unsaved === held) phone.unsaved = null;
  });
}

export function watchPhone(): () => void {
  void readPhone();
  return onPush(DEVICES_CHANGED, () => void readPhone());
}
