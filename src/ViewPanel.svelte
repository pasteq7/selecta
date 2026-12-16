<script lang="ts">
  import Icon from './Icon.svelte';
  import { dismissible } from './lib/dismissible';
  import type { SidebarPosition } from './lib/library/store.svelte';
  import type { Sort, View } from './lib/types';
  // One quiet icon for everything about how the collection is shown: which view, order, display, the sidebar
  // and the maintenance filters. An open playlist shows only the order. A dot on the icon means a filter is on.
  let {
    artworkMode = $bindable(),
    coverSize = $bindable(),
    artworkRadius = $bindable(),
    collectionPadding = $bindable(),
    dragScroll = $bindable(),
    dragSensitivity = $bindable(),
    summary = $bindable(),
    view,
    sort,
    descending,
    playlistOpen,
    sidebarVisible,
    sidebarPosition,
    missingArtwork,
    quality,
    total,
    onview,
    onsort,
    onreverse,
    onsidebar,
    onsidebarposition,
    onmissingartwork,
    onquality,
  }: {
    artworkMode: 'artwork' | 'below' | 'overlay';
    coverSize: number;
    artworkRadius: number;
    collectionPadding: number;
    dragScroll: boolean;
    dragSensitivity: number;
    summary?: HTMLElement | undefined;
    view: View;
    sort: Sort;
    descending: boolean;
    playlistOpen: boolean;
    sidebarVisible: boolean;
    sidebarPosition: SidebarPosition;
    missingArtwork: boolean;
    quality: string;
    /** How many items the current view shows; omitted on a playlist, whose header has its own count. */
    total?: number;
    onview: (view: View) => void;
    onsort: (sort: Sort) => void;
    onreverse: (descending: boolean) => void;
    onsidebar: (visible: boolean) => void;
    onsidebarposition: (position: SidebarPosition) => void;
    onmissingartwork: (on: boolean) => void;
    onquality: (value: string) => void;
  } = $props();

  const views: [View, string][] = [
    ['albums', 'Albums'],
    ['artists', 'Artists'],
    ['tracks', 'Tracks'],
    ['folders', 'Folders'],
  ];
  const formats = ['flac', 'wav', 'aiff', 'ape', 'wv', 'dsf', 'dff', 'm4a', 'mp3', 'ogg', 'opus', 'aac', 'mpc'];
  const filtered = $derived(!playlistOpen && (missingArtwork || !!quality));
  const cornerLabel = $derived(artworkRadius === 0 ? 'Square' : artworkRadius === 50 ? 'Circle' : `${artworkRadius}%`);
  const remember = (key: string, value: string) => {
    try {
      localStorage.setItem(key, value);
    } catch {}
  };
</script>

