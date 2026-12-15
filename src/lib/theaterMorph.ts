import { flushSync } from 'svelte';

// Entering or leaving Theater runs as a view transition: the player bar cover and the Theater cover share the
// `theater-cover` name, so the cover grows into Theater (and shrinks back), while the rest cross-fades.
// Styles live in base.css. Skipped with reduced motion or where the API is missing.
type StartViewTransition = (update: () => Promise<void>) => { finished: Promise<void> };
let running = false;

// Leaving Theater, the cover shrinks back into the playing album's open cover (`data-theater-cover`, set by
// AlbumGrid) when at least half of it shows in its collection; otherwise into the player bar. Theater is an overlay,
// so the library under it keeps its layout and the check holds for the frame Theater leaves.
function landingCover() {
  for (const el of document.querySelectorAll<HTMLElement>('[data-theater-cover]')) {
    if (!el.checkVisibility()) continue;
    const box = el.getBoundingClientRect();
    const view = el.closest('.results')?.getBoundingClientRect();
    if (!view || !box.height) continue;
    const top = Math.max(box.top, view.top, 0);
    const bottom = Math.min(box.bottom, view.bottom, innerHeight);
    if (bottom - top >= box.height / 2) return el;
  }
  return null;
}

// `from`: another cover to grow from instead of the player bar's, such as an open album's. While another cover
// carries the name, base.css keeps the player bar's out of the transition.
export function theaterMorph(entering: boolean, update: () => void, from?: HTMLElement | null) {
  const start = (document as Document & { startViewTransition?: StartViewTransition }).startViewTransition;
  if (!start || running || matchMedia('(prefers-reduced-motion: reduce)').matches) {
    update();
    return;
  }
  running = true;
  const root = document.documentElement;
  root.dataset.morph = entering ? 'enter' : 'exit';
  let album = entering ? (from ?? null) : null;
  if (album) {
    root.dataset.coverFrom = 'album';
    album.style.viewTransitionName = 'theater-cover';
  }
  const transition = start.call(document, async () => {
    // Only one element may carry the name in each snapshot: entering, Theater's cover takes it over.
    if (album) album.style.viewTransitionName = '';
    flushSync(update);
    if (entering) return;
    album = landingCover();
    if (album) {
      root.dataset.coverFrom = 'album';
      album.style.viewTransitionName = 'theater-cover';
    }
  });
  void transition.finished.finally(() => {
    running = false;
    delete root.dataset.morph;
    delete root.dataset.coverFrom;
    if (album) album.style.viewTransitionName = '';
  });
}
