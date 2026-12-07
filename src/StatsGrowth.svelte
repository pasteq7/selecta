<script lang="ts">
  import type { Summary } from './lib/stats';
  import { plural, size, tzOffset } from './lib/statsFormat';
  import './stats-shared.css';

  // How the library grew in Selecta: running totals of what it added, as one quiet area, with
  // the totals above it. Days for a short history, weeks within two years, months after that.
  let { growth }: { growth: Summary['growth'] } = $props();

  type Unit = 'day' | 'week' | 'month';
  type Point = { at: number; total: number; tracks: number; albums: number; bytes: number };
  const DAY = 86400;
  // Days arrive as local midnights in Unix seconds, so read them with UTC date methods.
  const today = Math.floor((Date.now() / 1000 + tzOffset()) / DAY) * DAY;
  const utc = (t: number) => new Date(t * 1000);
  function bucket(day: number, unit: Unit) {
    if (unit === 'day') return day;
    const d = utc(day);
    if (unit === 'week') return day - ((d.getUTCDay() + 6) % 7) * DAY;
    return Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), 1) / 1000;
  }
  function step(at: number, unit: Unit) {
    if (unit !== 'month') return at + (unit === 'week' ? 7 : 1) * DAY;
    const d = utc(at);
    return Date.UTC(d.getUTCFullYear(), d.getUTCMonth() + 1, 1) / 1000;
  }
  function label(at: number, unit: Unit, long = false) {
    const d = utc(at);
    if (unit === 'month')
      return d.toLocaleDateString(undefined, { month: long ? 'long' : 'short', year: 'numeric', timeZone: 'UTC' });
    const date = d.toLocaleDateString(undefined, {
      weekday: long && unit === 'day' ? 'short' : undefined,
      day: 'numeric',
      month: 'short',
      year: 'numeric',
      timeZone: 'UTC',
    });
    return unit === 'week' && long ? `Week of ${date}` : date;
  }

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
  const dated = $derived(growth.filter((g): g is typeof g & { day: number } => g.day !== null));
  const first = $derived(dated[0]?.day ?? null);
  const unit = $derived.by((): Unit => {
    const span = first === null ? 0 : (today - first) / DAY;
    return span <= 62 ? 'day' : span <= 730 ? 'week' : 'month';
  });
  // One point per day, week or month from the first scan to now, gaps filled. Tracks indexed
  // before Selecta kept added times are the starting level.
  const points = $derived.by(() => {
    if (first === null) return [] as Point[];
    const sums = new Map<number, Point>();
    for (const g of dated) {
      const at = bucket(g.day, unit);
      const p = sums.get(at) ?? { at, total: 0, tracks: 0, albums: 0, bytes: 0 };
      p.tracks += g.tracks;
      p.albums += g.albums;
      p.bytes += g.bytes;
      sums.set(at, p);
    }
    let total = growth.filter((g) => g.day === null).reduce((n, g) => n + g.tracks, 0);
    const out: Point[] = [];
    const end = Math.max(bucket(today, unit), bucket(dated.at(-1)!.day, unit));
    for (let at = bucket(first, unit); at <= end; at = step(at, unit)) {
      const p = sums.get(at) ?? { at, total: 0, tracks: 0, albums: 0, bytes: 0 };
      total += p.tracks;
      out.push({ ...p, total });
    }
    return out;
  });
  // What arrived after the first scan, which brought in the library as it was.
  const since = $derived(first === null ? 0 : dated.reduce((n, g) => n + (g.day > first ? g.tracks : 0), 0));
  const top = $derived(Math.max(1, ...points.map((p) => p.total)) * 1.08);
  const W = 1000,
    H = 100;
  const x = (i: number) => (points.length > 1 ? (i / (points.length - 1)) * W : W / 2);
  const y = (total: number) => H - (total / top) * H;
  const line = $derived(points.map((p, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(p.total).toFixed(1)}`).join(''));
  const area = $derived(points.length ? `${line}L${W},${H}L0,${H}Z` : '');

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
    `${label(p.at, unit, true)}: ${plural(p.total, 'track')}, ${p.tracks ? `${p.tracks.toLocaleString()} added` : 'nothing added'}`;
  // Long listening totals read better in days: "186 days of music", not "4,476 h".
  const length = $derived.by(() => {
    const h = totals.seconds / 3600;
    return h >= 48
      ? { value: Math.round(h / 24).toLocaleString(), unit: 'days of music' }
      : { value: Math.round(h).toLocaleString(), unit: 'hours of music' };
  });
</script>

{#if totals.tracks}
  <section class="card growth">
    <div class="card-head">
      <h2>Growth</h2>
      {#if first !== null}<span class="hint">
          {since ? `${plural(since, 'track')} added since ${label(first, 'day')}` : `Since ${label(first, 'day')}`}
        </span>{/if}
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
    {#if points.length > 1}<div
        class="plot"
        bind:this={plot}
        role="slider"
        tabindex="0"
        aria-label={`Library size by ${unit}`}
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
            <span class="tip-when">{label(shown.at, unit, true)}</span>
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
        <span>{label(points[0].at, unit)}</span><span>{label(points.at(-1)!.at, unit)}</span>
      </div>
    {:else}<p class="quiet">
        {first === null
          ? 'Growth starts with the next music Selecta adds.'
          : 'Growth shows here as Selecta adds more music.'}
      </p>{/if}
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
  .tip-when,
  .tip-added {
    color: var(--muted);
  }
  .quiet {
    margin: 0;
    font-size: 12px;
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
