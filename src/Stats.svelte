<script module lang="ts">
  import type { PlayableTrack, Range, Summary } from './lib/stats';

  // The last summary of each range, kept across visits: coming back to Stats shows the
  // previous numbers at once while fresh ones load, instead of an empty page.
  const cache = new Map<Range, Summary>();
</script>

<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { message } from './lib/types';
  import type { RecapPeriod } from './Recap.svelte';
  import StatsHistory from './StatsHistory.svelte';
  import StatsLibrary from './StatsLibrary.svelte';
  import StatsLists from './StatsLists.svelte';
  import StatsTop from './StatsTop.svelte';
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
    onplaytrack: (track: PlayableTrack) => void;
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
  // Listening follows the range picker; Library is all time.
  type Tab = 'listening' | 'library';
  const tabs: [Tab, string][] = [
    ['listening', 'Listening'],
    ['library', 'Library'],
  ];
  let tab = $state<Tab>(saved<Tab>('selecta.statsTab', ['listening', 'library'], 'listening'));
  function pickTab(t: Tab) {
    tab = t;
    try {
      localStorage.setItem('selecta.statsTab', t);
    } catch {}
  }
  function tabKeys(e: KeyboardEvent) {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    e.preventDefault();
    const next = tabs[(tabs.findIndex(([t]) => t === tab) + 1) % tabs.length][0];
    pickTab(next);
    document.getElementById(`stats-tab-${next}`)?.focus();
  }

  const initialRange = saved<Range>('selecta.statsRange', ['week', 'month', 'year', 'all'], 'month');
  let range = $state<Range>(initialRange);
  let data = $state<Summary | null>(cache.get(initialRange) ?? null),
    loading = $state(true),
    error = $state('');
  let epoch = 0;

  function saved<T extends string>(key: string, allowed: T[], fallback: T): T {
    try {
      const v = localStorage.getItem(key);
      if (allowed.includes(v as T)) return v as T;
    } catch {}
    return fallback;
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
        <h1>Stats</h1>
        <div class="tabs" role="tablist" aria-label="Stats sections">
          {#each tabs as [key, label] (key)}<button
              role="tab"
              id={`stats-tab-${key}`}
              aria-controls="stats-panel"
              aria-selected={tab === key}
              tabindex={tab === key ? 0 : -1}
              onclick={() => pickTab(key)}
              onkeydown={tabKeys}
            >
              {label}
            </button>{/each}
        </div>
      </div>
      <div class="tools">
        {#if data?.paused}<span class="paused" title="Nothing you play is recorded until you resume">
            History paused
          </span>{/if}
        {#if tab === 'listening'}<div class="ranges" role="group" aria-label="Stats range">
            {#each ranges as [key, label] (key)}<button class:selected={range === key} onclick={() => pick(key)}>
                {label}
              </button>{/each}
          </div>{:else}<span class="hint">All time, whatever the range</span>{/if}
        {#if data}<StatsHistory
            since={data.since}
            paused={data.paused}
            {recaps}
            {onrecap}
            onpause={(p) => void setPaused(p)}
            onclear={() => void clearHistory()}
          />{/if}
      </div>
    </header>

    <div id="stats-panel" role="tabpanel" aria-labelledby={`stats-tab-${tab}`}>
      {#if error}<div class="note" role="alert">
          <p>{error}</p>
          <button class="secondary" onclick={() => void fetch()}>Retry</button>
        </div>
      {:else if !data}<div class="skeleton" role="status" aria-label="Loading stats">
          <div class="sk-summary">
            {#each { length: 5 }, i (i)}<div><i class="label"></i><i class={i ? 'fact' : 'value'}></i></div>{/each}
          </div>
          <div class="sk-row">
            {#each { length: 2 }, i (i)}<div class="sk-panel"><i class="label"></i><i class="chart"></i></div>{/each}
          </div>
          <div class="sk-row lists">
            {#each { length: 3 }, i (i)}<div>
                <i class="label"></i>{#each { length: 5 }, j (j)}<i class="line"></i>{/each}
              </div>{/each}
          </div>
        </div>
      {:else if tab === 'library'}
        <StatsLibrary {data} {disabled} {onplaytrack} {onsave} />
      {:else if !data.plays}<div class="note">
          <strong>{data.since ? 'Nothing played in this range' : 'No listening history yet'}</strong>
          <p>
            {data.since
              ? `Nothing played in the last ${rangeLabel.toLowerCase()}. Try a longer range.`
              : 'Stats start counting from today. Play some music and come back.'}
          </p>
        </div>
      {:else}
        <dl class="summary">
          <div class="lead">
            <dt>Listening time</dt>
            <dd>
              {hours(data.heardMs)}<small>
                {plural(data.plays, 'play')}{data.skips ? ` · ${plural(data.skips, 'skip')}` : ''}
              </small>
            </dd>
          </div>
          <div>
            <dt>Tracks</dt>
            <dd>
              {data.tracks.toLocaleString()}{#if data.likedInRange}<small
                  title="Tracks you liked in this range that are still liked"
                >
                  {data.likedInRange.toLocaleString()} liked
                </small>{/if}
            </dd>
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

        <StatsTrends {data} {range} {rangeLabel} />

        <StatsTop
          {data}
          {rangeLabel}
          {disabled}
          {onartist}
          {onalbum}
          {onplayalbum}
          {onplayartist}
          {onplaytrack}
          {onsave}
        />

        <StatsLists {data} {rangeLabel} {disabled} {onplaygenre} {onplaytrack} {onsave} />
      {/if}
    </div>
  </div>
</section>

<style>
  .stats {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0 2px 40px;
  }
  .page {
    max-width: 1180px;
    margin: 0 auto;
    padding: 0 20px;
  }
  .heading {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 8px 16px;
    flex-wrap: wrap;
    padding-top: 16px;
    border-bottom: 1px solid var(--line);
  }
  .title {
    display: flex;
    align-items: flex-end;
    gap: 36px;
  }
  h1 {
    margin: 0 0 11px;
    font-size: 22px;
    font-weight: 600;
    letter-spacing: -0.4px;
  }
  .tabs {
    display: flex;
    gap: 24px;
  }
  .tabs button {
    margin-bottom: -1px;
    padding: 0 0 12px;
    border: 0;
    border-bottom: 2px solid transparent;
    border-radius: 0;
    background: transparent;
    color: var(--muted);
    font-size: 14px;
    font-weight: 500;
  }
  .tabs button:hover {
    color: var(--ink);
    filter: none;
  }
  .tabs button[aria-selected='true'] {
    color: var(--ink);
    border-bottom-color: var(--accent);
  }
  .tools {
    display: flex;
    align-items: center;
    gap: 10px;
    padding-bottom: 8px;
  }
  .hint {
    font-size: 12px;
    color: var(--muted);
  }
  .paused {
    padding: 3px 8px;
    border-radius: 999px;
    font-size: 11px;
    color: var(--ink);
    background: color-mix(in srgb, var(--error) 22%, transparent);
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

  /* Loading skeleton: the page's own shapes, with bars where the numbers will be */
  .skeleton i {
    display: block;
    border-radius: 5px;
    background: color-mix(in srgb, var(--muted) 14%, transparent);
    animation: pulse 1.4s ease-in-out infinite;
  }
  .sk-summary {
    display: grid;
    grid-template-columns: 2fr repeat(4, 1fr);
    gap: 24px;
    padding: 28px 0;
  }
  .sk-row {
    display: grid;
    grid-template-columns: 2fr 1fr;
    gap: 20px;
  }
  .sk-row.lists {
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 32px;
    margin-top: 36px;
  }
  .sk-panel {
    padding: 16px 20px 18px;
    border-radius: 12px;
    background: var(--field);
  }
  .skeleton .label {
    width: 80px;
    height: 10px;
  }
  .skeleton .value {
    width: 140px;
    height: 44px;
    margin-top: 8px;
    border-radius: 8px;
  }
  .skeleton .fact {
    width: 56px;
    height: 22px;
    margin-top: 10px;
  }
  .skeleton .chart {
    height: 140px;
    margin-top: 16px;
    border-radius: 8px;
  }
  .skeleton .line {
    height: 36px;
    margin-top: 12px;
    border-radius: 8px;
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
  @media (max-width: 800px) {
    .sk-summary,
    .sk-row,
    .sk-row.lists {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
