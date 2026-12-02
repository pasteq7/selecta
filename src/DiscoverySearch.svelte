<script lang="ts">
  import Icon from './Icon.svelte';
  import { dismissible } from './lib/dismissible';
  import { compact, type DiscoverMode, type Found, type ReleaseType } from './lib/discoveryView';
  import './discovery-shared.css';

  // The search box (catalog search or "describe it" AI request), the source switch and the artist picker.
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
  } = $props();
</script>

<form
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
</form>
<div class="source-row dsc">
  <div class="lane-switch" role="radiogroup" aria-label="Search type">
    <button
      role="radio"
      aria-checked={mode === 'catalog'}
      class:on={mode === 'catalog'}
      onclick={() => onsource('catalog')}
    >
      <Icon name="search" size={13} />Catalog
    </button>
    <button role="radio" aria-checked={mode === 'ask'} class:on={mode === 'ask'} onclick={() => onsource('ask')}>
      <Icon name="sparkle" size={13} />Ask AI
    </button>
  </div>
  <button
    class="for-you"
    aria-pressed={mode === 'taste'}
    class:on={mode === 'taste'}
    onclick={() => onsource(mode === 'taste' ? 'catalog' : 'taste')}
  >
    <Icon name="heart" size={13} />For you
  </button>
  <span class="lane-hint">
    {mode === 'ask'
      ? 'AI finds tracks that fit a scene, mood or memory.'
      : mode === 'taste'
        ? 'Suggestions from your taste and collection.'
        : 'Look up any artist or album in the online catalog.'}
  </span>
</div>
{#if searchMode}<div class="search-line dsc">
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
            {h.name}{#if h.fans}<small>{compact(h.fans)}</small>{/if}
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
    display: inline-block;
    margin: 0 0 0 4px;
    font-size: 12px;
    color: var(--muted);
  }
  .search-row {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 14px 0 12px;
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
    gap: 10px;
    margin: 0 0 14px;
  }
  .for-you {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: 0;
    border-radius: 999px;
    padding: 7px 14px;
    font-size: 13px;
    background: var(--panel);
    color: var(--muted);
  }
  .for-you.on {
    background: var(--field);
    color: var(--ink);
    box-shadow: 0 0 0 1.5px var(--accent);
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
  .search-line .distance small {
    margin-left: 5px;
    color: inherit;
    opacity: 0.6;
  }
</style>
