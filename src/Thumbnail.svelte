<script lang="ts">
  import { artworkSize, measureArtwork, observeArtwork, thumbnail } from './lib/thumbnails';
  // `seed`: an already-loaded image of the same artwork (often smaller), shown instead of the loading shimmer.
  let {
    artKey,
    label = '',
    small = false,
    seed = null,
  }: { artKey: string | null; label?: string; small?: boolean; seed?: string | null } = $props();
  let near = $state(false),
    visible = $state(false),
    size = $state(0);
  let loaded = $state<{ key: string; url: string } | null>(null);
  let failedKey = $state<string | null>(null);
  // Stable per-album tint so blank covers in a grid don't all look alike.
  const hue = $derived.by(() => {
    let h = 0;
    for (const c of label.trim().toLowerCase()) h = (h * 31 + c.codePointAt(0)!) >>> 0;
    return h % 360;
  });
  function watch(node: HTMLElement) {
    const stop = observeArtwork(node, (nextNear, nextVisible) => {
      near = nextNear;
      visible = nextVisible;
    });
    const unmeasure = measureArtwork(node, (pixels) => {
      size = artworkSize(pixels);
    });
    return {
      destroy() {
        stop();
        unmeasure();
      },
    };
  }
  $effect(() => {
    const key = artKey;
    if (!key || !near) {
      loaded = null;
      return;
    }
    if (!size) return;
    // Keep an existing image on screen during a density/scale upgrade.
    return thumbnail(
      key,
      size,
      visible ? 1 : 0,
      (url) => {
        loaded = { key, url };
      },
      () => (failedKey = key)
    );
  });
</script>

<span use:watch class="cover" class:small>
  {#if loaded?.key === artKey && loaded}<img
      src={loaded.url}
      alt=""
      decoding="async"
    />{:else if artKey && failedKey !== artKey && seed}<img
      src={seed}
      alt=""
    />{:else if artKey && failedKey !== artKey}<span class="skeleton" class:waiting={!near} aria-hidden="true"
    ></span>{:else}<span class="blank" style:--hue={hue} aria-hidden="true">
      <svg viewBox="0 0 100 100">
        <circle class="disc" cx="50" cy="50" r="34" /><circle class="groove" cx="50" cy="50" r="30" /><circle
          class="groove"
          cx="50"
          cy="50"
          r="25.5"
        /><circle class="groove" cx="50" cy="50" r="21" /><path
          class="sheen"
          d="M50 16a34 34 0 0 1 29.4 17L50 50Z"
        /><circle class="label" cx="50" cy="50" r="12" /><circle class="hole" cx="50" cy="50" r="1.8" />
      </svg>
    </span>{/if}
</span>

<style>
  .cover {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 56px;
    height: 56px;
    border: 1px solid var(--line);
    background: linear-gradient(135deg, var(--line), var(--panel));
    border-radius: 7px;
    overflow: hidden;
    color: var(--accent);
    font-size: 23px;
  }
  .small {
    width: 36px;
    height: 36px;
    font-size: 17px;
    border-radius: 5px;
  }
  .skeleton {
    width: 100%;
    height: 100%;
    background: linear-gradient(
        100deg,
        transparent 30%,
        color-mix(in srgb, var(--text, #fff) 9%, transparent) 50%,
        transparent 70%
      )
      0 0 / 250% 100%;
    animation: shimmer 1.4s linear infinite;
  }
  @keyframes shimmer {
    from {
      background-position: 100% 0;
    }
    to {
      background-position: -100% 0;
    }
  }
  /* Off-screen covers don't load, so they would shimmer forever and keep WebView2 animating. */
  .skeleton.waiting {
    animation: none;
  }
  @media (prefers-reduced-motion: reduce) {
    .skeleton {
      animation: none;
    }
  }
  .blank {
    display: block;
    width: 100%;
    height: 100%;
    background:
      radial-gradient(circle at 30% 20%, hsl(var(--hue) 55% 60% / 0.28), transparent 65%),
      linear-gradient(150deg, hsl(var(--hue) 35% 40% / 0.35), hsl(calc(var(--hue) + 40) 30% 25% / 0.25)),
      var(--field, var(--panel));
  }
  .blank svg {
    display: block;
    width: 100%;
    height: 100%;
  }
  .disc {
    fill: color-mix(in srgb, #000 72%, hsl(var(--hue) 30% 30%));
  }
  .groove {
    fill: none;
    stroke: color-mix(in srgb, #fff 9%, transparent);
    stroke-width: 0.5;
  }
  .sheen {
    fill: color-mix(in srgb, #fff 7%, transparent);
  }
  .label {
    fill: hsl(var(--hue) 50% 55%);
  }
  .hole {
    fill: var(--field, var(--panel));
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
