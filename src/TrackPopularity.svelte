<script lang="ts">
  import Icon from './Icon.svelte';
  import type { Score } from './lib/popularity.svelte';
  // How popular a track is within its album: a flame on the standouts, or a bar on every track. Fills a column the row
  // always keeps, empty when there is nothing to show. Scores that come after the tracks (`arriving`) ease in, bars one
  // after the other down the list (`order`).
  let { score, bars, arriving, order }: { score: Score | undefined; bars: boolean; arriving: boolean; order: number } =
    $props();
  const place = $derived(score ? `No. ${score.place} of ${score.of} on Deezer` : '');
</script>

{#if score && (bars || score.top)}<span
    class="popularity"
    class:bars
    class:arriving
    style:--wait={`${Math.min(order, 20) * 12}ms`}
    role="img"
    aria-label={`Popularity: ${place}`}
    title={place}
  >
    {#if bars}<span class="level"><span style:width={`${score.level * 100}%`}></span></span>{:else}<Icon
        name="flame"
        size={15}
      />{/if}
  </span>{:else}<span class="no-popularity" aria-hidden="true"></span>{/if}

<style>
  .popularity {
    display: grid;
    align-items: center;
    color: var(--album-emphasis);
  }
  /* Taller than the bar it shows, so the tooltip is easy to reach. */
  .bars {
    height: 20px;
  }
  .level {
    height: 3px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--album-ink) 14%, transparent);
    overflow: hidden;
  }
  .level span {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--album-muted);
    transition: width 0.3s ease-out;
  }
  .arriving {
    animation: appear 0.2s ease-out backwards;
  }
  .arriving.bars {
    animation-delay: var(--wait);
  }
  .arriving .level span {
    animation: grow 0.3s ease-out var(--wait) backwards;
  }
  @keyframes appear {
    from {
      opacity: 0;
    }
  }
  @keyframes grow {
    from {
      width: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .arriving,
    .arriving .level span {
      animation: none;
    }
    .level span {
      transition: none;
    }
  }
</style>
