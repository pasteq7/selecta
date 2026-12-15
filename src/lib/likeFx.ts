// Liking a track in the collection plays a small version of Theater's reward: the heart pops with a ring,
// a band of light crosses the row, and (in an open album) the cover flashes. Styles live in base.css.
// Only for liking, never unliking. Liking the playing track from elsewhere (player bar, hotkey) plays it on that
// track's row too, when the row is shown.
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

// The row liked last: the player bar hears of that like a moment later and must not replay it there.
let clicked: { row: Element | null; at: number } | null = null;

export function likeFx(button: HTMLElement, row: string, cover?: string) {
  if (motion?.matches) return;
  clicked = { row: button.closest(row), at: Date.now() };
  playRow(button, clicked.row, cover);
}

function playRow(button: Element | null, row: Element | null, cover?: string) {
  play(button, 'like-fx', 'like-fx-ring');
  play(row, 'like-fx-row', 'like-fx-sweep');
  if (cover) play(row?.closest('.album-band')?.querySelector(cover), 'like-fx-cover', 'like-fx-flash');
}

// Player bar: the current track became liked (from anywhere), so pop its heart if shown and flash its cover,
// and do the same on its row in an open album or a track list.
export function likeFxBar(id: number, heart: HTMLElement | null | undefined, cover: HTMLElement | null | undefined) {
  if (motion?.matches) return;
  play(heart, 'like-fx', 'like-fx-ring');
  play(cover, 'like-fx-cover', 'like-fx-flash');
  const own = clicked && Date.now() - clicked.at < 3000 ? clicked.row : null;
  clicked = null;
  for (const row of document.querySelectorAll(`.album-track[data-track-id="${id}"], tr[data-track-id="${id}"]`)) {
    // A hidden row would keep the effect waiting and play it when shown again.
    if (row === own || !row.checkVisibility({ contentVisibilityAuto: true })) continue;
    playRow(row.querySelector('.track-like, .like'), row, '.expanded-art');
  }
}
