<script lang="ts">
  import { fade } from 'svelte/transition';
  import Icon from './Icon.svelte';
  import type { FollowedArtist } from './lib/discoveryView';
  import './discovery-shared.css';

  // The Following lane: followed artists (click one for its discography), Check now and the feed's state.
  // The new releases themselves show in the shared grid below.
  let {
    artists,
    loaded,
    busy,
    checking,
    releases,
    fresh,
    motion = 1,
    oncheck,
    onartist,
    onunfollow,
  }: {
    artists: FollowedArtist[];
    loaded: boolean;
    busy: boolean;
    checking: boolean;
    releases: number;
    fresh: number;
    motion?: number;
    oncheck: () => void;
    onartist: (a: FollowedArtist) => void;
    onunfollow: (a: FollowedArtist) => void;
  } = $props();
  const pending = $derived(artists.filter((a) => a.checked === null).length);
  const lastCheck = $derived(Math.max(0, ...artists.map((a) => a.checked ?? 0)));
  function ago(seconds: number) {
    const minutes = Math.round((Date.now() / 1000 - seconds) / 60);
    if (minutes < 1) return 'just now';
    if (minutes < 60) return `${minutes} min ago`;
    const hours = Math.round(minutes / 60);
    return hours < 24 ? `${hours} h ago` : `${Math.round(hours / 24)} d ago`;
  }
</script>

{#if loaded && !artists.length}<div class="discover-empty dsc" in:fade={{ duration: 200 * motion }}>
    <Icon name="plus" size={30} />
    <p>
      Follow artists to see their new albums and EPs here. Use Follow on an artist's page in Search, or right-click an
      artist in your Library and choose Open discography.
    </p>
  </div>{:else if artists.length}<div class="following dsc">
    <div class="following-line">
      <span class="following-status" role="status">
        {#if checking}<span class="spinner" aria-hidden="true"></span>Checking {artists.length}
          {artists.length === 1 ? 'artist' : 'artists'} for new releases…{:else if fresh}{fresh} new since your last visit{:else if pending}Reading
          {pending === 1 ? 'a discography' : `${pending} discographies`}…{:else if lastCheck}Checked
          {ago(lastCheck)}{/if}
      </span>
      <button disabled={checking || busy} onclick={oncheck}><Icon name="refresh" size={13} />Check now</button>
    </div>
    <div class="artist-chips" aria-label="Followed artists">
      {#each artists as a (a.id)}<span class="chip">
          <button class="chip-name" title={`Open ${a.name}'s discography`} onclick={() => onartist(a)}>
            {a.name}
          </button><button
            class="chip-remove"
            aria-label={`Stop following ${a.name}`}
            title="Stop following"
            onclick={() => onunfollow(a)}
          >
            <Icon name="close" size={11} />
          </button>
        </span>{/each}
    </div>
    {#if loaded && !busy && !checking && !releases}<p class="following-empty" in:fade={{ duration: 200 * motion }}>
        {pending
          ? 'Their current releases are being recorded, so only what comes out from now on shows here.'
          : 'No new releases yet. Selecta checks twice a day while it is open.'}
      </p>{/if}
  </div>{/if}

<style>
  .following {
    display: grid;
    gap: 10px;
    margin: 0 0 14px;
  }
  .following-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 14px;
  }
  .following-status {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    color: var(--muted);
  }
  .following-line button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border-radius: 999px;
    padding: 6px 14px;
    font-size: 12px;
  }
  .artist-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    border-radius: 999px;
    background: var(--panel);
    overflow: hidden;
  }
  .chip button {
    border: 0;
    background: transparent;
    font-size: 12px;
  }
  .chip-name {
    padding: 6px 4px 6px 12px;
    max-width: 220px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .chip-name:hover {
    color: var(--accent);
  }
  .chip-remove {
    display: inline-flex;
    padding: 6px 9px 6px 5px;
    color: var(--muted);
    opacity: 0.5;
  }
  .chip:hover .chip-remove,
  .chip-remove:focus-visible {
    opacity: 1;
  }
  .following-empty {
    margin: 30px 0 0;
    text-align: center;
    font-size: 13px;
    color: var(--muted);
  }
  .discover-empty {
    margin: 70px auto;
    max-width: 520px;
    text-align: center;
    color: var(--muted);
    font-size: 14px;
    display: grid;
    justify-items: center;
    gap: 6px;
  }
</style>
