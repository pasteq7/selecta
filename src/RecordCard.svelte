<script lang="ts">
  import { fade } from 'svelte/transition';
  import Icon from './Icon.svelte';
  import { dismissible } from './lib/dismissible';
  import type { DiscoveryRecord } from './lib/discovery';
  import type { LookupState } from './lib/discoveryView';

  // One suggested release: cover with preview button, title line, and the save / more menu. Everything it
  // shows is passed in; Discovery owns the state and the native calls.
  let {
    record: r,
    shelf = false,
    shelfLabel = '',
    selected = false,
    inspected = false,
    playing = false,
    pending = false,
    owned = false,
    fresh = false,
    upcoming,
    playable,
    checking = false,
    lookup = null,
    retrying = false,
    source,
    connection,
    album,
    canExplain = false,
    motion = 1,
    onselect,
    oninspect,
    onpreview,
    onretry,
    onshelve,
    onexplain,
  }: {
    record: DiscoveryRecord;
    /** Shown on the Wishlist shelf: adds the select checkbox. */
    shelf?: boolean;
    shelfLabel?: string;
    selected?: boolean;
    inspected?: boolean;
    playing?: boolean;
    pending?: boolean;
    owned?: boolean;
    /** A followed artist's release that arrived since the last visit. */
    fresh?: boolean;
    /** Release date (YYYY-MM-DD) of a followed artist's release that is not out yet. */
    upcoming?: string;
    playable: boolean;
    /** The catalog lookup for this record is still running. */
    checking?: boolean;
    /** While checking: looked up now (spins), or waiting its turn (quiet). */
    lookup?: LookupState | null;
    /** The lookup failed and a click retries it. */
    retrying?: boolean;
    /** Where the preview comes from ("Deezer", "YouTube on play", ...); empty when there is none. */
    source: string;
    /** Why the AI suggested it, tied to a record in the user's library. */
    connection: string;
    /** For a track, the album it is on. */
    album: string;
    canExplain?: boolean;
    /** 0 under reduced motion, otherwise 1. */
    motion?: number;
    onselect: (checked: boolean) => void;
    oninspect: (event: MouseEvent) => void;
    onpreview: () => void;
    onretry: () => void;
    onshelve: (state: string) => void;
    onexplain: () => void;
  } = $props();
  /** "14 Mar" (with the year when it is not this year) for a YYYY-MM-DD date. */
  function outDate(date: string) {
    const d = new Date(`${date}T00:00:00`);
    if (Number.isNaN(d.getTime())) return date;
    const sameYear = d.getFullYear() === new Date().getFullYear();
    return d.toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: sameYear ? undefined : 'numeric' });
  }

  const looking = $derived(!playable && checking);
  /** Waiting for its turn: a still ring instead of a spinner. Without job details, everything spins. */
  const waiting = $derived(looking && !!lookup && lookup !== 'now');
  const noClip = $derived(!playable && !checking && !retrying);
</script>

<article
  class="record"
  class:inspected
  class:playing
  class:pending
  class:mute={!playable}
  class:owned
  data-record={r.id}
