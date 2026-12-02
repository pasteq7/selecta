import { invoke } from '@tauri-apps/api/core';

export type LyricsLine = { ms: number; text: string };
export type Lyrics = {
  trackId: number;
  source: 'file' | 'tag' | 'online' | 'none';
  synced: boolean;
  lines: LyricsLine[];
  /** LRCLIB could be asked about this track (artist and title known). */
  searchable: boolean;
};

// The Library setting "Find lyrics online", shared by Theater, track details and Settings. null = not read yet.
export const onlineLyrics = $state<{ on: boolean | null }>({ on: null });
let reading = false;
export function readOnlineLyrics() {
  if (onlineLyrics.on !== null || reading) return;
  reading = true;
  invoke<{ onlineLyrics: boolean }>('collection_action', { action: { kind: 'settings' } })
    .then((info) => (onlineLyrics.on = info.onlineLyrics))
    .catch(() => {})
    .finally(() => (reading = false));
}
export async function setOnlineLyrics(enabled: boolean) {
  await invoke('collection_action', { action: { kind: 'onlineLyrics', enabled } });
  onlineLyrics.on = enabled;
  clearLyricsCache();
}

function loadOpen() {
  try {
    return localStorage.getItem('selecta.theaterLyrics') === '1';
  } catch {
    return false;
  }
}

// Theater's lyrics panel; remembered so people who like lyrics keep them on.
export const lyricsView = $state({ open: loadOpen() });

export function setLyricsOpen(open: boolean) {
  lyricsView.open = open;
  try {
    localStorage.setItem('selecta.theaterLyrics', open ? '1' : '0');
  } catch {
    /* private mode: the choice lasts for this session */
  }
}

// Lyrics are read from disk on demand; keep the last few so track changes and reopening are instant.
const cache = new Map<number, Promise<Lyrics>>();
// Answers already in, readable at once so a view can lay itself out on its first frame.
const known = new Map<number, Lyrics>();
export const peekLyrics = (id: number) => known.get(id);
export function fetchLyrics(id: number, fresh = false): Promise<Lyrics> {
  let hit = fresh ? undefined : cache.get(id);
  if (!hit) {
    hit = invoke<Lyrics>('track_lyrics', { id });
    hit.then((l) => known.set(id, l)).catch(() => cache.delete(id));
    cache.delete(id);
    cache.set(id, hit);
    while (cache.size > 40) {
      const old = cache.keys().next().value!;
      cache.delete(old);
      known.delete(old);
    }
  }
  return hit;
}

// Turning online lookup on or off changes what an empty answer means.
export const clearLyricsCache = () => (cache.clear(), known.clear());

/** Index of the line playing at `ms` (the last line that has started), or -1 before the first. */
export function lineAt(lines: LyricsLine[], ms: number) {
  let lo = 0,
    hi = lines.length - 1,
    found = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (lines[mid].ms <= ms) {
      found = mid;
      lo = mid + 1;
    } else hi = mid - 1;
  }
  return found;
}
