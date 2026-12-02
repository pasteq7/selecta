<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  import Thumbnail from './Thumbnail.svelte';
  import type { MenuItem } from './lib/library/store.svelte';
  import { longDuration } from './lib/types';
  let {
    name,
    total,
    covers = [],
    seconds,
    empty,
    blocked,
    mix = false,
    smart = false,
    onedit,
    onrefresh,
    onfreeze,
    onplay,
    onshuffle,
    onexport,
    onrename,
    ondelete,
    onmenu,
    onback,
    tools,
  }: {
    name: string;
    total: number;
    covers?: string[];
    seconds?: number;
    empty: boolean;
    blocked: boolean;
    mix?: boolean;
    smart?: boolean;
    onedit?: () => void;
    onrefresh?: () => void;
    onfreeze?: () => void;
    onplay: () => void;
    onshuffle: () => void;
    onexport: () => void;
    onrename: () => void;
    ondelete: () => void;
    onmenu: (actions: MenuItem[], origin: HTMLElement) => void;
    onback: () => void;
    tools?: Snippet;
  } = $props();

  function more(origin: HTMLElement) {
    const actions: MenuItem[] = [];
    const living = mix || smart;
    if (smart && onedit) actions.push({ label: 'Edit rules…', run: onedit });
    if (living) {
      if (!blocked && onrefresh) actions.push({ label: 'Refresh tracks now', run: onrefresh });
      if (onfreeze) actions.push({ label: 'Keep these tracks', run: onfreeze });
    }
    if (!empty) actions.push({ label: 'Export…', run: onexport, separated: living });
    actions.push({ label: 'Rename…', run: onrename, separated: living && empty });
    actions.push({ label: 'Delete…', run: ondelete, danger: true, separated: true });
    onmenu(actions, origin);
  }
  const kind = $derived(mix ? 'Mood mix' : smart ? 'Smart playlist' : 'Playlist');
  const kindTitle = $derived(
    mix
      ? 'A mood mix: it picks fresh tracks every day'
      : smart
        ? 'A smart playlist: it fills itself from its rules and stays up to date'
        : undefined
  );
</script>

<header class="playlist-head">
  <button class="back" onclick={onback}>‹ All playlists</button>
  <div class="hero">
    <div class="cover" class:mosaic={covers.length >= 4} aria-hidden="true">
      {#if covers.length >= 4}{#each covers.slice(0, 4) as key (key)}<Thumbnail
            artKey={key}
            label={name}
          />{/each}{:else}<Thumbnail artKey={covers[0] ?? null} label={name} />{/if}
    </div>
    <div class="name">
      <span class="kind" class:living={mix || smart} title={kindTitle}>{kind}</span>
      <h2 title={name}>{name}</h2>
      <small>
        {total.toLocaleString()}
        {total === 1 ? 'track' : 'tracks'}{#if seconds}&nbsp;· {longDuration(seconds)}{/if}
      </small>
    </div>
    <div class="actions">
      <button class="play" aria-label={`Play ${name}`} title="Play" disabled={blocked || empty} onclick={onplay}>
        <Icon name="play" size={18} />
      </button><button
        class="icon"
        aria-label={`Shuffle ${name}`}
        title="Shuffle"
        disabled={blocked || empty}
        onclick={onshuffle}
      >
        <Icon name="shuffle" size={17} />
      </button>{@render tools?.()}<button
        class="icon"
        aria-label={`More actions for ${name}`}
        title="More"
        aria-haspopup="menu"
        onclick={(e) => more(e.currentTarget)}
      >
        <Icon name="more" size={18} />
      </button>
    </div>
  </div>
</header>

<style>
  .playlist-head {
    /* The header keeps the Playlists grid's page margin; the track list below runs full width. */
    padding: 18px clamp(16px, 3vw, 32px) 16px;
    min-width: 0;
  }
  .hero {
    display: flex;
    align-items: flex-end;
    gap: 18px;
    margin-top: 8px;
    min-width: 0;
  }
  .cover {
    display: grid;
    flex: none;
    width: 132px;
    aspect-ratio: 1;
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: var(--artwork-radius, 8px);
    background: var(--panel);
    box-shadow: 0 8px 24px #0004;
  }
  .cover.mosaic {
    grid-template-columns: 1fr 1fr;
    grid-template-rows: 1fr 1fr;
  }
  .cover :global(.cover) {
    width: 100%;
    height: 100%;
    border: 0;
    border-radius: 0;
  }
  .name {
    flex: 1;
    min-width: 0;
    padding-bottom: 2px;
  }
  .back {
    padding: 0;
    border: 0;
    background: transparent;
    font-size: 11px;
    color: var(--muted);
  }
  .back:hover,
  .back:focus-visible {
    color: var(--accent);
    background: transparent;
  }
  .kind {
    display: inline-block;
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.8px;
    text-transform: uppercase;
    color: var(--muted);
  }
  .kind.living {
    padding: 1px 8px;
    border-radius: 999px;
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 15%, transparent);
  }
  h2 {
    margin: 4px 0 0;
    font-size: 30px;
    font-weight: 650;
    letter-spacing: -0.6px;
    line-height: 1.15;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  small {
    display: block;
    margin-top: 4px;
    font-size: 12px;
    color: var(--muted);
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 4px;
    flex: none;
  }
  .actions button {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
  }
  .actions button:hover:not(:disabled),
  .actions button:focus-visible {
    color: var(--ink);
    background: var(--panel);
  }
  .actions .play {
    width: 46px;
    height: 46px;
    margin-right: 4px;
    background: var(--accent);
    color: var(--on-accent);
  }
  .actions .play:hover:not(:disabled) {
    background: var(--accent);
    color: var(--on-accent);
    filter: brightness(1.08);
  }
  .actions button:disabled {
    opacity: 0.4;
  }
  /* Narrow windows: a smaller cover, and the buttons drop below the title. */
  @media (max-width: 720px) {
    .hero {
      flex-wrap: wrap;
      align-items: center;
    }
    .cover {
      width: 88px;
    }
    h2 {
      font-size: 22px;
    }
    .actions {
      width: 100%;
    }
  }
</style>
