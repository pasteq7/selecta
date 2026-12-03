import { flushSync } from 'svelte';

// Opening or closing an album in the grid runs as a view transition: the cover flies from its tile into the open
// band's artwork (and back), while the rest of the page carries on live underneath, so the band still slides open.
// Only one element carries the `album-art` name at a time. The collection scroller is named too and holds the cover's
// group, so the flight is clipped to it and never passes over the title bar or player bar. Styles live in base.css. Skipped with reduced motion,
// while another transition runs, or where the API is missing.
type StartViewTransition = (update: () => Promise<void>) => { finished: Promise<void>; ready: Promise<void> };
let running = false;

export function albumMorph(from: HTMLElement | null, to: () => HTMLElement | null | undefined, update: () => void) {
  const start = (document as Document & { startViewTransition?: StartViewTransition }).startViewTransition;
  if (!start || running || !from || matchMedia('(prefers-reduced-motion: reduce)').matches) {
    update();
    return;
  }
  running = true;
  const root = document.documentElement;
  root.dataset.morph = 'album';
  const scroller = from.closest<HTMLElement>('.results');
  if (scroller) scroller.style.viewTransitionName = 'album-scroller';
  const name = (el: HTMLElement, on: boolean) => {
    el.style.viewTransitionName = on ? 'album-art' : '';
    el.style.setProperty('view-transition-group', on && scroller ? 'album-scroller' : '');
  };
  name(from, true);
  let target: HTMLElement | null | undefined = null;
  const transition = start.call(document, async () => {
    name(from, false);
    flushSync(update);
    target = to();
    if (target) name(target, true);
  });
  // A skipped transition (window hidden, another one started) rejects `ready`; the update has still run.
  transition.ready.catch(() => {});
  void transition.finished.finally(() => {
    running = false;
    name(from, false);
    if (target) name(target, false);
    if (scroller) scroller.style.viewTransitionName = '';
    if (root.dataset.morph === 'album') delete root.dataset.morph;
  });
}
