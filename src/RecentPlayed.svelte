<script lang="ts">
  import Skeleton from './Skeleton.svelte';
  import Busy from './Busy.svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Thumbnail from './Thumbnail.svelte';
  import { artistLine, artistNames, creditLine, isCompilation } from './lib/credits';
  import { dateBucket } from './lib/dateBuckets';
  import { lib } from './lib/library/store.svelte';
  import { message } from './lib/types';

  type Listen = {
    id: number;
    trackId: number;
    at: number;
    title: string;
    artist: string;
    albumArtist: string;
    album: string;
    artKey: string | null;
    albumKey: string | null;
  };
  type Row = Listen & { times: number };
  type Entry =
    | { kind: 'track'; id: number; row: Row }
    | { kind: 'album'; id: number; key: string; album: string; artist: string; artKey: string | null; rows: Row[] };
  let {
    disabled = false,
    currentId = null,
    onplaytrack,
    onplayalbum,
    onadded,
    summary = $bindable(''),
  }: {
    disabled?: boolean;
    currentId?: number | null;
    onplaytrack: (t: { id: number; title: string; albumKey: string | null }) => void;
    onplayalbum: (key: string, label: string) => void;
    onadded: () => void;
    summary?: string;
  } = $props();

  let listens = $state<Listen[]>([]),
    more = $state(false),
    paused = $state(false),
    loading = $state(true),
    error = $state('');
  let epoch = 0;

  async function fetch(reset: boolean) {
    const id = ++epoch;
    const last = reset ? null : listens.at(-1);
    loading = true;
    error = '';
    try {
      const page = await invoke<{ listens: Listen[]; more: boolean; paused: boolean }>('collection_action', {
        action: { kind: 'recentListens', beforeAt: last?.at ?? null, beforeId: last?.id ?? null },
      });
      if (id !== epoch) return;
      listens = reset ? page.listens : [...listens, ...page.listens];
      more = page.more;
      paused = page.paused;
    } catch (e) {
      if (id === epoch) error = message(e);
    } finally {
      if (id === epoch) loading = false;
    }
  }
  // A play is saved when the track ends and the session checkpoints (every few seconds), so reload shortly after a change.
  let timer: ReturnType<typeof setTimeout> | undefined;
  let first = true;
  $effect(() => {
    void currentId;
    if (first) {
      first = false;
      void fetch(true);
      return;
    }
    clearTimeout(timer);
    timer = setTimeout(() => void fetch(true), 4000);
  });
  // Relative times ("12 min ago") stay current without refetching.
  let now = $state(Date.now());
  $effect(() => {
    const tick = setInterval(() => (now = Date.now()), 60_000);
    return () => {
      clearInterval(tick);
      clearTimeout(timer);
    };
  });

  // Back-to-back plays of one track show once with a count; three or more tracks of one album in a row read as
  // an album session. Date headings follow the newest play.
  const sections = $derived.by(() => {
    const today = new Date(now),
      grouped: { label: string; rows: Row[] }[] = [];
    for (const l of listens) {
      const label = dateBucket(l.at, today),
        section = grouped.at(-1),
        previous = section?.rows.at(-1);
      if (section?.label === label && previous?.trackId === l.trackId) previous.times++;
      else if (section?.label === label) section.rows.push({ ...l, times: 1 });
      else grouped.push({ label, rows: [{ ...l, times: 1 }] });
    }
    return grouped.map(({ label, rows }) => {
      const entries: Entry[] = [];
      for (let i = 0; i < rows.length;) {
        const key = rows[i].albumKey;
        let j = i + 1;
        while (key && j < rows.length && rows[j].albumKey === key) j++;
        if (key && j - i >= 3) {
          const run = rows.slice(i, j),
            lead = run.find((r) => artistNames(r.albumArtist).length)?.albumArtist;
          entries.push({
            kind: 'album',
            id: run[0].id,
            key,
            album: run[0].album || 'Unknown album',
            artist: isCompilation(key) ? 'Various artists' : (lead ?? run[0].artist),
            artKey: run.find((r) => r.artKey)?.artKey ?? null,
            rows: run,
          });
        } else for (const row of rows.slice(i, j)) entries.push({ kind: 'track', id: row.id, row });
        i = j;
      }
      return { label, entries };
    });
  });
  $effect(() => {
    const date = new Date(now),
      today = listens.filter((l) => dateBucket(l.at, date) === 'Today').length,
      latest = listens[0];
    if (today)
      summary = `${today}${more && today === listens.length ? '+' : ''} ${today === 1 ? 'play' : 'plays'} today`;
    else if (!latest) summary = '';
    else {
      const label = dateBucket(latest.at, date);
      summary = `Last play ${label === 'Yesterday' ? 'yesterday' : when(latest.at, label)}`;
    }
  });

  function when(at: number, label: string): string {
    const d = new Date(at * 1000),
      minutes = Math.floor((now - d.getTime()) / 60_000);
    if (minutes < 1) return 'Just now';
    if (minutes < 60) return `${minutes} min ago`;
    const clock = d.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' });
    if (label === 'Today' || label === 'Yesterday') return clock;
    if (label === 'This week') return `${d.toLocaleDateString(undefined, { weekday: 'short' })} ${clock}`;
    return d.toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
  }

  let open = $state<number[]>([]);
  const toggle = (id: number) => (open = open.includes(id) ? open.filter((o) => o !== id) : [...open, id]);

  function moreOnScroll(node: HTMLElement) {
    const io = new IntersectionObserver(
      (entries) => {
        if (entries[0]?.isIntersecting && !loading && !error && more) void fetch(false);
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

{#snippet track(row: Row, label: string, thumb: boolean)}
  <button
    class="row"
    class:playing={row.trackId === currentId}
    class:gone={!row.albumKey}
    disabled={disabled || !row.albumKey}
    title={row.albumKey ? `Play ${row.title}` : 'No longer in your library'}
    data-track-id={row.albumKey ? row.trackId : undefined}
    data-title={row.title}
    data-artist={row.artist}
    data-album={row.album}
    data-album-key={row.albumKey ?? undefined}
    onclick={() => onplaytrack({ id: row.trackId, title: row.title, albumKey: row.albumKey })}
  >
    {#if thumb}<span class="thumb">
        <Thumbnail artKey={row.artKey} label={row.album} small /><span class="glyph" aria-hidden="true">▶</span>
      </span>{/if}
    <span class="text">
      <strong>{row.title}</strong>
      {#if thumb}<small>{[creditLine(row.artist, row.albumArtist), row.album].filter(Boolean).join(' · ')}</small>{/if}
    </span>
    <span class="meta">
      {#if row.times > 1}<span class="times" title={`Played ${row.times} times in a row`}>×{row.times}</span>{/if}
      <time datetime={new Date(row.at * 1000).toISOString()}>{when(row.at, label)}</time>
    </span>
  </button>
{/snippet}

<div class="played">
  {#if paused && listens.length}<p class="paused">
      History is paused<button class="link" onclick={() => (lib.screen = 'stats')}>Resume in Stats</button>
    </p>{/if}
  {#if error}<div class="empty" role="alert">
      <strong>History could not load</strong>
      <p>{error}</p>
      <button class="link" onclick={() => void fetch(true)}>Try again</button>
    </div>
  {:else if !listens.length && loading}<Skeleton count={8} label="Loading play history" />
  {:else if !listens.length && !loading}<div class="empty">
      {#if paused}<strong>History is paused</strong>
        <p>Plays are not being recorded.</p>
        <button class="link" onclick={() => (lib.screen = 'stats')}>Resume in Stats</button>
      {:else}<strong>No plays yet</strong>
        <p>A track appears here once you have heard 30 seconds of it, or half if it is short.</p>
        <button class="link" onclick={onadded}>Browse recently added</button>{/if}
    </div>
  {/if}
  {#each sections as section (section.label)}
    <h2>{section.label}</h2>
    <ol>
      {#each section.entries as entry (entry.id)}
        {#if entry.kind === 'track'}<li>{@render track(entry.row, section.label, true)}</li>
        {:else}{@const expanded = open.includes(entry.id)}
          <li class="album" class:expanded>
            <div class="album-head">
              <button
                class="row"
                class:playing={entry.rows.some((r) => r.trackId === currentId)}
                aria-expanded={expanded}
                title={expanded ? 'Hide tracks' : 'Show tracks'}
                data-side="album"
                data-key={entry.key}
                data-label={entry.album}
                data-artist={entry.artist}
                onclick={() => toggle(entry.id)}
              >
                <span class="thumb stack"><Thumbnail artKey={entry.artKey} label={entry.album} small /></span>
                <span class="text">
                  <strong>{entry.album}</strong>
                  <small>
                    {[artistLine(entry.artist), `${entry.rows.length} tracks`].filter(Boolean).join(' · ')}<svg
                      class="chevron"
                      viewBox="0 0 16 16"
                      aria-hidden="true"
                    >
                      <path d="M4 6l4 4 4-4" />
                    </svg>
                  </small>
                </span>
                <span class="meta">
                  <time datetime={new Date(entry.rows[0].at * 1000).toISOString()}>
                    {when(entry.rows[0].at, section.label)}
                  </time>
                </span>
              </button>
              <button
                class="cover-play"
                {disabled}
                aria-label={`Play ${entry.album}`}
                title={`Play ${entry.album}`}
                onclick={() => onplayalbum(entry.key, entry.album)}
              >
                ▶
              </button>
            </div>
            {#if expanded}<ol class="tracks">
                {#each entry.rows as row (row.id)}<li>{@render track(row, section.label, false)}</li>{/each}
              </ol>{/if}
          </li>
        {/if}
      {/each}
    </ol>
  {/each}
  {#if more}<div class="sentinel" use:moreOnScroll>
      {#if loading}<Busy size="small" label="Loading more plays" />{/if}
    </div>{/if}
</div>

<style>
  .played {
    max-width: 760px;
  }
  h2 {
    margin: 28px 0 6px;
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.8px;
    color: var(--muted);
  }
  ol {
    margin: 0 -8px;
    padding: 0;
    list-style: none;
  }
  .row {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 6px 8px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: inherit;
    text-align: left;
    transition: background 0.12s;
  }
  .row:hover:enabled {
    background: color-mix(in srgb, var(--ink) 5%, transparent);
  }
  .row:disabled {
    cursor: default;
  }
  .thumb {
    position: relative;
    display: block;
    width: 40px;
    height: 40px;
    border-radius: 5px;
    overflow: hidden;
  }
  /* An album session: a second card peeks behind the cover. */
  .stack {
    overflow: visible;
  }
  .stack::before {
    content: '';
    position: absolute;
    inset: -3px 3px 3px -3px;
    border-radius: inherit;
    background: color-mix(in srgb, var(--ink) 14%, transparent);
  }
  .stack :global(.cover) {
    position: relative;
  }
  .thumb :global(.cover) {
    width: 100%;
    height: 100%;
    border-radius: inherit;
  }
  .glyph {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    font-size: 11px;
    color: #fff;
    background: rgb(0 0 0 / 0.4);
    opacity: 0;
    transition: opacity 0.12s;
  }
  .row:hover:enabled .glyph,
  .row:focus-visible .glyph {
    opacity: 1;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .text strong,
  .text small {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .text strong {
    font-size: 13px;
    font-weight: 500;
  }
  .text small {
    font-size: 11px;
    color: var(--muted);
  }
  .playing .text strong {
    color: var(--accent);
  }
  .gone {
    opacity: 0.5;
  }
  .meta {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 11px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .times {
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--field);
  }
  .album-head {
    position: relative;
  }
  .chevron {
    width: 11px;
    height: 11px;
    margin-left: 4px;
    vertical-align: -1px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: transform 0.15s;
  }
  .expanded .chevron {
    transform: rotate(180deg);
  }
  .cover-play {
    position: absolute;
    top: 50%;
    left: 8px;
    width: 40px;
    height: 40px;
    margin-top: -20px;
    padding: 0;
    border: 0;
    border-radius: 5px;
    font-size: 11px;
    color: #fff;
    background: rgb(0 0 0 / 0.4);
    opacity: 0;
    transition: opacity 0.12s;
  }
  .album-head:hover .cover-play,
  .cover-play:focus-visible {
    opacity: 1;
  }
  .cover-play:hover:enabled {
    background: rgb(0 0 0 / 0.55);
  }
  /* Album session tracks line up under the album title. */
  .tracks {
    margin: 0 0 4px 52px;
  }
  .tracks .row {
    grid-template-columns: minmax(0, 1fr) auto;
    padding-block: 4px;
  }
  .tracks .text strong {
    font-size: 12px;
    font-weight: 400;
  }
  .paused {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 16px 0 0;
    font-size: 12px;
    color: var(--muted);
  }
  .paused::before {
    content: '';
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--muted);
  }
  .link {
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--accent);
    font-size: inherit;
  }
  .link:hover:enabled {
    background: transparent;
    text-decoration: underline;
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
    margin: 0 0 10px;
  }
  .sentinel {
    min-height: 40px;
    padding: 12px 0;
    font-size: 11px;
    color: var(--muted);
    text-align: center;
  }
  @media (prefers-reduced-motion: reduce) {
    .row,
    .glyph,
    .chevron,
    .cover-play {
      transition: none;
    }
  }
</style>
