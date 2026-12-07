<script module lang="ts">
  import type { Range, Summary } from './lib/stats';

  // The last summary of each range, kept across visits: coming back to Stats shows the
  // previous numbers at once while fresh ones load, instead of an empty page.
  const cache = new Map<Range, Summary>();
</script>

<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { message } from './lib/types';
  import { periodLabel, type RecapPeriod } from './Recap.svelte';
  import StatsLibrary from './StatsLibrary.svelte';
  import StatsLists from './StatsLists.svelte';
  import StatsRediscover from './StatsRediscover.svelte';
  import StatsShelves from './StatsShelves.svelte';
  import StatsTrends from './StatsTrends.svelte';
  import { hours, plural, tzOffset } from './lib/statsFormat';
  import './stats-shared.css';

  let {
    revision = null,
    disabled = false,
    onartist,
    onalbum,
    onplayalbum,
    onplayartist,
    onplaygenre,
    onplaytrack,
    onsave,
    onrecap,
  }: {
    revision?: number | null;
    disabled?: boolean;
    onartist: (name: string) => void;
    onalbum: (key: string, label: string) => void;
    onplayalbum: (key: string, label: string) => void;
    onplayartist: (name: string) => void;
    onplaygenre: (name: string) => void;
    onplaytrack: (track: { id: number; title: string; albumKey: string | null }) => void;
    onsave: (ids: number[], name: string) => void;
    onrecap: (period: RecapPeriod) => void;
  } = $props();
  let recaps = $state<RecapPeriod[]>([]);
  async function loadRecaps() {
    try {
      const r = await invoke<{ months: { period: string }[]; years: { period: string }[] }>('collection_action', {
        action: { kind: 'recaps', offset: -new Date().getTimezoneOffset() * 60 },
      });
      recaps = [
        ...r.years.map((y) => ({ kind: 'year' as const, key: y.period })),
        ...r.months.map((m) => ({ kind: 'month' as const, key: m.period })),
      ];
    } catch {
      recaps = [];
    }
  }

  const ranges: [Range, string][] = [
    ['week', '7 days'],
    ['month', '30 days'],
    ['year', 'This year'],
    ['all', 'All time'],
  ];
  const initialRange = savedRange();
  let range = $state<Range>(initialRange);
  let data = $state<Summary | null>(cache.get(initialRange) ?? null),
    loading = $state(true),
    error = $state(''),
    confirmClear = $state(false);
  let epoch = 0;

  function savedRange(): Range {
    try {
      const v = localStorage.getItem('selecta.statsRange');
      if (v === 'week' || v === 'month' || v === 'year' || v === 'all') return v;
    } catch {}
    return 'month';
  }
  function rangeStart(r: Range): number {
    const now = new Date();
    if (r === 'all') return 0;
    if (r === 'year') return Math.floor(new Date(now.getFullYear(), 0, 1).getTime() / 1000);
    const days = r === 'week' ? 6 : 29;
    return Math.floor(new Date(now.getFullYear(), now.getMonth(), now.getDate() - days).getTime() / 1000);
  }

  async function fetch() {
    const id = ++epoch;
    const r = range;
    loading = true;
    error = '';
    try {
      const result = await invoke<Summary>('collection_action', {
        action: { kind: 'stats', from: rangeStart(r), offset: tzOffset() },
      });
      cache.set(r, result);
      if (id === epoch) data = result;
    } catch (e) {
      if (id === epoch) error = message(e);
    } finally {
      if (id === epoch) loading = false;
    }
  }
  function pick(r: Range) {
    if (r === range) return;
    range = r;
    // Never show another range's numbers under this range's label.
    data = cache.get(r) ?? null;
    try {
      localStorage.setItem('selecta.statsRange', r);
    } catch {}
  }
  $effect(() => {
    void revision;
    void fetch();
    void loadRecaps();
  });

  async function setPaused(paused: boolean) {
    try {
      await invoke('collection_action', { action: { kind: 'historyPaused', paused } });
      await fetch();
    } catch (e) {
      error = message(e);
    }
  }
  async function clearHistory() {
    confirmClear = false;
    try {
      await invoke('collection_action', { action: { kind: 'clearHistory' } });
      cache.clear();
      await fetch();
    } catch (e) {
      error = message(e);
    }
  }

  const rangeLabel = $derived(ranges.find(([r]) => r === range)?.[1] ?? '');
</script>

