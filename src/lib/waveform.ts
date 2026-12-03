import { invoke } from '@tauri-apps/api/core';

// The player bar's waveform reuses Theater's analysis of the playing track (`library_spectrum`: per-frame band levels,
// cached on disk by Rust). Each frame's mean band level stands in for loudness; the bar shape is drawn from those.
export type Levels = { id: number; fps: number; values: Float32Array };
const memo = new Map<number, Levels>();

function parse(id: number, buffer: ArrayBuffer): Levels | null | 'other' {
  const bytes = new Uint8Array(buffer),
    view = new DataView(buffer);
  if (bytes.length < 12 || bytes[0] !== 67 || bytes[1] !== 83) return null;
  if (Number(view.getBigInt64(4, true)) !== id) return 'other';
  const bands = bytes[2],
    fps = bytes[3];
  if (!bands || !fps) return null;
  const frames = Math.floor((bytes.length - 12) / bands);
  const values = new Float32Array(frames);
  for (let f = 0, p = 12; f < frames; f++) {
    let sum = 0;
    for (let b = 0; b < bands; b++) sum += bytes[p++];
    values[f] = sum / bands / 255;
  }
  return { id, fps, values };
}

/** Calls back with the playing track's levels once Rust has them. Returns a cancel function. */
export function trackLevels(id: number, done: (levels: Levels) => void): () => void {
  const hit = memo.get(id);
  if (hit) {
    done(hit);
    return () => {};
  }
  let cancelled = false,
    tries = 0,
    timer = 0;
  const load = async () => {
    try {
      const got = parse(id, await invoke<ArrayBuffer>('library_spectrum'));
      if (cancelled) return;
      // The player may still be switching tracks; ask again shortly.
      if (got === 'other') {
        if (++tries < 6) timer = window.setTimeout(load, 400);
        return;
      }
      if (!got) return;
      memo.set(id, got);
      if (memo.size > 12) memo.delete(memo.keys().next().value!);
      done(got);
    } catch {
      if (!cancelled && ++tries < 3) timer = window.setTimeout(load, 1500);
    }
  };
  // Let quick skips through the queue pass before asking Rust to decode anything.
  timer = window.setTimeout(load, 600);
  return () => {
    cancelled = true;
    clearTimeout(timer);
  };
}

/** `count` bar heights (0–1) across `duration` seconds. Past the analysed part (very long mixes) bars stay flat. */
export function waveBars(levels: Levels, duration: number, count: number): Float32Array {
  const out = new Float32Array(count);
  const { values, fps } = levels;
  const total = Math.max(values.length, Math.round(duration * fps));
  const raw = new Float32Array(count).fill(NaN);
  for (let i = 0; i < count; i++) {
    const a = Math.floor((i * total) / count),
      b = Math.min(values.length, Math.max(a + 1, Math.floor(((i + 1) * total) / count)));
    if (a >= values.length) continue;
    let sum = 0;
    for (let f = a; f < b; f++) sum += values[f];
    raw[i] = sum / (b - a);
  }
  // Stretch between the quiet and loud ends of this track, so every track uses the full height.
  const sorted = Array.from(raw)
    .filter((v) => !Number.isNaN(v))
    .sort((x, y) => x - y);
  if (!sorted.length) return out.fill(0.12);
  const lo = sorted[Math.floor(sorted.length * 0.04)],
    hi = sorted[Math.floor(sorted.length * 0.98)];
  const span = Math.max(0.02, hi - lo);
  for (let i = 0; i < count; i++) {
    const v = Number.isNaN(raw[i]) ? 0 : Math.min(1, Math.max(0, (raw[i] - lo) / span));
    out[i] = 0.12 + 0.88 * v ** 1.4;
  }
  return out;
}
