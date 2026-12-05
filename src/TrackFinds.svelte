<script lang="ts">
  import { fly } from 'svelte/transition';
  import Icon from './Icon.svelte';
  import type { DiscoveryRecord } from './lib/discovery';
  import type { LookupState } from './lib/discoveryView';

  // Tracks-only finds as a quiet list: number (play on hover), cover, title and artist, the album, and
  // save / less-like-this on hover. Discovery owns the state and the native calls.
  let {
    records,
    loading = 0,
    previewId,
    pendingId,
    inspectId,
    previewBusy,
    motion = 1,
    playable,
    checking,
    lookup,
    retrying,
    owned,
    album,
    onpreview,
    oninspect,
    onretry,
    onshelve,
  }: {
    records: DiscoveryRecord[];
    /** Placeholder rows while the first results are on their way. */
    loading?: number;
    previewId: string | null;
    pendingId: string | null;
    inspectId: string | null;
    previewBusy: boolean;
    motion?: number;
    playable: (r: DiscoveryRecord) => boolean;
    checking: (r: DiscoveryRecord) => boolean;
    /** While checking: looked up now (spins), or waiting its turn (quiet). */
    lookup: (r: DiscoveryRecord) => LookupState | null;
    retrying: (r: DiscoveryRecord) => boolean;
    owned: (r: DiscoveryRecord) => boolean;
    album: (r: DiscoveryRecord) => string;
    onpreview: (r: DiscoveryRecord) => void;
    oninspect: (r: DiscoveryRecord, event: MouseEvent) => void;
    onretry: (r: DiscoveryRecord) => void;
    onshelve: (r: DiscoveryRecord, state: string) => void;
  } = $props();
  const why = (r: DiscoveryRecord) => r.candidate.connections[0]?.reason ?? r.candidate.reason ?? '';
</script>

