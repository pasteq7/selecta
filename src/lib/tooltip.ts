// Styled tooltips for every `title` inside a node (delegated, so Svelte can keep updating titles).
// The native title moves to data-tip on first hover so the browser's own tooltip never shows. An empty title stays
// behind: once Svelte sets or removes it, the text in data-tip is out of date and goes.
// data-tip-clipped makes a tooltip that only stands in for cut-off text: it shows only while that text is truncated
// or hidden. Its value is a selector for the text inside the element; left empty, the element itself is the text.
let tip: HTMLDivElement | null = null;
let timer: ReturnType<typeof setTimeout> | undefined;
let current: HTMLElement | null = null;
let hiddenAt = 0;

function element() {
  if (tip) return tip;
  tip = document.createElement('div');
  tip.className = 'selecta-tooltip';
  tip.setAttribute('role', 'presentation');
  tip.setAttribute('aria-hidden', 'true');
  // A manual popover sits in the top layer, so tooltips also show above modal dialogs.
  tip.popover = 'manual';
  document.body.append(tip);
  return tip;
}

const changes = new MutationObserver(forget);
function forget(records: MutationRecord[]) {
  for (const { target } of records) {
    if (!(target instanceof HTMLElement)) continue;
    delete target.dataset.tip;
    if (target === current && !target.title) hide();
  }
}

function textOf(target: HTMLElement) {
  const title = target.getAttribute('title');
  if (title) {
    forget(changes.takeRecords());
    target.dataset.tip = title;
    target.title = '';
    // Only changes made by others count.
    changes.takeRecords();
    changes.observe(target, { attributeFilter: ['title'] });
  }
  return target.dataset.tip ?? '';
}

function clipped(target: HTMLElement) {
  const selector = target.dataset.tipClipped;
  const parts = selector ? [...target.querySelectorAll<HTMLElement>(selector)] : [target];
  return parts.some((part) => part.getClientRects().length === 0 || part.scrollWidth > part.clientWidth);
}

function show(target: HTMLElement) {
  const text = textOf(target);
  if (!text) return;
  if (target.dataset.tipClipped !== undefined && !clipped(target)) return;
  const el = element();
  el.textContent = text;
  // Re-open so it lands above whatever entered the top layer since (a dialog opened meanwhile).
  if (el.matches(':popover-open')) el.hidePopover();
  el.showPopover();
  el.classList.add('shown');
  const zoom = parseFloat(getComputedStyle(document.body).zoom) || 1;
  const box = target.getBoundingClientRect();
  const width = el.offsetWidth;
  const height = el.offsetHeight;
  const vw = innerWidth / zoom;
  const left = Math.max(6, Math.min(box.left / zoom + box.width / zoom / 2 - width / 2, vw - width - 6));
  let top = box.top / zoom - height - 8;
  if (top < 6) top = box.bottom / zoom + 8;
  el.style.left = `${left}px`;
  el.style.top = `${top}px`;
}

function hide() {
  clearTimeout(timer);
  current = null;
  if (tip?.classList.contains('shown')) {
    tip.classList.remove('shown');
    if (tip.matches(':popover-open')) tip.hidePopover();
    hiddenAt = performance.now();
  }
}

function enter(target: HTMLElement) {
  if (target === current) return;
  hide();
  if (!target.getAttribute('title') && !target.dataset.tip) return;
  current = target;
  // Hide the native tooltip now; show ours after a short pause, at once when moving between icons.
  textOf(target);
  const delay = performance.now() - hiddenAt < 400 ? 0 : 450;
  timer = setTimeout(() => current === target && show(target), delay);
}

const find = (event: Event) =>
  event.target instanceof Element ? event.target.closest<HTMLElement>('[title],[data-tip]') : null;

export function tooltips(node: HTMLElement) {
  const over = (event: PointerEvent) => {
    const target = find(event);
    if (target && node.contains(target)) enter(target);
    else hide();
  };
  const out = (event: PointerEvent) => {
    if (!current) return;
    const to = event.relatedTarget;
    if (!(to instanceof Node) || !current.contains(to)) hide();
  };
  const focus = (event: FocusEvent) => {
    const target = find(event);
    if (target && target.matches(':focus-visible')) enter(target);
  };
  node.addEventListener('pointerover', over);
  node.addEventListener('pointerout', out);
  node.addEventListener('pointerdown', hide, true);
  node.addEventListener('focusin', focus);
  node.addEventListener('focusout', hide);
  addEventListener('keydown', hide, true);
  addEventListener('scroll', hide, true);
  return {
    destroy() {
      hide();
      node.removeEventListener('pointerover', over);
      node.removeEventListener('pointerout', out);
      node.removeEventListener('pointerdown', hide, true);
      node.removeEventListener('focusin', focus);
      node.removeEventListener('focusout', hide);
      removeEventListener('keydown', hide, true);
      removeEventListener('scroll', hide, true);
    },
  };
}
