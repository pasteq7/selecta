import { invoke } from '@tauri-apps/api/core';

// A cover's dominant colour, computed and stored by Rust. Artwork keys are content hashes, so an answer never goes
// stale. Asked for as soon as a cover is pressed, so the album opens in its own colour from the first frame.
const known = new Map<string, string | null>();
const asking = new Map<string, Promise<string | null>>();

/** The colour if it is already here: null when the cover has none, undefined when it has not been asked for. */
export const knownColor = (key: string) => known.get(key);

export function albumColor(key: string): Promise<string | null> {
  const ready = known.get(key);
  if (ready !== undefined) return Promise.resolve(ready);
  let asked = asking.get(key);
  if (!asked) {
    asked = invoke<string | null>('collection_action', { action: { kind: 'palette', key } })
      .then((color) => {
        known.set(key, color);
        return color;
      })
      .finally(() => asking.delete(key));
    asking.set(key, asked);
  }
  return asked;
}
