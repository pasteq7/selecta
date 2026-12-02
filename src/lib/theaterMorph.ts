import { flushSync } from 'svelte';
import { largestCachedArtwork } from './thumbnails';

// Entering or leaving Theater runs as a view transition: the player bar cover and the Theater cover share the
// `theater-cover` name, so the cover grows into Theater (and shrinks back), while the rest cross-fades.
// Styles live in base.css. Skipped with reduced motion or where the API is missing.
type StartViewTransition = (update: () => Promise<void>) => { finished: Promise<void> };
let running = false;

// While the update callback runs the page does not render, so Theater's own cover (loaded through observers at
// its larger size) cannot appear in time for the new snapshot. The player bar's already-loaded image is lent to
// Theater as a backdrop (`--theater-seed`) until its own image covers it.
let seedTimer = 0;
// Set on <body>, not <html>: artwork re-measures on every <html> style change.
function seedCover() {
  const root = document.body;
  const img = document.querySelector<HTMLImageElement>('.player-bar .art img');
  clearTimeout(seedTimer);
  // Prefer the large size the player bar prefetched for Theater over the small bar image.
  const key = img?.currentSrc.match(/([a-f0-9]{64})\/\d+$/)?.[1];
  const src = (key && largestCachedArtwork(key)) || img?.currentSrc;
  if (src) root.style.setProperty('--theater-seed', `url("${src.replace(/"/g, '%22')}")`);
  else root.style.removeProperty('--theater-seed');
  seedTimer = window.setTimeout(() => root.style.removeProperty('--theater-seed'), 3000);
}

export function theaterMorph(entering: boolean, update: () => void) {
  const start = (document as Document & { startViewTransition?: StartViewTransition }).startViewTransition;
  if (!start || running || matchMedia('(prefers-reduced-motion: reduce)').matches) {
    update();
    return;
  }
  running = true;
  const root = document.documentElement;
  root.dataset.morph = entering ? 'enter' : 'exit';
  if (entering) seedCover();
  const transition = start.call(document, async () => {
    flushSync(update);
  });
  void transition.finished.finally(() => {
    running = false;
    delete root.dataset.morph;
  });
}
