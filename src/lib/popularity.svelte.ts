import { invoke } from '@tauri-apps/api/core';

// An open album's standout tracks (Settings > Library > Show popular tracks). Rust owns the setting, the Deezer match
// and the saved scores, and answers with no marks while the setting is off.
export type Mark = { id: number; place: number; of: number };
type Popularity = { marks: Mark[]; ask: boolean };

/** Bumped when the setting changes, so an album that is already open follows it. */
export const popularTracks = $state({ changes: 0 });

const ask = (key: string, fetch: boolean) =>
  invoke<Popularity>('collection_action', { action: { kind: 'popularity', key, fetch } });

// Albums Deezer could not be asked about (offline, over its limit), so a library that keeps refreshing doesn't retry each time.
const RETRY_MS = 5 * 60_000;
const failed = new Map<string, number>();

/**
 * Shows the saved marks at once, then asks Deezer when there are none or they are old. The short wait skips albums that
 * are only passed by. Returns a cancel function. Errors stay silent: the marks are an extra.
 */
export function loadMarks(key: string, show: (marks: Map<number, Mark>) => void): () => void {
  let alive = true;
  let timer = 0;
  const put = (found: Popularity) => {
    if (alive) show(new Map(found.marks.map((m) => [m.id, m])));
  };
  ask(key, false)
    .then((saved) => {
      put(saved);
      if (!alive || !saved.ask || Date.now() - (failed.get(key) ?? -RETRY_MS) < RETRY_MS) return;
      timer = window.setTimeout(() => {
        ask(key, true)
          .then((found) => {
            failed.delete(key);
            put(found);
          })
          .catch(() => failed.set(key, Date.now()));
      }, 600);
    })
    .catch(() => {});
  return () => {
    alive = false;
    clearTimeout(timer);
  };
}
