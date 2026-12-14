<script lang="ts">
  /**
   * Placeholders in the shape of what is about to load, so nothing jumps when it arrives: track rows or album
   * tiles. The bars take the surrounding text colour, so they suit every theme and an open
   * album's own colours. Like Busy, they fade in after 0.2 s, so a quick load shows nothing.
   */
  let {
    kind = 'rows',
    count = 6,
    size = 150,
    label = 'Loading',
  }: {
    kind?: 'rows' | 'tiles';
    count?: number;
    /** Tile width in pixels (tiles only). */
    size?: number;
    /** What screen readers announce. */
    label?: string;
  } = $props();

  // Fixed, uneven widths (percent) so the bars read as text rather than a pattern.
  const widths = [62, 44, 71, 53, 38, 66, 49, 58];
  const width = (i: number) => `${widths[i % widths.length]}%`;
</script>

<div class="skeleton {kind}" role="status" style:--tile={`${size}px`}>
  <span class="sr-only">{label}</span>
  {#if kind === 'rows'}{#each { length: count }, i (i)}<div
        class="row"
        aria-hidden="true"
        style:animation-delay={`${i * 0.08}s`}
      >
        <i class="num"></i><i style:width={width(i)}></i><i class="time"></i>
      </div>{/each}
  {:else if kind === 'tiles'}{#each { length: count }, i (i)}<div
        class="tile"
        aria-hidden="true"
        style:animation-delay={`${(i % 6) * 0.08}s`}
      >
        <i class="art"></i><i style:width={width(i + 2)}></i><i class="sub" style:width={width(i + 5)}></i>
      </div>{/each}{/if}
</div>

<style>
  .skeleton {
    animation: skeleton-in 0.3s ease 0.2s both;
  }
  i {
    display: block;
    height: 9px;
    border-radius: 4px;
    background: color-mix(in srgb, currentColor 12%, transparent);
  }
  .row,
  .tile {
    animation: skeleton-pulse 1.4s ease-in-out infinite;
  }

  .row {
    display: grid;
    grid-template-columns: 28px minmax(0, 1fr) 42px;
    align-items: center;
    gap: 10px;
    height: var(--skeleton-row, 35px);
    padding: 0 7px;
  }
  .num {
    width: 12px;
    justify-self: end;
  }
  .time {
    width: 28px;
    justify-self: end;
  }

  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(var(--tile), 1fr));
    gap: 22px 16px;
  }
  .tile {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .tile .art {
    height: auto;
    aspect-ratio: 1;
    margin-bottom: 4px;
    border-radius: 6px;
  }
  .tile .sub {
    height: 7px;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  @keyframes skeleton-in {
    from {
      opacity: 0;
    }
  }
  @keyframes skeleton-pulse {
    50% {
      opacity: 0.45;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .row,
    .tile {
      animation: none;
    }
  }
</style>
