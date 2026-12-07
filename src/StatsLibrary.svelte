<script lang="ts">
  import type { PlayableTrack, Summary } from './lib/stats';
  import StatsGrowth from './StatsGrowth.svelte';
  import StatsRediscover from './StatsRediscover.svelte';
  import { hours, percent, plural, size } from './lib/statsFormat';
  import './stats-shared.css';

  // The all-time part of Stats: how the library grew, favourites gone quiet, how much has been
  // played and what file types it holds. The range picker doesn't change any of it.
  let {
    data,
    disabled,
    onplaytrack,
    onsave,
  }: {
    data: Summary;
    disabled: boolean;
    onplaytrack: (track: PlayableTrack) => void;
    onsave: (ids: number[], name: string) => void;
  } = $props();
  const coverage = $derived(data.libraryTracks ? Math.round((data.playedTracks / data.libraryTracks) * 100) : 0);
  const formatTotal = $derived(data.formats.reduce((n, f) => n + f.tracks, 0));
  const formatBytes = $derived(data.formats.reduce((n, f) => n + f.bytes, 0));
</script>

<header class="part-head">
  <h2>Library</h2>
  <span class="hint">All time, whatever the range</span>
</header>
<StatsGrowth growth={data.growth ?? []} />
<div class="lists">
  {#if data.since && data.goneQuiet?.length}
    <StatsRediscover kind="quiet" {data} {disabled} {onplaytrack} {onsave} />
    <div class="stack">
      {@render coverageCard()}
      {@render formatsCard()}
    </div>
  {:else}
    <!-- A Gone quiet card with only its note is short: it sits under Coverage instead. -->
    <div class="stack">
      {@render coverageCard()}
      {#if data.since}<StatsRediscover kind="quiet" {data} {disabled} {onplaytrack} {onsave} />{/if}
    </div>
    {@render formatsCard()}
  {/if}
</div>

{#snippet coverageCard()}
  <section class="card">
    <div class="card-head">
      <h2>Coverage</h2>
    </div>
    <div
      class="coverage"
      title={`${data.playedTracks.toLocaleString()} of ${data.libraryTracks.toLocaleString()} tracks`}
    >
      <strong>{coverage}%</strong>
      <span class="bar"><span style:width={`${coverage}%`}></span></span>
      <small>
        {data.playedTracks.toLocaleString()} of {data.libraryTracks.toLocaleString()} tracks played
      </small>
    </div>
  </section>
{/snippet}

{#snippet formatsCard()}
  {#if data.formats.length}
    <section class="card">
      <div class="card-head">
        <h2>File types</h2>
        <span class="hint">{formatTotal.toLocaleString()} tracks · {size(formatBytes)}</span>
      </div>
      <ul class="formats">
        {#each data.formats as f (f.format)}
          <li
            title={`${f.format.toUpperCase()} · ${plural(f.tracks, 'track')} · ${size(f.bytes)} · ${hours(f.seconds * 1000)}`}
          >
            <span class="name">{f.format.toUpperCase() || 'Unknown'}</span>
            <span class="bar"><span style:width={`${(f.tracks / formatTotal) * 100}%`}></span></span>
            <span class="count wide">{percent(f.tracks, formatTotal)}% · {size(f.bytes)}</span>
          </li>
        {/each}
      </ul>
    </section>
  {/if}
{/snippet}

<style>
  .formats li {
    display: grid;
    grid-template-columns: 56px minmax(0, 1fr) 110px;
    align-items: center;
    gap: 10px;
    padding: 6px 0;
    font-size: 12px;
  }
  .count.wide {
    white-space: nowrap;
  }
  .coverage {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .coverage strong {
    font-size: 32px;
    line-height: 1;
    font-weight: 650;
    letter-spacing: -0.5px;
  }
  .coverage small {
    font-size: 11px;
    color: var(--muted);
  }
</style>