<ol class="track-finds" aria-label="Suggested tracks">
  {#each Array.from({ length: records.length ? 0 : loading }, (_, i) => i) as i (i)}<li
      class="ghost"
      style={`animation-delay:${i * 60}ms`}
      aria-hidden="true"
    >
      <span></span><span class="art"></span><span class="lines"><i></i><i></i></span>
    </li>{/each}
  {#each records as r, i (r.id)}
    {@const playing = previewId === r.id}
    {@const canPlay = playable(r)}
    {@const looking = !canPlay && checking(r)}
    {@const state = looking ? lookup(r) : null}
    {@const waiting = !!state && state !== 'now'}
    {@const retry = retrying(r)}
    {@const mine = owned(r)}
    <li
      class="track-find"
      class:playing
      class:inspected={inspectId === r.id}
      class:mute={!canPlay && !looking}
      data-track-find={r.id}
      in:fly={{ y: 8, duration: 260 * motion, delay: Math.min(i, 12) * 35 * motion }}
    >
      <button
        class="play"
        disabled={retry ? false : !canPlay || previewBusy}
        title={retry
          ? 'Lookup failed — click to retry'
          : waiting
            ? state === 'deeper'
              ? 'Not on Deezer or Apple Music — other stores are searched next'
              : 'Waiting — previews are looked up one at a time'
            : looking
              ? 'Looking up preview…'
              : !canPlay
                ? 'No preview'
                : ''}
        onclick={() => (retry ? onretry(r) : onpreview(r))}
      >
        {#if waiting && pendingId !== r.id}<span class="wait-ring" class:deeper={state === 'deeper'} aria-hidden="true"
          ></span>{:else if pendingId === r.id || looking}<span class="spinner" aria-hidden="true"
          ></span>{:else if playing}<span class="eq" aria-hidden="true">
            <i></i><i></i><i></i>
          </span>{:else}<span class="index" aria-hidden="true">{i + 1}</span><span class="glyph" aria-hidden="true">
            <Icon name={retry ? 'refresh' : 'play'} size={14} />
          </span>{/if}<span class="sr-only">
          {playing ? 'Stop' : canPlay ? `Preview ${r.candidate.title}` : retry ? 'Retry lookup' : 'No clip'}
        </span>
      </button>
      <span class="art">
        {#if r.catalog.artwork}<img src={r.catalog.artwork} alt="" loading="lazy" />{/if}
      </span>
      <button class="titles" onclick={(e) => oninspect(r, e)}>
        <strong>{r.candidate.title}</strong>
        <span>{r.candidate.artist}</span>
        {#if why(r)}<em>{why(r)}</em>{/if}
      </button>
      <span class="album" title={album(r)}>
        {album(r)}{#if r.candidate.year}<small>{r.candidate.year}</small>{/if}
      </span>
      <span class="actions">
        {#if mine}<span class="owned">In library</span>{:else}<button
            class="icon-button heart"
            aria-pressed={r.state === 'wish'}
            title={r.state === 'wish' ? 'Saved' : 'Save to Wishlist'}
            onclick={() => onshelve(r, r.state === 'wish' ? 'available' : 'wish')}
          >
            <Icon name="heart" size={15} filled={r.state === 'wish'} /><span class="sr-only">
              {r.state === 'wish' ? 'Saved' : 'Save to Wishlist'}
            </span>
          </button>{/if}<button class="icon-button less" title="Less like this" onclick={() => onshelve(r, 'rejected')}>
          <Icon name="close" size={13} /><span class="sr-only">Less like this</span>
        </button>
      </span>
    </li>
  {/each}
</ol>

<style>
  .track-finds {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 2px;
  }
  li {
    display: grid;
    grid-template-columns: 32px 40px minmax(0, 1fr) minmax(0, 0.7fr) 64px;
    align-items: center;
    gap: 14px;
    padding: 8px 10px;
    border-radius: 10px;
    transition: background 0.15s;
  }
  .track-find:hover,
  .track-find:focus-within,
  .track-find.inspected {
    background: var(--panel);
  }
  button {
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    padding: 0;
    cursor: pointer;
  }
  button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
    border-radius: 6px;
  }
  .play {
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    border-radius: 999px;
    color: var(--muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  .play:disabled {
    cursor: default;
  }
  .glyph {
    display: none;
    color: var(--ink);
  }
  .track-find:hover .play:not(:disabled) .index,
  .play:not(:disabled):focus-visible .index {
    display: none;
  }
  .track-find:hover .play:not(:disabled) .glyph,
  .play:not(:disabled):focus-visible .glyph {
    display: grid;
  }
  .art {
    width: 40px;
    height: 40px;
    border-radius: 6px;
    background: var(--field);
    overflow: hidden;
  }
  .art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .titles {
    display: grid;
    gap: 2px;
    text-align: left;
    min-width: 0;
  }
  .titles > * {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .titles strong {
    font-weight: 500;
    font-size: 13px;
  }
  .titles span,
  .album {
    color: var(--muted);
    font-size: 12px;
  }
  .titles em {
    font-style: normal;
    font-size: 11px;
    color: var(--muted);
    opacity: 0.7;
  }
  .playing .titles strong {
    color: var(--accent);
  }
  .mute .titles strong {
    color: var(--muted);
  }
  .album {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .album small {
    margin-left: 8px;
    font-size: 11px;
    opacity: 0.7;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 2px;
  }
  .actions button {
    width: 28px;
    height: 28px;
    display: grid;
    place-items: center;
    border-radius: 999px;
    color: var(--muted);
  }
  .actions button:hover {
    color: var(--ink);
    background: var(--field);
  }
  .heart[aria-pressed='true'] {
    color: var(--accent);
  }
  .less,
  .heart[aria-pressed='false'] {
    opacity: 0;
    transition: opacity 0.15s;
  }
  .track-find:hover :is(.less, .heart),
  .track-find:focus-within :is(.less, .heart) {
    opacity: 1;
  }
  .owned {
    font-size: 11px;
    color: var(--muted);
    white-space: nowrap;
  }
  .eq {
    display: flex;
    gap: 2px;
    align-items: flex-end;
    height: 12px;
  }
  .eq i {
    width: 2px;
    background: var(--accent);
    border-radius: 1px;
    animation: eq 0.9s ease-in-out infinite;
  }
  .eq i:nth-child(2) {
    animation-delay: 0.2s;
  }
  .eq i:nth-child(3) {
    animation-delay: 0.4s;
  }
  @keyframes eq {
    0%,
    100% {
      height: 4px;
    }
    50% {
      height: 12px;
    }
  }
  .ghost {
    animation: breathe 1.4s ease-in-out infinite both;
  }
  .ghost .art {
    display: block;
  }
  .ghost .lines {
    display: grid;
    gap: 6px;
  }
  .ghost i {
    display: block;
    height: 9px;
    width: 45%;
    border-radius: 5px;
    background: var(--panel);
  }
  .ghost i + i {
    width: 28%;
  }
  @keyframes breathe {
    0%,
    100% {
      opacity: 0.45;
    }
    50% {
      opacity: 1;
    }
  }
  /* A find waiting its turn: a still ring, dashed once it waits for the slower store search. */
  .wait-ring {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    border: 1.5px solid color-mix(in srgb, var(--muted) 55%, transparent);
  }
  .wait-ring.deeper {
    border-style: dashed;
  }
  .spinner {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    border: 2px solid currentColor;
    border-right-color: transparent;
    animation: spin 0.7s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
    white-space: nowrap;
  }
  @media (max-width: 760px) {
    li {
      grid-template-columns: 32px 40px minmax(0, 1fr) 64px;
    }
    .album {
      display: none;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .ghost,
    .spinner,
    .eq i {
      animation: none;
    }
  }
</style>
