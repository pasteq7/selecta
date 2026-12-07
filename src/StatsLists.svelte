<script lang="ts">
  import StatsRediscover from './StatsRediscover.svelte';
  import type { PlayableTrack, Summary } from './lib/stats';
  import { hours, plural } from './lib/statsFormat';
  import './stats-shared.css';

  // Genres, with Back again beside them.
  let {
    data,
    rangeLabel,
    disabled,
    onplaygenre,
    onplaytrack,
    onsave,
  }: {
    data: Summary;
    rangeLabel: string;
    disabled: boolean;
    onplaygenre: (name: string) => void;
    onplaytrack: (track: PlayableTrack) => void;
    onsave: (ids: number[], name: string) => void;
  } = $props();
  const genreMax = $derived(Math.max(1, ...data.topGenres.map((g) => g.plays)));
</script>

<div class="row">
  <section>
    <div class="head"><h2>Genres</h2></div>
    <ul class="genres">
      {#each data.topGenres as genre (genre.name)}
        <li title={`${genre.name} · ${plural(genre.plays, 'play')} · ${hours(genre.heardMs)}`} data-genre={genre.name}>
          <span class="name">{genre.name}</span>
          <span class="bar"><span style:width={`${(genre.plays / genreMax) * 100}%`}></span></span>
          <span class="end">
            <span class="count">{genre.plays}</span>
            <button class="gplay" aria-label={`Play ${genre.name}`} {disabled} onclick={() => onplaygenre(genre.name)}>
              ▶
            </button>
          </span>
        </li>
      {:else}<li class="empty">No genre tags yet.</li>{/each}
    </ul>
  </section>
  <StatsRediscover kind="back" {data} {rangeLabel} {disabled} {onplaytrack} {onsave} />
</div>

<style>
  .genres {
    padding-top: 4px;
  }
  .genres li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.3fr) 32px;
    align-items: center;
    gap: 12px;
    padding: 6px 0;
    font-size: 13px;
  }
  .genres li.empty {
    display: block;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* The play button takes the count's place on hover. */
  .end {
    position: relative;
    display: grid;
    justify-items: end;
  }
  .gplay {
    position: absolute;
    right: 0;
    top: 50%;
    translate: 0 -50%;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    font-size: 8px;
    line-height: 20px;
    background: var(--accent);
    color: var(--on-accent);
    opacity: 0;
    transition: opacity 0.12s;
  }
  .genres li:hover .gplay:enabled,
  .gplay:focus-visible {
    opacity: 1;
  }
  .genres li:hover .end:has(.gplay:enabled) .count,
  .end:has(.gplay:focus-visible) .count {
    visibility: hidden;
  }
</style>
