<script lang="ts">
  import { fade } from 'svelte/transition';
  import Icon from './Icon.svelte';
  import type { FollowedArtist, FollowSuggestion } from './lib/discoveryView';
  import './discovery-shared.css';

  // The Following lane: followed artists (click one for its discography), Check now, the Wishlist
  // switch and artists from the library worth following. The new releases show in the shared grid below.
  let {
    artists,
    loaded,
    busy,
    checking,
    releases,
    fresh,
    autoWish,
    suggestions,
    motion = 1,
    oncheck,
    onartist,
    onunfollow,
    onautowish,
    onsuggest,
    onfollowname,
  }: {
    artists: FollowedArtist[];
    loaded: boolean;
    busy: boolean;
    checking: boolean;
    releases: number;
    fresh: number;
    autoWish: boolean;
    /** Library artists worth following; null until asked for. */
    suggestions: FollowSuggestion[] | null;
    motion?: number;
    oncheck: () => void;
    onartist: (a: FollowedArtist) => void;
    onunfollow: (a: FollowedArtist) => void;
    onautowish: (on: boolean) => void;
    onsuggest: () => void;
    onfollowname: (name: string) => void;
  } = $props();
  const pending = $derived(artists.filter((a) => a.checked === null).length);
  const lastCheck = $derived(Math.max(0, ...artists.map((a) => a.checked ?? 0)));
  let following = $state<string[]>([]);
  function ago(seconds: number) {
    const minutes = Math.round((Date.now() / 1000 - seconds) / 60);
    if (minutes < 1) return 'just now';
    if (minutes < 60) return `${minutes} min ago`;
    const hours = Math.round(minutes / 60);
    return hours < 24 ? `${hours} h ago` : `${Math.round(hours / 24)} d ago`;
  }
  function why(s: FollowSuggestion) {
    const parts = [`${s.albums} ${s.albums === 1 ? 'album' : 'albums'}`];
    if (s.plays) parts.push(`${s.plays} ${s.plays === 1 ? 'play' : 'plays'}`);
    if (s.likes) parts.push(`${s.likes} liked`);
    return parts.join(' · ');
  }
  function follow(name: string) {
    following = [...following, name];
    onfollowname(name);
  }
  $effect(() => {
    // A finished follow leaves the list; drop its pending mark.
    if (suggestions) following = following.filter((n) => suggestions.some((s) => s.name === n));
  });
</script>

{#snippet suggested()}
  {#if suggestions === null}<p class="hint">
      <span class="spinner" aria-hidden="true"></span>Looking at your library…
    </p>{:else if suggestions.length}<div class="artist-chips" aria-label="Suggested artists">
      {#each suggestions as s (s.name)}<button
          class="chip suggest"
          title={`${why(s)}. Follow the catalog artist with this exact name.`}
          disabled={following.includes(s.name)}
          onclick={() => follow(s.name)}
        >
          {#if following.includes(s.name)}<span class="spinner" aria-hidden="true"></span>{:else}<Icon
              name="plus"
              size={12}
            />{/if}{s.name}
        </button>{/each}
    </div>{:else}<p class="hint">No more artists to suggest from your library.</p>{/if}
{/snippet}

{#if loaded && !artists.length}<div class="discover-empty dsc" in:fade={{ duration: 200 * motion }}>
    <Icon name="plus" size={30} />
    <p>
      Follow artists to see their new albums and EPs here. Use Follow on an artist's page in Search, right-click an
      artist in your Library and choose Open discography, or start with these from your library.
    </p>
    <div class="first-suggestions">{@render suggested()}</div>
  </div>{:else if artists.length}<div class="following dsc">
    <div class="following-line">
      <span class="following-status" role="status">
        {#if checking}<span class="spinner" aria-hidden="true"></span>Checking {artists.length}
          {artists.length === 1 ? 'artist' : 'artists'} for new releases…{:else if fresh}{fresh} new since your last visit{:else if pending}Reading
          {pending === 1 ? 'a discography' : `${pending} discographies`}…{:else if lastCheck}Checked
          {ago(lastCheck)}{/if}
      </span>
      <button disabled={checking || busy} onclick={oncheck}><Icon name="refresh" size={13} />Check now</button>
      <label class="auto-wish" title="New albums and EPs you do not own go straight to your Wishlist when found">
        Save new releases to Wishlist
        <input type="checkbox" role="switch" checked={autoWish} onchange={(e) => onautowish(e.currentTarget.checked)} />
      </label>
    </div>
    <div class="artist-chips" aria-label="Followed artists">
      {#each artists as a (a.id)}<span class="chip">
          <button
            class="chip-name"
            title={`Open ${a.name}'s discography${a.singles ? ' (singles announced too)' : ''}`}
            onclick={() => onartist(a)}
          >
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
    <details
      class="more-artists"
      ontoggle={(e) => {
        if (e.currentTarget.open && suggestions === null) onsuggest();
      }}
    >
      <summary>Suggestions from your library</summary>
      {@render suggested()}
    </details>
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
  .auto-wish {
    display: inline-flex;
    flex-direction: row;
    align-items: center;
    gap: 10px;
    margin-left: auto;
    white-space: nowrap;
    font-size: 12px;
    color: var(--muted);
    cursor: pointer;
  }
  .more-artists > summary {
    width: fit-content;
    font-size: 12px;
    color: var(--muted);
    cursor: pointer;
  }
  .more-artists[open] > summary {
    margin-bottom: 8px;
  }
  .chip.suggest {
    gap: 5px;
    border: 1px dashed var(--line);
    background: transparent;
    padding: 5px 12px 5px 9px;
    font-size: 12px;
  }
  .chip.suggest:hover:not(:disabled) {
    border-color: var(--accent);
    color: var(--accent);
  }
  .first-suggestions {
    margin-top: 8px;
  }
  .first-suggestions .artist-chips {
    justify-content: center;
  }
  .hint {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    margin: 0;
    font-size: 12px;
    color: var(--muted);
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
