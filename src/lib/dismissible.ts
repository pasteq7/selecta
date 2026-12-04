const MARGIN = 8;

// The area a popup inside `node` can draw in: the window, narrowed by every ancestor that clips it and
// by the player bar, which is fixed over the bottom of the page.
function visibleBounds(node: Element) {
  let left = 0,
    top = 0,
    right = innerWidth,
    bottom = innerHeight;
  for (let el = node.parentElement; el && el !== document.body; el = el.parentElement) {
    const style = getComputedStyle(el);
    if (style.overflowX === 'visible' && style.overflowY === 'visible') continue;
    const box = el.getBoundingClientRect();
    if (style.overflowX !== 'visible') {
      left = Math.max(left, box.left);
      right = Math.min(right, box.right);
    }
    if (style.overflowY !== 'visible') {
      top = Math.max(top, box.top);
      bottom = Math.min(bottom, box.bottom);
    }
  }
  const bar = document.querySelector('.player-bar')?.getBoundingClientRect();
  if (bar?.height && !node.closest('.player-bar')) bottom = Math.min(bottom, bar.top);
  return { left, top, right, bottom };
}

// Nudges an open disclosure's panel sideways so it stays on screen and, with `flip`, opens it above its
// summary when it would run off the bottom and there is more room above.
function keepInView(node: HTMLDetailsElement, flip: boolean) {
  const panel = node.querySelector<HTMLElement>(':scope > :not(summary)');
  if (!panel) return;
  panel.style.translate = '';
  if (flip) {
    panel.style.top = '';
    panel.style.bottom = '';
  }
  if (getComputedStyle(panel).position !== 'absolute') return;
  const view = visibleBounds(node);
  const box = panel.getBoundingClientRect();
  // Rects are in zoomed pixels; the translate is in the panel's own CSS pixels.
  const scale = box.width / Math.max(1, panel.offsetWidth) || 1;
  let dx = 0;
  if (box.left < view.left + MARGIN) dx = view.left + MARGIN - box.left;
  else if (box.right > view.right - MARGIN)
    dx = Math.max(view.left + MARGIN - box.left, view.right - MARGIN - box.right);
  if (dx) panel.style.translate = `${dx / scale}px 0`;
  const summary = node.querySelector('summary')?.getBoundingClientRect();
  if (flip && summary && box.bottom > view.bottom - MARGIN && summary.top - view.top > view.bottom - summary.bottom) {
    panel.style.top = 'auto';
    panel.style.bottom = 'calc(100% + 4px)';
  }
}

// Native details disclosures retain normal keyboard semantics and dismiss like menus; their panels are
// kept inside the window.
export function dismissible(node: HTMLDetailsElement, options: { flip?: boolean } = {}) {
  let flip = options.flip ?? false;
  function close() {
    node.open = false;
  }
  function pointer(event: PointerEvent) {
    if (node.open && event.target instanceof Node && !node.contains(event.target)) close();
  }
  function key(event: KeyboardEvent) {
    if (event.key === 'Escape' && node.open && !document.querySelector('dialog[open],.context-menu')) {
      event.preventDefault();
      event.stopImmediatePropagation();
      close();
      node.querySelector('summary')?.focus();
    }
  }
  function toggle() {
    if (!node.open) return;
    document.querySelectorAll<HTMLDetailsElement>('details[data-menu]').forEach((other) => {
      if (other !== node) other.open = false;
    });
    keepInView(node, flip);
  }
  function resize() {
    if (node.open) keepInView(node, flip);
  }
  node.dataset.menu = '';
  document.addEventListener('pointerdown', pointer);
  document.addEventListener('keydown', key, true);
  node.addEventListener('toggle', toggle);
  addEventListener('resize', resize);
  return {
    update(next: { flip?: boolean } = {}) {
      flip = next.flip ?? false;
    },
    destroy() {
      document.removeEventListener('pointerdown', pointer);
      document.removeEventListener('keydown', key, true);
      node.removeEventListener('toggle', toggle);
      removeEventListener('resize', resize);
    },
  };
}
