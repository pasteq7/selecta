<script lang="ts">
  import Skeleton from './Skeleton.svelte';
  import Busy from './Busy.svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Icon from './Icon.svelte';
  import Thumbnail from './Thumbnail.svelte';
  import { creditLine } from './lib/credits';
  import { dateBucket } from './lib/dateBuckets';
  import { lib } from './lib/library/store.svelte';
  import { message } from './lib/types';

  // `at` is 0 for tracks liked before like times were kept; they come last, under Earlier.
  type Like = {
    id: number;
    at: number;
    title: string;
    artist: string;
    albumArtist: string;
    album: string;
    artKey: string | null;
    albumKey: string;
  };
  let {
    disabled = false,
    currentId = null,
    revision = null,
    onplaytrack,
    onlike,
    onadded,
    summary = $bindable(''),
  }: {
    disabled?: boolean;
    currentId?: number | null;
    revision?: number | null;
    onplaytrack: (t: { id: number; title: string; albumKey: string | null }) => void;
    onlike: (id: number, liked: boolean) => void;
    onadded: () => void;
    summary?: string;
  } = $props();

  let likes = $state<Like[]>([]),
    total = $state(0),
    more = $state(false),
    loading = $state(true),
    error = $state('');
  let epoch = 0;

  async function fetch(reset: boolean) {
    const id = ++epoch;
    const last = reset ? null : likes.at(-1);
    loading = true;
    error = '';
    try {
      const page = await invoke<{ tracks: Like[]; more: boolean; total: number }>('collection_action', {
        action: { kind: 'recentLikes', beforeAt: last?.at ?? null, beforeId: last?.id ?? null },
      });
      if (id !== epoch) return;
      likes = reset ? page.tracks : [...likes, ...page.tracks];
      more = page.more;
      total = page.total;
    } catch (e) {
      if (id === epoch) error = message(e);
    } finally {
      if (id === epoch) loading = false;
    }
  }
  // Reload when the library changes or a like lands anywhere (the player bar, a hotkey, the Library).
  $effect(() => {
    void revision;
    void lib.playerToken;
    void fetch(true);
  });

  let now = $state(Date.now());
  $effect(() => {
    const tick = setInterval(() => (now = Date.now()), 60_000);
    return () => clearInterval(tick);
  });

  const sections = $derived.by(() => {
    const today = new Date(now),
      out: { label: string; likes: Like[] }[] = [];
    for (const like of likes) {
      const label = dateBucket(like.at, today);
      if (out.at(-1)?.label === label) out.at(-1)!.likes.push(like);
      else out.push({ label, likes: [like] });
    }
    return out;
  });
  $effect(() => {
    summary = total ? `${total.toLocaleString()} liked ${total === 1 ? 'track' : 'tracks'}` : '';
  });

  function when(at: number, label: string): string {
    if (!at) return '';
    const d = new Date(at * 1000),
      minutes = Math.floor((now - d.getTime()) / 60_000);
    if (minutes < 1) return 'Just now';
    if (minutes < 60) return `${minutes} min ago`;
    const clock = d.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' });
    if (label === 'Today' || label === 'Yesterday') return clock;
    if (label === 'This week') return `${d.toLocaleDateString(undefined, { weekday: 'short' })} ${clock}`;
    return d.toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
  }

  function unlike(like: Like) {
    likes = likes.filter((l) => l.id !== like.id);
    total = Math.max(0, total - 1);
    onlike(like.id, false);
  }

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

<div class="liked">
  {#if error}<div class="empty" role="alert">
      <strong>Likes could not load</strong>
      <p>{error}</p>
      <button class="link" onclick={() => void fetch(true)}>Try again</button>
    </div>
  {:else if !likes.length && loading}<Skeleton count={8} label="Loading liked tracks" />
  {:else if !likes.length && !loading}<div class="empty">
      <strong>No liked tracks yet</strong>
      <p>Tracks you like with the ♥ appear here, newest first.</p>
      <button class="link" onclick={onadded}>Browse recently added</button>
    </div>
  {/if}
  {#each sections as section (section.label)}
    <h2>{section.label}</h2>
    <ol>
      {#each section.likes as like (like.id)}
        <li class="item">
          <button
            class="row"
            class:playing={like.id === currentId}
            {disabled}
            title={`Play ${like.title}`}
            data-track-id={like.id}
            data-title={like.title}
            data-liked="true"
            data-artist={like.artist}
            data-album={like.album}
            data-album-key={like.albumKey ?? undefined}
            onclick={() => onplaytrack({ id: like.id, title: like.title, albumKey: like.albumKey })}
          >
            <span class="thumb">
              <Thumbnail artKey={like.artKey} label={like.album} small /><span class="glyph" aria-hidden="true">▶</span>
            </span>
            <span class="text">
              <strong>{like.title}</strong>
              <small>{[creditLine(like.artist, like.albumArtist), like.album].filter(Boolean).join(' · ')}</small>
            </span>
            <span class="meta">
              {#if like.at}<time datetime={new Date(like.at * 1000).toISOString()}>
                  {when(like.at, section.label)}
                </time>{/if}
            </span>
          </button>
          <button
            class="heart"
            {disabled}
            aria-label={`Unlike ${like.title}`}
            title="Unlike"
            onclick={() => unlike(like)}
          >
            <Icon name="heart" size={15} filled />
          </button>
        </li>
      {/each}
    </ol>
  {/each}
  {#if more}<div class="sentinel" use:moreOnScroll>
      {#if loading}<Busy size="small" label="Loading more liked tracks" />{/if}
    </div>{/if}
</div>

<style>
  .liked {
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
  .item {
    display: flex;
    align-items: center;
    border-radius: 8px;
    transition: background 0.12s;
  }
  .item:hover {
    background: color-mix(in srgb, var(--ink) 5%, transparent);
  }
  .row {
    display: grid;
    flex: 1;
    min-width: 0;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center;
    gap: 12px;
    padding: 6px 4px 6px 8px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: inherit;
    text-align: left;
  }
  .row:hover:enabled {
    background: transparent;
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
  .meta {
    font-size: 11px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .heart {
    display: grid;
    flex: none;
    place-items: center;
    width: 32px;
    height: 32px;
    margin-right: 4px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--accent);
    opacity: 0.75;
    transition: opacity 0.12s;
  }
  .heart:hover:enabled,
  .heart:focus-visible {
    background: transparent;
    opacity: 1;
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
    .item,
    .glyph,
    .heart {
      transition: none;
    }
  }
</style>