<section class="stats" aria-busy={loading}>
  <div class="page">
    <header class="heading">
      <div class="title">
        <h1>Listening stats</h1>
        {#if data?.since}<small>
            Since {new Date(data.since * 1000).toLocaleDateString()}{data.paused ? ' · history paused' : ''}
          </small>{/if}
      </div>
      <div class="ranges" role="group" aria-label="Stats range">
        {#each ranges as [key, label] (key)}<button class:selected={range === key} onclick={() => pick(key)}>
            {label}
          </button>{/each}
      </div>
    </header>

    {#if error}<div class="note" role="alert">
        <p>{error}</p>
        <button class="secondary" onclick={() => void fetch()}>Retry</button>
      </div>
    {:else if !data}<div class="skeleton" role="status" aria-label="Loading stats">
        <div class="hero">
          <div class="lead"><i class="label"></i><i class="value"></i><i class="sub"></i></div>
          <div class="facts">
            {#each { length: 4 }, i (i)}<div><i class="label"></i><i class="fact"></i></div>{/each}
          </div>
        </div>
        <div class="trends">
          {#each { length: 2 }, i (i)}<div class="card"><i class="label"></i><i class="chart"></i></div>{/each}
        </div>
        <div class="section-head"><i class="label"></i></div>
        <div class="shelf">
          {#each { length: 7 }, i (i)}<div><i class="cover"></i><i class="sub"></i><i class="label"></i></div>{/each}
        </div>
        <div class="lists">
          {#each { length: 2 }, i (i)}<div class="card">
              <i class="label"></i>{#each { length: 6 }, j (j)}<i class="row"></i>{/each}
            </div>{/each}
        </div>
      </div>
    {:else if data && !data.plays}<div class="note">
        <strong>{data.since ? 'Nothing played in this range' : 'No listening history yet'}</strong>
        <p>
          {data.since
            ? `Nothing played in the last ${rangeLabel.toLowerCase()}. Try a longer range.`
            : 'Stats start counting from today. Play some music and come back.'}
        </p>
      </div>
    {:else if data}
      <div class="hero">
        <div class="lead">
          <span class="label">Listening time · {rangeLabel}</span>
          <strong>{hours(data.heardMs)}</strong>
          <span class="sub">
            {plural(data.plays, 'play')}{data.skips ? ` · ${plural(data.skips, 'skip')}` : ''}
          </span>
        </div>
        <dl class="facts">
          <div>
            <dt>Tracks</dt>
            <dd>{data.tracks.toLocaleString()}</dd>
          </div>
          <div>
            <dt>Artists</dt>
            <dd>
              {data.artists.toLocaleString()}{#if range !== 'all' && data.newArtists}<small>
                  {data.newArtists.toLocaleString()} new
                </small>{/if}
            </dd>
          </div>
          <div>
            <dt>Albums</dt>
            <dd>{data.albums.toLocaleString()}</dd>
          </div>
          <div title={`Longest run: ${plural(data.bestStreak, 'day')}`}>
            <dt>Streak</dt>
            <dd>{plural(data.streak, 'day')}<small>best {data.bestStreak}</small></dd>
          </div>
        </dl>
      </div>

      <StatsTrends {data} {range} {rangeLabel} />

      <StatsShelves {data} {disabled} {onartist} {onalbum} {onplayalbum} {onplayartist} />

      <StatsLists {data} {rangeLabel} {disabled} {onplaygenre} {onplaytrack} {onsave} />
    {/if}

    {#if data?.since}<StatsRediscover {data} {rangeLabel} {disabled} {onplaytrack} {onsave} />{/if}
    {#if data}
      <StatsLibrary {data} />

      <footer class="manage">
        <div class="manage-text">
          <strong>History</strong>
          <small>A play counts after 30 seconds, or half of a short track. Skips are logged too.</small>
        </div>
        <div class="manage-actions">
          {#if recaps.length}<select
              aria-label="Open a recap"
              value=""
              onchange={(e) => {
                const [kind, key] = e.currentTarget.value.split(':');
                e.currentTarget.value = '';
                if (key) onrecap({ kind: kind as RecapPeriod['kind'], key });
              }}
            >
              <option value="" disabled>Recaps…</option>
              {#each recaps as r (r.kind + r.key)}<option value={`${r.kind}:${r.key}`}>
                  {r.kind === 'year' ? `${r.key} (year)` : periodLabel(r)}
                </option>{/each}
            </select>{/if}
          <label class="check" title="While paused, nothing you play is recorded">
            <input
              type="checkbox"
              role="switch"
              checked={data.paused}
              onchange={(e) => void setPaused(e.currentTarget.checked)}
            />
            Pause history
          </label>
          {#if confirmClear}<button class="danger" onclick={() => void clearHistory()}>
              Delete all history
            </button><button class="secondary" onclick={() => (confirmClear = false)}>Cancel</button>{:else}<button
              class="secondary"
              disabled={!data.since}
              onclick={() => (confirmClear = true)}
            >
              Clear history…
            </button>{/if}
        </div>
      </footer>
    {/if}
  </div>
</section>

<style>
  .stats {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0 2px 32px;
  }
  .page {
    max-width: 1180px;
    margin: 0 auto;
    padding: 0 12px;
  }
  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    padding: 16px 0 0;
  }
  .title {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .title small {
    font-size: 11px;
    color: var(--muted);
  }
  h1 {
    margin: 0;
    font-size: 20px;
    font-weight: 600;
    letter-spacing: -0.3px;
  }
  .ranges {
    display: flex;
    gap: 2px;
    padding: 2px;
    border-radius: 8px;
    background: var(--field);
  }
  .ranges button {
    border: 0;
    background: transparent;
    color: var(--muted);
    padding: 5px 12px;
    border-radius: 6px;
    font-size: 12px;
  }
  .ranges button.selected {
    background: var(--panel);
    color: var(--ink);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--muted);
  }
  .danger {
    background: var(--error);
    color: var(--on-accent);
    border: 0;
  }
  .note {
    margin-top: 40px;
    padding: 28px;
    text-align: center;
    color: var(--muted);
    border: 1px dashed var(--line);
    border-radius: 12px;
  }
  .note strong {
    color: var(--ink);
  }
  .note p {
    margin: 6px 0 0;
  }

  /* Loading skeleton: the page's own boxes, with bars where the numbers will be */
  .skeleton i {
    display: block;
    border-radius: 5px;
    background: color-mix(in srgb, var(--muted) 14%, transparent);
    animation: pulse 1.4s ease-in-out infinite;
  }
  .skeleton .label {
    width: 72px;
    height: 10px;
  }
  .skeleton .value {
    width: 150px;
    height: 44px;
    margin: 4px 0;
    border-radius: 8px;
  }
  .skeleton .sub {
    width: 110px;
    height: 12px;
  }
  .skeleton .fact {
    width: 56px;
    height: 20px;
    margin-top: 6px;
  }
  .skeleton .chart {
    height: 161px;
    margin-top: 24px;
    border-radius: 8px;
  }
  .skeleton .section-head {
    margin-top: 40px;
  }
  .skeleton .shelf {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 148px;
    gap: 16px;
    overflow: hidden;
  }
  .skeleton .shelf div {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .skeleton .cover {
    aspect-ratio: 1;
    border-radius: 10px;
  }
  .skeleton .row {
    height: 14px;
    margin-top: 14px;
  }
  .skeleton .row:nth-child(odd) {
    width: 82%;
  }
  @keyframes pulse {
    50% {
      opacity: 0.45;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .skeleton i {
      animation: none;
    }
  }

  /* Hero summary */
  .hero {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr);
    gap: 20px;
    align-items: center;
    margin-top: 20px;
    padding: 24px 28px;
    border-radius: 14px;
    border: 1px solid var(--line);
    background: linear-gradient(135deg, color-mix(in srgb, var(--accent) 16%, var(--field)), var(--field) 70%);
  }
  .lead {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .lead .label {
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.7px;
    color: var(--muted);
  }
  .lead strong {
    font-size: 44px;
    line-height: 1.05;
    font-weight: 650;
    letter-spacing: -1px;
    font-variant-numeric: tabular-nums;
  }
  .lead .sub {
    font-size: 13px;
    color: var(--muted);
  }
  .facts {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(110px, 1fr));
    gap: 12px 20px;
    margin: 0;
    padding-left: 24px;
    border-left: 1px solid var(--line);
  }
  .facts dt {
    font-size: 11px;
    color: var(--muted);
  }
  .facts dd {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin: 2px 0 0;
    font-size: 20px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .facts dd small {
    font-size: 11px;
    font-weight: 400;
    color: var(--muted);
  }

  /* Cards */
  @media (max-width: 900px) {
    .hero {
      grid-template-columns: minmax(0, 1fr);
    }
    .facts {
      padding-left: 0;
      border-left: 0;
    }
  }

  /* History controls */
  .manage {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
    margin-top: 32px;
    padding: 14px 18px;
    border-radius: 12px;
    border: 1px solid var(--line);
  }
  .manage-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .manage-text strong {
    font-size: 12px;
  }
  .manage-text small {
    font-size: 11px;
    color: var(--muted);
  }
  .manage-actions {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }
</style>
