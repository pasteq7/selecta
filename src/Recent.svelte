<script lang="ts">
  import Skeleton from './Skeleton.svelte';
  import Busy from './Busy.svelte';
  import { invoke } from '@tauri-apps/api/core';
  import AlbumGrid from './AlbumGrid.svelte';
  import RecentLiked from './RecentLiked.svelte';
  import RecentPlayed from './RecentPlayed.svelte';
  import { dateBucket } from './lib/dateBuckets';
  import { libraryChanged, libraryWindow } from './lib/libraryPages';
  import { lib } from './lib/library/store.svelte';
  import { emptyFilter, message, type Group, type Page, type Request, type Track } from './lib/types';
  import { periodLabel, type RecapPeriod } from './Recap.svelte';
  let {
    size = 150,
    padding = 12,
    artworkMode = 'below',
    revision = null,
    disabled = false,
    currentId = null,
    onplay,
    onlike,
    onrecap,
    onplaylist,
    onplayalbum,
    playingAlbum = null,
    ontheater,
  }: {
    size?: number;
    padding?: number;
    artworkMode?: 'artwork' | 'below' | 'overlay';
    revision?: number | null;
    disabled?: boolean;
    currentId?: number | null;
    onplay: (g: Group, id?: number) => void;
    onlike: (id: number, liked: boolean) => void;
    onrecap?: (period: RecapPeriod) => void;
    /** Plays the Recently played or Recently liked list from the picked track. */
    onplaylist: (list: 'played' | 'liked', id: number) => void;
    onplayalbum: (key: string, label: string) => void;
    playingAlbum?: string | null;
    ontheater?: (from: HTMLElement | null) => void;
  } = $props();
  let playedSummary = $state(''),
    likedSummary = $state('');
  // Recently added albums, recently played tracks or recently liked tracks; the choice is remembered.
  type Mode = 'added' | 'played' | 'liked';
  const modeKey = 'selecta.recentMode';
  let mode = $state<Mode>('added');
  try {
    const saved = localStorage.getItem(modeKey);
    if (saved === 'played' || saved === 'liked') mode = saved;
  } catch {}
  function pickMode(next: Mode) {
    mode = next;
    try {
      localStorage.setItem(modeKey, next);
    } catch {}
  }
  // A ready recap: last year's in December/January, otherwise last month's, until opened or dismissed.
  let recap = $state<RecapPeriod | null>(null);
  const seenKey = 'selecta.recapSeen';
  async function findRecap() {
    try {
      const r = await invoke<{ months: { period: string }[]; years: { period: string }[] }>('collection_action', {
        action: { kind: 'recaps', offset: -new Date().getTimezoneOffset() * 60 },
      });
      const now = new Date(),
        last = new Date(now.getFullYear(), now.getMonth() - 1, 1);
      const year = now.getMonth() === 11 ? now.getFullYear() : now.getMonth() === 0 ? now.getFullYear() - 1 : null;
      const month = `${last.getFullYear()}-${String(last.getMonth() + 1).padStart(2, '0')}`;
      let seen = '';
      try {
        seen = localStorage.getItem(seenKey) ?? '';
      } catch {}
      const candidates: RecapPeriod[] = [];
      if (year !== null && r.years.some((y) => y.period === String(year)))
        candidates.push({ kind: 'year', key: String(year) });
      if (r.months.some((m) => m.period === month)) candidates.push({ kind: 'month', key: month });
      recap = candidates.find((c) => !seen.split(',').includes(c.key)) ?? null;
    } catch {
      recap = null;
    }
  }
  function markSeen(p: RecapPeriod) {
    try {
      const seen = (localStorage.getItem(seenKey) ?? '').split(',').filter(Boolean);
      localStorage.setItem(seenKey, [...seen.slice(-10), p.key].join(','));
    } catch {}
    recap = null;
  }
  $effect(() => {
    if (onrecap) void findRecap();
  });
  let albums = $state<Group[]>([]),
    total = $state(0),
    loading = $state(true),
    error = $state('');
  let seen = -1,
    epoch = 0,
    pageRevision: number | null = null;

  async function fetch(reset: boolean) {
    const id = ++epoch;
    loading = true;
    error = '';
    const req: Request = {
      requestId: id,
      filter: emptyFilter(),
      view: 'albums',
      sort: 'added',
      descending: true,
      offset: reset ? 0 : albums.length,
      limit: 50,
      revision: reset ? null : pageRevision,
    };
    try {
      const page = await invoke<Page>('browse_library', { request: req });
      if (id !== epoch) return;
      pageRevision = page.revision;
      total = page.total;
      albums = reset ? page.groups : [...albums, ...page.groups];
      if (reset) void refreshOpen();
    } catch (e) {
      if (id !== epoch) return;
      if (!reset && libraryChanged(e)) {
        void fetch(true);
        return;
      }
      error = message(e);
    } finally {
      if (id === epoch) loading = false;
    }
  }
  // Reload from the top on open and whenever the library revision moves.
  $effect(() => {
    const next = revision ?? 0;
    if (next !== seen) {
      seen = next;
      void fetch(true);
    }
  });

  const sections = $derived.by(() => {
    const now = new Date(),
      out: { label: string; albums: Group[] }[] = [];
    for (const album of albums) {
      const label = dateBucket(album.addedAt, now);
      if (out.at(-1)?.label === label) out.at(-1)!.albums.push(album);
      else out.push({ label, albums: [album] });
    }
    return out;
  });
  // The album expands in place here, with its own state so the Library's open album is untouched.
  let expanded = $state<string | null>(null),
    inline = $state<Page | null>(null),
    inlineLoading = $state(false),
    inlineError = $state(''),
    inlineOffset = $state(0),
    inlineRequest = 0;
  function collapse() {
    expanded = null;
    inline = null;
    inlineRequest++;
  }
  async function expand(g: Group, at = 0) {
    const id = ++inlineRequest;
    // Switching from another open album: wait briefly for the tracks so the grid changes once, already at its final size.
    const switching = expanded !== null && expanded !== g.key && !!inline;
    const show = () => {
      if (id !== inlineRequest || expanded === g.key) return;
      expanded = g.key;
      inline = null;
      inlineLoading = true;
    };
    const hold = switching ? setTimeout(show, 120) : 0;
    inlineError = '';
    if (!switching) {
      if (expanded !== g.key) inline = null;
      expanded = g.key;
      inlineLoading = true;
    }
    const start = g.count <= 150 ? 0 : Math.max(0, Math.floor((at - 50) / 50) * 50);
    try {
      const result = await libraryWindow(
        {
          requestId: id,
          filter: { ...emptyFilter(), group: { kind: 'album', key: g.key } },
          view: 'tracks',
          sort: 'album',
          descending: false,
          offset: start,
          limit: 50,
          revision: null,
        },
        150,
        () => id !== inlineRequest
      );
      clearTimeout(hold);
      if (id !== inlineRequest) return;
      expanded = g.key;
      inlineOffset = start;
      inline = result;
    } catch (e) {
      clearTimeout(hold);
      show();
      if (id === inlineRequest) inlineError = message(e);
    } finally {
      if (id === inlineRequest) inlineLoading = false;
    }
  }
  // After the album list reloads (an edit, a like, a scan), reload the open album's tracks in place so they are not stale.
  // If the album left the reloaded list (renamed, removed or beyond the first page), close it.
  async function refreshOpen() {
    if (expanded === null || inlineLoading) return;
    const g = albums.find((a) => a.key === expanded);
    if (!g) {
      collapse();
      return;
    }
    const id = ++inlineRequest,
      start = g.count <= 150 ? 0 : Math.min(inlineOffset, Math.floor(Math.max(0, g.count - 1) / 50) * 50);
    try {
      const result = await libraryWindow(
        {
          requestId: id,
          filter: { ...emptyFilter(), group: { kind: 'album', key: g.key } },
          view: 'tracks',
          sort: 'album',
          descending: false,
          offset: start,
          limit: 50,
          revision: null,
        },
        150,
        () => id !== inlineRequest
      );
      if (id !== inlineRequest || expanded !== g.key) return;
      inlineOffset = start;
      inline = result;
      inlineError = '';
    } catch {
      // Keep showing the tracks already loaded; the next change or reopening the album tries again.
    }
  }
  $effect(() => {
    const entry = {
      groups: albums,
      inline,
      expand: (g: Group) => {
        if (expanded !== g.key) void expand(g);
      },
      patch: (track: Track) => {
        if (inline?.tracks.some((t) => t.id === track.id))
          inline = { ...inline, tracks: inline.tracks.map((t) => (t.id === track.id ? track : t)) };
      },
    };
    lib.recent = entry;
    return () => {
      if (lib.recent === entry) lib.recent = null;
    };
  });
  function more(node: HTMLElement) {
    const io = new IntersectionObserver(
      (entries) => {
        if (entries[0]?.isIntersecting && !loading && !error && albums.length < total) void fetch(false);
      },
      { rootMargin: '400px' }
    );
    io.observe(node);
    return {
      destroy() {
        io.disconnect();
      },
    };
  }
