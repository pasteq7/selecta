<script lang="ts">
  import Thumbnail from './Thumbnail.svelte';
  import type { Summary, TopTrack } from './lib/stats';
  import { hours, plural } from './lib/statsFormat';
  import './stats-shared.css';

  // Top tracks (with Save as playlist) and genres.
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
    onplaytrack: (track: TopTrack) => void;
    onsave: (ids: number[], name: string) => void;
  } = $props();
  const trackMax = $derived(Math.max(1, ...data.topTracks.map((t) => t.plays)));
  const genreMax = $derived(Math.max(1, ...data.topGenres.map((g) => g.plays)));
</script>

<div class="lists">
  <section class="card">
    <div class="card-head">
      <h2>Top tracks</h2>
      <button
        class="secondary small"
        disabled={!data.topTracks.length}
        title="Save the top 50 tracks of this range as a playlist"
        onclick={() =>
          onsave(
            data.topTracks.filter((t) => t.albumKey).map((t) => t.id),
            `Top tracks · ${rangeLabel}`
          )}
      >
        Save as playlist
      </button>
    </div>
    <ol class="tracks">
      {#each data.topTracks.slice(0, 10) as track, i (track.id)}
        <li>
          <span class="rank">{i + 1}</span>
          <span class="thumb">
            <Thumbnail artKey={track.artKey} label={track.album} small />
            {#if track.albumKey}<button
                class="play mini"
                aria-label={`Play ${track.title}`}
                {disabled}
                onclick={() => onplaytrack(track)}
              >
                ▶
              </button>{/if}
          </span>
          <button
            class="track"
            disabled={disabled || !track.albumKey}
            title={track.albumKey ? `Play ${track.title} from ${track.album}` : 'No longer in your library'}
            data-track-id={track.albumKey ? track.id : undefined}
            data-title={track.title}
            data-artist={track.artist}
            data-album={track.album}
            data-album-key={track.albumKey ?? undefined}
            onclick={() => onplaytrack(track)}
          >
            <strong>{track.title}</strong><small>{track.artist} · {track.album}</small>
          </button>
          <span class="bar" title={`${plural(track.plays, 'play')} · ${hours(track.heardMs)}`}>
            <span style:width={`${(track.plays / trackMax) * 100}%`}></span>
          </span>
          <span class="count">{track.plays}</span>
        </li>
      {/each}
    </ol>
  </section>

  <section class="card">
    <div class="card-head"><h2>Genres</h2></div>
    <ul class="genres">
      {#each data.topGenres as genre (genre.name)}
        <li title={`${genre.name} · ${plural(genre.plays, 'play')} · ${hours(genre.heardMs)}`} data-genre={genre.name}>
          <span class="name">
            <button class="gplay" aria-label={`Play ${genre.name}`} {disabled} onclick={() => onplaygenre(genre.name)}>
              ▶
            </button>{genre.name}
          </span>
          <span class="bar"><span style:width={`${(genre.plays / genreMax) * 100}%`}></span></span>
          <span class="count">{genre.plays}</span>
        </li>
      {:else}<li class="muted">No genre tags yet.</li>{/each}
    </ul>
  </section>
</div>

<style>
  .gplay {
    display: inline-block;
    width: 18px;
    height: 18px;
    margin-right: 6px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    font-size: 8px;
    line-height: 18px;
    vertical-align: middle;
    background: var(--accent);
    color: var(--on-accent);
    opacity: 0;
    transition: opacity 0.12s;
  }
  .genres li:hover .gplay,
  .gplay:focus-visible {
    opacity: 1;
  }
  .tracks li {
    display: grid;
    grid-template-columns: 20px auto minmax(0, 1fr) 80px 32px;
    align-items: center;
    gap: 10px;
    padding: 6px 0;
    border-bottom: 1px solid var(--line);
  }
  .tracks li:last-child {
    border-bottom: 0;
  }
  .rank,
  .count {
    font-size: 11px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .track {
    display: flex;
    flex-direction: column;
    min-width: 0;
    padding: 0;
    border: 0;
    background: transparent !important;
    text-align: left;
    color: var(--ink);
  }
  .track strong,
  .track small {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .track strong {
    font-size: 12px;
    font-weight: 500;
  }
  .track small {
    font-size: 10px;
    color: var(--muted);
  }
  .track:hover:enabled strong {
    color: var(--accent);
  }
  .genres li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr) 32px;
    align-items: center;
    gap: 10px;
    padding: 7px 0;
    font-size: 12px;
  }
  .genres .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink);
  }
</style>
