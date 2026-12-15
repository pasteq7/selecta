<script lang="ts">
  import { untrack } from 'svelte';
  import Thumbnail from './Thumbnail.svelte';
  import { artworkPalette, knownPalette, type RGB } from './lib/palette';
  import { drawnStyle, leadFirst, type Look } from './lib/playlistCover.svelte';
  import { sleeveColors, stripColor, type Motif } from './lib/sleeve';
  import { observeArtwork } from './lib/thumbnails';
  // A playlist's cover, square, filling its parent: the user's own image, or its album covers in the style it has.
  let {
    name,
    covers = [],
    motif,
    smart = false,
    look = null,
    titled = false,
  }: {
    name: string;
    /** Its first album covers. Null while its tracks are not known yet: colours wait for them. */
    covers?: string[] | null;
    /** The shape on its sleeve. */
    motif: Motif;
    smart?: boolean;
    look?: Look | null;
    /** Writes the name on a sleeve: for places where it is not right beside it. */
    titled?: boolean;
  } = $props();

  const shown = $derived(leadFirst(covers ?? [], look?.lead));
  const style = $derived(drawnStyle(look, smart, shown));

  // The main colour of each album, once it is known. They land together, so a cover takes its colours in one step.
  const keys = $derived((style === 'sleeve' || style === 'strip') && covers ? shown.join(' ') : null);
  const known = (list: string | null) => {
    if (list === null) return null;
    const all = list ? list.split(' ').map((key) => knownPalette(key)[0]) : [];
    return all.every(Boolean) ? all : null;
  };
  let near = $state(false);
  let albums = $state.raw<RGB[] | null>(untrack(() => known(keys)));
  function watch(node: HTMLElement) {
    return { destroy: observeArtwork(node, (next) => (near = next)) };
  }
  $effect(() => {
    const ready = known(keys);
    if (ready) {
      albums = ready;
      return;
    }
    if (!near || keys === null) return;
    const list = keys.split(' ');
    const found: (RGB | null)[] = list.map(() => null);
    let left = list.length;
    const stops = list.map((key, i) => {
      const settle = (palette: RGB[]) => {
        found[i] = palette[0] ?? null;
        if (!--left) albums = found.filter((c) => c !== null);
      };
      return artworkPalette(key, settle, () => settle([]));
    });
    return () => stops.forEach((stop) => stop());
  });
  const colors = $derived(albums && sleeveColors(albums, name));
  const size = $derived(name.length > 34 ? 8.5 : name.length > 18 ? 10.5 : 13);
</script>

