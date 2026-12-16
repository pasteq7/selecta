// Pointer speeds are in screen pixels per millisecond: about 0.5 is a careful drag, 3 a hard flick.
const CAREFUL = 0.4;
const FLICK = 3;
/** How long a throw takes to lose most of its speed, in ms. */
const GLIDE = 400;
/** The speed is read over the last moments of the drag, so one uneven mouse report does not decide it. */
const RECENT = 80;

/** How many times further than the pointer the list moves in a hard flick. It grows with the list, so that a throw
 * crosses a worthwhile part of a huge one: up to about a tenth, until the limit. Short lists keep to the pointer. */
const reach = (range: number, sensitivity: number) =>
  Math.max(1, (sensitivity / 100) * Math.min(60, Math.max(1, range / (10 * FLICK * GLIDE))));

/** A careful drag moves the list exactly with the pointer; from there the gain rises with the speed. */
function gain(speed: number, range: number, sensitivity: number) {
  const t = Math.min(1, Math.max(0, (speed - CAREFUL) / (FLICK - CAREFUL)));
  return 1 + (reach(range, sensitivity) - 1) * t * t;
}

export type DragScroll = {
  enabled?: boolean;
  /** How far fast drags and throws go, in percent. Slow drags always follow the pointer. */
  sensitivity?: number;
  /** Runs on every move of a drag or throw. */
  ondrag?: () => void;
};

/**
 * Drag a scrolling list with the mouse to move it, as a finger does (touch and pen already pan natively).
 * Slow drags follow the pointer exactly, fast ones outrun it in a long list, and letting go while moving throws the
 * list: it glides on, another throw the same way adds to the speed, and a press, key or wheel stops it.
 * A press that stays within a few pixels is still a click; a drag never ends in one, selects text or picks up an image.
 */
