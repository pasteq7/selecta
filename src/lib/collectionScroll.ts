// While a programmatic glide runs, windowed loaders must hold off: their scrollTop restore would cancel it mid-flight.
// `count` lets a loader tell whether a glide began after it changed the rows (the glide then already targets the new layout).
export const glide = { active: false, count: 0 };
let settle = 0;
let waiting: (() => void)[] = [];
export function glideSettled() {
  return glide.active ? new Promise<void>((resolve) => waiting.push(resolve)) : Promise.resolve();
}
let finish: { scroller: HTMLElement; done: () => void } | null = null;
function glideUntilEnd(scroller: HTMLElement) {
  // A newer glide replaces the previous one; only its own end releases the loaders.
  if (finish) finish.scroller.removeEventListener('scrollend', finish.done);
  clearTimeout(settle);
  glide.active = true;
  glide.count++;
  const done = () => {
    if (finish?.done !== done) return;
    finish = null;
    clearTimeout(settle);
    scroller.removeEventListener('scrollend', done);
    glide.active = false;
    const resume = waiting;
    waiting = [];
    resume.forEach((resolve) => resolve());
    // Let the loaders catch up once, at the resting position.
    scroller.dispatchEvent(new Event('scroll'));
  };
  finish = { scroller, done };
  scroller.addEventListener('scrollend', done);
  settle = window.setTimeout(done, 1200);
}

const reducedMotion = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

// How far a row sits outside the collection viewport, in viewport heights (0 when it is fully in view).
export function collectionDistance(node: HTMLElement | null) {
  const scroller = node?.closest<HTMLElement>('.results');
  if (!node || !scroller) return Infinity;
  const viewport = scroller.getBoundingClientRect();
  const target = node.getBoundingClientRect();
  const height = Math.max(1, viewport.height);
  if (target.top >= viewport.top + 14 && target.bottom <= viewport.bottom - 14) return 0;
  return Math.max(viewport.top - target.top, target.bottom - viewport.bottom, 0) / height;
}

// Geometry is measured after album layout settles and converted from zoomed CSS pixels.
// `nudge` moves only as far as needed to bring the row in with a little room; otherwise the row is centred.
export function revealCollection(
  node: HTMLElement | null,
  context?: HTMLElement | null,
  how: { nudge?: boolean; instant?: boolean; start?: boolean } = {}
) {
  const scroller = node?.closest<HTMLElement>('.results');
  if (!node || !scroller) return;
  const viewport = scroller.getBoundingClientRect();
  const target = node.getBoundingClientRect();
  const upper = context?.getBoundingClientRect().top ?? target.top;
  const scale = viewport.height / Math.max(1, scroller.clientHeight);
  const fits = target.bottom - upper <= viewport.height - 28;
  // Nudging (next/previous) keeps the track itself in view; it must not pull back up to the album top.
  const top = fits && !how.nudge ? upper : target.top;
  if (top >= viewport.top + 14 && target.bottom <= viewport.bottom - 14) return;
  let delta: number;
  if (how.nudge) {
    const room = Math.min(56 * scale, viewport.height / 4);
    delta =
      top < viewport.top + 14 || target.bottom - top > viewport.height - 2 * room
        ? top - (viewport.top + room)
        : target.bottom - (viewport.bottom - room);
  } else if (how.start && !fits) {
    // Too tall to show whole: open at the start (cover/header) instead of the middle of the tracklist.
    delta = upper - (viewport.top + Math.min(56 * scale, viewport.height / 8));
  } else delta = (top + target.bottom) / 2 - (viewport.top + viewport.bottom) / 2;
  if (Math.abs(delta) <= 1) return;
  // Glide over short distances; jump when far so bounded row replacement never fights a long smooth scroll.
  const near = !how.instant && Math.abs(delta) <= viewport.height * 1.5 && !reducedMotion();
  if (near) glideUntilEnd(scroller);
  scroller.scrollTo({ top: scroller.scrollTop + delta / scale, behavior: near ? 'smooth' : 'instant' });
}

