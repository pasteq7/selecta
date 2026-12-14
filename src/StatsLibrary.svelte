<script lang="ts">
  import type { PlayableTrack, Summary } from './lib/stats';
  import StatsGrowth from './StatsGrowth.svelte';
  import StatsRediscover from './StatsRediscover.svelte';
  import { hours, percent, plural, size } from './lib/statsFormat';
  import './stats-shared.css';

  // The Library tab: what the library holds, how it grew, what file types it is made of, which
  // favourites have gone quiet, and your likes: how many, how they grew, and what you play often
  // without having liked. All time: the range picker doesn't change any of it.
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
  const totals = $derived(
    (data.growth ?? []).reduce(
      (t, g) => ({
        tracks: t.tracks + g.tracks,
        albums: t.albums + g.albums,
        bytes: t.bytes + g.bytes,
        seconds: t.seconds + g.seconds,
      }),
      { tracks: 0, albums: 0, bytes: 0, seconds: 0 }
    )
  );
  // Long totals read better in days: "186 days of music", not "4,476 h".
  const length = $derived.by(() => {
    const h = totals.seconds / 3600;
    return h >= 48
      ? { value: Math.round(h / 24).toLocaleString(), unit: 'days of music' }
      : { value: Math.round(h).toLocaleString(), unit: 'hours of music' };
  });
  const coverage = $derived(percent(data.playedTracks, data.libraryTracks));
  const liked = $derived(data.likedTracks ?? 0);
  const formatTotal = $derived(data.formats.reduce((n, f) => n + f.tracks, 0));
  const formatBytes = $derived(data.formats.reduce((n, f) => n + f.bytes, 0));
  // One accent, fading from the largest share to the smallest.
  const shade = (i: number) => `color-mix(in srgb, var(--accent) ${[100, 62, 38][i] ?? 22}%, var(--panel))`;
</script>

{#if totals.tracks}
  <dl class="summary">
    <div class="lead">
      <dt>Tracks</dt>
      <dd>{totals.tracks.toLocaleString()}<small>{plural(totals.albums, 'album')}</small></dd>
    </div>
    <div>
      <dt>Length</dt>
      <dd>{length.value}<small>{length.unit}</small></dd>
    </div>
    <div>
      <dt>On disk</dt>
      <dd>{size(totals.bytes)}<small>about {size(totals.bytes / totals.tracks)} a track</small></dd>
    </div>
    <div
      class="span"
      title={`${data.playedTracks.toLocaleString()} of ${data.libraryTracks.toLocaleString()} tracks played at least once`}
    >
      <dt>Played at least once</dt>
      <dd>
        {coverage}%
        <span class="bar coverage"><span style:width={`${coverage}%`}></span></span>
        <small>{data.playedTracks.toLocaleString()} of {data.libraryTracks.toLocaleString()} tracks</small>
      </dd>
    </div>
    <div title={`${liked.toLocaleString()} of ${data.libraryTracks.toLocaleString()} tracks liked`}>
      <dt>Liked</dt>
      <dd>
        {liked.toLocaleString()}<small>
          {liked ? `${percent(liked, data.libraryTracks) || '<1'}% of the library` : 'none yet'}
        </small>
      </dd>
    </div>
  </dl>
{:else}<p class="note">Your library is empty. Add a music folder and its numbers show here.</p>{/if}

<StatsGrowth growth={data.growth ?? []} />

<div class="row">
  {#if data.formats.length}
    <section>
      <div class="head">
        <h2>File types</h2>
        <span class="hint">{plural(formatTotal, 'track')} · {size(formatBytes)}</span>
      </div>
      <div class="split" role="img" aria-label="Share of tracks by file type">
        {#each data.formats as f, i (f.format)}<span style:flex-grow={f.tracks} style:background={shade(i)}
          ></span>{/each}
      </div>
      <ul class="formats">
        {#each data.formats as f, i (f.format)}
          <li
            title={`${f.format.toUpperCase()} · ${plural(f.tracks, 'track')} · ${size(f.bytes)} · ${hours(f.seconds * 1000)}`}
          >
            <span class="swatch" style:background={shade(i)}></span>
            <span class="name">{f.format.toUpperCase() || 'Unknown'}</span>
            <span class="count">{percent(f.tracks, formatTotal)}% · {size(f.bytes)}</span>
          </li>
        {/each}
      </ul>
    </section>
  {/if}
  {#if data.since}<StatsRediscover kind="quiet" {data} {disabled} {onplaytrack} {onsave} />{/if}
</div>

{#if liked || data.notLiked?.length}
  <div class="row">
    {#if liked}<StatsGrowth kind="likes" growth={data.likes ?? []} />{/if}
    {#if data.since}<StatsRediscover kind="unliked" {data} {disabled} {onplaytrack} {onsave} />{/if}
  </div>
{/if}

<style>
  .coverage {
    margin: 8px 0 3px;
    max-width: 240px;
  }
  .note {
    margin: 28px 0;
    font-size: 13px;
    color: var(--muted);
  }
  .split {
    display: flex;
    gap: 2px;
    height: 10px;
    margin: 14px 0 12px;
    border-radius: 5px;
    overflow: hidden;
  }
  .split span {
    flex-basis: 0;
    min-width: 2px;
  }
  .formats li {
    display: grid;
    grid-template-columns: 8px minmax(0, 1fr) auto;
    align-items: center;
    gap: 10px;
    padding: 5px 0;
    font-size: 13px;
  }
  .swatch {
    width: 8px;
    height: 8px;
    border-radius: 2px;
  }
</style>
