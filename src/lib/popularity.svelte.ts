import { invoke } from '@tauri-apps/api/core';

// How popular an open album's tracks are (Settings > Library > Show popular tracks). Rust owns the setting, the Deezer
// match and the saved scores, and answers with no tracks while the setting is off.
/** `level` is the bar's length (0 to 1); `top` marks the album's standouts. */
export type Score = { id: number; place: number; of: number; level: number; top: boolean };
type Popularity = { tracks: Score[]; ask: boolean };
export type PopularityStyle = 'top' | 'bars';

const STYLE = 'selecta.popularityStyle';
/** `changes` is bumped when the setting changes, so an album that is already open follows it. */
export const popularTracks = $state<{ changes: number; style: PopularityStyle }>({
  changes: 0,
  style: localStorage.getItem(STYLE) === 'bars' ? 'bars' : 'top',
});
export function setPopularityStyle(style: PopularityStyle) {
  popularTracks.style = style;
  localStorage.setItem(STYLE, style);
}

const ask = (key: string, fetch: boolean) =>
  invoke<Popularity>('collection_action', { action: { kind: 'popularity', key, fetch } });

// Albums Deezer could not be asked about (offline, over its limit), so a library that keeps refreshing doesn't retry each time.
const RETRY_MS = 5 * 60_000;
const failed = new Map<string, number>();

/**
 * Shows the saved scores at once, then asks Deezer when there are none or they are old. The short wait skips albums that
 * are only passed by. Returns a cancel function. Errors stay silent: the scores are an extra.
 */
export function loadScores(key: string, show: (scores: Map<number, Score>) => void): () => void {
  let alive = true;
  let timer = 0;
  const put = (found: Popularity) => {
    if (alive) show(new Map(found.tracks.map((t) => [t.id, t])));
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
