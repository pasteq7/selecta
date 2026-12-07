<script lang="ts">
  import { fade } from 'svelte/transition';
  import Icon from './Icon.svelte';
  import { dismissible } from './lib/dismissible';
  import { compact, type DiscoverMode, type Found, type ReleaseType } from './lib/discoveryView';
  import './discovery-shared.css';

  // The way-to-discover switch, the search box (catalog search or "describe it" AI request) and the artist picker.
  // The library lane has its own controls (DiscoveryTuning), so it shows no search box.
  const LANES: {
    mode: DiscoverMode;
    icon: 'search' | 'sparkle' | 'box' | 'plus';
    label: string;
    ai: boolean;
    hint: string;
  }[] = [
    {
      mode: 'catalog',
      icon: 'search',
      label: 'Search',
      ai: false,
      hint: 'Look up any artist or album in the online catalog.',
    },
    {
      mode: 'following',
      icon: 'plus',
      label: 'Following',
      ai: false,
      hint: 'New albums and EPs from the artists you follow.',
    },
    {
      mode: 'ask',
      icon: 'sparkle',
      label: 'Describe',
      ai: true,
      hint: 'Describe a scene, mood or memory, and AI finds tracks that fit.',
    },
    {
      mode: 'taste',
      icon: 'box',
      label: 'From my library',
      ai: true,
      hint: 'Pick a genre, playlist or folder you own, and AI suggests new records in that spirit.',
    },
  ];
  let {
    mode,
    memory = $bindable(''),
    query = $bindable(''),
    searchMode,
    searchBusy,
    generationBusy,
    preparing,
    starting,
    providerReady,
    memoryRun,
    hasReview,
    recordCount,
    hits,
    albumMatches,
    pick,
    pickLabel,
    counts,
    kind,
    typeTotal,
    onsubmit,
    onclear,
    oncancel,
    onmore,
    onsource,
    onartist,
    onalbums,
    followed = [],
    followNew = 0,
    singles = [],
    onfollow,
    onsingles,
    motion = 1,
  }: {
    mode: DiscoverMode;
    memory: string;
    query: string;
    searchMode: boolean;
    searchBusy: boolean;
    generationBusy: boolean;
    preparing: boolean;
    starting: boolean;
    providerReady: boolean;
    memoryRun: boolean;
    hasReview: boolean;
    recordCount: number;
    hits: Found['artists'];
    albumMatches: unknown[];
    pick: number | 'albums' | null;
    pickLabel: string;
    counts: Found['counts'];
    kind: string;
    typeTotal: number;
    onsubmit: () => void;
    onclear: () => void;
    oncancel: () => void;
    onmore: () => void;
    onsource: (next: DiscoverMode) => void;
    onartist: (id: number, type?: string) => void;
    onalbums: () => void;
    /** Catalog ids of the artists the listener follows. */
    followed?: number[];
    /** New releases from followed artists not seen yet, shown on the Following lane. */
    followNew?: number;
    /** Followed artists whose new singles are announced too. */
    singles?: number[];
    onsingles: (id: number, name: string, on: boolean) => void;
    onfollow: (id: number, name: string, follow: boolean) => void;
    motion?: number;
  } = $props();
  const current = $derived(LANES.find((l) => l.mode === mode) ?? LANES[0]);
  const artist = $derived(typeof pick === 'number' ? hits.find((h) => h.id === pick) : undefined);
  const following = $derived(!!artist && followed.includes(artist.id));
  const singlesOn = $derived(!!artist && singles.includes(artist.id));
</script>

