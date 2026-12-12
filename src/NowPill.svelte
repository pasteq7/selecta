<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { tick } from 'svelte';
  import { lib } from './lib/library/store.svelte';
  import { request, reveal } from './lib/library/browse';
  import { glide } from './lib/collectionScroll';

  // Points to the playing track when it is outside the visible collection, instead of moving the list.
  let { scroller }: { scroller: HTMLElement | undefined } = $props();
  type Spot = { offset: number; groupKey: string | null } | null;
  let spot = $state<{ id: number; scope: string; at: Spot } | null>(null);
  let side = $state<'up' | 'down' | null>(null);
  let shown = $state<'up' | 'down' | null>(null);
  let dismissed = $state<number | null>(null);

  // Where the playing track sits in the current scope; refreshed when the track or the scope changes.
  $effect(() => {
    const id = lib.currentId;
    const req = request(null, 0, null);
    const scope = JSON.stringify([req.filter, req.view, req.sort, req.descending, lib.page?.revision]);
    if (id === null) return;
    let alive = true;
    const timer = setTimeout(() => {
      invoke<Spot>('locate_track', { request: req, id })
        .then((at) => {
          if (alive) spot = { id, scope, at };
        })
        .catch(() => {});
    }, 200);
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  });

  function measure() {
    const id = lib.currentId;
    if (
      !scroller ||
      id === null ||
      id === dismissed ||
      lib.screen !== 'library' ||
      lib.navigating ||
      lib.loading ||
      glide.active ||
      spot?.id !== id ||
      !spot.at
    ) {
      side = null;
      return;
    }
    const viewport = scroller.getBoundingClientRect();
    const where = (node: Element) => {
      const rect = node.getBoundingClientRect();
      return rect.bottom <= viewport.top + 8 ? 'up' : rect.top >= viewport.bottom - 8 ? 'down' : null;
    };
    const row = scroller.querySelector(`[data-track-id="${id}"]`);
    if (row) side = where(row);
    else {
      const count = lib.view === 'tracks' ? (lib.page?.tracks.length ?? 0) : (lib.page?.groups.length ?? 0);
      const group = spot.at.groupKey
        ? Array.from(scroller.querySelectorAll<HTMLElement>('[data-key]')).find(
            (node) => node.dataset.key === spot!.at!.groupKey
          )
        : undefined;
      if (group) side = where(group);
      else if (spot.at.offset < lib.offset) side = 'up';
      else if (spot.at.offset >= lib.offset + count) side = 'down';
      else side = null;
    }
  }

  // Re-measure after layout-affecting state settles; scrolling re-measures on the next frame.
  $effect(() => {
    void [lib.currentId, lib.page, lib.inline, lib.expanded, lib.navigating, lib.loading, lib.screen, spot, dismissed];
    void tick().then(measure);
  });
  $effect(() => {
    const node = scroller;
    if (!node) return;
    let frame = 0;
    const later = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(measure);
    };
    node.addEventListener('scroll', later, { passive: true });
    const sizes = new ResizeObserver(later);
    sizes.observe(node);
    return () => {
      cancelAnimationFrame(frame);
      node.removeEventListener('scroll', later);
      sizes.disconnect();
    };
  });
  // Show only once the position has held for a moment, so a track change being revealed never flashes the pill.
  $effect(() => {
    const next = side;
    if (!next) {
      shown = null;
      return;
    }
    const timer = setTimeout(() => (shown = next), 450);
    return () => clearTimeout(timer);
  });

  async function go() {
    const id = lib.currentId;
    if (id === null) return;
    shown = null;
    if (!(await reveal(id, false, lib.followShuffled))) dismissed = id;
  }
</script>

{#if shown}
  <button class="now-pill" class:up={shown === 'up'} onclick={go} aria-label="Show the playing track">
    <span aria-hidden="true">{shown === 'up' ? '↑' : '↓'}</span> Now playing
  </button>
{/if}

<style>
  .now-pill {
    position: absolute;
    left: 50%;
    bottom: 14px;
    z-index: 3;
    display: flex;
    gap: 6px;
    align-items: center;
    padding: 6px 14px;
    border: 0;
    border-radius: 999px;
    background: var(--accent);
    color: var(--on-accent);
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    box-shadow: 0 4px 14px rgb(0 0 0 / 0.25);
    cursor: pointer;
    transform: translateX(-50%);
    animation: pill-in 0.22s cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  .now-pill.up {
    top: 14px;
    bottom: auto;
    --from: -8px;
  }
  /* Clears an open album's compact header. */
  :global(.collection:has(.album-band[data-past='true'])) .now-pill.up {
    top: 58px;
  }
  .now-pill:hover {
    filter: brightness(1.08);
  }
  @keyframes pill-in {
    from {
      opacity: 0;
      transform: translate(-50%, var(--from, 8px));
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .now-pill {
      animation: none;
    }
  }
</style>
