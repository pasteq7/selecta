// Albums added, removed or moved by a library refresh: remember where every tile is before the rows change, then play
// the difference. Tiles that stay in their row or column glide to their new place, tiles that wrap to another row fade
// in there (they would otherwise fly across the grid), and new albums fade in.
const timing = { duration: 280, easing: 'cubic-bezier(0.2, 0.8, 0.2, 1)' };
type Place = { left: number; top: number };

/** Call before the rows change; call the returned function once they have, with the scroll position already restored. */
export function albumArrivals(scroller: HTMLElement): () => void {
  const tiles = () => Array.from(scroller.querySelectorAll<HTMLElement>('.album-cover'));
  const before = new Map<string, Place>();
  for (const tile of tiles()) before.set(tile.dataset.key!, tile.getBoundingClientRect());
  const openBand = () => scroller.querySelector<HTMLElement>('.album-band');
  const band = openBand();
  const bandTop = band?.getBoundingClientRect().top ?? 0;
  return () => {
    if (!before.size || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const view = scroller.getBoundingClientRect();
    const scale = view.height / Math.max(1, scroller.offsetHeight);
    const seen = (top: number, height: number) => top + height > view.top && top < view.bottom;
    // Measure everything first: starting an animation moves its tile.
    const moves = tiles().map((tile) => ({ tile, rect: tile.getBoundingClientRect() }));
    const bandRect = band && openBand() === band ? band.getBoundingClientRect() : null;
    for (const { tile, rect } of moves) {
      const from = before.get(tile.dataset.key!);
      if (!from) {
        if (seen(rect.top, rect.height))
          tile.animate(
            [
              { opacity: 0, transform: 'scale(0.94)' },
              { opacity: 1, transform: 'none' },
            ],
            { ...timing, duration: 360 }
          );
        continue;
      }
      const dx = from.left - rect.left;
      const dy = from.top - rect.top;
      if (Math.abs(dx) < 0.5 && Math.abs(dy) < 0.5) continue;
      if (!seen(rect.top, rect.height) && !seen(from.top, rect.height)) continue;
      if (Math.abs(dx) >= 0.5 && Math.abs(dy) >= 0.5) tile.animate([{ opacity: 0 }, { opacity: 1 }], timing);
      else tile.animate([{ transform: `translate(${dx / scale}px, ${dy / scale}px)` }, { transform: 'none' }], timing);
    }
    const shift = bandRect ? bandTop - bandRect.top : 0;
    if (band && Math.abs(shift) >= 0.5)
      band.animate([{ transform: `translateY(${shift / scale}px)` }, { transform: 'none' }], timing);
  };
}
