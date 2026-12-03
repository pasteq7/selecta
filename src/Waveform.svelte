<script lang="ts">
  import { untrack } from 'svelte';
  import { trackLevels, waveBars, type Levels } from './lib/waveform';
  // Decorative layer behind the player bar's position slider: the playing track's shape, filled up to the playhead.
  // The slider itself stays the control; `ready` tells it to hide its own line once there is a shape to show.
  let {
    trackId,
    live,
    duration,
    fill,
    ready = $bindable(false),
  }: { trackId: number | null; live: boolean; duration: number; fill: number; ready?: boolean } = $props();
  let levels = $state.raw<Levels | null>(null);
  let width = $state(0),
    height = $state(0);
  $effect(() => {
    const id = trackId;
    const have = untrack(() => levels?.id);
    if (have !== id) levels = null;
    // Rust only analyses a track the player has started (a restored, not yet resumed track has nothing to give).
    if (!id || !live || have === id) return;
    return trackLevels(id, (next) => (levels = next));
  });
  const step = 4;
  const path = $derived.by(() => {
    if (!levels || width < 40 || height < 6 || duration <= 0) return '';
    const count = Math.floor(width / step),
      bars = waveBars(levels, duration, count),
      mid = height / 2,
      reach = mid - 1.5;
    let d = '';
    for (let i = 0; i < count; i++) {
      const x = i * step + step / 2,
        amp = Math.max(0.5, bars[i] * reach);
      d += `M${x.toFixed(1)} ${(mid - amp).toFixed(1)}V${(mid + amp).toFixed(1)}`;
    }
    return d;
  });
  $effect(() => {
    ready = !!path;
  });
</script>

<div class="wave" class:shown={!!path} bind:clientWidth={width} bind:clientHeight={height} aria-hidden="true">
  {#if path}
    {#key levels?.id}
      <svg class="rest" viewBox={`0 0 ${width} ${height}`} {width} {height}><path d={path} /></svg>
      <svg
        class="played"
        viewBox={`0 0 ${width} ${height}`}
        {width}
        {height}
        style:clip-path={`inset(0 ${100 - fill}% 0 0)`}
      >
        <path d={path} />
      </svg>
    {/key}
  {/if}
</div>

<style>
  .wave {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  svg {
    position: absolute;
    inset: 0;
    overflow: visible;
    transform-origin: center;
    animation: wave-in 520ms cubic-bezier(0.2, 0.8, 0.2, 1) both;
  }
  path {
    fill: none;
    stroke-width: 2.4;
    stroke-linecap: round;
  }
  .rest path {
    stroke: color-mix(in srgb, var(--muted) 38%, transparent);
  }
  .played path {
    stroke: var(--accent);
  }
  .played {
    filter: drop-shadow(0 0 3px color-mix(in srgb, var(--accent) 45%, transparent));
  }
  @keyframes wave-in {
    from {
      opacity: 0;
      transform: scaleY(0.15);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    svg {
      animation: none;
    }
  }
</style>
