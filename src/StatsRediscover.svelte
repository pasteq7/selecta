<script lang="ts">
  import Thumbnail from './Thumbnail.svelte';
  import { creditLine } from './lib/credits';
  import type { PlayableTrack, RediscoverTrack, Summary } from './lib/stats';
  import { plural } from './lib/statsFormat';
  import './stats-shared.css';

  // One rediscovery card: tracks you came back to after a long break (back: follows the range),
  // favourites that have gone quiet (quiet: as of now), or tracks you play often and haven't
  // liked (unliked: as of now). Until the history is long enough, back and quiet say when they start.
  let {
    kind,
    data,
    rangeLabel = '',
    disabled,
    onplaytrack,
    onsave,
  }: {
    kind: 'back' | 'quiet' | 'unliked';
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
      : kind === 'unliked'
        ? {
            title: 'Played often, not liked',
            about: `${data.oftenPlays ?? 5}+ plays`,
            explain: `Tracks you have played ${data.oftenPlays ?? 5} or more times and haven't liked, most played first`,
            tracks: data.notLiked ?? [],
            meta: (t: RediscoverTrack) => plural(t.plays, 'play'),
            save: 'Played often, not liked',
            empty: `No track with ${data.oftenPlays ?? 5}+ plays is waiting for a like.`,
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

<section class="wide">
  <div class="head">
    <h2>{card.title} <small title={card.explain}>· {card.about}</small></h2>
    {#if card.tracks.length}<button
        class="link"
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
        <li class="item">
          <span class="thumb">
            <Thumbnail artKey={track.artKey} label={track.album} small />
            <button class="play" aria-label={`Play ${track.title}`} {disabled} onclick={() => onplaytrack(track)}>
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
            <strong>{track.title}</strong><small>{creditLine(track.artist, track.albumArtist)}</small>
          </button>
          <span class="count" title={lastPlayed(track)}>{card.meta(track)}</span>
        </li>
      {/each}
    </ol>
    {#if card.tracks.length > SHOWN}<p class="hint more">
        {plural(card.tracks.length - SHOWN, 'more track')} when saved as a playlist
      </p>{/if}
  {:else}<p class="empty">{card.empty}</p>{/if}
</section>

<style>
  .rows {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    column-gap: 32px;
  }
  .more {
    margin: 6px 0 0;
  }
</style>
