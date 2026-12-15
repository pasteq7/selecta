/**
 * Drag a scrolling list with the mouse to move it, as a finger does (touch and pen already pan natively).
 * A press that stays within a few pixels is still a click; a drag never ends in one.
 */
export function dragScroll(node: HTMLElement) {
  const threshold = 5;
  let pointer: number | null = null;
  let dragging = false;
  let x = 0,
    y = 0,
    left = 0,
    top = 0;
  const down = (event: PointerEvent) => {
    if (event.button !== 0 || event.pointerType !== 'mouse') return;
    // The scrollbar sits inside the element but outside its client box: leave it to the browser.
    const box = node.getBoundingClientRect();
    const scale = box.width / Math.max(1, node.offsetWidth);
    if (event.clientX - box.left > node.clientWidth * scale || event.clientY - box.top > node.clientHeight * scale)
      return;
    pointer = event.pointerId;
    dragging = false;
    x = event.clientX;
    y = event.clientY;
    left = node.scrollLeft;
    top = node.scrollTop;
  };
  const move = (event: PointerEvent) => {
    if (event.pointerId !== pointer) return;
    // Released outside the window before the drag began, so no pointerup was seen.
    if (!(event.buttons & 1)) return end();
    const dx = event.clientX - x,
      dy = event.clientY - y;
    if (!dragging) {
      if (Math.hypot(dx, dy) < threshold) return;
      dragging = true;
      node.setPointerCapture(pointer);
      node.classList.add('dragging');
    }
    // Pointer positions are in screen pixels, scroll offsets in zoomed CSS pixels.
    const scale = node.getBoundingClientRect().width / Math.max(1, node.offsetWidth);
    node.scrollLeft = left - dx / scale;
    node.scrollTop = top - dy / scale;
  };
  const end = () => {
    pointer = null;
    node.classList.remove('dragging');
    // The click that follows a drag comes right after pointerup; later clicks are real ones.
    if (dragging) setTimeout(() => (dragging = false));
  };
  const up = (event: PointerEvent) => {
    if (event.pointerId === pointer) end();
  };
  const click = (event: MouseEvent) => {
    if (!dragging) return;
    event.preventDefault();
    event.stopPropagation();
  };
  node.addEventListener('pointerdown', down);
  node.addEventListener('pointermove', move);
  node.addEventListener('pointerup', up);
  node.addEventListener('pointercancel', up);
  node.addEventListener('lostpointercapture', up);
  node.addEventListener('click', click, true);
  return {
    destroy() {
      node.removeEventListener('pointerdown', down);
      node.removeEventListener('pointermove', move);
      node.removeEventListener('pointerup', up);
      node.removeEventListener('pointercancel', up);
      node.removeEventListener('lostpointercapture', up);
      node.removeEventListener('click', click, true);
    },
  };
}
