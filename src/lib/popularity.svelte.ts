import { invoke } from '@tauri-apps/api/core';

// How popular an open album's tracks are (Settings > Library > Show popular tracks). Rust owns the setting, the Deezer
// match and the saved scores, and answers with no tracks while the setting is off.
/** `level` is the bar's length (0 to 1); `top` marks the album's standouts. */
export type Score = { id: number; place: number; of: number; level: number; top: boolean };
type Popularity = { on: boolean; tracks: Score[]; ask: boolean };
export type PopularityStyle = 'top' | 'bars';

const STYLE = 'selecta.popularityStyle';
/**
 * `on` is the setting as last answered by Rust: rows keep room for the scores while it is on. `changes` is bumped when
 * the setting changes, so an album that is already open follows it.
 */
export const popularTracks = $state<{ on: boolean; changes: number; style: PopularityStyle }>({
  on: false,
  changes: 0,
  style: localStorage.getItem(STYLE) === 'bars' ? 'bars' : 'top',
});
export function setPopularityStyle(style: PopularityStyle) {
  popularTracks.style = style;
  localStorage.setItem(STYLE, style);
}

const ask = async (key: string, fetch: boolean) => {
  const found = await invoke<Popularity>('collection_action', { action: { kind: 'popularity', key, fetch } });
  popularTracks.on = found.on;
  return found;
};

// The saved scores of the album being pressed, so they are here when its tracks are. Used once, and only while recent.
const WARM_MS = 10_000;
let warmed: { key: string; at: number; saved: Promise<Popularity> } | null = null;
const isWarm = (key: string) => warmed?.key === key && Date.now() - warmed.at < WARM_MS;
/** Asks for an album's saved scores ahead of opening it. Never asks Deezer. */
export function warmScores(key: string) {
  if (isWarm(key)) return;
  warmed = { key, at: Date.now(), saved: ask(key, false) };
  warmed.saved.catch(() => {});
}
function savedScores(key: string) {
  const saved = isWarm(key) ? warmed!.saved : ask(key, false);
  warmed = null;
  return saved;
}

// Albums Deezer could not be asked about (offline, over its limit), so a library that keeps refreshing doesn't retry each time.
const RETRY_MS = 5 * 60_000;
const failed = new Map<string, number>();

// Scores this long after the tracks count as late: they ease in instead of being there from the first frame.
const LATE_MS = 120;
const ARRIVAL_MS = 800;

/** The open album's scores by track id. */
export class AlbumScores {
  byTrack = $state.raw(new Map<number, Score>());
  /** True while late scores ease in; rows scrolled in afterwards show theirs at once. */
  arriving = $state(false);
  #key = '';

  /**
   * Shows the saved scores at once, then asks Deezer when there are none or they are old. The short wait skips albums
   * that are only passed by. Returns a cancel function. Errors stay silent: the scores are an extra.
   */
  load(key: string): () => void {
    const began = performance.now();
    let alive = true;
    let timer = 0;
    let settle = 0;
    const put = (found: Popularity) => {
      if (!alive) return;
      // Scores already on screen are only updated: their bars slide instead of growing again.
      const first = this.#key !== key || !this.byTrack.size;
      this.#key = key;
      this.arriving = first && performance.now() - began > LATE_MS;
      if (this.arriving) settle = window.setTimeout(() => (this.arriving = false), ARRIVAL_MS);
      this.byTrack = new Map(found.tracks.map((t) => [t.id, t]));
    };
    savedScores(key)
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
      this.arriving = false;
      clearTimeout(timer);
      clearTimeout(settle);
    };
  }
}
