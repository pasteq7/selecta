<script lang="ts">
  import type { Summary } from './lib/stats';
  import { plural, size } from './lib/statsFormat';
  import './stats-shared.css';

  // How the library grew: running totals per month as one quiet area, with the totals above it.
  let { growth }: { growth: Summary['growth'] } = $props();

  type Point = { index: number; total: number; tracks: number; albums: number; bytes: number };
  const monthIndex = (key: string) => {
    const [y, m] = key.split('-').map(Number);
    return y * 12 + m - 1;
  };
  const now = new Date();
  const thisMonth = now.getFullYear() * 12 + now.getMonth();
  const monthLabel = (index: number, long = false) =>
    new Date(Math.floor(index / 12), index % 12, 1).toLocaleDateString(undefined, {
      month: long ? 'long' : 'short',
      year: 'numeric',
    });

  const totals = $derived(
    growth.reduce(
      (t, g) => ({
        tracks: t.tracks + g.tracks,
        albums: t.albums + g.albums,
        bytes: t.bytes + g.bytes,
        seconds: t.seconds + g.seconds,
      }),
      { tracks: 0, albums: 0, bytes: 0, seconds: 0 }
    )
  );

  // One point per month, gaps filled. A few stray old files (say 10 tracks from 2015) would
  // stretch the chart into a long flat line, so it starts where the library reached 1% of its
  // size, one month early so the first rise is visible; earlier tracks are the starting level.
  const points = $derived.by(() => {
    if (!growth.length) return [] as Point[];
    const byMonth = new Map(growth.map((g) => [monthIndex(g.month), g]));
    const threshold = totals.tracks * 0.01;
    let start = monthIndex(growth[0].month);
    let base = 0;
    for (const g of growth) {
      if (base + g.tracks >= threshold) {
        start = monthIndex(g.month);
        break;
      }
      base += g.tracks;
    }
    const last = Math.max(thisMonth, monthIndex(growth.at(-1)!.month));
    const out: Point[] = [];
    let total = base;
    for (let index = start - 1; index <= last; index++) {
      const g = index >= start ? byMonth.get(index) : undefined;
      total += g?.tracks ?? 0;
      out.push({ index, total, tracks: g?.tracks ?? 0, albums: g?.albums ?? 0, bytes: g?.bytes ?? 0 });
    }
    return out;
  });
  const top = $derived(Math.max(1, ...points.map((p) => p.total)) * 1.08);
  const W = 1000,
    H = 100;
  const x = (i: number) => (points.length > 1 ? (i / (points.length - 1)) * W : W / 2);
  const y = (total: number) => H - (total / top) * H;
  const line = $derived(points.map((p, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(p.total).toFixed(1)}`).join(''));
  const area = $derived(points.length ? `${line}L${W},${H}L0,${H}Z` : '');
  const added = $derived(points.find((p) => p.index === thisMonth)?.tracks ?? 0);

  let active = $state<number | null>(null);
  const shown = $derived(active === null ? null : points[active]);
  let plot = $state<HTMLDivElement>();
  function hover(e: PointerEvent) {
    if (!plot || points.length < 2) return;
    const box = plot.getBoundingClientRect();
    const t = Math.min(1, Math.max(0, (e.clientX - box.left) / box.width));
    active = Math.round(t * (points.length - 1));
  }
  function keys(e: KeyboardEvent) {
    const last = points.length - 1;
    const current = active ?? last;
    const next =
      e.key === 'ArrowLeft'
        ? current - 1
        : e.key === 'ArrowRight'
          ? current + 1
          : e.key === 'Home'
            ? 0
            : e.key === 'End'
              ? last
              : null;
    if (next === null) return;
    e.preventDefault();
    active = Math.min(last, Math.max(0, next));
  }
  const describe = (p: Point) =>
    `${monthLabel(p.index, true)}: ${plural(p.total, 'track')}, ${p.tracks ? `${p.tracks.toLocaleString()} added` : 'nothing added'}`;
  // Long listening totals read better in days: "186 days of music", not "4,476 h".
  const length = $derived.by(() => {
    const h = totals.seconds / 3600;
    return h >= 48
      ? { value: Math.round(h / 24).toLocaleString(), unit: 'days of music' }
      : { value: Math.round(h).toLocaleString(), unit: 'hours of music' };
  });
</script>

{#if points.length}
  <section class="card growth">
    <div class="card-head">
      <h2>Growth</h2>
      <span class="hint">
        {added ? `+${plural(added, 'track')} this month` : `Since ${monthLabel(points[1]?.index ?? points[0].index)}`}
      </span>
    </div>
    <dl class="totals">
      <div>
        <dt>tracks</dt>
        <dd>{totals.tracks.toLocaleString()}</dd>
      </div>
      <div>
        <dt>albums</dt>
        <dd>{totals.albums.toLocaleString()}</dd>
      </div>
      <div>
        <dt>{length.unit}</dt>
        <dd>{length.value}</dd>
      </div>
      <div>
        <dt>on disk</dt>
        <dd>{size(totals.bytes)}</dd>
      </div>
    </dl>
    <div
      class="plot"
      bind:this={plot}
      role="slider"
      tabindex="0"
      aria-label="Library size by month"
      aria-valuemin={0}
      aria-valuemax={points.length - 1}
      aria-valuenow={active ?? points.length - 1}
      aria-valuetext={describe(points[active ?? points.length - 1])}
      onpointermove={hover}
      onpointerleave={() => (active = null)}
      onkeydown={keys}
      onblur={() => (active = null)}
    >
      <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden="true">
        <defs>
          <linearGradient id="growth-fill" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stop-color="var(--accent)" stop-opacity="0.22" />
            <stop offset="1" stop-color="var(--accent)" stop-opacity="0" />
          </linearGradient>
        </defs>
        <path class="area" d={area} fill="url(#growth-fill)" />
        <path class="line" d={line} />
      </svg>
      {#if shown && active !== null}
        {@const left = (x(active) / W) * 100}
        <span class="rule" style:left={`${left}%`}></span>
        <span class="dot" style:left={`${left}%`} style:top={`${(y(shown.total) / H) * 100}%`}></span>
        <div class="tip" class:flip={left > 60} style:left={`${left}%`}>
          <span class="tip-month">{monthLabel(shown.index, true)}</span>
          <strong>{plural(shown.total, 'track')}</strong>
          <span class="tip-added">
            {#if shown.tracks}+{shown.tracks.toLocaleString()} added{shown.albums
                ? ` · ${plural(shown.albums, 'album')}`
                : ''} · {size(shown.bytes)}{:else}Nothing added{/if}
          </span>
        </div>
      {/if}
    </div>
    <div class="axis">
      <span>{monthLabel(points[0].index)}</span><span>{monthLabel(points.at(-1)!.index)}</span>
    </div>
  </section>
{/if}

<style>
  .growth {
    margin-bottom: 16px;
  }
  .totals {
    display: flex;
    flex-wrap: wrap;
    gap: 12px 40px;
    margin: 0 0 22px;
  }
  .totals div {
    display: flex;
    flex-direction: column-reverse;
    gap: 3px;
  }
  .totals dd {
    margin: 0;
    font-size: 24px;
    line-height: 1.1;
    font-weight: 600;
    letter-spacing: -0.4px;
    font-variant-numeric: tabular-nums;
  }
  .totals dt {
    font-size: 11px;
    color: var(--muted);
  }
  .plot {
    position: relative;
    height: 120px;
    border-bottom: 1px solid var(--line);
    outline: none;
    cursor: crosshair;
    touch-action: pan-y;
  }
  .plot:focus-visible {
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 45%, transparent);
    border-radius: 4px;
  }
  svg {
    display: block;
    width: 100%;
    height: 100%;
    overflow: visible;
  }
  .line {
    fill: none;
    stroke: var(--accent);
    stroke-width: 2;
    stroke-linejoin: round;
    stroke-linecap: round;
    vector-effect: non-scaling-stroke;
  }
  .rule {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 1px;
    background: var(--line);
    pointer-events: none;
  }
  .dot {
    position: absolute;
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 0 2px var(--field);
    transform: translate(-50%, -50%);
    pointer-events: none;
  }
  .tip {
    position: absolute;
    top: -6px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px 10px;
    margin-left: 12px;
    border-radius: 8px;
    border: 1px solid var(--line);
    background: var(--panel);
    font-size: 11px;
    white-space: nowrap;
    pointer-events: none;
    z-index: 1;
  }
  .tip.flip {
    transform: translateX(-100%);
    margin-left: -12px;
  }
  .tip strong {
    font-size: 13px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .tip-month,
  .tip-added {
    color: var(--muted);
  }
  .axis {
    display: flex;
    justify-content: space-between;
    margin-top: 6px;
    font-size: 10px;
    color: var(--muted);
  }
</style>
