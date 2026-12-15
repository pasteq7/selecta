import type { Playlist } from './types';
import type { RGB } from './palette';
import { fromRecipe, type Draft } from './library/recipe';

// The sleeve a playlist can wear (smart ones do by default): a shape in the colours of its albums. A smart playlist's
// shape says what it picks, so it stays put while the tracks behind it change.

export type Motif =
  | 'horizon'
  | 'moon'
  | 'lines'
  | 'sun'
  | 'bars'
  | 'rise'
  | 'fall'
  | 'record'
  | 'target'
  | 'deep'
  | 'ring'
  | 'heart'
  | 'arches';

/** The shape that says most about a draft: its mood first, then what makes it pick a track. */
export function motif(d: Draft): Motif {
  const m = d.mood;
  if (m) {
    if (m.track !== undefined) return 'record';
    if (m.shape === 'rise') return 'rise';
    if (m.shape === 'fall') return 'fall';
    if (m.energy < 0.3) return m.tone !== null && m.tone < 0.3 ? 'moon' : 'horizon';
    if (m.energy < 0.5) return 'lines';
    return m.energy < 0.8 ? 'sun' : 'bars';
  }
  if (d.popularity) return d.popularity === 'top' ? 'target' : 'deep';
  if (d.liked || d.ratings[0] >= 3) return 'heart';
  if (d.never || d.rarely !== null) return 'ring';
  if (d.often || d.recent || d.order === 'plays') return 'record';
  if (d.added || d.order === 'added') return 'sun';
  return 'arches';
}

// The list is read again after every change; a recipe's shape is worked out once.
const shapes = new Map<string, Motif>();
/** Shapes that stand for nothing in particular: an ordinary playlist keeps one of them. */
const PLAIN: Motif[] = ['arches', 'target', 'sun', 'record', 'horizon', 'ring', 'lines'];
/** The shape of a saved playlist. */
export function playlistMotif(p: Playlist | null | undefined): Motif {
  if (!p?.recipe) return PLAIN[(p?.id ?? 0) % PLAIN.length];
  const key = JSON.stringify(p.recipe);
  let shape = shapes.get(key);
  if (!shape) shapes.set(key, (shape = motif(fromRecipe(p.recipe))));
  return shape;
}

export type SleeveColors = { ground: string; shade: string; mid: string; light: string };

type Tone = { hue: number; chroma: number };
function tone([r, g, b]: RGB): Tone {
  const [lr, lg, lb] = [r, g, b].map((v) => {
    v /= 255;
    return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  });
  const l = Math.cbrt(0.4122214708 * lr + 0.5363325363 * lg + 0.0514459455 * lb),
    m = Math.cbrt(0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb),
    s = Math.cbrt(0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb);
  const a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    bb = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  return { hue: ((Math.atan2(bb, a) * 180) / Math.PI + 360) % 360, chroma: Math.hypot(a, bb) };
}
const apart = (a: number, b: number) => Math.min(Math.abs(a - b), 360 - Math.abs(a - b));
const color = (t: Tone, l: number, c: number) =>
  `oklch(${l} ${t.chroma < 0.04 ? 0.015 : c} ${Math.round(t.chroma < 0.04 ? 285 : t.hue)})`;
/** An album's colour in the strip under another cover. */
export const stripColor = (album: RGB) => color(tone(album), 0.64, 0.13);
/** Orange and yellow: dark, they turn to mud. */
const OCHRE = 75;

/** Sleeve colours from the albums' main colours, in playlist order. `name` gives a hue when there are none. */
export function sleeveColors(albums: RGB[], name = ''): SleeveColors {
  const tones = albums.map(tone);
  if (!tones.length) {
    let h = 0;
    for (const c of name.trim().toLowerCase()) h = (h * 31 + c.codePointAt(0)!) >>> 0;
    tones.push({ hue: h % 360, chroma: 0.1 });
  }
  // The ground is the first album's colour, unless a later one makes a better dark. Greys only when all are grey.
  const dark = (t: Tone, i: number) => (t.chroma < 0.04 ? -100 : Math.min(apart(t.hue, OCHRE), 75)) - i * 10;
  let at = 0;
  tones.forEach((t, i) => {
    if (dark(t, i) > dark(tones[at], at)) at = i;
  });
  const ground = tones[at];
  // Colours before greys.
  const rest = tones.filter((_, i) => i !== at).sort((a, b) => Number(a.chroma < 0.04) - Number(b.chroma < 0.04));
  const mid = rest[0] ?? ground;
  const light = rest.find((t) => apart(t.hue, mid.hue) > 30) ?? rest[1] ?? mid;
  // When every album is orange, a lighter ground reads as terracotta instead of brown.
  const base = apart(ground.hue, OCHRE) < 35 && ground.chroma >= 0.04 ? 0.45 : 0.34;
  return {
    ground: color(ground, base, 0.1),
    shade: color(ground, base + 0.09, 0.12),
    mid: color(mid, 0.66, 0.13),
    light: color(light, 0.84, 0.09),
  };
}
