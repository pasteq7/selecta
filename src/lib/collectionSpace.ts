import { lib } from './library/store.svelte';

// The collection scrolls through every item, loaded or not. Only a window of rows is rendered; a spacer above it and
// one below stand in for the rest at the height they would take, so the scrollbar spans the whole collection, a drag
// lands anywhere in it, and loading another window never moves what is on screen.

/** Items a window holds at least; it is rounded up to whole grid rows and to three screens of rows. */
export const windowItems = 150;
/** Items one `browse_library` call may return. */
export const pageLimit = 200;

/** Items per row: the album grid's columns, otherwise one. */
export const perRow = () => (lib.view === 'albums' ? Math.max(1, lib.columns) : 1);
/** A window starts at a whole grid row, so every album keeps its column whichever window shows it. */
export const align = (offset: number) => Math.floor(Math.max(0, offset) / perRow()) * perRow();
export const loadedCount = () =>
  !lib.page ? 0 : lib.view === 'tracks' ? lib.page.tracks.length : lib.page.groups.length;

export function windowCount(viewport = document.querySelector<HTMLElement>('.results')?.clientHeight ?? 0) {
  const n = perRow();
  const screens = lib.pitch > 0 ? Math.ceil((3 * viewport) / lib.pitch) : 0;
  return Math.min(Math.max(1, Math.floor(600 / n)), Math.max(Math.ceil(windowItems / n), screens)) * n;
}

/** The open album or group, with its row and the height it adds below that row; null when nothing is open. */
export function openBand() {
  const r = lib.reserved;
  if (!r || r.key !== lib.expanded || lib.view === 'tracks' || !lib.pitch) return null;
  return {
    row: Math.floor(r.index / perRow()),
    extra: r.extra,
    shown: !!lib.page?.groups.some((g) => g.key === r.key),
  };
}

/** Heights of the spacers above and below the loaded window, in CSS pixels. */
export function spaces() {
  const page = lib.page,
    pitch = lib.pitch;
  if (!page || pitch <= 0) return { above: 0, below: 0 };
  const n = perRow();
  const first = Math.floor(lib.offset / n),
    loaded = Math.ceil(loadedCount() / n),
    rows = Math.ceil(page.total / n);
  let above = first * pitch,
    below = Math.max(0, rows - first - loaded) * pitch;
  // Out of the window, an open album keeps the height of its band where it would be.
  const band = openBand();
  if (band && !band.shown) {
    if (band.row < first) above += band.extra;
    else if (band.row >= first + loaded) below += band.extra;
  }
  return { above, below };
}

/** The row at a scroll position, counting the open band's extra height after its row. */
export function rowAt(y: number) {
  const page = lib.page,
    pitch = lib.pitch;
  if (!page || pitch <= 0) return 0;
  const rows = Math.ceil(page.total / perRow());
  const band = openBand();
  if (band) {
    const end = (band.row + 1) * pitch;
    if (y >= end) y = Math.max(end - 1, y - band.extra);
  }
  return Math.max(0, Math.min(rows - 1, Math.floor(y / pitch)));
}

/** A saved place's scroll position; one saved before the scroll area spanned the whole collection counts from the top
 * of its window, which now sits below the spacer. Read once the place's window is loaded and measured. */
export function placedScroll(place: { scroll: number; relative?: boolean }) {
  return place.relative ? spaces().above + place.scroll : place.scroll;
}

/** Rects are in zoomed pixels; scroll positions and heights are in the list's own CSS pixels. */
export function scaleOf(node: HTMLElement) {
  const css = parseFloat(getComputedStyle(node).height);
  return css > 0 ? node.getBoundingClientRect().height / css : 1;
}

// Distance between the tops of two neighbouring rows, from two elements at rest (an animation would move them).
function between(a: Element | undefined, b: Element | undefined, scale: number) {
  if (!a || !b || a.getAnimations().length || b.getAnimations().length) return 0;
  return (b.getBoundingClientRect().top - a.getBoundingClientRect().top) / scale;
}

