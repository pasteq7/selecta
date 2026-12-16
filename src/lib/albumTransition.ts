import { cubicInOut, cubicOut } from 'svelte/easing';
import type { TransitionConfig } from 'svelte/transition';

// Opening an album uncovers its band from the row down; closing covers it again. The band is at its final size
// throughout and moves as one piece: a negative margin holds the rows below against its visible edge, a clip hides the
// rest, and it fades as a whole, so nothing inside shows through, shifts or arrives on its own. Switching between open
// albums keeps the band, so this does not play (see switchAlbum in AlbumGrid).
const OPEN = 260;
const CLOSE = 220;
/** How far a band's notch reaches above it, with room to spare: a clip has to leave it in. */
export const NOTCH = 12;

// Returns a function, so opening and closing can differ while Svelte still reverses one into the other midway.
type Directed = (options?: { direction: 'in' | 'out' }) => TransitionConfig;

// `still`: no motion, and not deferred either: the band is gone by the time the rows around it are measured and held in
// place (a window swap). `gap`: the grid's row gap. The band's row brings one of its own at once; `--fold` (on the rows
// below) takes it up.
export function unfold(
  node: HTMLElement,
  { still, gap }: { still: boolean; gap: number }
): Directed | TransitionConfig {
  const grid = node.parentElement!;
  if (still) {
    grid.style.removeProperty('--fold');
    return { duration: 0 };
  }
  const height = node.offsetHeight + parseFloat(getComputedStyle(node).marginTop);
  return ({ direction } = { direction: 'in' }) => ({
    duration: direction === 'in' ? OPEN : CLOSE,
    easing: direction === 'in' ? cubicOut : cubicInOut,
    css: (t, u) => `margin-bottom: ${-u * height}px; clip-path: inset(${-NOTCH}px 0 ${u * height}px 0); opacity: ${t}`,
    tick: (t, u) => {
      if (t === 1) grid.style.removeProperty('--fold');
      else grid.style.setProperty('--fold', `0 ${-u * gap}px`);
    },
  });
}
