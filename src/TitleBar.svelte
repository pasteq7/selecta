<script lang="ts">
  import { tick, type Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  import type { DiscoveryTab, Screen } from './lib/types';

  let {
    screen = $bindable(),
    discoveryTab = $bindable(),
    search = $bindable(),
    activityOpen = $bindable(),
    librarySearch = $bindable(),
    playlistOpen,
    activities,
    followNew = 0,
    phone = false,
    phoneBadge = '',
    found = '',
    actionable = false,
    onsearch,
    onresults,
    onplayresults,
    onsettings,
    onmini,
    onwindow,
    onlibrary,
    onplaylists,
    tools,
  }: {
    screen: Screen;
    discoveryTab: DiscoveryTab;
    search: string;
    activityOpen: boolean;
    librarySearch: HTMLInputElement | undefined;
    playlistOpen: boolean;
    activities: number;
    /** New releases from followed artists, shown on the Discover tab. */
    followNew?: number;
    /** Whether a phone was ever connected; without one there is no Phone tab. */
    phone?: boolean;
    /** Changes waiting for the phone, or how far its sync is. */
    phoneBadge?: string;
    /** What the search finds, said short ("42 tracks · 6 albums"); empty while it looks. */
    found?: string;
    /** Whether there are results for Enter to play. */
    actionable?: boolean;
    onsearch: () => void;
    /** Moves focus to the first result; false when there is none. */
    onresults?: () => boolean;
    /** Plays the results, or adds them to the queue. */
    onplayresults?: (queue: boolean) => void;
    onsettings: () => void;
    onmini: () => void;
    onwindow: (action: 'minimize' | 'toggleMaximize' | 'close') => void;
    onlibrary: () => void;
    onplaylists: () => void;
    /** The current page's own options icon, first among the tools on the right. */
    tools?: Snippet;
  } = $props();

  let searchOpen = $state(false);
  const toggleSearch = async () => {
    searchOpen = !searchOpen;
    if (searchOpen) {
      await tick();
      librarySearch?.focus();
      librarySearch?.select();
    }
  };
  const searching = $derived(!!search.trim());
  const changed = () => {
    screen = 'library';
    onsearch();
  };
  const clear = () => {
    search = '';
    changed();
    librarySearch?.focus();
  };
  function keydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      // The first Escape clears the words, the next one puts the field away.
      e.preventDefault();
      if (search) clear();
      else {
        searchOpen = false;
        librarySearch?.blur();
      }
    } else if (e.key === 'ArrowDown' && searching && !e.altKey) {
      if (onresults?.()) e.preventDefault();
    } else if (e.key === 'Enter' && searching && actionable && !e.ctrlKey && !e.altKey && !e.metaKey) {
      e.preventDefault();
      onplayresults?.(e.shiftKey);
    }
  }
</script>

