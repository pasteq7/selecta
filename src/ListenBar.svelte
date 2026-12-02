<script lang="ts">
  import { fly } from 'svelte/transition';
  import Icon from './Icon.svelte';
  import type { DiscoveryRecord } from './lib/discovery';

  // The strip shown while "Play previews" steps through the finds.
  let {
    record,
    source,
    owned,
    motion = 1,
    onprevious,
    onstop,
    onnext,
    onsave,
    onskip,
  }: {
    record: DiscoveryRecord;
    /** Where the preview comes from; empty when unknown. */
    source: string;
    owned: boolean;
    motion?: number;
    onprevious: () => void;
    onstop: () => void;
    onnext: () => void;
    onsave: () => void;
    onskip: () => void;
  } = $props();
</script>

<div class="listen-bar" role="region" aria-label="Listening" transition:fly|global={{ y: 24, duration: 220 * motion }}>
  {#if record.catalog.artwork}<img src={record.catalog.artwork} alt="" />{/if}
  <div class="listen-title">
    <strong>{record.candidate.title}</strong><span>
      {record.candidate.artist}{#if source}
        · {source}{/if}
    </span>
  </div>
  <div class="listen-controls">
    <button class="icon-button" aria-label="Previous find" title="Previous (←)" onclick={onprevious}>
      <Icon name="previous" size={16} />
    </button><button class="icon-button" aria-label="Stop listening" title="Stop (Esc)" onclick={onstop}>
      <Icon name="stop" size={16} />
    </button><button class="icon-button" aria-label="Next find" title="Next (→)" onclick={onnext}>
      <Icon name="next" size={16} />
    </button>
  </div>
  <div class="listen-controls">
    <button
      class="icon-button heart"
      aria-pressed={record.state === 'wish'}
      disabled={owned}
      aria-label="Save to Wishlist"
      title="Save (L)"
      onclick={onsave}
    >
      <Icon name="heart" size={16} />
    </button><button
      class="icon-button"
      aria-label="Less like this and skip"
      title="Less like this (X)"
      onclick={onskip}
    >
      <Icon name="close" size={16} />
    </button>
  </div>
</div>

<style>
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
      transform 0.15s;
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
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
  .heart[aria-pressed='true'] {
    color: var(--accent);
  }
  .heart[aria-pressed='true'] :global(svg) {
    fill: currentColor;
  }
  .heart:not(:disabled):active {
    transform: scale(0.85);
  }
  .listen-bar {
    position: sticky;
    bottom: 12px;
    z-index: 19;
    margin: 20px auto 0;
    width: min(560px, 100%);
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 10px 8px 8px;
    border-radius: 14px;
    background: var(--panel);
    border: 1px solid var(--line);
    box-shadow: 0 16px 40px #0006;
    backdrop-filter: blur(10px);
  }
  .listen-bar img {
    width: 42px;
    height: 42px;
    border-radius: 6px;
    object-fit: cover;
  }
  .listen-title {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 2px;
    font-size: 12px;
  }
  .listen-title strong {
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .listen-title span {
    color: var(--muted);
    font-size: 11px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .listen-controls {
    display: flex;
    gap: 2px;
  }
  .listen-controls + .listen-controls {
    padding-left: 8px;
    border-left: 1px solid var(--line);
  }
</style>
