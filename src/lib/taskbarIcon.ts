import { invoke } from '@tauri-apps/api/core';
import mark from '../../src-tauri/icon.svg?raw';

/** Recolours the taskbar/window icon to the theme: the app mark with the tile in `--accent` and the
 * record and arm in `--on-accent`, like the title bar logo. Pinned taskbar shortcuts keep the
 * file icon; this changes the icon of the running window. */
const SIZE = 64;
const TILE = '#c4de9a';
const INK = '#233019';

export function followThemeIcon(): () => void {
  const root = document.documentElement;
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = SIZE;
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  if (!ctx) return () => {};
  let sent = '';
  let timer: ReturnType<typeof setTimeout> | undefined;

  // Normalises any CSS colour (custom themes included) to a plain value safe to put in the SVG.
  const colour = (name: string, fallback: string) => {
    ctx.fillStyle = fallback;
    ctx.fillStyle = getComputedStyle(root).getPropertyValue(name).trim() || fallback;
    return ctx.fillStyle;
  };

  const paint = async () => {
    const tile = colour('--accent', TILE);
    const ink = colour('--on-accent', INK);
    const key = tile + ink;
    if (key === sent) return;
    const svg = mark.replaceAll(TILE, tile).replaceAll(INK, ink);
    const img = new Image(SIZE, SIZE);
    img.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg);
    try {
      await img.decode();
      ctx.clearRect(0, 0, SIZE, SIZE);
      ctx.drawImage(img, 0, 0, SIZE, SIZE);
      const rgba = Array.from(ctx.getImageData(0, 0, SIZE, SIZE).data);
      await invoke('window_icon', { rgba, size: SIZE });
      sent = key;
    } catch {}
  };
  // Album colours fade over about a second, so wait for the change to settle.
  const later = () => {
    clearTimeout(timer);
    timer = setTimeout(() => void paint(), 300);
  };

  const settled = (e: TransitionEvent) => e.target === root && later();
  void paint();
  const observer = new MutationObserver(later);
  observer.observe(root, { attributes: true, attributeFilter: ['data-theme', 'data-base', 'style'] });
  root.addEventListener('transitionend', settled);
  return () => {
    observer.disconnect();
    root.removeEventListener('transitionend', settled);
    clearTimeout(timer);
  };
}
