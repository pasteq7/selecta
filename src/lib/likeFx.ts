// Liking a track in the collection plays a small version of Theater's reward: the heart pops with a ring,
// a band of light crosses the row, and (in an open album) the cover flashes. Styles live in base.css.
// Only for liking, never unliking, and only for the row that was clicked.
const motion = typeof matchMedia === 'function' ? matchMedia('(prefers-reduced-motion: reduce)') : null;

function play(element: Element | null | undefined, name: string, last: string) {
  if (!element) return;
  element.classList.remove(name);
  void (element as HTMLElement).offsetWidth; // restart when liked again quickly
  element.classList.add(name);
  const done = (event: Event) => {
    if (event.target !== element || (event as AnimationEvent).animationName !== last) return;
    element.removeEventListener('animationend', done);
    element.classList.remove(name);
  };
  element.addEventListener('animationend', done);
}

export function likeFx(button: HTMLElement, row: string, cover?: string) {
  if (motion?.matches) return;
  play(button, 'like-fx', 'like-fx-ring');
  play(button.closest(row), 'like-fx-row', 'like-fx-sweep');
  if (cover) play(button.closest('.album-band')?.querySelector(cover), 'like-fx-cover', 'like-fx-flash');
}

// Player bar: the current track became liked (from anywhere), so pop its heart if shown and flash its cover.
export function likeFxBar(heart: HTMLElement | null | undefined, cover: HTMLElement | null | undefined) {
  if (motion?.matches) return;
  play(heart, 'like-fx', 'like-fx-ring');
  play(cover, 'like-fx-cover', 'like-fx-flash');
}
