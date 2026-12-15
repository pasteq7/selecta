<script lang="ts">
  import Icon from './Icon.svelte';
  import type { Score } from './lib/popularity.svelte';
  // How popular a track is within its album: a flame on the standouts, or a bar on every track.
  let { score, bars }: { score: Score; bars: boolean } = $props();
  const place = $derived(`No. ${score.place} of ${score.of} on Deezer`);
</script>

<span class="popularity" class:bars role="img" aria-label={`Popularity: ${place}`} title={place}>
  {#if bars}<span class="level"><span style:width={`${score.level * 100}%`}></span></span>{:else}<Icon
      name="flame"
      size={15}
    />{/if}
</span>

<style>
  .popularity {
    display: grid;
    align-items: center;
    color: var(--album-emphasis);
  }
  /* Taller than the bar it shows, so the tooltip is easy to reach. */
  .bars {
    width: 56px;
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
  }
</style>
