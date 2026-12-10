<script lang="ts">
  import Thumbnail from './Thumbnail.svelte';
  import { artistLine, creditLine } from './lib/credits';
  import type { PlayableTrack, Summary } from './lib/stats';
  import { hours, plural } from './lib/statsFormat';
  import './stats-shared.css';

  // Top artists, albums and tracks as three short ranked lists side by side. Each shows five,
  // and Show more opens it to ten.
  let {
    data,
    rangeLabel,
    disabled,
    onartist,
    onalbum,
    onplayalbum,
    onplayartist,
    onplaytrack,
    onsave,
  }: {
    data: Summary;
    rangeLabel: string;
    disabled: boolean;
    onartist: (name: string) => void;
    onalbum: (key: string, label: string) => void;
    onplayalbum: (key: string, label: string) => void;
    onplayartist: (name: string) => void;
    onplaytrack: (track: PlayableTrack) => void;
    onsave: (ids: number[], name: string) => void;
  } = $props();

  const FEW = 5,
    MANY = 10;
  type List = 'artists' | 'albums' | 'tracks';
  let open = $state<Record<List, boolean>>({ artists: false, albums: false, tracks: false });
  const take = <T,>(items: T[], list: List) => items.slice(0, open[list] ? MANY : FEW);
  const about = (plays: number, heardMs: number) => `${plural(plays, 'play')} · ${hours(heardMs)}`;
</script>

<div class="row">
  {#if data.topArtists.length}
    <section>
      <div class="head"><h2>Top artists</h2></div>
      <ol>
        {#each take(data.topArtists, 'artists') as artist, i (artist.name)}
          {@const name = artistLine(artist.name)}
          <li class="item ranked">
            <span class="rank">{i + 1}</span>
            <span class="thumb round">
              <Thumbnail artKey={artist.artKey} label={name} small />
              <button class="play" aria-label={`Play ${name}`} {disabled} onclick={() => onplayartist(artist.name)}>
                ▶
              </button>
            </span>
            <button
              class="track"
              title={`${name} · ${about(artist.plays, artist.heardMs)}`}
              data-side="artist"
              data-label={artist.name}
              onclick={() => onartist(artist.name)}
            >
              <strong>{name}</strong><small>{plural(artist.tracks, 'track')} · {hours(artist.heardMs)}</small>
            </button>
            <span class="count" title={plural(artist.plays, 'play')}>{artist.plays}</span>
          </li>
        {/each}
      </ol>
      {@render more('artists', data.topArtists.length)}
    </section>
  {/if}

  {#if data.topAlbums.length}
    <section>
      <div class="head"><h2>Top albums</h2></div>
      <ol>
        {#each take(data.topAlbums, 'albums') as album, i (album.albumKey ?? i)}
          <li class="item ranked">
            <span class="rank">{i + 1}</span>
            <span class="thumb">
              <Thumbnail artKey={album.artKey} label={album.label} small />
              {#if album.albumKey}<button
                  class="play"
                  aria-label={`Play ${album.label}`}
                  {disabled}
                  onclick={() => onplayalbum(album.albumKey!, album.label)}
                >
                  ▶
                </button>{/if}
            </span>
            <button
              class="track"
              disabled={!album.albumKey}
              title={album.albumKey
                ? `${album.label} · ${about(album.plays, album.heardMs)}`
                : `${album.label} is no longer in your library`}
              data-side={album.albumKey ? 'album' : undefined}
              data-key={album.albumKey ?? undefined}
              data-label={album.label}
              data-artist={album.artist}
              onclick={() => album.albumKey && onalbum(album.albumKey, album.label)}
            >
              <strong>{album.label}</strong><small>{artistLine(album.artist)}</small>
            </button>
            <span class="count" title={plural(album.plays, 'play')}>{album.plays}</span>
          </li>
        {/each}
      </ol>
      {@render more('albums', data.topAlbums.length)}
    </section>
  {/if}

  {#if data.topTracks.length}
    <section>
      <div class="head">
        <h2>Top tracks</h2>
        <button
          class="link"
          title={`Save the top ${Math.min(50, data.topTracks.length)} tracks of this range as a playlist`}
          onclick={() =>
            onsave(
              data.topTracks.filter((t) => t.albumKey).map((t) => t.id),
              `Top tracks · ${rangeLabel}`
            )}
        >
          Save as playlist
        </button>
      </div>
      <ol>
        {#each take(data.topTracks, 'tracks') as track, i (track.id)}
          <li class="item ranked">
            <span class="rank">{i + 1}</span>
            <span class="thumb">
              <Thumbnail artKey={track.artKey} label={track.album} small />
              {#if track.albumKey}<button
                  class="play"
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
              title={track.albumKey
                ? `Play ${track.title} from ${track.album} · ${about(track.plays, track.heardMs)}`
                : 'No longer in your library'}
              data-track-id={track.albumKey ? track.id : undefined}
              data-title={track.title}
              data-artist={track.artist}
              data-album={track.album}
              data-album-key={track.albumKey ?? undefined}
              onclick={() => onplaytrack(track)}
            >
              <strong>{track.title}</strong><small>{creditLine(track.artist, track.albumArtist)}</small>
            </button>
            <span class="count" title={plural(track.plays, 'play')}>{track.plays}</span>
          </li>
        {/each}
      </ol>
      {@render more('tracks', data.topTracks.length)}
    </section>
  {/if}
</div>

{#snippet more(list: List, count: number)}
  {#if count > FEW}<button class="link more" aria-expanded={open[list]} onclick={() => (open[list] = !open[list])}>
      {open[list] ? 'Show fewer' : `Show ${Math.min(MANY, count)}`}
    </button>{/if}
{/snippet}
