<script lang="ts">
  // The mini player window: cover, title, a seekable timeline and transport, kept on top by
  // default. It shows the status Rust pushes (see src-tauri/src/push.rs) and asks Rust only for
  // transport actions; the main window is hidden while it is open.
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import Icon from './Icon.svelte';
  import Thumbnail from './Thumbnail.svelte';
  import { onPush, PLAYER_STATUS, watchVisibility } from './lib/push';
  import { duration, message, type Session } from './lib/types';

  type Action = { kind: 'play' | 'pause' | 'next' | 'previous' } | { kind: 'seek'; seconds: number };

  let session = $state<Session | null>(null);
  let pending = $state(false);
  let error = $state('');
  let pinned = $state(readPinned());
  // While the timeline is being dragged it shows the pointer, not the pushed position.
  let scrub = $state<number | null>(null);

  function readPinned() {
    try {
      return localStorage.getItem('selecta.miniPinned') !== '0';
    } catch {
      return true;
    }
  }
  const playing = $derived(!!session?.player.running && !session.player.paused);
  const track = $derived(session?.current ?? null);
  const title = $derived(session?.preview ? (session.previewLabel ?? 'Preview') : (track?.title ?? 'Nothing playing'));
  const subtitle = $derived(
    session?.preview ? 'Discovery preview' : [track?.artist, track?.album].filter(Boolean).join(' · ')
  );
  const length = $derived(session?.player.duration ?? 0);
  const position = $derived(Math.min(scrub ?? session?.player.position ?? 0, length || Infinity));
  const seekable = $derived(!!session?.player.running && length > 0);
  const stepping = $derived(pending || !track || !!session?.preview);

  async function refresh() {
    try {
      session = await invoke<Session>('library_player');
      error = '';
    } catch (e) {
      error = message(e);
    }
  }
  async function transport(action: Action) {
    if (pending) return;
    pending = true;
    try {
      session = await invoke<Session>('library_transport', { action });
      error = '';
    } catch (e) {
      error = message(e);
    } finally {
      pending = false;
      scrub = null;
    }
  }
  const toggle = () => transport({ kind: playing ? 'pause' : 'play' });
  async function pin() {
    pinned = !pinned;
    try {
      localStorage.setItem('selecta.miniPinned', pinned ? '1' : '0');
    } catch {}
    await getCurrentWindow()
      .setAlwaysOnTop(pinned)
      .catch(() => undefined);
  }
  function expand() {
    void invoke('mini_player', { open: false }).catch((e) => (error = message(e)));
  }
  function key(event: KeyboardEvent) {
    if (event.key === 'Escape') expand();
    else if (event.code === 'Space' && !(event.target instanceof HTMLButtonElement)) {
      event.preventDefault();
      void toggle();
    }
  }
  onMount(() => {
    void refresh();
    if (!pinned)
      void getCurrentWindow()
        .setAlwaysOnTop(false)
        .catch(() => undefined);
    const unwatch = watchVisibility();
    const unpush = onPush<Session>(PLAYER_STATUS, (next) => {
      if (!pending) session = next;
    });
    const shown = () => !document.hidden && void refresh();
    document.addEventListener('visibilitychange', shown);
    return () => {
      unwatch();
      unpush();
      document.removeEventListener('visibilitychange', shown);
    };
  });
</script>

