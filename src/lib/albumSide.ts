// Room for the small title under the cover, plus the gaps above and below the pair while they stick.
const TITLE_SPACE = 88;

// Lays out the left side of an open album: measures the space under the cover and tracks how far the album is scrolled.
// `data-room`: the tracklist outgrows the cover, so there is space beside it for the reflection and the small title.
// `data-short`: the collection is too low to hold the whole cover and title, so only the title sticks.
// `data-past`: the album's own heading has scrolled off the top, so the small title stands in for it.
export function albumSide(node: HTMLElement) {
  const scroller = node.closest<HTMLElement>('.results');
  let frame = 0;
  const measure = () => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      const art = node.querySelector<HTMLElement>('.expanded-art');
      const rows = node.querySelector<HTMLElement>('.track-rows');
      const tracks = node.querySelector<HTMLElement>('.album-tracks');
      // Measure the actual disclosed rows, rather than assuming a track count or font size.
      const room =
        art && rows && tracks && rows.offsetHeight > art.offsetHeight + 12 && !node.classList.contains('compact')
          ? Math.max(0, Math.min(art.offsetHeight * 0.6, tracks.offsetHeight - art.offsetHeight - 12))
          : 0;
      node.style.setProperty('--reflection-height', `${room}px`);
      node.dataset.reflection = String(room > 0 && !!node.querySelector('.expanded-art img'));
      node.dataset.room = String(room > 0);
      node.dataset.short = String(!!art && !!scroller && scroller.clientHeight < art.offsetHeight + TITLE_SPACE);
    });
  };
  const sizes = new ResizeObserver(measure);
  const observe = () => {
    sizes.disconnect();
    sizes.observe(node);
    if (scroller) sizes.observe(scroller);
    node.querySelectorAll('.expanded-art,.track-rows,.album-tracks').forEach((element) => sizes.observe(element));
    measure();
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
      sizes.disconnect();
      changes.disconnect();
      heading.disconnect();
    },
  };
}