>
  {#if shelf}<label class="shelf-select">
      <input
        aria-label={`Select ${r.candidate.title}`}
        type="checkbox"
        checked={selected}
        onchange={(e) => onselect(e.currentTarget.checked)}
      /><span>{shelfLabel}</span>
    </label>{/if}
  <div class="cover">
    <button class="inspect-cover" aria-label={`Explore ${r.candidate.title}`} onclick={oninspect}>
      <div class="discovery-art">
        {#if r.catalog.artwork}<img
            src={r.catalog.artwork}
            alt={`Cover of ${r.candidate.title}`}
            loading="lazy"
          />{:else if checking}<span
            class="art-skeleton"
            class:still={waiting}
            role="status"
            aria-label="Looking up cover"
          ></span>{:else}<span class="art-fallback" aria-label="Artwork unavailable">
            <Icon name="box" size={32} /><span>{r.candidate.artist}</span>
          </span>{/if}
      </div>
      {#if connection}<span class="cover-reason">{connection}</span>{/if}
    </button>
    <button
      class="preview-record"
      class:checking={looking}
      class:retry={retrying}
      class:noclip={noClip}
      disabled={retrying ? false : !playable || pending}
      title={retrying
        ? 'Lookup failed — click to retry'
        : waiting
          ? lookup === 'deeper'
            ? 'Not on Deezer or Apple Music — other stores are searched next'
            : 'Waiting — previews are looked up one at a time'
          : looking
            ? 'Looking up preview…'
            : !playable
              ? 'No preview available'
              : source || undefined}
      onclick={() => (retrying ? onretry() : onpreview())}
    >
      {#if waiting && !pending}<span class="wait-ring" class:deeper={lookup === 'deeper'} aria-hidden="true"
        ></span>{:else if pending || looking}<span class="spinner" aria-hidden="true"></span>{:else if retrying}<Icon
          name="refresh"
          size={18}
        />{:else}<Icon name={playing ? 'pause' : 'play'} size={18} />{/if}<span class="sr-only">
        {playing
          ? 'Stop'
          : playable
            ? 'Preview'
            : waiting
              ? 'Waiting for preview lookup'
              : checking
                ? 'Checking…'
                : retrying
                  ? 'Lookup failed, retry'
                  : 'No clip'}
      </span>
    </button>
    {#if owned}<span class="owned-badge" title="Already in your library">✓ In library</span>{:else if upcoming}<span
        class="owned-badge upcoming-badge"
        title="Announced, not out yet"
      >
        Out {outDate(upcoming)}
      </span>{:else if fresh}<span class="owned-badge fresh-badge" title="New since your last visit"> New </span>{/if}
    {#if playing}<span class="eq" aria-hidden="true" transition:fade={{ duration: 150 * motion }}>
        <i></i><i></i><i></i>
      </span>{/if}
    {#if source}<span
        class="source"
        class:guess={r.catalog.previewMatch === 'artist' || r.catalog.previewMatch === 'search' || !r.catalog.preview}
        title={source}
      >
        {source.split(' ')[0]}
      </span>{/if}
  </div>
  <div class="meta">
    <div class="titles">
      <h2>
        <button class="inspect-title" title={r.candidate.title} onclick={oninspect}>
          {r.candidate.title}
        </button>
      </h2>
      <p class="record-artist" title={r.candidate.artist}>
        {[r.candidate.artist, album, r.candidate.year].filter(Boolean).join(' · ')}
      </p>
    </div>
    <div class="record-actions">
      <button
        class="save-record icon-button heart"
        disabled={owned}
        aria-pressed={r.state === 'wish'}
        title={owned ? 'In library' : r.state === 'wish' ? 'Saved' : 'Save to Wishlist'}
        onclick={() => onshelve(r.state === 'wish' ? 'available' : 'wish')}
      >
        <Icon name="heart" size={15} /><span class="sr-only">
          {owned ? 'In library' : r.state === 'wish' ? '✓ Saved' : '+ Save'}
        </span>
      </button>
      <details class="record-options" use:dismissible={{ flip: true }}>
        <summary class="icon-button" aria-label={`More for ${r.candidate.title}`}>
          <Icon name="more" size={16} />
        </summary>
        <div class="record-details">
          <p>{r.catalog.detail || 'Waiting for catalog lookup.'}</p>
          {#each r.candidate.connections as c}<p class="why">{c.reason}</p>{/each}{#if r.candidate.reason}<p
              class="why"
            >
              {r.candidate.reason}
            </p>{/if}<button onclick={oninspect}>
            <Icon name="info" size={13} />Release details
          </button><button onclick={onretry}>
            <Icon name="refresh" size={13} />Retry catalog / preview
          </button><button onclick={() => onshelve(r.state === 'rejected' ? 'available' : 'rejected')}>
            <Icon name="close" size={13} />{r.state === 'rejected' ? 'Restore' : 'Less like this'}
          </button>{#if shelf}<button onclick={() => onshelve('removed')}>
              <Icon name="close" size={13} />Remove from Wishlist
            </button>{/if}<button disabled={!canExplain} onclick={onexplain}>
            <Icon name="sparkle" size={13} />Ask AI to explain
          </button>
        </div>
      </details>
    </div>
  </div>
</article>

<style>
  /* Shared form primitives (Discovery has its own copies; scoped styles do not cross components). */
  button {
    background: var(--field);
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 8px 11px;
    color: var(--ink);
    font: inherit;
    font-size: 11px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    transition:
      background 0.15s,
      color 0.15s,
      opacity 0.15s,
      transform 0.15s,
      border-color 0.15s;
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .icon-button {
    border: 0;
    background: transparent;
    padding: 6px;
    border-radius: 50%;
    color: var(--muted);
    justify-content: center;
    line-height: 0;
  }
  .icon-button:not(:disabled):hover {
    background: var(--panel);
    color: var(--ink);
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 11px;
    color: var(--muted);
  }
  input[type='checkbox'] {
    accent-color: var(--accent);
  }
  summary {
    cursor: pointer;
  }
  :is(input, button, summary):focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }
  .spinner {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    border: 2px solid currentColor;
    border-right-color: transparent;
    display: inline-block;
    animation: spin 0.7s linear infinite;
    flex: none;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(-4px) scale(0.98);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }

  /* The card */
  .owned-badge {
    position: absolute;
    left: 8px;
    top: 8px;
    z-index: 1;
    font-size: 10px;
    padding: 3px 8px;
    border-radius: 999px;
    background: #000b;
    color: #fff;
    backdrop-filter: blur(6px);
    pointer-events: none;
  }
  .upcoming-badge {
    background: var(--panel);
    color: var(--accent);
    font-weight: 600;
  }
  .fresh-badge {
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  .owned .discovery-art {
    filter: saturate(0.45) brightness(0.72);
  }
  .owned .source {
    top: 32px;
  }
  .record {
    min-width: 0;
    position: relative;
  }
  .cover {
    position: relative;
    border-radius: 8px;
    overflow: hidden;
    background: var(--panel);
    box-shadow: 0 1px 2px #0002;
    transition:
      transform 0.22s cubic-bezier(0.2, 0.8, 0.2, 1),
      box-shadow 0.22s;
  }
  .record:hover .cover {
    transform: translateY(-2px);
    box-shadow: 0 10px 26px #0004;
  }
  .inspect-cover {
    display: block;
    position: relative;
    padding: 0;
    border: 0;
    border-radius: 0;
    width: 100%;
    background: transparent;
  }
  .discovery-art {
    aspect-ratio: 1;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .discovery-art img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    animation: appear 0.35s ease-out;
  }
  @keyframes appear {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }
  .art-skeleton {
    display: block;
    width: 100%;
    height: 100%;
    background:
      linear-gradient(100deg, transparent 30%, color-mix(in srgb, var(--muted) 20%, transparent) 50%, transparent 70%) 0
        0/250% 100%,
      color-mix(in srgb, var(--muted) 9%, transparent);
    animation: shimmer 1.4s linear infinite;
  }
  @keyframes shimmer {
    from {
      background-position:
        130% 0,
        0 0;
    }
    to {
      background-position:
        -30% 0,
        0 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .art-skeleton {
      animation: none;
    }
  }
  .preview-record.checking,
  .preview-record.noclip {
    background: color-mix(in srgb, var(--muted) 35%, #000a);
    color: #fff;
  }
  .preview-record.checking:disabled {
    opacity: 1;
  }
  .art-skeleton.still {
    animation: none;
  }
  /* A find waiting its turn: a still ring, dashed once it waits for the slower store search. */
  .wait-ring {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    border: 1.5px solid color-mix(in srgb, #fff 55%, transparent);
  }
  .wait-ring.deeper {
    border-style: dashed;
  }
  .preview-record.noclip:disabled {
    opacity: 0;
  }
  .preview-record.retry {
    opacity: 1;
    background: #0009;
    color: #fff;
    transform: none;
  }
  .art-fallback {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    color: var(--muted);
    font-size: 11px;
    text-align: center;
    padding: 14px;
    opacity: 0.8;
  }
  .cover-reason {
    position: absolute;
    inset: auto 0 0 0;
    padding: 34px 58px 11px 12px;
    font-size: 11px;
    line-height: 1.5;
    color: #fff;
    text-align: left;
    background: linear-gradient(transparent, #000c 55%);
    display: -webkit-box;
    -webkit-line-clamp: 4;
    line-clamp: 4;
    -webkit-box-orient: vertical;
    overflow: hidden;
    opacity: 0;
    transform: translateY(6px);
    transition:
      opacity 0.2s,
      transform 0.2s;
    pointer-events: none;
  }
  .record:hover .cover-reason,
  .inspect-cover:focus-visible .cover-reason {
    opacity: 1;
    transform: none;
  }
  .preview-record {
    position: absolute;
    right: 10px;
    bottom: 10px;
    width: 40px;
    height: 40px;
    border-radius: 50%;
    padding: 0;
    justify-content: center;
    border: 0;
    background: var(--accent);
    color: var(--on-accent);
    box-shadow: 0 6px 16px #0005;
    opacity: 0;
    transform: translateY(6px) scale(0.92);
    transition:
      opacity 0.18s,
      transform 0.18s,
      background 0.18s;
  }
  .record:hover .preview-record:not(:disabled),
  .preview-record:focus-visible,
  .playing .preview-record,
  .pending .preview-record {
    opacity: 1;
    transform: none;
  }
  .preview-record:not(:disabled):hover {
    transform: scale(1.06);
  }
  .preview-record:disabled {
    opacity: 0;
  }
  .pending .preview-record:disabled {
    opacity: 1;
  }
  .mute .discovery-art {
    filter: saturate(0.35) brightness(0.8);
  }
  .playing .cover {
    box-shadow:
      0 0 0 2px var(--accent),
      0 10px 26px #0004;
  }
  .inspected .cover {
    box-shadow:
      0 0 0 2px var(--line),
      0 6px 18px #0003;
  }
  .eq {
    position: absolute;
    left: 10px;
    bottom: 12px;
    display: flex;
    align-items: end;
    gap: 2px;
    height: 14px;
    padding: 4px 5px;
    border-radius: 4px;
    background: #0008;
    box-sizing: content-box;
  }
  .eq i {
    width: 3px;
    background: var(--accent);
    border-radius: 1px;
    animation: eq 0.9s ease-in-out infinite;
  }
  .eq i:nth-child(2) {
    animation-delay: -0.3s;
  }
  .eq i:nth-child(3) {
    animation-delay: -0.6s;
  }
  @keyframes eq {
    0%,
    100% {
      height: 30%;
    }
    50% {
      height: 100%;
    }
  }
  .source {
    position: absolute;
    left: 8px;
    top: 8px;
    font-size: 9.5px;
    letter-spacing: 0.3px;
    padding: 3px 7px;
    border-radius: 999px;
    background: #000a;
    color: #fff;
    backdrop-filter: blur(6px);
    opacity: 0;
    transition: opacity 0.18s;
  }
  .record:hover .source,
  .playing .source {
    opacity: 1;
  }
  .source.guess {
    background: #0006;
    color: #fffc;
    font-style: italic;
  }
  .meta {
    display: flex;
    align-items: start;
    gap: 4px;
    margin-top: 10px;
  }
  .titles {
    flex: 1;
    min-width: 0;
  }
  .record h2 {
    font-size: 13px;
    line-height: 1.35;
    margin: 0 0 2px;
    font-weight: 500;
  }
  .inspect-title {
    font-size: inherit;
    border: 0;
    background: transparent;
    padding: 0;
    text-align: left;
    display: block;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink);
  }
  .inspect-title:hover {
    color: var(--accent);
  }
  .record-artist {
    color: var(--muted);
    font-size: 12px;
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .record-actions {
    display: flex;
    align-items: center;
    gap: 0;
    margin-right: -6px;
  }
  .heart[aria-pressed='true'] {
    color: var(--accent);
  }
  .heart[aria-pressed='true'] :global(svg) {
    fill: currentColor;
  }
  .heart:not(:disabled):active {
    transform: scale(0.85);
  }
  .save-record:not([aria-pressed='true']) {
    opacity: 0;
  }
  .record:hover .save-record,
  .save-record:focus-visible {
    opacity: 1;
  }
  .record-options {
    position: relative;
  }
  .record-options > summary {
    list-style: none;
    display: flex;
  }
  .record-options > summary::-webkit-details-marker {
    display: none;
  }
  .record-details {
    position: absolute;
    right: 0;
    top: calc(100% + 4px);
    z-index: 10;
    width: 240px;
    padding: 12px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 10px;
    box-shadow: 0 18px 40px #0004;
    display: grid;
    gap: 4px;
    animation: pop 0.16s ease-out;
    transform-origin: top right;
  }
  .record-details p {
    font-size: 11px;
    line-height: 1.6;
    margin: 0 0 6px;
    color: var(--muted);
    overflow-wrap: anywhere;
  }
  .record-details .why {
    color: var(--ink);
    font-style: italic;
  }
  .record-details button {
    font-size: 11.5px;
    text-align: left;
    background: transparent;
    border: 0;
    padding: 6px 6px;
    margin: 0 -6px;
    border-radius: 6px;
    color: var(--ink);
  }
  .record-details button:not(:disabled):hover {
    background: var(--field);
  }
  .shelf-select {
    flex-direction: row;
    align-items: center;
    gap: 7px;
    margin-bottom: 8px;
    font-size: 11px;
  }

  @media (hover: none) {
    .preview-record:not(:disabled),
    .save-record,
    .source {
      opacity: 1;
      transform: none;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .cover,
    .preview-record,
    .cover-reason,
    .record-details,
    .discovery-art img {
      transition: none;
      animation: none;
    }
    .eq i {
      animation: none;
    }
  }
</style>