<svelte:window onkeydown={key} />
<main class="mini" data-tauri-drag-region aria-label="Mini player">
  <div class="art" data-tauri-drag-region>
    {#if session?.preview}<Icon name="play" size={30} />{:else}<Thumbnail
        artKey={track?.artKey ?? null}
        label={track?.album ?? ''}
      />{/if}
  </div>
  <div class="body" data-tauri-drag-region>
    <header data-tauri-drag-region>
      <div class="text" data-tauri-drag-region>
        <strong data-tauri-drag-region {title}>{title}</strong>
        <span class:error data-tauri-drag-region title={error || subtitle}>{error || subtitle}</span>
      </div>
      <div class="window">
        <button class:on={pinned} aria-label="Keep on top" aria-pressed={pinned} title="Keep on top" onclick={pin}>
          <Icon name="pin" size={14} filled={pinned} />
        </button>
        <button aria-label="Back to the full window" title="Full window (Esc)" onclick={expand}>
          <Icon name="expand" size={14} />
        </button>
      </div>
    </header>
    <div class="timeline">
      <span class="time">{duration(position)}</span>
      <input
        type="range"
        aria-label="Playback position"
        style:--range-fill={`${length > 0 ? (100 * position) / length : 0}%`}
        min="0"
        max={Math.max(1, length)}
        step="1"
        value={position}
        disabled={!seekable || pending}
        oninput={(e) => (scrub = Number(e.currentTarget.value))}
        onchange={(e) => transport({ kind: 'seek', seconds: Number(e.currentTarget.value) })}
        onpointercancel={() => (scrub = null)}
      />
      <span class="time">{duration(length)}</span>
    </div>
    <div class="controls" data-tauri-drag-region>
      <button
        aria-label="Previous"
        title="Previous"
        disabled={stepping}
        onclick={() => transport({ kind: 'previous' })}
      >
        <Icon name="previous" size={17} />
      </button>
      <button
        class="play"
        aria-label={playing ? 'Pause' : 'Play'}
        title={playing ? 'Pause (Space)' : 'Play (Space)'}
        disabled={pending || (!track && !session?.preview)}
        onclick={toggle}
      >
        <Icon name={playing ? 'pause' : 'play'} size={16} />
      </button>
      <button aria-label="Next" title="Next" disabled={stepping} onclick={() => transport({ kind: 'next' })}>
        <Icon name="next" size={17} />
      </button>
    </div>
  </div>
</main>

<style>
  /* The window has a fixed size, so the main window's text scale (a zoom on body) is not applied. */
  :global(html > body) {
    zoom: 1;
    background: var(--canvas);
  }
  /* themes.css strips padding from every <main>; this one sets its own layout. */
  main.mini {
    box-sizing: border-box;
    height: 100vh;
    display: grid;
    grid-template-columns: auto 1fr;
    background: var(--canvas);
    color: var(--ink);
    user-select: none;
    overflow: hidden;
  }
  .art {
    height: 100vh;
    aspect-ratio: 1;
    display: grid;
    place-items: center;
    background: var(--panel);
    color: var(--muted);
  }
  .art :global(span.cover) {
    width: 100%;
    height: 100%;
    border: 0;
    border-radius: 0;
  }
  .body {
    min-width: 0;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    padding: 9px 8px 8px 14px;
  }
  header {
    display: flex;
    align-items: flex-start;
    gap: 4px;
    min-width: 0;
  }
  .text {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 1px;
    padding-top: 1px;
  }
  .text strong,
  .text span {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .text strong {
    font-size: 14px;
    font-weight: 600;
  }
  .text span {
    font-size: 12px;
    color: var(--muted);
  }
  .text span.error {
    color: var(--error);
  }
  .window {
    display: flex;
    flex: none;
    margin: -3px -2px 0 0;
  }
  button {
    display: grid;
    place-items: center;
    padding: 5px;
    background: transparent;
    color: var(--muted);
  }
  button:hover:not(:disabled),
  button:focus-visible {
    background: var(--panel);
    color: var(--ink);
  }
  button.on {
    color: var(--accent);
  }
  .timeline {
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: center;
    gap: 8px;
    padding-right: 6px;
  }
  .timeline input {
    width: 100%;
    height: 14px;
  }
  /* The thumb appears only while the timeline is pointed at, focused or dragged. */
  .timeline input::-webkit-slider-thumb {
    transform: scale(0);
    transition: transform 0.12s;
  }
  .timeline input:is(:hover, :focus-visible, :active):enabled::-webkit-slider-thumb {
    transform: scale(1);
  }
  .timeline input:disabled {
    cursor: default;
  }
  .time {
    min-width: 30px;
    font-size: 11px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .time:last-child {
    text-align: right;
  }
  .controls {
    display: flex;
    justify-content: center;
    align-items: center;
    gap: 10px;
    padding-right: 6px;
  }
  .controls .play {
    width: 32px;
    height: 32px;
    padding: 0;
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
  }
  .controls .play:hover:not(:disabled),
  .controls .play:focus-visible {
    background: var(--accent);
    color: var(--on-accent);
    filter: brightness(1.1);
  }
</style>