// Slide the playing highlight from the previous row to the new one instead of switching it in place.
// Each row paints its own highlight offset toward the other, so colours stay whatever the row's theme says.
export function slideHighlight(from: Element | null, to: Element | null) {
  if (!(from instanceof HTMLElement) || !(to instanceof HTMLElement) || from === to || !from.isConnected) return;
  const scroller = to.closest<HTMLElement>('.results');
  if (!scroller || reducedMotion()) return;
  const viewport = scroller.getBoundingClientRect();
  const a = from.getBoundingClientRect(),
    b = to.getBoundingClientRect();
  if (Math.abs(b.top - a.top) > viewport.height) return;
  const color = getComputedStyle(to).backgroundColor;
  if (!color || color === 'transparent' || /rgba\(.*,\s*0\)$/.test(color)) return;
  const scale = viewport.height / Math.max(1, scroller.clientHeight);
  const dy = (b.top - a.top) / scale;
  const paint = {
    backgroundColor: 'transparent',
    backgroundImage: `linear-gradient(${color}, ${color})`,
    backgroundRepeat: 'no-repeat',
  };
  const timing = { duration: 240, easing: 'cubic-bezier(0.3, 0.7, 0.2, 1)' };
  to.animate(
    [
      { ...paint, backgroundPosition: `0px ${-dy}px` },
      { ...paint, backgroundPosition: '0px 0px' },
    ],
    timing
  );
  from.animate(
    [
      { ...paint, backgroundPosition: '0px 0px' },
      { ...paint, backgroundPosition: `0px ${dy}px` },
    ],
    timing
  );
}

// A still copy of the list laid exactly over it, for the old view to stay up while the real list moves underneath.
// It loses the `results` class and ids so nothing that looks up the live list or its rows ever finds the copy.
function freeze(scroller: HTMLElement) {
  const copy = scroller.cloneNode(true) as HTMLElement;
  copy.classList.remove('results', 'loading');
  copy.removeAttribute('id');
  copy.querySelectorAll('[id]').forEach((node) => node.removeAttribute('id'));
  copy.inert = true;
  copy.setAttribute('aria-hidden', 'true');
  Object.assign(copy.style, {
    position: 'absolute',
    top: `${scroller.offsetTop}px`,
    left: `${scroller.offsetLeft}px`,
    width: `${scroller.offsetWidth}px`,
    height: `${scroller.offsetHeight}px`,
    margin: '0',
    overflow: 'hidden',
    scrollbarGutter: 'stable',
    pointerEvents: 'none',
    transition: 'none',
  });
  scroller.after(copy);
  copy.scrollTop = scroller.scrollTop;
  copy.scrollLeft = scroller.scrollLeft;
  return copy;
}

let crossing = 0;
let cover: HTMLElement | null = null;
// Far jumps keep the old view up while the list moves behind it, then cross-fade straight to the new place,
// each drifting along the travel direction, so the eye never sees rows race past, windows being replaced, or an empty list.
export async function fadeThrough(scroller: HTMLElement | null, down: boolean, move: () => Promise<void>) {
  if (!scroller || reducedMotion()) return move();
  const run = ++crossing;
  const drift = down ? 10 : -10;
  // A newer jump replaces an older one still in flight: its copy goes, and only the newest one fades in.
  cover?.remove();
  const still = (cover = freeze(scroller));
  const hide = scroller.animate([{ opacity: 0 }, { opacity: 0 }], { duration: 1, fill: 'forwards' });
  try {
    await move();
  } finally {
    if (run === crossing) {
      scroller.animate(
        [
          { opacity: 0, transform: `translateY(${drift}px)` },
          { opacity: 1, transform: 'none' },
        ],
        {
          duration: 240,
          easing: 'cubic-bezier(0.2, 0.8, 0.2, 1)',
        }
      );
      const out = still.animate(
        [
          { opacity: 1, transform: 'none' },
          { opacity: 0, transform: `translateY(${-drift}px)` },
        ],
        { duration: 200, easing: 'ease-in', fill: 'forwards' }
      );
      void out.finished
        .catch(() => {})
        .then(() => {
          still.remove();
          if (cover === still) cover = null;
        });
    }
    hide.cancel();
  }
}
import type { DiscBoundary } from './types';

export const discHeadingHeight = (index: number) => (index === 0 ? 24 : 44);
export function albumSpaceBefore(index: number, discs: DiscBoundary[]) {
  return index * 35 + discs.reduce((height, disc, at) => height + (disc.offset < index ? discHeadingHeight(at) : 0), 0);
}
export function albumRowTop(index: number, discs: DiscBoundary[]) {
  return (
    albumSpaceBefore(index, discs) +
    discs.reduce((height, disc, at) => height + (disc.offset === index ? discHeadingHeight(at) : 0), 0)
  );
}
export function albumIndexAt(y: number, total: number, discs: DiscBoundary[]) {
  if (!discs.length) return Math.max(0, Math.min(total - 1, Math.floor(y / 35)));
  let headers = 0;
  for (let at = 0; at < discs.length; at++) {
    const disc = discs[at];
    headers += discHeadingHeight(at);
    const top = disc.offset * 35 + headers;
    if (y < top + disc.count * 35)
      return disc.offset + Math.max(0, Math.min(disc.count - 1, Math.floor((y - top) / 35)));
  }
  return total - 1;
}
