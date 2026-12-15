<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  // Frequency-band visualizer for Theater's idle state. Rust analyses the current track once (bands per frame);
  // frames are looked up by playback position, so bars move with what is heard. Bass sits in the middle,
  // highs fan out to both sides; drawn as bars mirrored above and below a centre line, bars rising from the bottom,
  // or one smooth wave (look).
  // Because the whole track is known up front, each track is scaled to itself (a quiet soundtrack still reaches
  // full height in its loud parts), hits are found ahead of time, and every frame gets a section intensity
  // (how loud this part is compared with the rest of the song).
  // Bars take the album's colours (palette) when known. onenergy reports the song's overall energy,
  // averaged over several seconds so it follows sections (intro, chorus), never single beats.
  // onlevels reports smoothed bass/mid/high/loudness, plus kick (hit flash, fast decay) and lift (section intensity),
  // all 0..1, for the rest of the scene to react with.
  // mood (calm..energetic, per track), tension (build-up ahead), burst (a drop just landed, slow decay) and beat
  // (estimated BPM, 0 when unclear) let the backdrop feel the track's character, not just its level.
  type Levels = {
    bass: number;
    mid: number;
    high: number;
    loud: number;
    kick: number;
    lift: number;
    mood: number;
    tension: number;
    burst: number;
    beat: number;
  };
  let {
    active,
    look = 'mirror',
    playing,
    position,
    length = 0,
    trackId,
    palette = [],
    onenergy,
    onlevels,
  }: {
    active: boolean;
    /** mirror: bars mirrored around a centre line; rise: bars from the bottom; wave: one smooth mirrored shape. */
    look?: 'mirror' | 'rise' | 'wave';
    playing: boolean;
    position: number;
    length?: number;
    trackId: number;
    palette?: number[][];
    onenergy?: (energy: number) => void;
    onlevels?: (l: Levels) => void;
  } = $props();
  let canvas: HTMLCanvasElement;
  type Track = {
    id: number;
    bands: number;
    fps: number;
    count: number;
    frames: Uint8Array;
    hits: Float32Array;
    lift: Float32Array;
    tension: Float32Array;
    drops: Float32Array;
    mood: number;
    bpm: number;
    pitch: Float32Array;
    tone: Float32Array;
  };
  let data: Track | null = null;
  // Frames are drawn at most every 12 ms while the bars show (60 to 80 a second, whatever the screen's rate) and every
  // 30 ms while only the levels are needed. Paused, the loop stops once everything has settled; any change wakes it.
  const SHOWN_MS = 12,
    HIDDEN_MS = 30,
    SETTLE_MS = 10000;
  let wake = () => {};
  const inputs = $derived([playing, active, look, trackId, position, length, palette.join()].join('|'));
  $effect(() => {
    void inputs;
    wake();
  });
  let pos = 0,
    posAt = 0;
  let len = 0;
  $effect(() => {
    len = length;
  });
  $effect(() => {
    pos = position;
    posAt = performance.now();
  });

  // One pass over the track when its analysis arrives (a few ms even for long tracks).
  function prepare(id: number, raw: Uint8Array, n: number, fps: number): Track {
    const count = Math.floor(raw.length / n),
      frames = new Uint8Array(count * n),
      col = new Uint8Array(count);
    // Per band: map the track's own quiet..loud range to 0..1. A floor keeps near-silent bands from being blown up into noise.
    for (let b = 0; b < n; b++) {
      let k = 0;
      for (let i = 0; i < count; i++) {
        const v = raw[i * n + b];
        if (v > 8) col[k++] = v;
      }
      const s = col.subarray(0, k).sort(),
        q = (p: number) => (k ? s[Math.min(k - 1, Math.floor(p * k))] : 0);
      const top = Math.max(q(0.98), 70),
        lo = Math.min(q(0.3), top - 40) * 0.7,
        span = top - lo;
      for (let i = 0; i < count; i++) {
        const v = (raw[i * n + b] - lo) / span;
        frames[i * n + b] = v <= 0 ? 0 : v >= 1 ? 255 : Math.round(v * 255);
      }
    }
    // Loudness and onset strength (rise in level since the previous frame, bass weighted) per frame.
    const loud = new Float32Array(count),
      flux = new Float32Array(count);
    for (let i = 0; i < count; i++) {
      let s = 0,
        f = 0;
      for (let b = 0; b < n; b++) {
        const v = frames[i * n + b];
        s += v;
        if (i) {
          const up = v - frames[(i - 1) * n + b];
          if (up > 0) f += up * (b < n * 0.2 ? 1.6 : 1);
        }
      }
      loud[i] = s / n / 255;
      flux[i] = f / n / 255;
    }
    // Hits: local peaks clearly above the recent average, at least ~130 ms apart.
    const sorted = Float32Array.from(flux).sort(),
      fq = (p: number) => (count ? sorted[Math.min(count - 1, Math.floor(p * count))] : 0);
    const base = fq(0.6),
      top = Math.max(fq(0.985), base + 1e-3),
      hits = new Float32Array(count),
      win = Math.round(fps * 0.5),
      gap = Math.round(fps * 0.13);
    let recent = 0,
      lastHit = -gap;
    for (let i = 0; i < count; i++) {
      const thr = Math.max(base, (recent / win) * 1.5),
        f = flux[i];
      if (f > thr && f >= (flux[i - 1] ?? 0) && f >= (flux[i + 1] ?? 0) && i - lastHit >= gap) {
        hits[i] = Math.max(0.3, Math.min(1, Math.sqrt((f - thr) / (top - thr))));
        lastHit = i;
      }
      recent += f;
      if (i >= win) recent -= flux[i - win];
    }
    // Section intensity: loudness averaged over ~4 s around each frame, ranked against the whole track
    // and blended with its absolute level so a uniformly loud song still reads as loud.
    const half = fps * 2,
      sec = new Float32Array(count);
    let acc = 0,
      lo2 = 0,
      hi2 = 0;
    for (let i = 0; i < count; i++) {
      while (hi2 < count && hi2 <= i + half) acc += loud[hi2++];
      while (lo2 < i - half) acc -= loud[lo2++];
      sec[i] = acc / (hi2 - lo2);
    }
    const ranks = Float32Array.from(sec).sort(),
      peak = Math.max(ranks[count - 1] ?? 0, 1e-3),
      lift = new Float32Array(count);
    for (let i = 0; i < count; i++) {
      let a = 0,
        z = count;
      while (a < z) {
        const m = (a + z) >> 1;
        if (ranks[m] < sec[i]) a = m + 1;
        else z = m;
      }
      const r = a / Math.max(1, count - 1);
      lift[i] = Math.min(1, 0.65 * r * r + (0.35 * sec[i]) / peak);
    }
    // Tension: the section is getting louder over the next ~2 s (a build-up).
    const ahead = Math.round(fps * 2),
      tension = new Float32Array(count);
    for (let i = 0; i < count; i++)
      tension[i] = Math.max(0, Math.min(1, ((sec[Math.min(count - 1, i + ahead)] - sec[i]) / peak) * 5));
    // Drops: the next ~0.4 s is clearly louder than the last ~2 s. Strongest point of each jump, at least 6 s apart.
    const sum = new Float32Array(count + 1);
    for (let i = 0; i < count; i++) sum[i + 1] = sum[i] + loud[i];
    const mean = (a: number, z: number) => {
      const lo = Math.max(0, a),
        hi = Math.min(count, z);
      return hi > lo ? (sum[hi] - sum[lo]) / (hi - lo) : 0;
    };
    const jump = new Float32Array(count),
      drops = new Float32Array(count),
      shortW = Math.round(fps * 0.4),
      longW = fps * 2,
      near = Math.round(fps * 0.5);
    for (let i = longW; i < count; i++) jump[i] = mean(i, i + shortW) - mean(i - longW, i);
    let lastDrop = -fps * 6;
    for (let i = 0; i < count; i++) {
      const j = jump[i];
      if (j < 0.15 || i - lastDrop < fps * 6) continue;
      let best = true;
      for (let k = Math.max(0, i - near); k <= Math.min(count - 1, i + near) && best; k++)
        if (jump[k] > j) best = false;
      if (best) {
        drops[i] = 0.35 + 0.65 * Math.min(1, (j - 0.15) / 0.25);
        lastDrop = i;
      }
    }
    // Tempo: autocorrelation of onset strength over 60..180 BPM, nudged toward ~120 to avoid half/double picks.
    let fm = 0;
    for (let i = 0; i < count; i++) fm += flux[i];
    fm /= Math.max(1, count);
    let zero = 0;
    for (let i = 0; i < count; i++) zero += (flux[i] - fm) ** 2;
    let bpm = 0,
      bestScore = 0;
    for (let lag = Math.round((fps * 60) / 180); lag <= Math.round((fps * 60) / 60); lag++) {
      let s = 0;
      for (let i = lag; i < count; i++) s += (flux[i] - fm) * (flux[i - lag] - fm);
      const corr = zero > 0 ? s / zero : 0,
        b = (fps * 60) / lag,
        score = corr * Math.exp(-0.5 * (Math.log2(b / 120) / 0.9) ** 2);
      if (corr > 0.06 && score > bestScore) {
        bestScore = score;
        bpm = b;
      }
    }
    // Mood: one calm..energetic value for the whole track, from absolute traits (not ranked within the track):
    // tempo, how often hits land, how dense/compressed it is (level relative to its own peaks) and how bright.
    let audible = 0,
      hitCount = 0,
      dense = 0,
      lows = 0,
      highs = 0;
    for (let i = 0; i < count; i++) {
      if (loud[i] < 0.05) continue;
      audible++;
      if (hits[i]) hitCount++;
      let s = 0;
      for (let b = 0; b < n; b++) {
        const v = raw[i * n + b];
        s += v;
        if (b < n * 0.15) lows += v / (n * 0.15);
        else if (b >= n * 0.5) highs += v / (n * 0.5);
      }
      dense += s / n / 255;
    }
    const clamp01 = (v: number) => Math.max(0, Math.min(1, v)),
      seconds = audible / fps,
      rate = seconds > 0 ? hitCount / seconds : 0,
      tempoN = bpm ? clamp01((bpm - 70) / 80) : clamp01((rate - 0.8) / 2.5),
      rateN = clamp01((rate - 0.8) / 2.5),
      denseN = audible ? clamp01((dense / audible - 0.3) / 0.35) : 0,
      brightN = audible ? clamp01(((highs - lows) / audible / 255 + 0.25) / 0.35) : 0;
    const mood = clamp01(0.4 * tempoN + 0.25 * rateN + 0.2 * denseN + 0.15 * brightN);
    // Melody: the band that stands out most in the mid/high range, refined between bands, with how clearly it stands out.
    // Smoothed forward and backward so the trace glides with the tune instead of jittering between bands.
    const a0 = Math.floor(n * 0.18),
      a1 = Math.floor(n * 0.9),
      pitch = new Float32Array(count),
      tone = new Float32Array(count);
    for (let i = 0; i < count; i++) {
      let best = a0,
        bv = -1,
        s = 0;
      for (let b = a0; b < a1; b++) {
        const v = frames[i * n + b];
        s += v;
        if (v > bv) {
          bv = v;
          best = b;
        }
      }
      const l = best > a0 ? frames[i * n + best - 1] : bv,
        r = best < a1 - 1 ? frames[i * n + best + 1] : bv,
        den = l - 2 * bv + r;
      const at = best + (den < 0 ? Math.max(-0.5, Math.min(0.5, (0.5 * (l - r)) / den)) : 0);
      pitch[i] = (at - a0) / (a1 - 1 - a0);
      tone[i] = Math.max(0, Math.min(1, ((bv - s / (a1 - a0)) / 255 - 0.12) / 0.3)) * Math.min(1, bv / 160);
    }
    for (const dir of [1, -1]) {
      let p = pitch[dir > 0 ? 0 : count - 1] ?? 0,
        q = 0;
      for (let j = 0; j < count; j++) {
        const i = dir > 0 ? j : count - 1 - j;
        // Pitch follows only while the melody is clear; otherwise it holds where it was.
        const k = 0.06 + 0.18 * tone[i];
        p += (pitch[i] - p) * k;
        pitch[i] = p;
        q += (tone[i] - q) * 0.06;
        tone[i] = q;
      }
    }
    return { id, bands: n, fps, count, frames, hits, lift, tension, drops, mood, bpm, pitch, tone };
  }

  $effect(() => {
    const id = trackId;
    if (!id || data?.id === id) return;
    let cancelled = false,
      tries = 0;
    const load = async () => {
      try {
        const buffer = await invoke<ArrayBuffer>('library_spectrum');
        const bytes = new Uint8Array(buffer),
          view = new DataView(buffer);
        if (cancelled || bytes.length < 12 || bytes[0] !== 67 || bytes[1] !== 83) return;
        const got = Number(view.getBigInt64(4, true));
        // The player may still be switching tracks; ask again shortly.
        if (got !== id) {
          if (++tries < 6) setTimeout(load, 400);
          return;
        }
        if (bytes[2] > 0 && bytes[3] > 0) {
          data = prepare(id, bytes.subarray(12), bytes[2], bytes[3]);
          wake();
        }
      } catch {
        if (!cancelled && ++tries < 3) setTimeout(load, 1000);
      }
    };
    void load();
    return () => {
      cancelled = true;
    };
  });
  onMount(() => {
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const reduce = matchMedia('(prefers-reduced-motion:reduce)').matches;
    let w = 0,
      h = 0,
      raf = 0,
      last = 0,
      wokeAt = 0,
      liftCss = '',
      rgb = [139, 92, 246];
    const rgba = (c: number[], a: number) => `rgba(${c[0]},${c[1]},${c[2]},${a})`;
    const toward = (c: number[], to: number, k: number) => c.map((v) => Math.round(v + (to - v) * k));
    let peak = new Float32Array(0),
      glow = new Float32Array(0),
      waitSince = 0,
      wait = 0,
      rise = 1;
    const env = [0, 0, 0, 0];
    let level = new Float32Array(0),
      c1 = [0, 0, 0],
      c2 = [0, 0, 0],
      tinted = false,
      fromArt = false,
      catchUp = 0,
      energy = 0,
      sent = -1;
    let kick = 0,
      lift = 0,
      liftSent = -1,
      seen = -1,
      seenId = 0,
      mel = 0,
      tension = 0,
      burst = 0,
      mood = 0.35,
      moodSent = -1;
    const fit = () => {
      const r = canvas.getBoundingClientRect(),
        d = Math.min(2, devicePixelRatio || 1);
      w = r.width;
      h = r.height;
      canvas.width = Math.max(1, Math.round(w * d));
      canvas.height = Math.max(1, Math.round(h * d));
      ctx.setTransform(d, 0, 0, d, 0, 0);
      readAccent();
      wake(); // resizing clears the canvas
    };
    // Canvas needs plain rgb: resolve the current accent (album colour or neutral) through the computed style.
    // Read again each time the strip appears, since the accent changes with the track.
    const readAccent = () => {
      canvas.style.color = 'var(--accent)';
      const m = getComputedStyle(canvas).color.match(/[\d.]+/g);
      if (m && m.length >= 3) rgb = m.slice(0, 3).map(Number);
    };
    const ro = new ResizeObserver(fit);
    ro.observe(canvas);
    fit();
    const draw = (now: number) => {
      if (!playing && now - wokeAt > SETTLE_MS) {
        raf = 0;
        return;
      }
      raf = requestAnimationFrame(draw);
      if (now - last < (active ? SHOWN_MS : HIDDEN_MS)) return;
      const dt = Math.min(0.05, (now - (last || now)) / 1000);
      last = now;
      const n = data?.bands ?? 48;
      if (level.length !== n) {
        level = new Float32Array(n);
        peak = new Float32Array(n);
        glow = new Float32Array(n);
      }
      // Target level per band: interpolated between analysis frames at the current playback time.
      const t = pos + (playing ? (now - posAt) / 1000 : 0);
      const d = data && data.id === trackId ? data : null;
      // Waiting for the analysis (after a short grace so quick tracks never show it): a dim pulse radiates from the centre.
      // When data arrives the real bars rise outward from the centre while the pulse fades.
      if (playing && trackId && !d) {
        if (!waitSince) waitSince = now;
      } else waitSince = 0;
      const waitTo = waitSince && now - waitSince > 400 ? 1 : 0;
      wait += (waitTo - wait) * Math.min(1, dt * 1.5);
      rise = d ? Math.min(1, rise + dt / 0.9) : 0;
      const sweep = ((t0) => t0 - Math.floor(t0))(now / 3200);
      const f = d ? t * d.fps : 0,
        i0 = Math.floor(f),
        frac = f - i0,
        count = d ? d.count : 0,
        live = !!d && playing && i0 >= 0 && i0 < count;
      // Hits passed since the last frame fire the kick; a seek or track change only resyncs.
      if (live && d) {
        if (seenId === d.id && i0 > seen && i0 - seen < 8) {
          for (let j = seen + 1; j <= i0; j++) {
            if (d.hits[j] > kick) kick = d.hits[j];
            if (d.drops[j] > burst) burst = d.drops[j];
          }
        }
        seen = i0;
        seenId = d.id;
      }
      kick *= Math.exp(-dt * 5.5);
      burst *= Math.exp(-dt * 0.9);
      // A drop releases the build-up that led to it.
      const tensionTo = live && d ? d.tension[i0] * rise * (1 - burst) : 0;
      tension += (tensionTo - tension) * Math.min(1, dt * 0.8);
      mood += ((d ? d.mood : 0.35) - mood) * Math.min(1, dt * 0.5);
      // Section intensity, read half a second ahead so the scene starts to swell as a big part arrives.
      const liftTo = live && d ? d.lift[Math.min(count - 1, i0 + Math.round(d.fps * 0.5))] * rise : 0;
      lift += (liftTo - lift) * Math.min(1, dt * (liftTo > lift ? 1.2 : 0.6));
      for (let b = 0; b < n; b++) {
        let target = 0;
        if (live && d) {
          const a = d.frames[i0 * n + b],
            c = i0 + 1 < count ? d.frames[(i0 + 1) * n + b] : a;
          const g = Math.max(0, Math.min(1, rise * 1.5 - (b / n) * 0.5));
          target = Math.pow((a + (c - a) * frac) / 255, 1.35) * g * g * (3 - 2 * g);
          // A hit kicks the low and mid bars up a little further.
          target = Math.min(1, target * (1 + kick * (b < n * 0.4 ? 0.06 : 0.03)));
        }
        if (wait > 0.01) {
          const x = b / n - sweep;
          target = Math.max(target, wait * (0.05 + 0.1 * Math.exp(-x * x * 70)));
        }
        // Quick but soft attack, long release: hits read clearly without flicker.
        level[b] += (target - level[b]) * Math.min(1, dt * (target > level[b] ? 16 : 4));
      }
      for (let b = 0; b < n; b++) peak[b] = Math.max(level[b], peak[b] - dt * 0.3);
      // Region levels: quick attack (~60 ms) and slow release (~0.7 s) so the scene swells instead of flickering.
      const avg = (a: number, z: number) => {
        let s = 0;
        const lo = Math.floor(a),
          hi = Math.max(lo + 1, Math.floor(z));
        for (let b = lo; b < hi; b++) s += level[b];
        return s / (hi - lo);
      };
      const want = [avg(0, n * 0.15), avg(n * 0.15, n * 0.5), avg(n * 0.5, n), avg(0, n)];
      let moved = kick > 0.002;
      for (let i = 0; i < 4; i++) {
        const t2 = Math.min(1, want[i] * 1.25);
        const before = env[i];
        env[i] += (t2 - env[i]) * Math.min(1, dt * (t2 > env[i] ? 2.5 : 1));
        if (Math.abs(env[i] - before) > 0.0005) moved = true;
      }
      if (Math.abs(lift - liftSent) > 0.002) {
        liftSent = lift;
        moved = true;
      }
      if (burst > 0.002 || tension > 0.002 || Math.abs(mood - moodSent) > 0.002) {
        moodSent = mood;
        moved = true;
      }
      if (moved)
        onlevels?.({
          bass: env[0],
          mid: env[1],
          high: env[2],
          loud: env[3],
          kick: reduce ? 0 : kick,
          lift,
          mood,
          tension,
          burst: reduce ? 0 : burst,
          beat: d ? d.bpm : 0,
        });
      let sum = 0;
      for (let b = 0; b < n; b++) sum += level[b];
      energy += (Math.min(1, (sum / n) * 1.25) - energy) * Math.min(1, dt * 0.25);
      if (Math.abs(energy - sent) > 0.004) {
        sent = energy;
        onenergy?.(energy);
      }
      if (!active) {
        tinted = false;
        return;
      }
      const shownLift = lift.toFixed(2);
      if (shownLift !== liftCss) canvas.style.setProperty('--lift', (liftCss = shownLift));
      // Colours glide to the new album's palette instead of jumping. On appearing they start at the album colours;
      // if the artwork palette is still loading they start at the accent and catch up quickly once it arrives.
      // Never darker than readable on the backdrop, whatever the artwork gave us. The backdrop is tinted with the
      // same palette, so the bars must stand out by being light, not by their colour alone.
      const vis = (c: number[]) => {
        const m = Math.max(c[0], c[1], c[2], 1);
        return m >= 225 ? c : c.map((v) => Math.min(255, Math.round((v * 225) / m)));
      };
      if (!tinted) readAccent();
      const p1 = vis(palette[0] ?? rgb),
        p2 = vis(palette[1] ?? palette[0] ?? rgb);
      if (!tinted) {
        c1 = [...p1];
        c2 = [...p2];
        tinted = true;
        fromArt = palette.length > 0;
      }
      if (palette.length && !fromArt) {
        fromArt = true;
        catchUp = 0.4;
      }
      catchUp = Math.max(0, catchUp - dt);
      const k = Math.min(1, dt * (catchUp > 0 ? 10 : 2));
      for (let i = 0; i < 3; i++) {
        c1[i] += (p1[i] - c1[i]) * k;
        c2[i] += (p2[i] - c2[i]) * k;
      }
      // Played bars carry a vivid, light version of the album colours (saturation pushed up, then kept bright),
      // so they contrast with the pale unplayed part and the softer backdrop. Intense sections run slightly brighter;
      // hits never change the colour.
      const vivid = (c: number[], k: number) => {
        const g = 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
        return vis(c.map((v) => Math.max(0, Math.min(255, Math.round(g + (v - g) * k)))));
      };
      const C1 = toward(vivid(c1, 1.6), 255, lift * 0.08),
        C2 = vivid(c2, 1.4);
      ctx.clearRect(0, 0, w, h);
      // Calm parts use about half the strip; the loudest sections fill it. Mirrored and wave shapes grow both ways
      // from the centre line; bars from the bottom grow up from the strip's lower edge, so they get its full height.
      const style = look,
        up = style === 'rise',
        mid = up ? h - 3 : h / 2,
        max = (up ? h - 6 : h / 2 - 3) * (0.5 + 0.5 * lift),
        slot = w / (n * 2),
        bar = Math.max(1.5, slot * 0.55),
        r = bar / 2;
      // A bar of length v covers mid - v .. mid + v, or mid - v .. mid when it rises from the bottom.
      const span = (v: number) => (up ? v : v * 2);
      const grad = ctx.createLinearGradient(0, mid - max, 0, up ? mid : mid + max);
      const tip = rgba(toward(C2, 255, 0.35), 0.95);
      grad.addColorStop(0, tip);
      grad.addColorStop(up ? 1 : 0.5, rgba(C1, 1));
      if (!up) grad.addColorStop(1, tip);
      ctx.fillStyle = grad;
      ctx.shadowColor = rgba(C1, 0.75);
      ctx.shadowBlur = 5 + lift * 4;
      ctx.beginPath();
      if (style === 'wave') {
        // One smooth outline through the bar heights (highs on the outside, bass in the middle), mirrored below
        // the centre line. Never thinner than a hairline, so silence still reads as a line.
        const pts: number[][] = [[0, 0]];
        for (let b = n - 1; b >= 0; b--) pts.push([w / 2 - (b + 0.5) * slot, Math.max(1, level[b] * max)]);
        for (let b = 0; b < n; b++) pts.push([w / 2 + (b + 0.5) * slot, Math.max(1, level[b] * max)]);
        pts.push([w, 0]);
        for (const s of [-1, 1]) {
          const path = s < 0 ? pts : [...pts].reverse();
          if (s < 0) ctx.moveTo(path[0][0], mid);
          for (let i = 1; i < path.length; i++) {
            const [x0, a0] = path[i - 1],
              [x1, a1] = path[i];
            ctx.quadraticCurveTo(x0, mid + s * a0, (x0 + x1) / 2, mid + (s * (a0 + a1)) / 2);
          }
          ctx.lineTo(path[path.length - 1][0], mid);
        }
        ctx.closePath();
      } else
        for (let b = 0; b < n; b++) {
          const half = Math.max(r, level[b] * max);
          for (const side of [-1, 1]) {
            const x = w / 2 + side * (b + 0.5) * slot - bar / 2;
            ctx.roundRect(x, mid - half, bar, span(half), r);
          }
        }
      ctx.fill();
      ctx.shadowBlur = 0;
      // Melody: the bars at the band that stands out most in the mid/high range glow, on the same frequency
      // axis as the bars. Bright where the melody is clear, gone where nothing stands out; the glow fades behind it
      // as the tune moves, leaving a short trail.
      mel += ((live ? 1 : 0) - mel) * Math.min(1, dt * 3);
      const fade = Math.exp(-dt * 4);
      for (let b = 0; b < n; b++) glow[b] *= fade;
      if (live && d) {
        const j = Math.min(count - 1, i0 + 1),
          p = d.pitch[i0] + (d.pitch[j] - d.pitch[i0]) * frac,
          a = (d.tone[i0] + (d.tone[j] - d.tone[i0]) * frac) * mel,
          a0 = Math.floor(n * 0.18),
          a1 = Math.floor(n * 0.9),
          at = a0 + p * (a1 - 1 - a0);
        for (let b = Math.max(0, Math.floor(at - 3)); b <= Math.min(n - 1, Math.ceil(at + 3)); b++) {
          const x = b - at;
          glow[b] = Math.max(glow[b], a * Math.exp(-x * x * 0.7));
        }
      }
      // Drawn as a hot halo behind the bars (never over them), so the bar colours keep meaning played/unplayed:
      // a more saturated mix of the two album colours, glowing out around the melody bars (or that part of the wave).
      const hot = vivid(
          C1.map((v, i) => v + (C2[i] - v) * 0.3),
          1.8
        ),
        pad = 2;
      ctx.globalCompositeOperation = 'destination-over';
      ctx.fillStyle = rgba(hot, 0.6);
      ctx.shadowColor = rgba(hot, 0.95);
      ctx.shadowBlur = 10 + lift * 6;
      for (let b = 0; b < n; b++) {
        if (glow[b] < 0.03) continue;
        const half = Math.max(r, level[b] * max) + pad;
        ctx.globalAlpha = Math.min(1, glow[b]) * 0.9;
        ctx.beginPath();
        for (const side of [-1, 1])
          ctx.roundRect(
            w / 2 + side * (b + 0.5) * slot - bar / 2 - pad,
            mid - half,
            bar + pad * 2,
            span(half) + (up ? pad : 0),
            r + pad
          );
        ctx.fill();
      }
      ctx.globalCompositeOperation = 'source-over';
      ctx.globalAlpha = 1;
      ctx.shadowBlur = 0;
      // Peak caps hover above the bars (and below them when mirrored) and fall slowly. The wave has none.
      ctx.fillStyle = tip;
      ctx.globalAlpha = 0.55;
      ctx.beginPath();
      for (let b = 0; b < n && style !== 'wave'; b++) {
        if (peak[b] < level[b] + 0.04) continue;
        const y = peak[b] * max,
          x0 = (b + 0.5) * slot - bar / 2;
        for (const side of [-1, 1]) {
          const x = side < 0 ? w / 2 - x0 - bar : w / 2 + x0;
          for (const s2 of up ? [-1] : [-1, 1])
            ctx.roundRect(x, mid + s2 * (y + 2) - (s2 < 0 ? bar * 0.8 : 0), bar, bar * 0.8, r);
        }
      }
      ctx.fill();
      ctx.globalAlpha = 1;
      // Track progress, left to right like a progress bar, shown by colour: what has played keeps the album colours,
      // what is still to come turns pale (near white) and slightly fainter, so every bar stays readable.
      // A short soft edge at the playhead. Length is the track's, else the analysis's.
      const total = len > 0 ? len : d && count ? count / d.fps : 0;
      if (total > 0 && rise > 0) {
        const px = Math.max(0, Math.min(1, t / total)) * w,
          edge = 6,
          pale = toward(C1, 255, 0.9),
          // Greyscale art has no hue to tell played from unplayed, so there the unplayed part also drops much fainter:
          // played = bright, unplayed = dim, instead of pale on pale.
          sat = (Math.max(...C1) - Math.min(...C1)) / Math.max(...C1, 1),
          neutral = Math.max(0, Math.min(1, 1 - sat / 0.4)),
          dim = 0.4 + 0.35 * neutral;
        const ramp = (c: number[], a: number) => {
          const g = ctx.createLinearGradient(px - edge, 0, px + edge, 0);
          g.addColorStop(0, rgba(c, 0));
          g.addColorStop(1, rgba(c, a));
          return g;
        };
        ctx.globalCompositeOperation = 'source-atop';
        ctx.fillStyle = ramp(pale, rise);
        ctx.fillRect(px - edge, 0, w - px + edge, h);
        ctx.globalCompositeOperation = 'destination-out';
        ctx.fillStyle = ramp([0, 0, 0], dim * rise);
        ctx.fillRect(px - edge, 0, w - px + edge, h);
        ctx.globalCompositeOperation = 'source-over';
      }
    };
    wake = () => {
      wokeAt = performance.now();
      if (!raf) raf = requestAnimationFrame(draw);
    };
    wake();
    return () => {
      wake = () => {};
      cancelAnimationFrame(raf);
      ro.disconnect();
      onenergy?.(0);
      onlevels?.({ bass: 0, mid: 0, high: 0, loud: 0, kick: 0, lift: 0, mood: 0.35, tension: 0, burst: 0, beat: 0 });
    };
  });
</script>

<canvas bind:this={canvas} class="spectrum" class:on={active} aria-hidden="true"></canvas>

<style>
  /* A strip below the artwork, never over it. Its row is --spectrum-h; it extends --spectrum-drop further down
     over the controls, which are hidden whenever it shows. Brighter in intense sections. */
  .spectrum {
    position: relative;
    flex: none;
    align-self: center;
    width: min(calc(100% - 48px), 680px);
    height: calc(var(--spectrum-h, 48px) + var(--spectrum-drop, 0px));
    margin-bottom: calc(-6px - var(--spectrum-drop, 0px));
    z-index: 1;
    pointer-events: none;
    opacity: 0;
    transition: opacity 0.35s;
    mask-image: linear-gradient(90deg, transparent, #000 15%, #000 85%, transparent);
  }
  .spectrum.on {
    opacity: calc(0.75 + var(--lift, 0) * 0.25);
  }
  @media (prefers-reduced-motion: reduce) {
    .spectrum {
      transition: none;
    }
  }
</style>