function rowPitch(node: HTMLElement, scale: number) {
  if (lib.view === 'albums') {
    const grid = node.querySelector<HTMLElement>('.album-grid');
    if (!grid) return 0;
    const tiles = Array.from(grid.querySelectorAll<HTMLElement>(':scope > .album-cover'));
    const open = tiles.findIndex((tile) => tile.classList.contains('expanded'));
    // A band folding shut (or one left behind) still holds its row: measure once it is gone.
    if (open < 0 && grid.querySelector(':scope > .album-band')) return 0;
    const n = perRow();
    const openRow = open < 0 ? -1 : Math.floor(open / n);
    for (let row = 0; (row + 1) * n < tiles.length; row++) {
      if (row === openRow) continue;
      const pitch = between(tiles[row * n], tiles[(row + 1) * n], scale);
      if (pitch > 0) return pitch;
    }
    return 0;
  }
  const rows = Array.from(
    node.querySelectorAll<HTMLElement>(lib.view === 'tracks' ? 'tr[data-track-id]' : '.collection-list > .group')
  );
  for (let i = 0; i + 1 < rows.length && i < 8; i++) {
    if (rows[i].querySelector('.group-open[aria-expanded="true"]')) continue;
    const pitch = between(rows[i], rows[i + 1], scale);
    if (pitch > 0) return pitch;
  }
  return 0;
}

// The open album's band (or open group's tracks) and the height it adds, while it is rendered.
function measureOpen(node: HTMLElement, scale: number) {
  if (!lib.expanded || lib.view === 'tracks') {
    if (lib.reserved) lib.reserved = null;
    return;
  }
  const at = lib.page?.groups.findIndex((g) => g.key === lib.expanded) ?? -1;
  if (at < 0) return;
  let extra = 0;
  if (lib.view === 'albums') {
    const band = node.querySelector<HTMLElement>('.album-grid > .album-band');
    if (!band || band.getAnimations().length) return;
    const gap = parseFloat(getComputedStyle(band.parentElement!).rowGap) || 0;
    extra = band.getBoundingClientRect().height / scale + gap;
  } else {
    const open = node.querySelector<HTMLElement>('.group-open[aria-expanded="true"]')?.closest<HTMLElement>('.group');
    if (!open || lib.pitch <= 0) return;
    extra = Math.max(0, open.getBoundingClientRect().height / scale - lib.pitch);
  }
  const index = lib.offset + at,
    r = lib.reserved;
  if (!r || r.key !== lib.expanded || r.index !== index || Math.abs(r.extra - extra) > 0.01)
    lib.reserved = { key: lib.expanded, index, extra };
}

/** Measures the rendered rows. Returns true when the row pitch changed (the spacers resize with it). */
export function measure(node: HTMLElement) {
  if (!lib.page) return false;
  const scale = scaleOf(node);
  const pitch = rowPitch(node, scale);
  const changed = pitch > 0 && Math.abs(pitch - lib.pitch) > 0.01;
  if (changed) lib.pitch = pitch;
  measureOpen(node, scale);
  return changed;
}

const anchorSelector = '.album-cover,.group-open,tr[data-track-id]';
export type Anchor = { key: string; top: number };

/** The first row the reader can see, and where it is: kept in place across changes above it. */
export function anchorOf(node: HTMLElement): Anchor | null {
  const viewport = node.getBoundingClientRect();
  const scale = scaleOf(node);
  for (const element of node.querySelectorAll<HTMLElement>(anchorSelector)) {
    const rect = element.getBoundingClientRect();
    if (rect.bottom > viewport.top + 1 && rect.top < viewport.bottom) {
      const key = element.dataset.key ?? element.dataset.trackId;
      return key === undefined ? null : { key, top: (rect.top - viewport.top) / scale };
    }
  }
  return null;
}

/** Scrolls so the anchored row is back where it was; false when it is no longer rendered. */
export function restoreAnchor(node: HTMLElement, anchor: Anchor | null) {
  if (!anchor) return false;
  const element = Array.from(node.querySelectorAll<HTMLElement>(anchorSelector)).find(
    (e) => (e.dataset.key ?? e.dataset.trackId) === anchor.key
  );
  if (!element) return false;
  const scale = scaleOf(node);
  const top = (element.getBoundingClientRect().top - node.getBoundingClientRect().top) / scale;
  if (Math.abs(top - anchor.top) > 0.5) node.scrollTop += top - anchor.top;
  return true;
}
