import { artworkSizes, thumbnail } from './thumbnails';

export type RGB = [number, number, number];
const memo = new Map<string, RGB[]>();

function toHsl([r, g, b]: RGB): RGB {
  r /= 255;
  g /= 255;
  b /= 255;
  const max = Math.max(r, g, b),
    min = Math.min(r, g, b),
    l = (max + min) / 2,
    d = max - min;
  if (!d) return [0, 0, l];
  const s = d / (1 - Math.abs(2 * l - 1));
  const h = max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [h / 6, s, l];
}
function toRgb([h, s, l]: RGB): RGB {
  const c = (1 - Math.abs(2 * l - 1)) * s,
    x = c * (1 - Math.abs(((h * 6) % 2) - 1)),
    m = l - c / 2;
  const [r, g, b] = [
    [c, x, 0],
    [x, c, 0],
    [0, c, x],
    [0, x, c],
    [x, 0, c],
    [c, 0, x],
  ][Math.floor(h * 6) % 6];
  return [r, g, b].map((v) => Math.round((v + m) * 255)) as RGB;
}
// Bright enough to glow on Theater's dark backdrop, saturated enough to read as the album's colour.
const vivid = (c: RGB): RGB => {
  const [h, s, l] = toHsl(c);
  return toRgb([h, Math.max(s, 0.55), Math.min(0.72, Math.max(0.58, l))]);
};

/** Two dominant vivid colours of an image (primary, then a contrasting hue); pale grey tints for greyscale art. */
function extract(img: HTMLImageElement): RGB[] {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 32;
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  if (!ctx) return [];
  ctx.drawImage(img, 0, 0, 32, 32);
  const data = ctx.getImageData(0, 0, 32, 32).data;
  const bins = Array.from({ length: 12 }, (_, i) => ({ i, w: 0, r: 0, g: 0, b: 0 }));
  for (let p = 0; p < data.length; p += 4) {
    const rgb: RGB = [data[p], data[p + 1], data[p + 2]];
    const [h, s, l] = toHsl(rgb),
      w = s * (1 - Math.abs(l - 0.5) * 2);
    if (w < 0.1) continue;
    const bin = bins[Math.floor(h * 12) % 12];
    bin.w += w;
    bin.r += rgb[0] * w;
    bin.g += rgb[1] * w;
    bin.b += rgb[2] * w;
  }
  const ranked = bins.filter((b) => b.w > 0).sort((a, b) => b.w - a.w);
  // Greyscale art has no hue to pick: use a soft pale tint so the visualizer and smoke stay visible.
  // Low cutoff: mostly-black covers with small coloured lettering (e.g. Dr. Dre 2001) still have a clear hue.
  if (!ranked.length || ranked[0].w < 2)
    return [
      [222, 222, 232],
      [150, 150, 170],
    ];
  const first = ranked[0];
  const second =
    ranked.find((b) => Math.min(Math.abs(b.i - first.i), 12 - Math.abs(b.i - first.i)) >= 2 && b.w > first.w * 0.15) ??
    first;
  return [first, second].map((b) => vivid([b.r / b.w, b.g / b.w, b.b / b.w]));
}

function load(key: string, onImage: (img: HTMLImageElement) => void, failed?: () => void): () => void {
  let cancelled = false;
  const missing = () => {
    if (!cancelled) failed?.();
  };
  const show = (url: string) => {
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.onload = () => {
      if (cancelled) return;
      try {
        onImage(img);
      } catch {
        missing(); // decorative only
      }
    };
    img.onerror = missing;
    img.src = url;
  };
  const stop = thumbnail(key, artworkSizes[0], 1, show, missing);
  return () => {
    cancelled = true;
    stop();
  };
}

/** The artwork's palette if it is already known, else empty. */
export const knownPalette = (key: string | null): RGB[] => (key && memo.get(key)) || [];

/** Calls back with the artwork's palette (cached per key), or `failed` without one. Returns a cancel function. */
export function artworkPalette(key: string, done: (palette: RGB[]) => void, failed?: () => void): () => void {
  const hit = memo.get(key);
  if (hit) {
    done(hit);
    return () => {};
  }
  return load(
    key,
    (img) => {
      const palette = extract(img);
      memo.set(key, palette);
      done(palette);
    },
    failed
  );
}

const lumaMemo = new Map<string, number>();
/** Average brightness (0–1) of the artwork, cached per key. */
function averageLuma(img: HTMLImageElement): number {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 16;
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  if (!ctx) return 0.3;
  ctx.drawImage(img, 0, 0, 16, 16);
  const data = ctx.getImageData(0, 0, 16, 16).data;
  let sum = 0;
  for (let p = 0; p < data.length; p += 4) sum += 0.2126 * data[p] + 0.7152 * data[p + 1] + 0.0722 * data[p + 2];
  return sum / (data.length / 4) / 255;
}

export type AlbumTone = { bg: string; text: string; accent: string; onAccent: string; light: boolean };
const hex = (c: RGB) => '#' + c.map((v) => v.toString(16).padStart(2, '0')).join('');

/** App colours from the artwork: a dark or light surface in the album's hue; `mode` auto picks by how bright the art is. */
export function artworkTone(key: string, mode: 'auto' | 'dark' | 'light', done: (tone: AlbumTone) => void): () => void {
  const finish = (palette: RGB[], luma: number) => {
    const [h, sat] = toHsl(palette[0]);
    // Greyscale art falls back to a pale blue tint; keep that theme neutral instead of inventing a hue.
    const s = sat < 0.3 ? 0 : sat;
    const light = mode === 'light' || (mode === 'auto' && luma > 0.5);
    const tint = Math.min(s, 0.45);
    const accent = toRgb([h, s, light ? 0.36 : 0.7]);
    done({
      bg: hex(toRgb([h, tint, light ? 0.93 : 0.12])),
      text: hex(toRgb([h, Math.min(s, 0.25), light ? 0.15 : 0.93])),
      accent: hex(accent),
      onAccent: light ? '#ffffff' : '#14131a',
      light,
    });
  };
  const known = memo.get(key),
    lum = lumaMemo.get(key);
  if (known && lum !== undefined) {
    finish(known, lum);
    return () => {};
  }
  return load(key, (img) => {
    const palette = extract(img),
      luma = averageLuma(img);
    memo.set(key, palette);
    lumaMemo.set(key, luma);
    finish(palette, luma);
  });
}
