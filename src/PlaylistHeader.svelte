<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  import PlaylistCover from './PlaylistCover.svelte';
  import type { MenuItem } from './lib/library/store.svelte';
  import { longDuration } from './lib/types';
  import type { Look } from './lib/playlistCover.svelte';
  import type { Motif } from './lib/sleeve';
  let {
    name,
    total,
    covers = [],
    look = null,
    motif,
    seconds,
    empty,
    blocked,
    mix = false,
    smart = false,
    onedit,
    onrefresh,
    onplain,
    onplay,
    onshuffle,
    onexport,
    onrename,
    oncover,
    ondelete,
    onmenu,
    onback,
    tools,
  }: {
    name: string;
    total: number;
    covers?: string[];
    look?: Look | null;
    motif: Motif;
    seconds?: number;
    empty: boolean;
    blocked: boolean;
    mix?: boolean;
    smart?: boolean;
    onedit?: () => void;
    onrefresh?: () => void;
    /** Turns a smart playlist into an ordinary one. */
    onplain?: () => void;
    onplay: () => void;
    onshuffle: () => void;
    onexport: () => void;
    onrename: () => void;
    oncover: () => void;
    ondelete: () => void;
    onmenu: (actions: MenuItem[], origin: HTMLElement, edge: 'left' | 'right') => void;
    onback: () => void;
    tools?: Snippet;
  } = $props();

  function more(origin: HTMLElement) {
    const actions: MenuItem[] = [];
    if (!empty) actions.push({ label: 'Export…', run: onexport });
    actions.push({ label: 'Rename…', run: onrename });
    actions.push({ label: 'Change cover…', run: oncover });
    actions.push({ label: 'Delete…', run: ondelete, danger: true, separated: true });
    onmenu(actions, origin, 'right');
  }
  /** What only a smart playlist can do. */
  function smartMenu(origin: HTMLElement) {
    const actions: MenuItem[] = [];
    if (onedit) actions.push({ label: 'Edit filters…', run: onedit });
    if (!blocked && onrefresh) actions.push({ label: 'Refresh tracks now', run: onrefresh });
    if (onplain) actions.push({ label: 'Turn into a playlist', run: onplain, separated: true });
    onmenu(actions, origin, 'left');
  }
  const kindTitle = $derived(
    mix
      ? 'It picks fresh tracks for its mood every day'
      : smart
        ? 'It fills itself from its filters and stays up to date'
        : undefined
  );
</script>

<header class="playlist-head">
  <button class="back" onclick={onback}>‹ All playlists</button>
  <div class="hero">
    <button class="sleeve" aria-label={`Change the cover of ${name}`} title="Change cover" onclick={oncover}>
      <PlaylistCover {name} {covers} {motif} {look} smart={mix || smart} />
    </button>
    <div class="name">
      {#if mix || smart}<button
          class="kind living"
          title={kindTitle}
          aria-haspopup="menu"
          onclick={(e) => smartMenu(e.currentTarget)}
        >
          Smart playlist
          <svg width="10" height="10" viewBox="0 0 24 24" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg>
        </button>{:else}<span class="kind">Playlist</span>{/if}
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
  .sleeve {
    flex: none;
    width: 132px;
    padding: 0;
    background: transparent;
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
    font-size: 12px;
    color: var(--muted);
  }
  .kind.living {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    /* The words line up with the title; the pill shows on hover. */
    margin-left: -10px;
    padding: 4px 9px 4px 10px;
    border-radius: 999px;
    color: var(--accent);
    background: transparent;
  }
  .kind.living:hover,
  .kind.living:focus-visible {
    background: var(--panel);
  }
  .kind svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 2.4;
    stroke-linecap: round;
    stroke-linejoin: round;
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
    .sleeve {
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
