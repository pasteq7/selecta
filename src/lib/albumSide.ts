// Gaps above and below the cover while it sticks.
const COVER_MARGIN = 32;

// Lays out an open album as it scrolls: measures the space under the cover and tracks how far the album is scrolled.
// `data-short`: the collection is too low to hold the whole cover, so it scrolls away instead of sticking.
// `data-past`: the album's own heading has scrolled off the top, so the compact header stands in for it.
// `--fade-top` on the rows: where the compact header sits, so the rows can fade out before they reach it.
// `--reflection-shown`/`--reflection-fade`: how much of the reflection fits under the cover before the end of the
// album, so the cover follows the tracks to their real bottom while its reflection fades away.
export function albumSide(node: HTMLElement) {
  const scroller = node.closest<HTMLElement>('.results');
  let frame = 0;
  let room = 0;
  const measure = () => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      const art = node.querySelector<HTMLElement>('.expanded-art');
      const rows = node.querySelector<HTMLElement>('.track-rows');
      const tracks = node.querySelector<HTMLElement>('.album-tracks');
      // Measure the actual disclosed rows, rather than assuming a track count or font size.
      room =
        art && rows && tracks && rows.offsetHeight > art.offsetHeight + 12 && !node.classList.contains('compact')
          ? Math.max(0, Math.min(art.offsetHeight * 0.6, tracks.offsetHeight - art.offsetHeight - 12))
          : 0;
      node.style.setProperty('--reflection-height', `${room}px`);
      node.dataset.reflection = String(room > 0 && !!node.querySelector('.expanded-art img'));
      node.dataset.short = String(!!art && !!scroller && scroller.clientHeight < art.offsetHeight + COVER_MARGIN);
      fade();
    });
  };
  // Read on every scroll frame, so the fade follows the header, also as the end of the album pushes it off.
  let fading = 0;
  const fade = () => {
    cancelAnimationFrame(fading);
    fading = requestAnimationFrame(() => {
      const bar = node.querySelector<HTMLElement>('.album-bar');
      const rows = node.querySelector<HTMLElement>('.track-rows');
      if (bar && rows) {
        const box = rows.getBoundingClientRect();
        const scale = box.height / Math.max(1, rows.offsetHeight) || 1;
        rows.style.setProperty('--fade-top', `${(bar.getBoundingClientRect().top - box.top) / scale}px`);
      }
      // The reflection hangs below the cover without taking room, so the stuck cover runs on to the end of the
      // album; whatever of it would reach past that end is cut off, and it fades out as the gap closes.
      const art = node.querySelector<HTMLElement>('.expanded-art');
      const side = node.querySelector<HTMLElement>('.album-summary');
      if (art && side) {
        const box = art.getBoundingClientRect();
        const scale = box.height / Math.max(1, art.offsetHeight) || 1;
        const shown = Math.max(0, Math.min(room, (side.getBoundingClientRect().bottom - box.bottom) / scale - 12));
        node.style.setProperty('--reflection-shown', `${shown}px`);
        node.style.setProperty('--reflection-fade', String(room > 0 ? shown / room : 0));
      }
    });
  };
  scroller?.addEventListener('scroll', fade, { passive: true });
  const sizes = new ResizeObserver(() => {
    measure();
    fade();
  });
  const observe = () => {
    sizes.disconnect();
    sizes.observe(node);
    if (scroller) sizes.observe(scroller);
    node.querySelectorAll('.expanded-art,.track-rows,.album-tracks').forEach((element) => sizes.observe(element));
    measure();
    fade();
  };
  const changes = new MutationObserver(observe);
  changes.observe(node, { childList: true, subtree: true });
  observe();
  // The area reaches far below the collection, so the title only counts as gone above it, also after a jump
  // straight from above the album to deep inside it.
  const heading = new IntersectionObserver(
    (entries) => (node.dataset.past = String(!entries[entries.length - 1].isIntersecting)),
    { root: scroller, rootMargin: '0px 0px 1000000px 0px' }
  );
  const title = node.querySelector('.album-heading h2');
  if (title) heading.observe(title);
  return {
    destroy() {
      cancelAnimationFrame(frame);
      cancelAnimationFrame(fading);
      scroller?.removeEventListener('scroll', fade);
      sizes.disconnect();
      changes.disconnect();
      heading.disconnect();
    },
  };
}
