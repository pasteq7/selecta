<script lang="ts">
  import Thumbnail from './Thumbnail.svelte';
  import type { PlayableTrack, RediscoverTrack, Summary } from './lib/stats';
  import { plural } from './lib/statsFormat';
  import './stats-shared.css';

  // One rediscovery card: tracks you came back to after a long break (back: follows the range),
  // or favourites that have gone quiet (quiet: as of now). Until the history is long enough, the
  // card says when it starts.
  let {
    kind,
    data,
    rangeLabel = '',
    disabled,
    onplaytrack,
    onsave,
  }: {
    kind: 'back' | 'quiet';
    data: Summary;
    rangeLabel?: string;
    disabled: boolean;
    onplaytrack: (track: PlayableTrack) => void;
    onsave: (ids: number[], name: string) => void;
  } = $props();

  const SHOWN = 6;
  const DAY = 86400;
  const quietDays = $derived(data.quietDays ?? 90);
  const away = $derived(`${Math.round(quietDays / 30)} months`);
  // The first day a break this long can exist in the history.
  const opens = $derived((data.since ?? Date.now() / 1000) + quietDays * DAY);
  const ready = $derived(Date.now() / 1000 >= opens);
  const opensLabel = $derived(
    new Date(opens * 1000).toLocaleDateString(undefined, { day: 'numeric', month: 'long', year: 'numeric' })
  );
  function span(days: number) {
    const months = Math.round(days / 30.44);
    return months >= 24 ? `${Math.round(days / 365.25)} years` : plural(Math.max(1, months), 'month');
  }
  const lastPlayed = (t: RediscoverTrack) =>
    `${plural(t.plays, 'play')} · last played ${new Date(t.lastPlayed * 1000).toLocaleDateString()}`;

  const card = $derived(
    kind === 'back'
      ? {
          title: 'Back again',
          about: `Played again after ${away}+ away`,
          explain: `Tracks you played in this range after at least ${quietDays} days without playing them`,
          tracks: data.backAgain ?? [],
          meta: (t: RediscoverTrack) => `after ${span(t.awayDays)}`,
          save: `Back again · ${rangeLabel}`,
          empty: ready
            ? 'Nothing came back after a long break in this range.'
            : `From ${opensLabel}, tracks you return to after ${away} away show here.`,
        }
      : {
          title: 'Gone quiet',
          about: `Favourites not played in ${away}+`,
          explain: `Tracks with 3 or more plays, or liked, that you haven't played for ${quietDays} days`,
          tracks: data.goneQuiet ?? [],
          meta: (t: RediscoverTrack) => `${span(t.awayDays)} ago`,
          save: 'Gone quiet',
          empty: ready
            ? `None of your favourites have gone quiet.`
            : `From ${opensLabel}, favourites you haven't played for ${away} show here.`,
        }
  );
</script>

<section class="card">
  <div class="card-head">
    <div class="heading">
      <h2>{card.title}</h2>
      <small title={card.explain}>{card.about}</small>
    </div>
    {#if card.tracks.length}<button
        class="secondary small"
        title={`Save all ${card.tracks.length} as a playlist`}
        onclick={() =>
          onsave(
            card.tracks.map((t) => t.id),
            card.save
          )}
      >
        Save as playlist
      </button>{/if}
  </div>
  {#if card.tracks.length}
    <ol class="rows">
      {#each card.tracks.slice(0, SHOWN) as track (track.id)}
        <li>
          <span class="thumb">
            <Thumbnail artKey={track.artKey} label={track.album} small />
            <button class="play mini" aria-label={`Play ${track.title}`} {disabled} onclick={() => onplaytrack(track)}>
              ▶
            </button>
          </span>
          <button
            class="track"
            {disabled}
            title={`Play ${track.title} from ${track.album}`}
            data-track-id={track.id}
            data-title={track.title}
            data-artist={track.artist}
            data-album={track.album}
            data-album-key={track.albumKey}
            onclick={() => onplaytrack(track)}
          >
            <strong>{track.title}</strong><small>{track.artist}</small>
          </button>
          <span class="meta" title={lastPlayed(track)}>{card.meta(track)}</span>
        </li>
      {/each}
    </ol>
    {#if card.tracks.length > SHOWN}<p class="more">
        {plural(card.tracks.length - SHOWN, 'more track')} when saved as a playlist
      </p>{/if}
  {:else}<p class="empty">{card.empty}</p>{/if}
</section>

<style>
  .heading {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .heading small {
    font-size: 11px;
    color: var(--muted);
  }
  .rows li {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center;
    gap: 12px;
    padding: 6px 0;
  }
  .meta {
    font-size: 11px;
    color: var(--muted);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .empty,
  .more {
    margin: 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--muted);
  }
  .more {
    margin-top: 8px;
    font-size: 11px;
  }
</style>
