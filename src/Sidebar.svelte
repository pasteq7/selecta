<script lang="ts">
  import Busy from './Busy.svelte';
  import { untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Icon from './Icon.svelte';
  import PickerMenu from './PickerMenu.svelte';
  import { dragScroll } from './lib/dragScroll';
  import type { FilterField } from './lib/library/navigation';
  import { emptyFilter, message, type Page, type SideKind as Kind, type SideItem as Item } from './lib/types';
  let {
    horizontal = false,
    kind,
    genres,
    genreFind = $bindable(),
    genreMore,
    genreOffset,
    genre,
    unknownGenre,
    artist,
    composer,
    conductor,
    albumKey,
    albumLabel = '',
    currentId,
    revision,
    disabled,
    starting = undefined,
    ongenrepage,
    onfindgenre,
    onpick,
    onplay,
    onall,
    onclear,
    onerror,
    onkind,
  }: {
    /** Laid out as one row above or below the collection (see sidebar-position.css) instead of a column beside it. */
    horizontal?: boolean;
    kind: Kind;
    genres: string[];
    genreFind: string;
    genreMore: boolean;
    genreOffset: number;
    genre: string;
    unknownGenre: boolean;
    artist: string;
    composer: string;
    conductor: string;
    albumKey: string;
    albumLabel?: string;
    currentId: number | null;
    revision: number | undefined;
    disabled: boolean;
    // Genre whose playback is starting (null = all genres).
    starting?: string | null;
    ongenrepage: (reset: boolean, back?: boolean) => void;
    onfindgenre: () => void;
    onpick: (kind: Kind, item: Item | string) => void;
    onplay: (kind: Kind, item: Item | string | null) => void;
    onall: (kind: Kind) => void;
    /** Clears a filter set from elsewhere (Show artist, Show album) while the sidebar shows another category. */
    onclear: (field: FilterField) => void;
    onerror: (value: string) => void;
    onkind: (kind: Kind) => void;
  } = $props();
  const kinds: [Kind, string][] = [
    ['genre', 'Genres'],
    ['artist', 'Artists'],
    ['composer', 'Composers'],
    ['conductor', 'Conductors'],
    ['album', 'Albums'],
    ['track', 'Songs'],
  ];
  const names = {
    genre: ['genres', 'All genres'],
    artist: ['artists', 'All artists'],
    composer: ['composers', 'All composers'],
    conductor: ['conductors', 'All conductors'],
    album: ['albums', 'All albums'],
    track: ['songs', 'All songs'],
  } as const;
  let items = $state<Item[]>([]);
  let more = $state(false);
  let loading = $state(false);
  let find = $state('');
  let sequence = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  async function fetchItems(reset: boolean) {
    if (kind === 'genre') return;
    const token = ++sequence;
    const at = reset ? 0 : items.length;
    loading = true;
    try {
      let next: Item[] = [];
      if (kind === 'artist' || kind === 'composer' || kind === 'conductor') {
        const values = await invoke<string[]>('library_facets', {
          request: { kind, prefix: find, offset: at },
        });
        next = values.map((label) => ({ key: label, label, detail: '' }));
      } else {
        const page = await invoke<Page>('browse_library', {
          request: {
            requestId: token,
            filter: { ...emptyFilter(), search: find },
            view: kind === 'album' ? 'albums' : 'tracks',
            sort: kind === 'album' ? 'album' : 'title',
            descending: false,
            offset: at,
            limit: 50,
            revision: null,
          },
        });
        next =
          kind === 'album'
            ? page.groups.map((g) => ({ key: g.key, label: g.label, detail: g.artist ?? '' }))
            : page.tracks.map((t) => ({
                key: String(t.id),
                id: t.id,
                album: t.albumKey,
                label: t.title,
                detail: t.artist,
              }));
      }
      if (token !== sequence) return;
      items = reset ? next : [...items, ...next];
      more = next.length === 50;
    } catch (e) {
      if (token === sequence) onerror(message(e));
    } finally {
      if (token === sequence) loading = false;
    }
  }
  // Reload when the list kind changes, the filter text settles, or the library changes underneath.
  // A library change alone refreshes only short lists, so a long scrolled list does not jump back to the top (e.g. when liking a song).
  let lastKey = '';
  $effect(() => {
    const key = `${kind}|${find}`;
    void revision;
    clearTimeout(timer);
    const fresh = key !== lastKey;
    lastKey = key;
    timer = setTimeout(
      () => {
        if (!fresh && items.length > 50) return;
        void fetchItems(true);
      },
      fresh && untrack(() => items.length) ? 160 : 0
    );
    return () => clearTimeout(timer);
  });
  $effect(() => {
    void kind;
    find = '';
    items = [];
    more = false;
  });
  // `count` is how many items are listed: after a page arrives, look again, as a wide or tall list may have room for more.
  function visible(node: HTMLElement, count: number) {
    void count;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting) && more && !loading) void fetchItems(false);
      },
      { rootMargin: '160px' }
    );
    observer.observe(node);
    return {
      update() {
        observer.unobserve(node);
        observer.observe(node);
      },
      destroy() {
        observer.disconnect();
      },
    };
  }
  // In a single row the list scrolls sideways, so a plain mouse wheel moves it along.
  function wheel(e: WheelEvent & { currentTarget: HTMLElement }) {
    const list = e.currentTarget;
    if (!horizontal || e.ctrlKey || e.shiftKey || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
    if (list.scrollWidth <= list.clientWidth) return;
    e.preventDefault();
    list.scrollLeft += e.deltaY;
  }
  const selected = (item: Item) =>
    kind === 'artist'
      ? item.label.toLowerCase() === artist.toLowerCase() && !!artist
      : kind === 'composer'
        ? item.label.toLowerCase() === composer.toLowerCase() && !!composer
        : kind === 'conductor'
          ? item.label.toLowerCase() === conductor.toLowerCase() && !!conductor
          : kind === 'album'
            ? item.key === albumKey
            : false;
  // The active filter, shown in the heading with a clear control: this category's first, else one set from
  // elsewhere (Show artist while on Genres, say), so a narrowed library always shows a way back to everything.
  const active = $derived.by(() => {
    const set = (
      [
        ['genre', unknownGenre ? 'Unknown genre' : genre],
        ['artist', artist],
        ['composer', composer],
        ['conductor', conductor],
        ['album', albumKey ? albumLabel || items.find((i) => i.key === albumKey)?.label || 'Album' : ''],
      ] as [Kind & FilterField, string][]
    ).filter(([, label]) => label);
    const [field, label] = set.find(([f]) => f === kind) ?? set[0] ?? [null, ''];
    return field ? { field, label } : null;
  });
  function clearActive() {
    if (!active) return;
    if (active.field === kind && kind !== 'album') onall(kind);
    else onclear(active.field);
  }
</script>

<div class="rail-head genre-row">
  <PickerMenu options={kinds} value={kind} label="Sidebar categories" size="heading" onpick={onkind} />
  {#if kind === 'genre'}<button
      class="genre-play head-play"
      aria-label="Play all genres"
      title="Play all genres"
      class:starting={starting === null}
      aria-busy={starting === null}
      {disabled}
      onclick={() => onplay('genre', null)}
    >
      <Icon name="play" size={12} />
    </button>{/if}
  {#if active}<button
      class="rail-clear"
      title={active.field === kind
        ? `Clear ${active.label} and show ${names[kind][1].toLowerCase()}`
        : `Clear the ${active.field} filter ${active.label}`}
      aria-label={`Clear ${active.label}`}
      onclick={clearActive}
    >
      <span>{active.label}</span><Icon name="close" size={11} />
    </button>{/if}
</div>
{#if kind !== 'genre'}<input
    class="find"
    type="search"
    aria-label={`Find ${names[kind][0]}`}
    placeholder={`Find ${names[kind][0]}`}
    autocomplete="off"
    value={find}
    oninput={(e) => (find = e.currentTarget.value)}
  />{/if}
<div class="scroll" use:dragScroll onwheel={wheel}>
  <nav aria-label={names[kind][0]}>
    {#if kind === 'genre'}
      {#each genres as value}<div class="genre-row">
          <button
            class="genre-name"
            data-genre={value}
            class:selected={value ? genre === value && !unknownGenre : unknownGenre}
            onclick={() => onpick('genre', value)}
          >
            {value || 'Unknown genre'}
          </button><button
            class="genre-play"
            aria-label={`Play ${value || 'Unknown genre'}`}
            title={`Play ${value || 'Unknown genre'}`}
            class:starting={starting === value}
            aria-busy={starting === value}
            {disabled}
            onclick={() => onplay('genre', value)}
          >
            <Icon name="play" size={12} />
          </button>
        </div>{/each}
      {#if !genres.length}<p class="hint">No genres found.</p>{/if}
      {#if genreOffset > 0}<button class="more" onclick={() => ongenrepage(false, true)}>
          Previous
        </button>{/if}{#if genreMore}<button class="more" onclick={() => ongenrepage(false)}>More</button>{/if}
    {:else}
      {#each items as item (item.key)}<div class="genre-row">
          <button
            class="genre-name two-line"
            data-side={kind}
            data-key={item.key}
            data-id={item.id}
            data-album={item.album}
            data-label={item.label}
            class:selected={selected(item)}
            class:playing={item.id !== undefined && item.id === currentId}
            onclick={() => onpick(kind, item)}
            ondblclick={() => {
              if (kind === 'track') onplay(kind, item);
            }}
          >
            <span class="label">{item.label || 'Untitled'}</span>{#if item.detail}<small>{item.detail}</small>{/if}
          </button><button
            class="genre-play"
            aria-label={`Play ${item.label}`}
            title={`Play ${item.label}`}
            {disabled}
            onclick={() => onplay(kind, item)}
          >
            <Icon name="play" size={12} />
          </button>
        </div>{/each}
      {#if !items.length && !loading}<p class="hint">
          {find ? 'Nothing matches.' : `No ${names[kind][0]} yet.`}
        </p>{/if}
      {#if more}<div class="sentinel" use:visible={items.length}>
          {#if loading}<Busy size="small" label="Loading more" />{/if}
        </div>{/if}
    {/if}
  </nav>
</div>

<style>
  .rail-head {
    gap: 8px;
    margin: 2px 10px 10px;
    min-height: 24px;
  }
  /* Play all sits right after the heading, so it reads as "play genres", not the filter beside it. */
  .rail-head :global(.picker) {
    flex: none;
  }
  /* relative, not static: the starting ring (::after) is sized against this button. */
  .rail-head .head-play {
    position: relative !important;
    top: auto !important;
    right: auto !important;
    transform: none !important;
    flex: none;
  }
  .rail-clear {
    display: inline-flex !important;
    align-items: center;
    gap: 5px;
    min-width: 0;
    margin-left: auto;
    padding: 2px 4px 2px 8px !important;
    border: 0;
    border-radius: 999px;
    font-size: 11px !important;
    color: var(--muted);
    background: color-mix(in srgb, var(--ink) 6%, transparent) !important;
    animation: clear-in 0.14s ease-out;
  }
  .rail-clear span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .rail-clear :global(svg) {
    flex: none;
    opacity: 0.6;
  }
  .rail-clear:hover {
    color: var(--ink);
    background: color-mix(in srgb, var(--ink) 11%, transparent) !important;
  }
  .rail-clear:hover :global(svg) {
    opacity: 1;
  }
  @keyframes clear-in {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .rail-clear {
      animation: none;
    }
  }
  .find {
    width: calc(100% - 4px);
    margin: 0 2px;
    font-size: 12px;
    padding: 7px 10px;
    border-radius: 8px;
    background: transparent;
    border-color: var(--line);
  }
  .scroll {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-height: 0;
    /* Rows ellipsize, so never scroll sideways; the rotating Play ring's corners would otherwise flash a bar. */
    overflow: hidden auto;
    overscroll-behavior: contain;
    flex: 1;
  }
  .scroll:global(.dragging) {
    user-select: none;
    cursor: grabbing;
  }
  .two-line {
    display: grid !important;
    gap: 1px;
    line-height: 1.25;
  }
  .two-line .label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .two-line small {
    font-size: 10px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .two-line.playing .label:before {
    content: '♪ ';
    color: var(--accent);
  }
  .hint {
    margin: 8px 10px;
    font-size: 11px;
    color: var(--muted);
  }
  .more {
    width: 100%;
    font-size: 11px !important;
    color: var(--muted);
  }
  .sentinel {
    min-height: 24px;
    text-align: center;
    font-size: 10px;
    color: var(--muted);
  }
</style>