</script>

<section class="recent results" aria-busy={loading}>
  <header class="heading">
    <div class="title">
      <h1>{mode === 'added' ? 'Recently added' : mode === 'played' ? 'Recently played' : 'Recently liked'}</h1>
      {#if mode === 'added' ? total : mode === 'played' ? playedSummary : likedSummary}<small>
          {mode === 'added'
            ? `${total.toLocaleString()} ${total === 1 ? 'album' : 'albums'}`
            : mode === 'played'
              ? playedSummary
              : likedSummary}
        </small>{/if}
    </div>
    <div class="modes" role="group" aria-label="Recent view">
      <button class:selected={mode === 'added'} aria-pressed={mode === 'added'} onclick={() => pickMode('added')}>
        Added
      </button><button
        class:selected={mode === 'played'}
        aria-pressed={mode === 'played'}
        onclick={() => pickMode('played')}
      >
        Played
      </button><button
        class:selected={mode === 'liked'}
        aria-pressed={mode === 'liked'}
        onclick={() => pickMode('liked')}
      >
        Liked
      </button>
    </div>
  </header>
  {#if recap && onrecap}{@const r = recap}
    <div class="recap-chip">
      <button
        class="open-recap"
        onclick={() => {
          markSeen(r);
          onrecap(r);
        }}
      >
        ✦ Your {periodLabel(r)} recap is ready
      </button><button class="dismiss" aria-label="Dismiss recap" onclick={() => markSeen(r)}>✕</button>
    </div>{/if}
  {#if mode === 'played'}<RecentPlayed
      {disabled}
      {currentId}
      onplay={(id) => onplaylist('played', id)}
      {onplayalbum}
      bind:summary={playedSummary}
      onadded={() => pickMode('added')}
    />{:else if mode === 'liked'}<RecentLiked
      {disabled}
      {currentId}
      {revision}
      onplay={(id) => onplaylist('liked', id)}
      {onlike}
      bind:summary={likedSummary}
      onadded={() => pickMode('added')}
    />{:else}
    {#if error}<div class="note" role="alert">
        <p>{error}</p>
        <button class="secondary" onclick={() => void fetch(true)}>Retry</button>
      </div>
    {:else if !albums.length && loading}<Skeleton kind="tiles" count={12} {size} label="Loading recently added" />
    {:else if !albums.length && !loading}<div class="empty">
        <strong>Nothing added yet</strong>
        <p>New albums appear here after a scan or an import.</p>
      </div>
    {/if}
    {#each sections as section (section.label)}
      <h2>{section.label}</h2>
      <!-- The collection padding sets the gaps between covers; the grid's outer edge lines up with the page. -->
      <div class="grid" style:margin={`${8 - padding}px -${padding}px -${padding}px`}>
        <AlbumGrid
          {padding}
          {artworkMode}
          {size}
          groups={section.albums}
          expanded={section.albums.some((a) => a.key === expanded) ? expanded : null}
          {inline}
          loading={inlineLoading}
          error={inlineError}
          offset={inlineOffset}
          {currentId}
          {playingAlbum}
          {ontheater}
          {disabled}
          onexpand={(g, at = 0) => {
            if (expanded === g.key && at === 0 && !inlineError) collapse();
            else void expand(g, at);
          }}
          onclose={collapse}
          {onplay}
          {onlike}
          onpage={(g, at) => void expand(g, at)}
        />
      </div>
    {/each}
    {#if albums.length < total}<div class="sentinel" use:more>
        {#if loading}<Busy size="small" label="Loading more albums" />{/if}
      </div>{/if}
  {/if}
</section>

<style>
  .recent {
    flex: 1;
    min-height: 0;
    overflow: auto;
    /* A fixed page margin: independent of the collection padding setting. */
    padding: 0 clamp(16px, 3vw, 32px) 32px;
  }
  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 12px 0 0;
  }
  .title {
    display: flex;
    align-items: baseline;
    gap: 10px;
    min-width: 0;
  }
  h1 {
    margin: 0;
    font-size: 20px;
    font-weight: 600;
    letter-spacing: -0.3px;
    white-space: nowrap;
  }
  .title small {
    overflow: hidden;
    font-size: 12px;
    color: var(--muted);
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .modes {
    display: flex;
    flex: none;
    gap: 2px;
    padding: 2px;
    border-radius: 999px;
    background: var(--field);
  }
  .modes button {
    border: 0;
    background: transparent;
    color: var(--muted);
    padding: 4px 14px;
    border-radius: 999px;
    font-size: 12px;
    transition:
      background 0.15s,
      color 0.15s;
  }
  .modes button:hover:enabled {
    background: transparent;
    color: var(--ink);
  }
  .modes button.selected,
  .modes button.selected:hover:enabled {
    background: var(--panel);
    color: var(--ink);
    box-shadow: 0 1px 2px color-mix(in srgb, var(--ink) 12%, transparent);
  }
  .recap-chip {
    display: inline-flex;
    align-items: center;
    margin: 14px 0 0;
    border-radius: 999px;
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    color: var(--accent);
  }
  .recap-chip button {
    border: 0;
    background: transparent;
    color: inherit;
    font-weight: 600;
    font-size: 12px;
    padding: 5px 12px;
  }
  .recap-chip .dismiss {
    padding: 5px 12px 5px 2px;
    opacity: 0.6;
  }
  .recap-chip .dismiss:hover {
    opacity: 1;
  }
  .empty {
    margin: 64px auto 0;
    max-width: 360px;
    text-align: center;
    color: var(--muted);
    font-size: 13px;
  }
  .empty strong {
    display: block;
    margin-bottom: 4px;
    font-size: 14px;
    font-weight: 600;
    color: var(--ink);
  }
  .empty p {
    margin: 0;
  }
  h2 {
    margin: 28px 0 0;
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.8px;
    color: var(--muted);
  }
  .sentinel {
    min-height: 40px;
    padding: 12px 0;
    font-size: 11px;
    color: var(--muted);
    text-align: center;
  }
  .note {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 20px;
    color: var(--muted);
    font-size: 13px;
  }
</style>