<details class="view-panel" use:dismissible>
  <summary
    bind:this={summary}
    aria-label="View options"
    title={filtered ? 'View options · a filter is on' : 'View options'}
  >
    <Icon name="sliders" size={17} />{#if filtered}<span class="dot" aria-hidden="true"></span>{/if}
  </summary>
  <div class="panel">
    {#if !playlistOpen}<section>
        <div class="views" role="radiogroup" aria-label="Collection view">
          {#each views as [key, text], i (key)}<button
              role="radio"
              aria-checked={view === key}
              title={`${text} (Alt ${i + 1})`}
              onclick={() => view !== key && onview(key)}
            >
              {text}
            </button>{/each}
        </div>
        {#if total !== undefined}<small class="count">{total.toLocaleString()} {view}</small>{/if}
      </section>{/if}
    <section>
      <h3>Order</h3>
      <select aria-label="Sort library" value={sort} onchange={(e) => onsort(e.currentTarget.value as Sort)}>
        {#if playlistOpen && view === 'tracks'}<option value="playlist">
            Playlist order
          </option>{/if}{#if view === 'albums' || view === 'tracks'}<option value="album">
            Album / disc / track
          </option>{/if}{#if view === 'tracks'}<option value="title">Title</option>{/if}{#if view !== 'folders'}<option
            value="artist"
          >
            Artist
          </option>{/if}{#if view === 'albums' || view === 'tracks'}<option value="year">Year</option><option
            value="added"
          >
            Recently added
          </option>{/if}{#if view === 'tracks'}<option value="plays">Most played</option><option value="lastPlayed">
            Recently played
          </option><option value="quality">Audio quality</option><option value="bitrate">Bitrate</option><option
            value="dr"
          >
            Dynamic range
          </option><option value="format">Format</option>{/if}{#if view !== 'artists'}<option value="path">
            Root / path
          </option>{/if}
      </select>
      <label class="check">
        <input
          aria-label="Reverse sort order"
          type="checkbox"
          checked={descending}
          onchange={(e) => onreverse(e.currentTarget.checked)}
        /> Reverse
      </label>
    </section>
    {#if !playlistOpen && view === 'albums'}<section>
        <h3>Display</h3>
        <label>
          Captions<select
            aria-label="Artwork display"
            bind:value={artworkMode}
            onchange={(e) => remember('selecta.artworkMode', e.currentTarget.value)}
          >
            <option value="artwork">Artwork only</option><option value="below">Titles below</option><option
              value="overlay"
            >
              Titles over artwork
            </option>
          </select>
        </label><label>
          <span>Cover size <em>{coverSize}</em></span><input
            aria-label="Cover size"
            type="range"
            min="90"
            max="190"
            step="5"
            bind:value={coverSize}
            oninput={(e) => remember('selecta.coverSize', e.currentTarget.value)}
          />
        </label><label>
          <span>Corners <em>{cornerLabel}</em></span><input
            aria-label="Artwork border radius"
            aria-valuetext={cornerLabel}
            type="range"
            min="0"
            max="50"
            step="1"
            bind:value={artworkRadius}
            oninput={(e) => remember('selecta.artworkRadius', e.currentTarget.value)}
          />
        </label><label>
          <span>Spacing <em>{collectionPadding}px</em></span><input
            aria-label="Collection padding"
            type="range"
            min="0"
            max="32"
            step="1"
            bind:value={collectionPadding}
            oninput={(e) => remember('selecta.collectionPadding', e.currentTarget.value)}
          />
        </label>
      </section>{/if}
    {#if !playlistOpen}<section>
        <h3>Scrolling</h3>
        <label class="check" title="Drag the list with the mouse to scroll it. Let go while moving to throw it.">
          <input
            aria-label="Drag to scroll"
            type="checkbox"
            bind:checked={dragScroll}
            onchange={(e) => remember('selecta.dragScroll', String(e.currentTarget.checked))}
          /> Drag to scroll
        </label>
        {#if dragScroll}<label title="How far fast drags and throws go. Slow drags always follow the mouse.">
            <span>Sensitivity <em>{dragSensitivity}%</em></span><input
              aria-label="Drag sensitivity"
              aria-valuetext={`${dragSensitivity}%`}
              type="range"
              min="10"
              max="100"
              step="10"
              bind:value={dragSensitivity}
              oninput={(e) => remember('selecta.dragSensitivity', e.currentTarget.value)}
            />
          </label>{/if}
      </section>
      <section>
        <label class="check">
          <input
            aria-label="Show sidebar"
            type="checkbox"
            checked={sidebarVisible}
            onchange={(e) => onsidebar(e.currentTarget.checked)}
          />
          Sidebar <kbd>Ctrl B</kbd>
        </label>
        {#if sidebarVisible}<label>
            Sidebar position<select
              aria-label="Sidebar position"
              value={sidebarPosition}
              onchange={(e) => onsidebarposition(e.currentTarget.value as SidebarPosition)}
            >
              <option value="left">Left side</option><option value="right">Right side</option><option value="top">
                Top bar
              </option><option value="bottom">Bottom bar</option>
            </select>
          </label>{/if}
      </section>
      <section class="tools">
        <h3>Library tools</h3>
        <label class="check">
          <input
            aria-label="Show only albums missing artwork"
            type="checkbox"
            checked={missingArtwork}
            onchange={(e) => onmissingartwork(e.currentTarget.checked)}
          /> Only albums missing artwork
        </label>
        <label>
          Quality / format<select
            aria-label="Quality or format filter"
            value={quality}
            onchange={(e) => onquality(e.currentTarget.value)}
          >
            <option value="">All</option>
            <option value="lossless">Lossless</option>
            <option value="hires">Hi-res (above 16-bit or 48 kHz)</option>
            <option value="lossy">Lossy</option>
            <option value="accurate">AccurateRip verified rips</option>
            <option value="ripissues">Rips with problems</option>
            <option value="suspect">Possible lossy source or fake hi-res</option>
            {#each formats as ext (ext)}<option value={ext === 'aiff' ? 'aif' : ext}>
                {ext.toUpperCase()} only
              </option>{/each}
          </select>
        </label>
      </section>{/if}
  </div>
</details>

<style>
  .view-panel {
    position: relative;
    flex: none;
  }
  summary {
    position: relative;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 999px;
    color: var(--muted);
    cursor: pointer;
    list-style: none;
    transition:
      color 0.15s,
      background-color 0.15s;
  }
  summary::-webkit-details-marker {
    display: none;
  }
  summary::after {
    content: none !important;
  }
  summary:hover,
  summary:focus-visible,
  details[open] > summary {
    color: var(--ink);
    background: color-mix(in srgb, var(--ink) 7%, transparent);
  }
  .dot {
    position: absolute;
    top: 6px;
    right: 6px;
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--accent);
  }
  .panel {
    position: absolute;
    right: 0;
    top: calc(100% + 8px);
    z-index: 36;
    display: grid;
    width: 248px;
    max-height: min(520px, calc(100vh / var(--font-scale, 1) - 230px));
    overflow: hidden auto;
    padding: 6px 18px;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--panel);
    box-shadow: 0 12px 36px #0004;
    animation: panel-in 0.14s ease-out;
  }
  section {
    display: grid;
    gap: 10px;
    padding: 14px 0;
  }
  section + section {
    border-top: 1px solid var(--line);
  }
  h3 {
    margin: 0;
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.9px;
    text-transform: uppercase;
    color: var(--muted);
  }
  /* The view switch: four words, the current one in ink. */
  .views {
    display: flex;
    justify-content: space-between;
    margin: 0 -6px;
  }
  .views button {
    padding: 4px 6px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    font-size: 13px;
    color: var(--muted);
  }
  .views button:hover:not(:disabled),
  .views button:focus-visible {
    color: var(--ink);
    background: color-mix(in srgb, var(--ink) 7%, transparent);
  }
  .views button[aria-checked='true'] {
    color: var(--ink);
    font-weight: 600;
  }
  .count {
    margin-top: -4px;
    font-size: 11px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  label {
    display: grid;
    gap: 6px;
    font-size: 12px;
    color: var(--ink);
  }
  label span {
    display: flex;
    justify-content: space-between;
  }
  em {
    font-style: normal;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  label.check {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  select,
  input[type='range'] {
    width: 100%;
    font-size: 12px;
  }
  kbd {
    margin-left: auto;
    font-family: inherit;
    font-size: 10px;
    color: var(--muted);
  }
  .tools label {
    color: var(--muted);
  }
  @keyframes panel-in {
    from {
      opacity: 0;
      transform: translateY(-4px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .panel {
      animation: none;
    }
  }
</style>