<div class="source-row dsc">
  <div class="lane-switch" role="radiogroup" aria-label="How to discover">
    {#each LANES as lane (lane.mode)}<button
        role="radio"
        aria-checked={mode === lane.mode}
        class:on={mode === lane.mode}
        class={lane.mode === 'taste' ? 'for-you' : undefined}
        title={lane.hint}
        onclick={() => onsource(lane.mode)}
      >
        <Icon name={lane.icon} size={13} />{lane.label}{#if lane.mode === 'following' && followNew}<span
            class="new-count"
            aria-label={`${followNew} new`}
          >
            {followNew}
          </span>{/if}{#if lane.ai}<span class="ai-tag" aria-label="uses AI"> AI </span>{/if}
      </button>{/each}
  </div>
  {#key mode}<p class="lane-hint" in:fade={{ duration: 180 * motion }}>{current.hint}</p>{/key}
</div>
{#if mode === 'catalog' || mode === 'ask'}<form
    class="search-row dsc"
    role="search"
    class:ask={mode === 'ask'}
    onsubmit={(e) => {
      e.preventDefault();
      onsubmit();
    }}
  >
    <Icon name={mode === 'ask' ? 'sparkle' : 'search'} size={14} />{#if mode === 'ask'}<input
        aria-label="Describe what you are looking for"
        bind:value={memory}
        maxlength="1000"
        placeholder="Describe a scene, mood or memory…"
      />{:else}<input
        aria-label="Search artists and albums"
        bind:value={query}
        maxlength="120"
        placeholder="Search any artist or album…"
        onkeydown={(e) => {
          if (e.key === 'Escape' && (searchMode || query)) {
            e.preventDefault();
            onclear();
          }
        }}
      />{/if}
    {#if searchBusy || (mode === 'ask' && generationBusy)}<span class="spinner" aria-hidden="true"
      ></span>{/if}{#if mode !== 'ask' && (searchMode || query)}<button
        type="button"
        class="icon-button"
        aria-label="Clear search"
        onclick={onclear}
      >
        <Icon name="close" size={14} />
      </button>{/if}{#if mode === 'ask' && generationBusy}<button
        type="button"
        class="icon-button"
        aria-label="Cancel discovery"
        title="Cancel"
        onclick={oncancel}
      >
        <Icon name="close" size={14} />
      </button>{/if}{#if mode === 'ask' && memoryRun && recordCount && !generationBusy}<button
        type="button"
        disabled={!hasReview || preparing || starting}
        onclick={onmore}
      >
        More
      </button>{/if}
    <button
      class="primary"
      disabled={mode === 'ask'
        ? !memory.trim() || !providerReady || preparing || generationBusy || starting
        : !query.trim() || searchBusy}
    >
      {mode === 'ask' ? 'Find tracks' : 'Search'}
    </button>
  </form>{/if}
{#if searchMode && mode === 'catalog'}<div class="search-line dsc">
    <details class="pick-menu" use:dismissible>
      <summary>{pickLabel}<span aria-hidden="true">▾</span></summary>
      <div class="pick-list">
        {#each hits as h (h.id)}<button
            class:on={pick === h.id}
            onclick={(e) => {
              e.currentTarget.closest('details')?.removeAttribute('open');
              onartist(h.id);
            }}
          >
            {h.name}{#if followed.includes(h.id)}<small class="followed">Following</small>{:else if h.fans}<small>
                {compact(h.fans)}
              </small>{/if}
          </button>{/each}{#if albumMatches.length}<button
            class:on={pick === 'albums'}
            onclick={(e) => {
              e.currentTarget.closest('details')?.removeAttribute('open');
              onalbums();
            }}
          >
            Albums matching "{query}"
          </button>{/if}{#if !hits.length && !albumMatches.length}<span class="scope-hint">
            Nothing found. Try another spelling.
          </span>{/if}
      </div>
    </details>
    {#if artist}<button
        class="follow"
        class:on={following}
        aria-pressed={following}
        title={following ? `Stop following ${artist.name}` : `Follow ${artist.name}`}
        onclick={() => artist && onfollow(artist.id, artist.name, !following)}
      >
        {#if !following}<Icon name="plus" size={13} />{/if}{following ? 'Following' : 'Follow'}
      </button>{#if following}<button
          class="follow singles"
          class:on={singlesOn}
          aria-pressed={singlesOn}
          title={singlesOn
            ? 'New singles show in Following too. Click for albums and EPs only.'
            : 'Show new singles in Following too, not only albums and EPs'}
          onclick={() => artist && onsingles(artist.id, artist.name, !singlesOn)}
        >
          {singlesOn ? '✓ Singles too' : 'Singles too'}
        </button>{/if}{/if}
    {#if typeof pick === 'number' && counts.album + counts.ep + counts.single > 0}<div
        class="distance"
        role="radiogroup"
        aria-label="Release type"
      >
        {#each [['album', 'Albums'], ['ep', 'EPs'], ['single', 'Singles'], ['all', 'All']] as [t, label]}{#if t === 'all' || counts[t as ReleaseType]}<button
              role="radio"
              aria-checked={kind === t}
              class:on={kind === t}
              disabled={searchBusy}
              onclick={() => onartist(pick as number, t)}
            >
              {label}<small>
                {t === 'all' ? counts.album + counts.ep + counts.single : counts[t as ReleaseType]}
              </small>
            </button>{/if}{/each}
      </div>{/if}
    {#if typeTotal > recordCount && !searchBusy}<span class="scope-hint">
        Newest {recordCount} of {typeTotal}
      </span>{/if}
  </div>{/if}

<style>
  /* One quiet control line; the music owns the page. */
  .lane-switch {
    display: inline-flex;
    padding: 3px;
    gap: 2px;
    border-radius: 999px;
    background: var(--panel);
  }
  .lane-switch button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: 0;
    background: transparent;
    border-radius: 999px;
    padding: 7px 16px;
    font-size: 13px;
    color: var(--muted);
  }
  .lane-switch button.on {
    background: var(--field);
    color: var(--ink);
    box-shadow: 0 1px 3px #0002;
  }
  .lane-hint {
    margin: 0 0 0 4px;
    font-size: 12px;
    color: var(--muted);
  }
  .search-row {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 0 12px;
    padding: 4px 4px 4px 14px;
    border-radius: 999px;
    background: var(--panel);
    color: var(--muted);
    max-width: 560px;
    transition: box-shadow 0.15s;
  }
  .search-row:focus-within {
    box-shadow: 0 0 0 1.5px var(--accent);
  }
  .search-row input {
    flex: 1;
    border: 0;
    background: transparent;
    padding: 7px 0;
    font-size: 13px;
  }
  .search-row input:focus-visible {
    outline: 0 !important;
  }
  .search-row .primary {
    border-radius: 999px;
    padding: 7px 16px;
    font-size: 12px;
  }
  .search-row.ask {
    color: var(--accent);
  }
  .source-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 14px;
    margin: 6px 0 14px;
  }
  /* Marks the lanes that send a request to the AI provider. */
  .ai-tag {
    margin-left: 2px;
    padding: 1px 5px;
    border-radius: 4px;
    font-size: 9px;
    font-weight: 600;
    letter-spacing: 0.6px;
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .new-count {
    margin-left: 2px;
    min-width: 16px;
    padding: 1px 5px;
    border-radius: 999px;
    font-size: 10px;
    font-weight: 600;
    text-align: center;
    color: var(--on-accent);
    background: var(--accent);
  }
  .lane-switch button:not(.on) .ai-tag {
    opacity: 0.7;
  }
  .search-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    margin: 0 0 14px;
  }
  .pick-menu {
    position: relative;
  }
  .pick-menu > summary {
    list-style: none;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 7px 14px;
    border-radius: 999px;
    background: var(--panel);
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
    max-width: 320px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pick-menu > summary::-webkit-details-marker {
    display: none;
  }
  .pick-menu > summary span {
    color: var(--muted);
    font-size: 11px;
  }
  .pick-list {
    position: absolute;
    left: 0;
    top: calc(100% + 6px);
    z-index: 12;
    min-width: 230px;
    max-width: min(340px, 90vw);
    padding: 6px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 12px;
    box-shadow: 0 18px 40px #0004;
    display: grid;
    gap: 2px;
    animation: dsc-pop 0.16s ease-out;
  }
  .pick-list button {
    justify-content: space-between;
    text-align: left;
    background: transparent;
    border: 0;
    border-radius: 8px;
    padding: 8px 10px;
    font-size: 12px;
  }
  .pick-list button:hover,
  .pick-list button.on {
    background: var(--field);
  }
  .pick-list button.on {
    color: var(--accent);
  }
  .pick-list small {
    opacity: 0.7;
  }
  .follow {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    border: 1px solid var(--line);
    background: transparent;
    border-radius: 999px;
    padding: 6px 14px;
    font-size: 12px;
  }
  .follow.on {
    border-color: color-mix(in srgb, var(--accent) 45%, transparent);
    color: var(--accent);
  }
  .follow.singles:not(.on) {
    color: var(--muted);
  }
  .follow.singles.on:hover {
    border-color: color-mix(in srgb, var(--accent) 45%, transparent);
    color: var(--accent);
  }
  .follow.on:hover {
    border-color: var(--line);
    color: var(--muted);
  }
  .pick-list small.followed {
    color: var(--accent);
    opacity: 1;
  }
  .search-line .distance small {
    margin-left: 5px;
    color: inherit;
    opacity: 0.6;
  }
</style>
