<script lang="ts">
  import Thumbnail from './Thumbnail.svelte';
  import type { Summary } from './lib/stats';
  import { hours, plural } from './lib/statsFormat';
  import './stats-shared.css';

  // Top artists and top albums as scrolling shelves.
  let {
    data,
    disabled,
    onartist,
    onalbum,
    onplayalbum,
    onplayartist,
  }: {
    data: Summary;
    disabled: boolean;
    onartist: (name: string) => void;
    onalbum: (key: string, label: string) => void;
    onplayalbum: (key: string, label: string) => void;
    onplayartist: (name: string) => void;
  } = $props();
</script>

{#if data.topArtists.length}
  <div class="section-head"><h2>Top artists</h2></div>
  <div class="shelf">
    {#each data.topArtists as artist, i (artist.name)}
      <div class="card-wrap">
        <button
          class="item"
          title={`${artist.name} · ${plural(artist.plays, 'play')} · ${hours(artist.heardMs)}`}
          data-side="artist"
          data-label={artist.name}
          onclick={() => onartist(artist.name)}
        >
          <span class="round"><Thumbnail artKey={artist.artKey} label={artist.name} /></span>
          <span class="caption">
            <strong>{artist.name}</strong>
            <small><b>{i + 1}</b> · {plural(artist.plays, 'play')}</small>
          </span>
        </button>
        <button class="play" aria-label={`Play ${artist.name}`} {disabled} onclick={() => onplayartist(artist.name)}>
          ▶
        </button>
      </div>
    {/each}
  </div>
{/if}

{#if data.topAlbums.length}
  <div class="section-head"><h2>Top albums</h2></div>
  <div class="shelf">
    {#each data.topAlbums as album, i (album.label + album.artist)}
      <div class="card-wrap">
        <button
          class="item"
          disabled={!album.albumKey}
          title={album.albumKey
            ? `${album.label} · ${plural(album.plays, 'play')} · ${hours(album.heardMs)}`
            : `${album.label} is no longer in your library`}
          data-side={album.albumKey ? 'album' : undefined}
          data-key={album.albumKey ?? undefined}
          data-label={album.label}
          data-artist={album.artist}
          onclick={() => album.albumKey && onalbum(album.albumKey, album.label)}
        >
          <Thumbnail artKey={album.artKey} label={album.label} />
          <span class="caption">
            <strong>{album.label}</strong>
            <small><b>{i + 1}</b> · {album.artist} · {plural(album.plays, 'play')}</small>
          </span>
        </button>
        {#if album.albumKey}<button
            class="play"
            aria-label={`Play ${album.label}`}
            {disabled}
            onclick={() => onplayalbum(album.albumKey!, album.label)}
          >
            ▶
          </button>{/if}
      </div>
    {/each}
  </div>
{/if}

<style>
  .shelf {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 148px;
    gap: 16px;
    overflow-x: auto;
    padding-bottom: 10px;
    scroll-snap-type: x proximity;
  }
  .card-wrap {
    position: relative;
    min-width: 0;
    scroll-snap-align: start;
  }
  .item {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 100%;
    min-width: 0;
    padding: 0;
    border: 0;
    background: transparent !important;
    text-align: left;
    color: var(--ink);
    cursor: pointer;
  }
  .item:disabled {
    cursor: default;
    opacity: 0.6;
  }
  .item :global(.cover) {
    width: 100%;
    height: auto;
    aspect-ratio: 1;
    border: 0;
    transition: transform 0.15s;
  }
  .item:hover:enabled :global(.cover) {
    transform: translateY(-2px);
  }
  .round {
    display: block;
  }
  .round :global(.cover) {
    border-radius: 50%;
  }
  .caption {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .caption strong,
  .caption small {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .caption strong {
    font-size: 12px;
    font-weight: 600;
  }
  .caption small {
    font-size: 11px;
    color: var(--muted);
  }
  .caption small b {
    color: var(--accent);
    font-weight: 600;
  }
</style>