<header class="titlebar">
  <span class="title-brand" data-tauri-drag-region>
    <svg class="brand-mark" width="24" height="24" viewBox="0 0 256 256" aria-hidden="true">
      <defs>
        <path
          id="brand-arm"
          d="M205 29c7 0 12 6 12 14v35c0 10-3 18-10 24l-17 14v16c0 8-4 12-11 12h-11c-7 0-11-4-11-11v-7c0-5 3-9 7-12l24-20c7-6 9-11 9-18V42c0-9 3-13 8-13Z"
        />
        <mask id="brand-disc" maskUnits="userSpaceOnUse" x="0" y="0" width="256" height="256">
          <rect width="256" height="256" fill="#fff" />
          <use href="#brand-arm" fill="#000" stroke="#000" stroke-width="20" stroke-linejoin="round" />
        </mask>
      </defs>
      <rect class="brand-tile" width="256" height="256" rx="56" />
      <g class="brand-ink">
        <circle cx="118" cy="143" r="86" mask="url(#brand-disc)" />
        <use href="#brand-arm" />
      </g>
      <circle class="brand-tile" cx="115" cy="145" r="24" />
      <circle class="brand-ink" cx="115" cy="145" r="6" />
    </svg>
    Selecta
  </span>

  <nav aria-label="Discovery tools">
    <button class:selected={screen === 'library' && !playlistOpen} onclick={onlibrary}>Library</button><button
      class:selected={screen === 'playlists' || (screen === 'library' && playlistOpen)}
      onclick={onplaylists}
    >
      Playlists
    </button><button
      class:selected={screen === 'recent'}
      title="Recently added and recently played music"
      onclick={() => (screen = 'recent')}
    >
      Recent
    </button><button class:selected={screen === 'stats'} title="Listening stats" onclick={() => (screen = 'stats')}>
      Stats
    </button>{#each [['discover', 'Discover'], ['wishlist', 'Wishlist']] as [key, label]}<button
        class:selected={screen === 'discovery' && discoveryTab === key}
        onclick={() => {
          screen = 'discovery';
          discoveryTab = key as DiscoveryTab;
        }}
      >
        {label}{#if key === 'discover' && followNew}<span
            class="tab-count"
            title={`${followNew} new ${followNew === 1 ? 'release' : 'releases'} from artists you follow`}
          >
            {followNew > 99 ? '99+' : followNew}
          </span>{/if}
      </button>{/each}{#if phone}<button
        class:selected={screen === 'phone'}
        title="Keep music on your phone"
        onclick={() => (screen = 'phone')}
      >
        Phone{#if phoneBadge}<span class="tab-count" title={phoneBadge.endsWith('%') ? 'Syncing' : 'Changes to sync'}>
            {phoneBadge}
          </span>{/if}
      </button>{/if}
  </nav>

  <div class="drag-space" data-tauri-drag-region></div>

  <div class="collection-search" class:open={searchOpen}>
    <div class="search-row">
      <Icon name="search" size={17} /><input
        bind:this={librarySearch}
        aria-label="Search library"
        aria-describedby="search-found"
        placeholder="Search music · Ctrl K"
        spellcheck="false"
        bind:value={search}
        onkeydown={keydown}
        oninput={changed}
      />{#if searching}<output id="search-found" class="search-found" aria-live="polite">
          {found}
        </output>{/if}{#if search}<button
          class="search-clear"
          aria-label="Clear search"
          title="Clear search (Esc)"
          onclick={clear}
        >
          <Icon name="close" size={14} />
        </button>{/if}
    </div>
    {#if searching && actionable}<p class="search-keys" aria-hidden="true">
        <span><kbd>Enter</kbd> play</span><span><kbd>Shift</kbd>+<kbd>Enter</kbd> queue</span><span>
          <kbd>↓</kbd> results
        </span>
      </p>{/if}
  </div>
  <div class="title-tools" role="group" aria-label="Application tools">
    {@render tools?.()}
    <button
      class="title-icon search-toggle"
      class:searching
      aria-label={searching ? `Search library, searching for ${search.trim()}` : 'Search library'}
      title={searching ? `Searching for “${search.trim()}” (Ctrl K)` : 'Search (Ctrl K)'}
      aria-expanded={searchOpen}
      onclick={toggleSearch}
    >
      <Icon name="search" size={19} />{#if searching && !searchOpen}<span class="search-dot" aria-hidden="true"
        ></span>{/if}
    </button>
    <button
      class="title-icon global-activity"
      aria-label="Open activity"
      title="Activity"
      aria-expanded={activityOpen}
      onclick={() => {
        activityOpen = !activityOpen;
      }}
    >
      <Icon name="activity" size={19} />{#if activities}<span class="activity-badge" aria-label="Current activities">
          {activities}
        </span>{/if}
    </button>
    <button class="title-icon" aria-label="Mini player" title="Mini player" onclick={onmini}>
      <Icon name="collapse" size={19} />
    </button>
    <button class="title-icon" aria-label="Settings" title="Settings" aria-haspopup="dialog" onclick={onsettings}>
      <Icon name="settings" size={19} />
    </button>
  </div>
  <div class="window-controls">
    <button aria-label="Minimize window" onclick={() => onwindow('minimize')}>—</button><button
      aria-label="Maximize or restore window"
      onclick={() => onwindow('toggleMaximize')}
    >
      □
    </button><button aria-label="Close window" onclick={() => onwindow('close')}>×</button>
  </div>
</header>

<style>
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 15px;
  }
  nav {
    display: grid;
    gap: 5px;
  }
  nav button {
    display: flex;
    align-items: center;
    gap: 12px;
    text-align: left;
    background: transparent;
    color: var(--muted);
    border: 1px solid transparent;
    font-size: 13px;
    padding: 11px;
  }
  .tab-count {
    margin-left: -6px;
    min-width: 16px;
    padding: 1px 5px;
    border-radius: 999px;
    font-size: 10px;
    font-weight: 600;
    line-height: 14px;
    text-align: center;
    color: var(--on-accent);
    background: var(--accent);
  }
  .search-row {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    min-width: 0;
  }
  .search-found {
    flex: none;
    font-size: 11px;
    color: var(--muted);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .search-clear {
    flex: none;
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    padding: 0;
    margin-right: -6px;
    border: 0;
    border-radius: 50%;
    color: var(--muted);
  }
  .search-clear:hover {
    color: var(--ink);
    background: var(--field);
  }
  .search-keys {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
    margin: 0;
    padding: 6px 0 8px;
    border-top: 1px solid var(--line);
    font-size: 10.5px;
    color: var(--muted);
  }
  .search-keys kbd {
    font: inherit;
    font-size: 10px;
    padding: 0 4px;
    border: 1px solid var(--line);
    border-radius: 4px;
    color: var(--ink);
  }
  .search-toggle {
    position: relative;
  }
  .search-toggle.searching {
    color: var(--accent);
  }
  .search-dot {
    position: absolute;
    top: 5px;
    right: 5px;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 0 2px var(--field);
  }
  nav button.selected {
    background: var(--panel);
    border-color: var(--line);
    color: var(--ink);
  }
  /* The view options icon matches its neighbours. */
  .title-tools :global(.view-panel > summary) {
    border-radius: 6px;
  }
  .title-tools :global(.view-panel > summary:hover),
  .title-tools :global(.view-panel[open] > summary) {
    background: var(--panel);
    color: var(--accent);
  }
</style>