export function dragScroll(node: HTMLElement, options: DragScroll = {}) {
  const threshold = 5;
  let pointer: number | null = null;
  let press: PointerEvent | null = null;
  let dragging = false;
  // The press caught a moving list: it stops it, and does not click what happened to be under the pointer.
  let caught = false;
  let trail: { at: number; x: number; y: number }[] = [];
  // Where the list should be. Kept apart from the scroll position, which the browser rounds.
  let left = 0,
    top = 0,
    seenLeft = 0,
    seenTop = 0;
  // The throw's speed in the list's own pixels per millisecond, and the one a press has just stopped.
  let speed = { x: 0, y: 0 };
  let stopped = { x: 0, y: 0, at: -Infinity };
  let frame = 0;

  const rangeX = () => Math.max(0, node.scrollWidth - node.clientWidth);
  const rangeY = () => Math.max(0, node.scrollHeight - node.clientHeight);
  // Pointer positions are in screen pixels, scroll offsets in zoomed CSS pixels.
  const scaleOf = () => node.getBoundingClientRect().width / Math.max(1, node.offsetWidth);
  const look = () => {
    seenLeft = node.scrollLeft;
    seenTop = node.scrollTop;
  };
  const start = () => {
    look();
    left = seenLeft;
    top = seenTop;
  };
  /** Moves the list by this much, on top of any move rows loading or refreshing made meanwhile. */
  const shift = (dx: number, dy: number) => {
    left = Math.min(rangeX(), Math.max(0, left + node.scrollLeft - seenLeft + dx));
    top = Math.min(rangeY(), Math.max(0, top + node.scrollTop - seenTop + dy));
    node.scrollLeft = left;
    node.scrollTop = top;
    look();
    options.ondrag?.();
  };
  /** The pointer's recent speed, and how much the list multiplies it. */
  const pace = () => {
    const last = trail[trail.length - 1],
      first = trail[0];
    const time = last.at - first.at;
    if (time <= 0) return { x: 0, y: 0, gain: 1 };
    const x = (last.x - first.x) / time,
      y = (last.y - first.y) / time;
    return { x, y, gain: gain(Math.hypot(x, y), Math.max(rangeX(), rangeY()), options.sensitivity ?? 100) };
  };

  const halt = () => {
    if (!frame) return;
    cancelAnimationFrame(frame);
    frame = 0;
    stopped = { ...speed, at: performance.now() };
    for (const name of ['pointerdown', 'keydown', 'wheel']) window.removeEventListener(name, elsewhere, true);
  };
  // Whatever the reader does next takes over from the throw. A press in the list is `down`'s to handle.
  const elsewhere = (event: Event) => {
    if (event.type !== 'pointerdown' || !node.contains(event.target as Node)) halt();
  };
  const toss = (x: number, y: number) => {
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const most = Math.max(rangeX(), rangeY()) / (4 * GLIDE);
    // Thrown again the same way: the speed adds up, to a quarter of the list per throw.
    const add = (now: number, before: number) =>
      now * before > 0 ? Math.sign(now) * Math.max(Math.abs(now), Math.min(most, Math.abs(now + before))) : now;
    const again = performance.now() - stopped.at < 600;
    speed = again ? { x: add(x, stopped.x), y: add(y, stopped.y) } : { x, y };
    let then = performance.now();
    const step = () => {
      // The list was put somewhere else altogether (another filter, a jump): leave it there.
      if (
        Math.abs(node.scrollLeft - seenLeft) > node.clientWidth ||
        Math.abs(node.scrollTop - seenTop) > node.clientHeight
      )
        return halt();
      const now = performance.now();
      const time = Math.min(50, now - then);
      then = now;
      const was = { left, top };
      shift(speed.x * time, speed.y * time);
      const slow = Math.exp(-time / GLIDE);
      speed = { x: speed.x * slow, y: speed.y * slow };
      const still = time > 0 && left === was.left && top === was.top;
      // Come to rest, or at the end of the list.
      if (Math.hypot(speed.x, speed.y) < 0.05 || still) halt();
      else frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    for (const name of ['pointerdown', 'keydown', 'wheel'])
      window.addEventListener(name, elsewhere, { capture: true, passive: true });
  };

  const down = (event: PointerEvent) => {
    // A throw about to end is as good as still: that press is a click.
    const flying = frame !== 0 && Math.hypot(speed.x, speed.y) > 0.3;
    halt();
    if (options.enabled === false || event.button !== 0 || event.pointerType !== 'mouse') return;
    if (event.target instanceof Element && event.target.closest('input, select, textarea')) return;
    // The scrollbar sits inside the element but outside its client box: leave it to the browser.
    const box = node.getBoundingClientRect();
    const scale = scaleOf();
    if (event.clientX - box.left > node.clientWidth * scale || event.clientY - box.top > node.clientHeight * scale)
      return;
    pointer = event.pointerId;
    press = event;
    dragging = false;
    caught = flying;
    trail = [{ at: event.timeStamp, x: event.clientX, y: event.clientY }];
    start();
  };
  const move = (event: PointerEvent) => {
    if (event.pointerId !== pointer || !press) return;
    // Released outside the window before the drag began, so no pointerup was seen.
    if (!(event.buttons & 1)) return end();
    const from = trail[trail.length - 1];
    if (!dragging) {
      // A control with a drag of its own (a reorder grip) prevented the press. Read here, not in `down`: Svelte runs
      // the control's handler from the document root, after this one.
      if (press.defaultPrevented) return end();
      if (Math.hypot(event.clientX - press.clientX, event.clientY - press.clientY) < threshold) return;
      dragging = true;
      node.setPointerCapture(pointer);
      node.classList.add('dragging');
    }
    trail.push({ at: event.timeStamp, x: event.clientX, y: event.clientY });
    while (trail.length > 2 && event.timeStamp - trail[0].at > RECENT) trail.shift();
    const times = pace().gain / scaleOf();
    shift((from.x - event.clientX) * times, (from.y - event.clientY) * times);
  };
  const end = () => {
    pointer = null;
    press = null;
    node.classList.remove('dragging');
    // The click that follows a drag comes right after pointerup; later clicks are real ones.
    if (dragging || caught) setTimeout(() => (dragging = caught = false));
  };
  const up = (event: PointerEvent) => {
    if (event.pointerId !== pointer) return;
    const last = trail[trail.length - 1];
    // Held still before letting go: the list stays where it was put.
    if (dragging && event.type === 'pointerup' && event.timeStamp - last.at < 50) {
      const { x, y, gain } = pace();
      const times = gain / scaleOf();
      if (Math.hypot(x, y) > CAREFUL / 2) toss(-x * times, -y * times);
    }
    end();
  };
  const click = (event: MouseEvent) => {
    if (!dragging && !caught) return;
    event.preventDefault();
    event.stopPropagation();
  };
  // Either would take over the press: a native image drag cancels the pointer, a selection scrolls on its own.
  const hold = (event: Event) => {
    if (pointer !== null && !press?.defaultPrevented) event.preventDefault();
  };
  node.addEventListener('pointerdown', down);
  node.addEventListener('pointermove', move);
  node.addEventListener('pointerup', up);
  node.addEventListener('pointercancel', up);
  node.addEventListener('lostpointercapture', up);
  node.addEventListener('click', click, true);
  node.addEventListener('dragstart', hold);
  node.addEventListener('selectstart', hold);
  return {
    update(next: DragScroll = {}) {
      options = next;
      if (options.enabled === false) halt();
    },
    destroy() {
      halt();
      node.removeEventListener('pointerdown', down);
      node.removeEventListener('pointermove', move);
      node.removeEventListener('pointerup', up);
      node.removeEventListener('pointercancel', up);
      node.removeEventListener('lostpointercapture', up);
      node.removeEventListener('click', click, true);
      node.removeEventListener('dragstart', hold);
      node.removeEventListener('selectstart', hold);
    },
  };
}