<span class="playlist-cover" class:stack={style === 'stack'} use:watch>
  {#if style === 'image'}<span class="face"><Thumbnail artKey={look?.image ?? null} label={name} /></span>
  {:else if style === 'sleeve'}<span
      class="face sleeve"
      class:waiting={!colors}
      style:--ground={colors?.ground}
      style:--shade={colors?.shade}
      style:--mid={colors?.mid}
      style:--light={colors?.light}
    >
      {#if colors}<svg viewBox="0 0 160 160" aria-hidden="true">
          {#if motif === 'horizon'}<circle class="light" cx="80" cy="122" r="37" /><rect
              class="mid"
              y="122"
              width="160"
              height="38"
            /><rect class="shade" y="138" width="160" height="22" />
          {:else if motif === 'moon'}<circle class="shade" cx="112" cy="116" r="62" /><circle
              class="light"
              cx="112"
              cy="116"
              r="34"
            /><circle class="shade" cx="98" cy="106" r="30" />
          {:else if motif === 'lines'}<rect class="shade" y="88" width="160" height="12" /><rect
              class="mid"
              y="112"
              width="160"
              height="12"
            /><rect class="light" y="136" width="160" height="12" />
          {:else if motif === 'sun'}<circle class="shade" cx="160" cy="160" r="100" /><circle
              class="mid"
              cx="160"
              cy="160"
              r="72"
            /><circle class="light" cx="160" cy="160" r="44" />
          {:else if motif === 'bars'}<rect class="shade" x="13" y="112" width="26" height="48" /><rect
              class="mid"
              x="49"
              y="86"
              width="26"
              height="74"
            /><rect class="light" x="85" y="102" width="26" height="58" /><rect
              class="mid"
              x="121"
              y="78"
              width="26"
              height="82"
            />
          {:else if motif === 'rise'}<rect class="shade" y="134" width="54" height="26" /><rect
              class="mid"
              x="53.5"
              y="108"
              width="54"
              height="52"
            /><rect class="light" x="107" y="80" width="53" height="80" />
          {:else if motif === 'fall'}<rect class="light" y="80" width="54" height="80" /><rect
              class="mid"
              x="53.5"
              y="108"
              width="54"
              height="52"
            /><rect class="shade" x="107" y="134" width="53" height="26" />
          {:else if motif === 'record'}<circle class="shade" cx="104" cy="118" r="66" /><circle
              class="groove"
              cx="104"
              cy="118"
              r="54"
            /><circle class="groove" cx="104" cy="118" r="42" /><circle class="mid" cx="104" cy="118" r="26" /><circle
              class="light"
              cx="104"
              cy="118"
              r="6"
            />
          {:else if motif === 'target'}<circle class="shade" cx="112" cy="124" r="66" /><circle
              class="mid"
              cx="112"
              cy="124"
              r="44"
            /><circle class="light" cx="112" cy="124" r="22" />
          {:else if motif === 'deep'}<path class="light" d="M0 84H160V120H0Z" /><path
              class="mid"
              d="M0 102Q40 88 80 102T160 102V160H0Z"
            /><path class="shade" d="M0 128Q40 114 80 128T160 128V160H0Z" />
          {:else if motif === 'ring'}<circle class="shade" cx="112" cy="120" r="64" /><circle
              class="open"
              cx="112"
              cy="120"
              r="34"
            />
          {:else if motif === 'heart'}<circle class="shade" cx="108" cy="118" r="66" /><path
              class="light"
              d="M108 148C84 130 74 118 74 104A17 17 0 0 1 108 98A17 17 0 0 1 142 104C142 118 132 130 108 148Z"
            />
          {:else}<path class="shade" d="M16 160A64 64 0 0 1 144 160Z" /><path
              class="mid"
              d="M36 160A44 44 0 0 1 124 160Z"
            /><path class="light" d="M56 160A24 24 0 0 1 104 160Z" />{/if}
        </svg>{/if}
      {#if titled}<span class="title" style:--size={`${size}cqw`} aria-hidden="true">{name}</span>{/if}
    </span>
  {:else if style === 'stack'}{#if shown[2]}<span class="face third">
        <Thumbnail artKey={shown[2]} label={name} />
      </span>{/if}<span class="face second"><Thumbnail artKey={shown[1]} label={name} /></span><span class="face first">
      <Thumbnail artKey={shown[0]} label={name} />
    </span>
  {:else if style === 'grid'}<span class="face grid">
      {#each shown.slice(0, 4) as key (key)}<Thumbnail artKey={key} label={name} />{/each}
    </span>
  {:else}<span class="face">
      <Thumbnail artKey={shown[0] ?? null} label={name} />{#if style === 'strip' && albums && albums.length > 1}<span
          class="strip"
        >
          {#each albums.slice(1) as album}<i style:background={stripColor(album)}></i>{/each}
        </span>{/if}
    </span>{/if}
</span>

<style>
  .playlist-cover {
    position: relative;
    display: block;
    width: 100%;
    aspect-ratio: 1;
  }
  .face {
    position: absolute;
    inset: 0;
    overflow: hidden;
    border-radius: var(--artwork-radius, 8px);
    background: var(--panel);
    box-shadow: 0 0 0 1px var(--line);
    transition: box-shadow 0.15s;
  }
  .face :global(.cover) {
    display: flex;
    width: 100%;
    height: 100%;
    border: 0;
    border-radius: 0;
  }
  /* The covers step up to the right and fill the square together, so a stack has the edges of every other style: the
     main one at the bottom left, the last at the top right. A light edge keeps dark ones apart on a dark theme. */
  .stack .face {
    box-shadow:
      0 0 0 1px color-mix(in srgb, var(--ink) 16%, transparent),
      0 -2px 8px #0005;
  }
  .stack .first {
    inset: 14% 14% 0 0;
  }
  .stack .second {
    inset: 7% 7% 7% 7%;
  }
  .stack .third {
    inset: 0 0 14% 14%;
  }
  /* Only two covers: the same square, in one smaller step. */
  .stack .second:first-child {
    inset: 0 0 10% 10%;
  }
  .stack .second:first-child + .first {
    inset: 10% 10% 0 0;
  }
  .second :global(img) {
    filter: brightness(0.85);
  }
  .third :global(img) {
    filter: brightness(0.7);
  }
  .grid {
    display: grid;
    grid-template: repeat(2, minmax(0, 1fr)) / repeat(2, minmax(0, 1fr));
  }
  .strip {
    position: absolute;
    inset: auto 0 0;
    display: flex;
    height: 13%;
  }
  .strip i {
    flex: 1;
  }
  .sleeve {
    container-type: inline-size;
    background: var(--ground);
  }
  .sleeve.waiting {
    background: var(--panel);
  }
  svg {
    display: block;
    width: 100%;
    height: 100%;
    animation: show 0.2s ease-out;
  }
  @keyframes show {
    from {
      opacity: 0;
    }
  }
  .shade {
    fill: var(--shade);
  }
  .mid {
    fill: var(--mid);
  }
  .light {
    fill: var(--light);
  }
  .groove {
    fill: none;
    stroke: var(--ground);
    stroke-width: 1.5;
  }
  .open {
    fill: none;
    stroke: var(--light);
    stroke-width: 9;
  }
  .title {
    position: absolute;
    inset: 7% 8% auto;
    /* Room for descenders, which the clamp would cut. */
    padding-bottom: 0.12em;
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    font-size: var(--size);
    font-weight: 600;
    line-height: 1.12;
    letter-spacing: -0.02em;
    text-align: left;
    overflow-wrap: anywhere;
    color: #fff;
  }
  .waiting .title {
    color: var(--ink);
  }
  @media (prefers-reduced-motion: reduce) {
    svg {
      animation: none;
    }
  }
</style>
