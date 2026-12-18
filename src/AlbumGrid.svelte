<script lang="ts">
  import Skeleton from './Skeleton.svelte';
  import Busy from './Busy.svelte';
  import { likeFx } from './lib/likeFx';
  import { artistNames, isCompilation, splitCredits } from './lib/credits';
  import { onMount, tick, untrack } from 'svelte';
  import { glide, fadeThrough, revealCollection, albumSpaceBefore, albumIndexAt } from './lib/collectionScroll';
  import Thumbnail from './Thumbnail.svelte';
  import Icon from './Icon.svelte';
  import StarRating from './StarRating.svelte';
  import { lib } from './lib/library/store.svelte';
  import { rate } from './lib/library/playback';
  import { menuUnder } from './lib/menuUnder';
  import { albumSide } from './lib/albumSide';
  import { albumColor, knownColor } from './lib/albumColor';
  import { NOTCH, unfold } from './lib/albumTransition';
  import { largestCachedArtwork } from './lib/thumbnails';
  import { appearance } from './lib/appearance.svelte';
  import { AlbumScores, popularTracks, warmScores } from './lib/popularity.svelte';
  import TrackPopularity from './TrackPopularity.svelte';
  import { albumDr, duration, suspectLabels, type Group, type Page, type DiscBoundary } from './lib/types';
  let {
    movingWindow = false,
    following = false,
    size = 130,
    padding = 12,
    artworkMode = 'below',
    groups,
    expanded,
    inline,
    loading,
    error,
    offset,
    currentId,
    playingAlbum = null,
    ontheater,
    disabled,
    onexpand,
    onclose,
    onplay,
    onlike,
    onpage,
    oncolumns,
  }: {
    movingWindow?: boolean;
    // The list is jumping to the playing track behind a fade: the library places it, so the grid neither holds nor reveals.
    following?: boolean;
    size?: number;
    padding?: number;
    artworkMode?: 'artwork' | 'below' | 'overlay';
    groups: Group[];
    expanded: string | null;
    inline: Page | null;
    loading: boolean;
    error: string;
    offset: number;
    currentId: number | null;
    // The playing track's album: its open cover opens Theater, growing from the cover (`from`).
    playingAlbum?: string | null;
    ontheater?: (from: HTMLElement | null) => void;
    disabled: boolean;
    onexpand: (g: Group, at?: number) => void;
    onclose: () => void;
    onplay: (g: Group, id?: number) => void;
    onlike: (id: number, liked: boolean) => void;
    onpage: (g: Group, at: number) => void;
    // The library sizes its spacers and aligns its windows to whole rows of this many columns.
    oncolumns?: (columns: number) => void;
  } = $props();
  const inlineReady = $derived(!!inline);
  // Keep the previous album's tracks on screen (dimmed) while the next album loads, so the open band doesn't collapse and regrow.
  let shown = $state.raw<Page | null>(null);
  // Worst rip-log verdict among the loaded tracks (0 when none has a log).
  const rip = $derived(Math.max(0, ...(shown?.tracks.map((t) => t.rip) ?? [])));
  // DR (rounded mean of measured tracks) and every signal-check hint among the loaded tracks.
  const dr = $derived(albumDr(shown?.tracks ?? []));
  const suspect = $derived(suspectLabels((shown?.tracks ?? []).reduce((flags, t) => flags | t.suspect, 0)));
  $effect(() => {
    if (!expanded) shown = null;
    else if (inline) shown = inline;
  });
  const stale = $derived(!!shown && !inline);
  // Track popularity: asked for with the tracks, then read again when the library changes, since an edit can change the match.
  const scores = new AlbumScores();
  const bars = $derived(popularTracks.style === 'bars');
  const revision = $derived(inline?.revision);
  $effect(() => {
    void popularTracks.changes;
    if (!expanded || revision === undefined) return;
    return scores.load(expanded);
  });
  $effect.pre(() => {
    if (expanded) warmScores(expanded);
  });
  // Credit shown dimmed in square brackets beside a track title: every track's artists on a compilation, otherwise only
  // those who aren't the album artist.
  function credit(album: Group, artist: string, albumArtist: string) {
    if (isCompilation(album.key)) return artistNames(artist).join(', ');
    if (!artistNames(albumArtist).length) return '';
    return splitCredits(artist, albumArtist).guests.join(', ');
  }
  const selectedArtKey = $derived(groups.find((group) => group.key === expanded)?.artKey);
  // With the band set to theme colours the cover's colour is never fetched, so the band falls back to the theme's panel.
  const bandKey = $derived(appearance.albumBandColor === 'theme' ? null : (selectedArtKey ?? null));
  // A colour that was not here yet when its album opened: the band blends to it. Never carried over to another album.
  let late = $state.raw<{ key: string; color: string | null } | null>(null);
  const palette = $derived(!bandKey ? null : late?.key === bandKey ? late.color : (knownColor(bandKey) ?? null));
  // Under the Album colours theme the band follows that theme's forced light/dark instead of its own artwork surface.
  let albumTheme = $state(document.documentElement.dataset.theme === 'album');
  onMount(() => {
    const watch = new MutationObserver(() => (albumTheme = document.documentElement.dataset.theme === 'album'));
    watch.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
    return () => watch.disconnect();
  });
  // Strong artwork-coloured surface with whichever of white/near-black reads best on it.
  const bandTone = $derived.by(() => {
    if (albumTheme) return null;
    const m = palette?.trim().match(/^#([0-9a-f]{6})$/i);
    if (!m) return null;
    const [r, g, b] = [0, 2, 4].map((i) => parseInt(m[1].slice(i, i + 2), 16));
    const lin = (c: number) => ((c /= 255) <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
    const lum = 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
    return { light: lum > 0.179 };
  });
  $effect.pre(() => {
    const key = bandKey;
    late = null;
    if (!key || knownColor(key) !== undefined) return;
    let alive = true;
    albumColor(key)
      .then((color) => {
        if (alive) late = { key, color };
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  });
  // Ahead of the click, so the colour and the popularity are here when the album opens.
  function warm(g: Group) {
    if (g.key !== expanded) warmScores(g.key);
    if (g.artKey && appearance.albumBandColor !== 'theme') albumColor(g.artKey).catch(() => {});
  }
  let grid: HTMLDivElement;
  let width = $state(900);
  let reduced = $state(false);
  let portrait = $state(false);
  // Where the rows below a closing band start, until it is gone.
  let closingAfter = $state(-1);
  // Closing behind a fade: the band goes at once instead of folding shut.
  let fading = $state(false);
  // The band appears or goes at once, without its opening and closing motion.
  const still = $derived(reduced || movingWindow || fading);
  // A continuous full-height list with at most 150 native rows retained.
  function autoTracks(
    node: HTMLElement,
    initial: {
      album: Group;
      offset: number;
      total: number;
      loaded: number;
      loading: boolean;
      error: string;
      discs: DiscBoundary[];
    }
  ) {
    let state = initial;
    let frame = 0;
    const scroller = node.closest<HTMLElement>('.results')!;
    const pump = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        if (glide.active || state.loading || state.error || state.total <= 150) return;
        const bounds = node.getBoundingClientRect(),
          viewport = scroller.getBoundingClientRect();
        if (bounds.bottom < viewport.top || bounds.top > viewport.bottom) return;
        const scale = node.getBoundingClientRect().height / Math.max(1, node.offsetHeight);
        const first = albumIndexAt((viewport.top - bounds.top) / scale, state.total, state.discs);
        const last = albumIndexAt((viewport.bottom - bounds.top) / scale, state.total, state.discs);
        if (first < state.offset || last >= state.offset + state.loaded)
          onpage(state.album, Math.min(first, state.total - 1));
      });
    };
    scroller.addEventListener('scroll', pump, { passive: true });
    const observer = new ResizeObserver(pump);
    observer.observe(scroller);
    observer.observe(node);
    pump();
    return {
      update(next: typeof initial) {
        state = next;
        pump();
      },
      destroy() {
        cancelAnimationFrame(frame);
        scroller.removeEventListener('scroll', pump);
        observer.disconnect();
      },
    };
  }
  const columns = $derived(Math.max(1, Math.floor((width + padding) / (size + padding))));
  $effect(() => oncolumns?.(columns));
  const selected = $derived(groups.findIndex((g) => g.key === expanded));
  // Switching straight to another open album reflows the grid once. Keep the clicked cover where it was under the pointer,
  // then play the change as one motion: the old band folds shut where it was, the new one unfolds under the click, and
  // the covers in between glide to their new rows.
  type Switch = {
    key: string;
    previous: string;
    view: string;
    covers: Map<string, number>;
    band: DOMRect;
    ghost: HTMLElement;
  };
  let pending: Switch | null = null;
  let prevOpen: string | null = untrack(() => expanded);
  $effect.pre(() => {
    const key = expanded;
    const previous = prevOpen;
    prevOpen = key;
    pending = null;
    const band = grid?.querySelector<HTMLElement>('.album-band');
    // Following playback, nothing was clicked: holding the old cover in place would undo the jump to the new track.
    if (!key || !previous || key === previous || !band || untrack(() => following)) return;
    const covers = new Map<string, number>();
    for (const cover of grid.querySelectorAll<HTMLElement>('.album-cover'))
      covers.set(cover.dataset.key!, cover.getBoundingClientRect().top);
    if (!covers.has(key) || !covers.has(previous)) return;
    const view = untrack(() => `${columns}:${artworkMode}`);
    pending = {
      key,
      previous,
      view,
      covers,
      band: band.getBoundingClientRect(),
      ghost: band.cloneNode(true) as HTMLElement,
    };
  });
  $effect(() => {
    if (!expanded || pending?.key !== expanded) return;
    const change = pending;
    pending = null;
    // The band rows and stale tracks settle in their own effects; the frame callback runs after them and before paint.
    requestAnimationFrame(() => switchAlbum(change));
  });
  function switchAlbum(change: Switch) {
    const scroller = grid?.closest<HTMLElement>('.results');
    const band = grid?.querySelector<HTMLElement>('.album-band');
    if (!scroller || !band || expanded !== change.key) return;
    const covers = new Map<string, HTMLElement>();
    for (const cover of grid.querySelectorAll<HTMLElement>('.album-cover')) covers.set(cover.dataset.key!, cover);
    const clicked = covers.get(change.key);
    if (!clicked) return;
    const scale = scroller.getBoundingClientRect().height / Math.max(1, scroller.clientHeight);
    const moved = clicked.getBoundingClientRect().top - change.covers.get(change.key)!;
    if (Math.abs(moved) > 0.5) scroller.scrollTop += moved / scale;
    if (reduced || `${columns}:${artworkMode}` !== change.view) return;
    const timing = { duration: 240, easing: 'cubic-bezier(0.3, 0.7, 0.2, 1)' };
    const index = (key: string) => groups.findIndex((g) => g.key === key);
    const sameRow = Math.floor(index(change.previous) / columns) === Math.floor(index(change.key) / columns);
    // How far the two albums' rows travel, measured before the covers start moving: an animated cover still reads as
    // where it came from.
    const lift = covers.get(change.previous)!.getBoundingClientRect().top - change.covers.get(change.previous)!;
    const residual = clicked.getBoundingClientRect().top - change.covers.get(change.key)!;
    const view = scroller.getBoundingClientRect();
    const seen = (top: number, height: number) => top + height > view.top && top < view.bottom;
    for (const [key, cover] of covers) {
      const rect = cover.getBoundingClientRect();
      const dy = change.covers.get(key)! - rect.top;
      if (Math.abs(dy) < 0.5 || !(seen(rect.top, rect.height) || seen(rect.top + dy, rect.height))) continue;
      cover.animate([{ transform: `translateY(${dy / scale}px)` }, { transform: 'none' }], timing);
    }
    const box = grid.getBoundingClientRect();
    const grown = band.offsetHeight - change.band.height / scale;
    // A still copy of the old band, over the new one: both are whole from the start, so nothing of the two mixes.
    const ghost = change.ghost;
    for (const image of ghost.querySelectorAll('img')) image.decoding = 'sync';
    ghost.removeAttribute('id');
    ghost.setAttribute('aria-hidden', 'true');
    ghost.inert = true;
    Object.assign(ghost.style, {
      position: 'absolute',
      gridArea: 'auto',
      boxSizing: 'border-box',
      margin: '0',
      pointerEvents: 'none',
      left: `${(change.band.left - box.left) / scale}px`,
      top: `${(change.band.top - box.top) / scale}px`,
      width: `${change.band.width / scale}px`,
      height: `${change.band.height / scale}px`,
    });
    grid.append(ghost);
    const clip = (bottom: string) => `inset(${-NOTCH}px 0 ${bottom} 0)`;
    // Same row: the old band dissolves into the new one while their lower edge moves to its new place. Otherwise the
    // new band opens down from the clicked row, its lower edge travelling with the covers below it, and the old one
    // closes where it was, riding with the row above it.
    band.animate(
      [
        {
          transform: sameRow ? 'none' : `translateY(${-residual / scale}px)`,
          clipPath: clip(sameRow ? `${Math.max(0, grown)}px` : '100%'),
        },
        { transform: 'none', clipPath: clip('0px') },
      ],
      timing
    );
    const fold = ghost.animate(
      [
        { transform: 'none', clipPath: clip('0px'), opacity: 1 },
        {
          transform: sameRow ? 'none' : `translateY(${lift / scale}px)`,
          clipPath: clip(sameRow ? `${Math.max(0, -grown)}px` : '100%'),
          opacity: 0,
        },
      ],
      timing
    );
    fold.onfinish = fold.oncancel = () => ghost.remove();
  }
  const after = $derived(
    selected < 0 ? -1 : Math.min(groups.length - 1, Math.floor(selected / columns) * columns + columns - 1)
  );
  $effect(() => {
    if (selected >= 0) closingAfter = after;
  });
  // The last tile above the open band. Derived, so a window swap lays every row out at once, before the library holds
  // the view still against it; an album that left with its rows has no band to close.
  const layoutAfter = $derived(selected >= 0 ? after : movingWindow ? -1 : closingAfter);
  let lastReveal = '';
  let lastView = '';
  let lastOpen: string | null = null;
  let switching = false;
  // Remounted with the album already open (returning from another tab): the parent restores the scroll, so don't reveal again.
  let remounted = untrack(() => (inline ? expanded : null));
  const settle = setTimeout(() => (remounted = null), 1000);
  onMount(() => () => clearTimeout(settle));
  $effect(() => {
    const reveal = `${expanded}:${columns}:${artworkMode}`;
    if (!expanded) lastReveal = '';
    if (remounted !== null) {
      if (expanded === remounted) {
        lastReveal = reveal;
        return;
      }
      remounted = null;
    }
    // Switching straight from one open album to another: the clicked cover is held in place and the band opens under it,
    // so don't glide away. Only nudge if the band's header would be off-screen. Latched until the tracks arrive.
    const view = `${columns}:${artworkMode}`;
    if (expanded !== lastOpen) switching = lastOpen !== null && expanded !== null && view === lastView;
    else if (view !== lastView) switching = false;
    lastOpen = expanded;
    lastView = view;
    // Automatic window replacement must preserve the reader's scroll position.
    const ready = inlineReady;
    if (!ready || selected < 0 || reveal === lastReveal) return;
    lastReveal = reveal;
    // A second, later reveal here would glide against the jump that is already placing the playing track.
    if (untrack(() => following)) return;
    const timer = setTimeout(
      () => {
        const cover = grid.querySelector<HTMLElement>('.album-cover.expanded');
        const band = grid.querySelector<HTMLElement>('.album-band');
        const track = grid.querySelector<HTMLElement>('.album-track.playing');
        if (switching)
          revealCollection(band?.querySelector<HTMLElement>('.album-heading') ?? band, null, { nudge: true });
        else revealCollection(track ?? band, track ? null : cover, { start: !track });
      },
      // Opening, the band is at its full size at once, so the view moves with it. A switch is still gliding.
      reduced || !switching ? 0 : 280
    );
    const scroller = grid.closest('.results');
    const cancel = () => clearTimeout(timer);
    scroller?.addEventListener('wheel', cancel, { passive: true });
    scroller?.addEventListener('pointerdown', cancel, { passive: true });
    scroller?.addEventListener('touchstart', cancel, { passive: true });
    return () => {
      clearTimeout(timer);
      scroller?.removeEventListener('wheel', cancel);
      scroller?.removeEventListener('pointerdown', cancel);
      scroller?.removeEventListener('touchstart', cancel);
    };
  });
  onMount(() => {
    const orient = () => (portrait = innerHeight > innerWidth);
    orient();
    window.addEventListener('resize', orient);
    const motion = matchMedia('(prefers-reduced-motion: reduce)');
    reduced = motion.matches;
    const change = () => (reduced = motion.matches);
    motion.addEventListener('change', change);
    const observer = new ResizeObserver((entries) => (width = entries[0].contentRect.width));
    observer.observe(grid);
    return () => {
      observer.disconnect();
      motion.removeEventListener('change', change);
      window.removeEventListener('resize', orient);
    };
  });
  // The image the clicked tile already shows, lent to the open band's artwork until its own larger size loads.
  let seed = $state<{ key: string; url: string } | null>(null);
  const tileFor = (key: string | null) =>
    Array.from(grid.querySelectorAll<HTMLElement>('.album-cover')).find((b) => b.dataset.key === key);
  const bandArt = () => grid?.querySelector<HTMLElement>('.album-band .expanded-art');
  function seedFrom(g: Group) {
    const img = tileFor(g.key)?.querySelector<HTMLImageElement>('.cover img');
    const url = (g.artKey && largestCachedArtwork(g.artKey)) || img?.currentSrc;
    seed = url ? { key: g.key, url } : null;
  }
  async function open(g: Group) {
    warm(g);
    // Clicking the open album again closes it, so its artwork needs no stand-in.
    if (expanded !== g.key) seedFrom(g);
    onexpand(g);
    await tick();
    // By key, not `.expanded`: a switch commits only once the tracks arrive.
    Array.from(grid.querySelectorAll<HTMLButtonElement>('.album-cover'))
      .find((b) => b.dataset.key === g.key)
      ?.focus({ preventScroll: true });
  }
  async function close() {
    const key = expanded;
    // Deep inside, the album's tile is far off screen: fade to it rather than fold the band across a jumping list.
    if (grid.querySelector<HTMLElement>('.album-band')?.dataset.past === 'true') return closeFar(key);
    onclose();
    await tick();
    const cover = Array.from(grid.querySelectorAll<HTMLButtonElement>('.album-cover')).find(
      (b) => b.dataset.key === key
    );
    cover?.focus({ preventScroll: true });
  }
  async function closeFar(key: string | null) {
    fading = true;
    try {
      await fadeThrough(grid.closest<HTMLElement>('.results'), async () => {
        onclose();
        await tick();
        // The band leaves and the rows below it close up before the tile is placed.
        await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        const tile = tileFor(key) ?? null;
        tile?.focus({ preventScroll: true });
        revealCollection(tile, null, { instant: true });
      });
    } finally {
      fading = false;
    }
    if (reduced) return;
    // Point out where the album went.
    tileFor(key)
      ?.querySelector<HTMLElement>('.cover')
      ?.animate(
        [
          { boxShadow: '0 0 0 3px var(--accent)' },
          { boxShadow: '0 0 0 3px var(--accent)', offset: 0.4 },
          { boxShadow: '0 0 0 3px transparent' },
        ],
        { duration: 900, easing: 'ease-out' }
      );
  }
  async function closed() {
    if (selected < 0) closingAfter = -1;
    // Still open, its row only left the loaded window: the library keeps its place, and nothing should move.
    if (expanded !== null) return;
    await tick();
    revealCollection(
      document.activeElement instanceof HTMLElement && grid.contains(document.activeElement)
        ? document.activeElement
        : null
    );
  }
  function key(event: KeyboardEvent) {
    if (event.defaultPrevented || document.querySelector('dialog[open]')) return;
    if (event.key === 'Escape' && expanded) {
      event.preventDefault();
      void close();
    }
  }
</script>

<svelte:window onkeydown={key} />

<div
  class="album-grid"
  data-artwork-mode={artworkMode}
  bind:this={grid}
  style:gap={`${padding}px`}
  style:padding={`${padding}px`}
  style:grid-template-columns={`repeat(${columns},minmax(0,1fr))`}
>
  {#each groups as group, i (group.key)}
    <button
      style:grid-row={Math.floor(i / columns) + 1 + (layoutAfter >= 0 && i > layoutAfter ? 1 : 0)}
      style:grid-column={(i % columns) + 1}
      class="album-cover"
      class:expanded={expanded === group.key}
      class:below={layoutAfter >= 0 && i > layoutAfter}
      data-key={group.key}
      aria-expanded={expanded === group.key}
      aria-controls={expanded === group.key ? 'album-tracks' : undefined}
      title={`${group.label}  /  ${group.detail}`}
      data-tip-clipped="strong, small"
      aria-label={`Expand ${group.label}  /  ${group.detail}`}
      {disabled}
      onpointerdown={() => warm(group)}
      onfocus={() => warm(group)}
      onclick={() => open(group)}
    >
      <Thumbnail artKey={group.artKey} label={group.label} /><span class="album-caption">
        <strong>{group.label}</strong><small>{group.artist ?? group.detail}</small>
      </span>
    </button>
    <div
      class="album-play"
      class:below={layoutAfter >= 0 && i > layoutAfter}
      style:grid-row={Math.floor(i / columns) + 1 + (layoutAfter >= 0 && i > layoutAfter ? 1 : 0)}
      style:grid-column={(i % columns) + 1}
    >
      <button aria-label={`Play ${group.label}`} title={`Play ${group.label}`} {disabled} onclick={() => onplay(group)}>
        <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true">
          <path d="M8 5v14l11-7z" fill="currentColor" />
        </svg>
      </button>
    </div>
  {/each}
  {#if selected >= 0}
    {@const album = groups[selected]}
    <section
      use:albumSide
      transition:unfold={{ still, gap: padding }}
      onoutroend={closed}
      style:grid-row={Math.floor(selected / columns) + 2}
      id="album-tracks"
      class="album-band"
      class:compact={portrait}
      class:late={!!late}
      style:--notch-col={selected % columns}
      style:--notch-cols={columns}
      style:--notch-gap={`${padding}px`}
      style:--album-color={palette ?? 'var(--panel)'}
      style:--album-surface={bandTone ? palette : undefined}
      style:--album-ink={bandTone ? (bandTone.light ? '#12121a' : '#ffffff') : undefined}
      data-palette={palette}
      aria-label={`${album.label} tracks`}
    >
      <div class="band-glow" aria-hidden="true"><Thumbnail artKey={album.artKey} label={album.label} /></div>
      <div class="album-summary">
        <div class="album-side">
          <div class="expanded-art" data-theater-cover={ontheater && playingAlbum === album.key ? '' : undefined}>
            <Thumbnail artKey={album.artKey} label={album.label} seed={seed?.key === album.key ? seed.url : null} />
            {#if ontheater && playingAlbum === album.key}<button
                class="open-theater"
                aria-label="Open Theater view"
                title="Theater (Ctrl+3)"
                onclick={() => ontheater(bandArt() ?? null)}
              >
                <span><Icon name="expand" size={16} /></span>
              </button>{/if}
          </div>
          <div class="art-reflection" aria-hidden="true"><Thumbnail artKey={album.artKey} label={album.label} /></div>
        </div>
      </div>
      <div class="album-tracks">
        <!-- Stands in for the heading once it has scrolled away; the tracks fade out before they reach it. -->
        <div class="album-bar">
          <div>
            <!-- One line, so a long title cuts off cleanly and takes the artist with it. -->
            <strong aria-hidden="true" title={album.label}>
              {album.label}<span>{album.artist ?? album.detail}</span>
            </strong>
            <button class="close-album" aria-label="Close album tracks" onclick={close}>×</button>
          </div>
        </div>
        <header class="album-heading">
          <div class="album-copy">
            <h2>{album.label}</h2>
            {#if album.artist && !isCompilation(album.key)}<p>
                <button
                  class="album-artist"
                  data-side="artist"
                  data-label={album.artist}
                  title={`${album.artist}: show, play or follow`}
                  aria-haspopup="menu"
                  onclick={menuUnder}
                >
                  {album.artist}
                </button>
              </p>{:else}<p title={album.detail}>{album.artist ?? album.detail}</p>{/if}
            <small>
              {#if album.year}{album.year}<span aria-hidden="true"> · </span>{/if}{album.count}
              {album.count === 1 ? 'track' : 'tracks'}{#if shown?.discLayout && shown.discLayout.length > 1}<span
                  aria-hidden="true"
                >
                  ·
                </span>{shown.discLayout.length} discs{/if}{#if rip === 1}<span aria-hidden="true"> · </span><span
                  class="rip good"
                  title="From the EAC/XLD rip log beside the files. A track's details show the full summary."
                >
                  AccurateRip verified
                </span>{/if}{#if dr !== null}<span aria-hidden="true"> · </span><span
                  title="Dynamic range (DR meter method): the mean of the measured tracks. Higher means less compressed."
                >
                  DR{dr}
                </span>{/if}{#if suspect.length}<span aria-hidden="true"> · </span><span
                  class="rip bad"
                  title="A signal check on the decoded audio: a hint to review, not proof. A track's details say more."
                >
                  {suspect.join(', ')}
                </span>{/if}
            </small>
          </div>
          <button class="close-album" aria-label="Close album tracks" onclick={close}>×</button>
        </header>
        <!-- At the tracks' own height, so the band unfolds to its final size before they arrive. -->
        {#if loading && !shown}<div style:min-height={`${albumSpaceBefore(album.count, [])}px`}>
            <Skeleton count={Math.min(album.count, 8)} label="Loading tracks" />
          </div>{:else if shown}
          <div
            class="track-rows"
            class:stale
            class:flames={popularTracks.on && !bars}
            class:bars={popularTracks.on && bars}
            aria-busy={stale}
            role="list"
            aria-label="Album tracks"
            use:autoTracks={{
              album,
              offset,
              total: shown.total,
              loaded: shown.tracks.length,
              loading,
              error,
              discs: shown.discLayout ?? [],
            }}
          >
            <div aria-hidden="true" style:height={`${albumSpaceBefore(offset, shown.discLayout ?? [])}px`}></div>
            {#each shown.tracks as track, i (track.id)}{@const boundary = shown.discLayout?.find(
                (d) => d.offset === offset + i
              )}{@const by = credit(album, track.artist, track.albumArtist)}{#if boundary}<div
                  class="disc-heading"
                  class:first-disc={boundary.offset === 0}
                  role="heading"
                  aria-level="3"
                  data-disc={boundary.disc}
                >
                  {boundary.disc ? `Disc ${boundary.disc}` : 'Unnumbered tracks'}
                </div>{/if}
              <div
                class="album-track"
                role="listitem"
                aria-setsize={shown.total}
                aria-posinset={offset + i + 1}
                data-track-id={track.id}
                class:playing={track.id === currentId}
                class:with-stars={lib.starRatings}
                aria-current={track.id === currentId ? 'true' : undefined}
              >
                <span class="track-number">
                  {track.id === currentId ? '♪' : `${track.disc > 1 ? `${track.disc}.` : ''}${track.track || '—'}`}
                </span><button
                  class="track-name"
                  title={by ? `Play ${track.title} by ${artistNames(track.artist).join(', ')}` : `Play ${track.title}`}
                  aria-label={by ? `${track.title}, ${by}` : undefined}
                  {disabled}
                  onclick={() => onplay(album, track.id)}
                >
                  <span class="track-title">{track.title}</span>{#if by}<span class="track-by">[{by}]</span>{/if}
                </button>{#if popularTracks.on}<TrackPopularity
                    score={scores.byTrack.get(track.id)}
                    {bars}
                    arriving={scores.arriving}
                    order={i}
                  />{/if}{#if lib.starRatings}<StarRating
                    class="track-stars"
                    value={track.rating}
                    size={12}
                    focusable={false}
                    label={`Rate ${track.title}`}
                    onchange={(n) => void rate(track.id, n)}
                  />{/if}<button
                  class="track-like"
                  aria-label={`${track.favorite ? 'Unlike' : 'Like'} ${track.title}`}
                  aria-pressed={track.favorite}
                  {disabled}
                  onclick={(event) => {
                    if (!track.favorite) likeFx(event.currentTarget, '.album-track', '.expanded-art');
                    onlike(track.id, !track.favorite);
                  }}
                >
                  {track.favorite ? '♥' : '♡'}
                </button><span class="track-duration">{duration(track.duration)}</span>
              </div>{/each}
            <div
              aria-hidden="true"
              style:height={`${Math.max(0, albumSpaceBefore(shown.total, shown.discLayout ?? []) - albumSpaceBefore(offset + shown.tracks.length, shown.discLayout ?? []))}px`}
            ></div>
          </div>
          {#if error}<p role="alert">{error}</p>
            <button onclick={() => onpage(album, offset)}>Retry</button>{/if}
          {#if loading && !stale}<Busy size="small" label="Loading more tracks" />{/if}
        {:else if error}<p role="alert">{error}</p>
          <button onclick={() => onpage(album, offset)}>Retry</button>{/if}
      </div>
    </section>
  {/if}
</div>

<style>
  .disc-heading {
    height: 44px;
    padding-top: 20px;
    display: flex;
    align-items: center;
    font-size: 11px;
    font-weight: 600;
    color: var(--album-muted);
  }
  .disc-heading.first-disc {
    height: 24px;
    padding-top: 0;
  }
  .album-grid {
    position: relative;
    display: grid;
    gap: 14px 10px;
    padding: 14px;
    align-items: start;
  }
  .album-cover {
    padding: 0;
    background: transparent;
    text-align: left;
    min-width: 0;
    border: 0;
  }
  .album-cover :global(.cover) {
    width: 100%;
    height: auto;
    aspect-ratio: 1;
    border: 0;
    border-radius: var(--artwork-radius, 3%);
  }
  .album-cover :global(.cover) {
    transition:
      transform 0.2s ease,
      box-shadow 0.2s ease;
  }
  .album-cover.expanded :global(.cover) {
    transform: translateY(-2px) scale(1.02);
    box-shadow: 0 8px 22px color-mix(in srgb, #000 40%, transparent);
  }
  /* The rows under an album that is opening or closing (lib/albumTransition.ts). */
  .below {
    translate: var(--fold, none);
  }
  .album-cover.expanded strong {
    color: var(--accent);
  }
  .album-play {
    box-sizing: border-box;
    width: 100%;
    justify-self: stretch;
    align-self: start;
    aspect-ratio: 1;
    min-width: 0;
    display: flex;
    align-items: flex-end;
    justify-content: flex-end;
    padding: 8px;
    pointer-events: none;
    z-index: 1;
  }
  .album-play button {
    pointer-events: auto;
    width: 38px;
    height: 38px;
    padding: 0;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent, #fff);
    box-shadow: 0 4px 12px color-mix(in srgb, #000 40%, transparent);
    opacity: 0;
    transform: translateY(6px);
    transition:
      opacity 0.15s ease,
      transform 0.15s ease;
  }
  .album-cover:hover + .album-play button,
  .album-play button:hover,
  .album-play button:focus-visible {
    opacity: 1;
    transform: none;
  }
  .album-play button:hover {
    filter: brightness(1.1);
  }
  .album-cover strong {
    display: flex;
    justify-content: space-between;
    gap: 4px;
    font-size: 12px;
    font-weight: 500;
    margin-top: 4px;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .album-cover small {
    display: block;
    font-size: 11px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    margin-top: 2px;
  }
  .album-band {
    --album-surface: color-mix(in srgb, var(--album-color) 16%, var(--canvas));
    --album-ink: color-mix(in srgb, var(--ink) 96%, var(--album-color));
    --album-muted: color-mix(in srgb, var(--album-ink) 80%, var(--album-surface));
    --album-emphasis: color-mix(in srgb, var(--album-ink) 94%, var(--album-surface));
    --busy-color: var(--album-emphasis);
    grid-column: 1/-1;
    display: grid;
    grid-template-columns: clamp(120px, 30%, 340px) minmax(0, 1fr);
    gap: clamp(12px, 3%, 40px);
    padding: clamp(12px, 2.3vw, 28px);
    background:
      radial-gradient(ellipse at 0 0, color-mix(in srgb, #fff 8%, transparent), transparent 70%), var(--album-surface);
    color: var(--album-ink);
    --album-line: color-mix(in srgb, var(--album-color) 18%, var(--line));
    border-block: 1px solid var(--album-line);
    border-radius: 6px;
    position: relative;
  }
  /* The cover's colour came after the band opened: blend to it instead of flashing from the theme's. Only then, so a
     band never opens in the previous album's colour. */
  .album-band.late {
    transition:
      background-color 0.2s,
      border-color 0.2s;
  }
  .album-band.late:before,
  .album-band.late:after {
    transition: background-color 0.2s;
  }
  /* Notch pointing up at the selected cover, filled with the band's surface. */
  .album-band:before,
  .album-band:after {
    content: '';
    position: absolute;
    bottom: calc(100% + 1px);
    left: calc(
      (100% - (var(--notch-cols) - 1) * var(--notch-gap)) / var(--notch-cols) * (var(--notch-col) + 0.5) +
        var(--notch-col) * var(--notch-gap) - 10px
    );
    width: 20px;
    height: 10px;
    background: var(--album-line);
    clip-path: polygon(50% 0, 100% 100%, 0 100%);
    transition: left 0.2s ease;
    pointer-events: none;
  }
  /* A caption sits between the cover and the band: leave room so the notch clears the text. */
  [data-artwork-mode='below'] .album-band {
    margin-top: 10px;
  }
  /* Inner fill, inset so the band's 1px edge line continues up around the notch. */
  .album-band:after {
    bottom: 100%;
    left: calc(
      (100% - (var(--notch-cols) - 1) * var(--notch-gap)) / var(--notch-cols) * (var(--notch-col) + 0.5) +
        var(--notch-col) * var(--notch-gap) - 9px
    );
    width: 18px;
    height: 9px;
    background: var(--album-surface);
  }
  /* Ambient light from the cover: a heavily blurred copy glows out from behind the artwork and fades out before the
     tracklist, so the text keeps reading on the band's own surface. */
  .band-glow {
    position: absolute;
    inset: 0;
    overflow: hidden;
    border-radius: inherit;
    pointer-events: none;
    mask-image: linear-gradient(to right, #000 0, #000 18%, transparent 46%);
    opacity: 0.55;
  }
  .band-glow :global(.cover) {
    position: absolute;
    top: -12%;
    left: -8%;
    width: 56%;
    height: auto;
    aspect-ratio: 1;
    border: 0;
    border-radius: 0;
    background: none;
    filter: blur(56px) saturate(1.5);
  }
  .band-glow :global(.cover img) {
    object-fit: cover;
  }
  .album-summary,
  .album-tracks {
    position: relative;
    min-width: 0;
  }
  /* Its own height, not the row's: the reflection under the cover is sized from it. The compact header's height is set
     here, where both the header and the heading after it can read it. */
  .album-tracks {
    align-self: start;
    --bar-height: 76px;
  }
  .album-summary {
    align-self: stretch;
  }
  /* The cover stays in view beside a long tracklist and leaves with the end of the album. */
  .album-side {
    position: sticky;
    top: 16px;
  }
  /* Too low for the whole cover: it scrolls away as usual, and the compact header alone stays. */
  .album-band:global([data-short='true']) .album-side {
    position: static;
  }
  /* Sticks to the top of the collection while the tracks are in view, and the end of the album pushes it off. Its
     full height counts for that; the heading moves up under it so it adds no space. */
  .album-bar {
    position: sticky;
    top: 0;
    z-index: 2;
    height: var(--bar-height);
    pointer-events: none;
  }
  .album-bar + .album-heading {
    margin-top: calc(-1 * var(--bar-height));
  }
  /* Nothing is painted behind the text: the tracks themselves fade out before they reach it (see .track-rows), so
     the band shows through as it is. The text sits level with the stuck cover. It takes the pointer only once shown,
     so the faded rows under it can't be clicked by accident. */
  .album-bar > div {
    display: flex;
    align-items: center;
    gap: 10px;
    box-sizing: border-box;
    height: 38px;
    margin-inline: -8px;
    padding: 10px 8px 0 15px;
    visibility: hidden;
    transition: visibility 0.2s;
  }
  .album-bar > div > * {
    opacity: 0;
    transform: translateY(-4px);
    transition:
      opacity 0.2s,
      transform 0.2s;
  }
  .album-band:global([data-past='true']) .album-bar > div {
    visibility: visible;
    pointer-events: auto;
  }
  .album-band:global([data-past='true']) .album-bar > div > * {
    opacity: 1;
    transform: none;
  }
  /* The header comes in once the title is gone, while the artist and year may still show: they fade out with the
     title instead of showing through it. Still read by screen readers, and back while focused from the keyboard. */
  .album-band:global([data-past='true']) .album-copy:not(:has(:focus-visible)) {
    opacity: 0;
    pointer-events: none;
  }
  .album-bar strong {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 14px;
    font-weight: 600;
    letter-spacing: -0.01em;
  }
  .album-bar strong span {
    margin-left: 0.7em;
    font-size: 12px;
    font-weight: 400;
    letter-spacing: 0;
    color: var(--album-muted);
  }
  .album-bar .close-album {
    margin-left: auto;
  }
  /* Rows fade out on their way under the compact header. --fade-top is where the header sits, in the rows' own
     coordinates (albumSide keeps it current); far above them while the header rests at the top of the album. */
  .track-rows {
    mask-image: linear-gradient(
      to bottom,
      transparent calc(var(--fade-top, -1000px) + 40px),
      #000 calc(var(--fade-top, -1000px) + 72px)
    );
  }
  .track-rows.stale {
    opacity: 0.45;
    transition: opacity 0.15s;
    pointer-events: none;
  }
  .expanded-art {
    position: relative;
    z-index: 1;
    line-height: 0;
    border-radius: var(--artwork-radius, 3%);
    box-shadow:
      0 8px 24px #0002,
      0 1px 3px #0002;
  }
  .expanded-art :global(.cover),
  .art-reflection :global(.cover) {
    display: flex;
    width: 100%;
    height: auto;
    aspect-ratio: 1;
    border: 0;
    border-radius: var(--artwork-radius, 3%);
  }
  /* Only on the playing album's cover: the whole cover is the button, the icon in its corner shows on hover. */
  .open-theater {
    position: absolute;
    inset: 0;
    z-index: 1;
    display: flex;
    align-items: flex-end;
    justify-content: flex-end;
    padding: 10px;
    border: 0;
    border-radius: inherit;
    background: transparent;
    cursor: pointer;
  }
  .open-theater span {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: rgb(12 12 22 / 0.6);
    color: #fff;
    backdrop-filter: blur(6px);
    opacity: 0;
    transform: scale(0.9);
    transition:
      opacity 0.15s,
      transform 0.15s;
  }
  .open-theater:hover span,
  .open-theater:focus-visible span {
    opacity: 1;
    transform: none;
  }
  .expanded-art:after {
    content: '';
    position: absolute;
    inset: 0;
    pointer-events: none;
    border-radius: inherit;
    box-shadow: inset 0 0 0 1px #ffffff16;
  }
  /* Hangs below the stuck cover without taking room, so the cover follows the tracks to their real end. As that end
     comes up, albumSide cuts off what would reach past it (--reflection-shown) and fades the rest out. */
  .art-reflection {
    position: absolute;
    top: calc(100% + 12px);
    left: 0;
    width: 100%;
    height: var(--reflection-shown, var(--reflection-height, 0px));
    overflow: hidden;
    opacity: 0;
    pointer-events: none;
    mask-image: linear-gradient(to bottom, #000, transparent);
    transition: opacity 0.25s;
  }
  .art-reflection :global(.cover) {
    transform: scaleY(-1);
    border-radius: var(--artwork-radius, 3%);
    opacity: var(--reflection-fade, 1);
  }
  .album-band:global([data-reflection='true']) .art-reflection {
    opacity: 0.2;
  }
  .album-heading {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    margin: 0 0 20px;
  }
  .album-copy {
    min-width: 0;
    transition: opacity 0.2s;
  }
  .rip.good {
    color: var(--accent);
  }
  .rip.bad {
    color: var(--error);
  }
  .album-heading h2 {
    font-size: clamp(21px, 2.2vw, 29px);
    font-weight: 550;
    line-height: 1.2;
    letter-spacing: -0.035em;
    margin: 0 0 7px;
    text-wrap: balance;
    overflow-wrap: anywhere;
  }
  .album-heading p {
    font-size: 14px;
    line-height: 1.4;
    color: var(--album-emphasis);
    margin: 0 0 9px;
    overflow-wrap: anywhere;
  }
  .album-artist {
    display: inline;
    padding: 0;
    border: 0;
    background: transparent;
    font: inherit;
    color: inherit;
    text-align: left;
    cursor: pointer;
    text-decoration: underline transparent;
    text-underline-offset: 3px;
    transition: text-decoration-color 0.15s;
  }
  .album-artist:hover,
  .album-artist:focus-visible {
    text-decoration-color: currentColor;
  }
  .album-heading small {
    font-size: 11px;
    color: var(--album-muted);
    line-height: 1.5;
  }
  .album-heading small span {
    padding: 0 4px;
  }
  .close-album {
    flex: none;
    background: transparent;
    color: var(--album-muted);
    padding: 0;
    width: 28px;
    height: 28px;
    font-size: 22px;
    line-height: 1;
    border-radius: 50%;
  }
  .close-album:hover {
    background: color-mix(in srgb, var(--album-ink) 8%, transparent);
    color: var(--album-ink);
  }
  .album-track {
    display: grid;
    grid-template-columns: 28px minmax(0, 1fr) var(--popular-column,) var(--stars-column,) 28px 42px;
    align-items: center;
    gap: 10px;
    height: 35px;
    padding: 0 7px;
    border-radius: 4px;
    font-size: 12px;
    transition: background 0.15s;
  }
  .album-track > span {
    color: var(--album-muted);
    font-variant-numeric: tabular-nums;
    font-size: 11px;
  }
  .track-number {
    text-align: center;
  }
  .track-duration {
    text-align: right;
  }
  .album-track button {
    background: transparent;
    color: var(--album-ink);
    padding: 8px 0;
  }
  .album-track .track-name {
    display: flex;
    align-items: baseline;
    gap: 0.7em;
    min-width: 0;
    text-align: left;
    white-space: nowrap;
    line-height: 1.5;
    font-size: 12px;
  }
  .track-name > span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .track-title {
    flex: 0 1 auto;
  }
  /* The credit gives way first: it ellipsizes long before the title starts to. */
  .track-name .track-by {
    flex: 0 1000 auto;
    color: var(--album-muted);
    font-weight: 400;
    font-size: 11px;
  }
  .album-track:hover,
  .album-track:focus-within {
    background: color-mix(in srgb, var(--album-ink) 5%, transparent);
  }
  .album-track.playing {
    background: color-mix(in srgb, var(--album-ink) 14%, transparent);
  }
  .playing .track-name,
  .playing .track-number {
    color: var(--album-emphasis);
    font-weight: 600;
  }
  /* Star ratings on: a star column before the heart; empty stars show only on hover or focus, like the heart. */
  .album-track.with-stars {
    --stars-column: auto;
  }
  /* Track popularity, before the stars and heart. Every row keeps its room, so nothing moves when scores arrive. */
  .flames {
    --popular-column: 15px;
  }
  .bars {
    --popular-column: 56px;
  }
  /* In a narrow list the room goes to the titles instead, which the stars already squeeze. */
  .flames,
  .bars {
    container: rows / inline-size;
  }
  @container rows (width < 310px) {
    .album-track {
      --popular-column: ;
    }
    .album-track :global(:is(.popularity, .no-popularity)) {
      display: none;
    }
  }
  @container rows (width < 390px) {
    .with-stars {
      --popular-column: ;
    }
    .with-stars :global(:is(.popularity, .no-popularity)) {
      display: none;
    }
  }
  .album-track :global(.track-stars) {
    --accent: var(--album-emphasis);
    --muted: var(--album-muted);
  }
  .album-track :global(.track-stars .star:not(.on)) {
    opacity: 0;
  }
  .album-track:hover :global(.track-stars .star),
  .album-track:focus-within :global(.track-stars .star) {
    opacity: 1;
  }
  .album-track .track-like {
    font-size: 16px;
    padding: 4px;
    color: var(--album-muted);
    opacity: 0;
    transition: opacity 0.15s;
  }
  .album-track:hover .track-like,
  .album-track:focus-within .track-like,
  .album-track .track-like[aria-pressed='true'] {
    opacity: 1;
  }
  .album-track .track-like[aria-pressed='true'] {
    color: var(--album-emphasis);
  }
  .album-cover {
    position: relative;
    border-radius: 4px;
    transition:
      background 0.18s,
      box-shadow 0.18s;
  }
  .album-cover:hover {
    background: color-mix(in srgb, var(--accent) 5%, transparent);
  }
  .album-caption {
    display: block;
    padding: 0 3px 1px;
    min-width: 0;
  }
  .album-caption strong {
    display: block;
    text-overflow: ellipsis;
    position: relative;
  }
  [data-artwork-mode='artwork'] .album-caption {
    display: none;
  }
  [data-artwork-mode='overlay'] .album-cover {
    border-radius: var(--artwork-radius, 3%);
    overflow: hidden;
  }
  /* An inline cover leaves a text-baseline gap under it, where the caption would hang below the artwork. */
  [data-artwork-mode='overlay'] .album-cover :global(.cover) {
    display: flex;
  }
  /* The tile does the clipping. A rounded clip on the caption itself cuts its blur off from the cover behind it, and
     the 1px overhang keeps fractional tile widths from leaving an untinted sliver at the edges. */
  [data-artwork-mode='overlay'] .album-caption {
    position: absolute;
    bottom: -1px;
    left: -1px;
    right: -1px;
    padding: 30px 13px 11px;
    isolation: isolate;
    color: #fff;
    /* eased tint: stays dark behind the text, vanishes smoothly (no grey band on light art) */
    background: linear-gradient(
      to top,
      rgba(12, 12, 22, 0.78) 0,
      rgba(12, 12, 22, 0.7) 30%,
      rgba(12, 12, 22, 0.5) 52%,
      rgba(12, 12, 22, 0.28) 70%,
      rgba(12, 12, 22, 0.1) 86%,
      rgba(12, 12, 22, 0) 100%
    );
  }
  /* progressive blur: a light layer reaches higher, a strong layer covers the text up to the top of the title */
  [data-artwork-mode='overlay'] .album-caption:before,
  [data-artwork-mode='overlay'] .album-caption:after {
    content: '';
    position: absolute;
    inset: 0;
    z-index: -1;
  }
  [data-artwork-mode='overlay'] .album-caption:before {
    backdrop-filter: blur(5px);
    mask-image: linear-gradient(to top, #000 60%, transparent 100%);
  }
  [data-artwork-mode='overlay'] .album-caption:after {
    backdrop-filter: blur(16px);
    mask-image: linear-gradient(to top, #000 58%, transparent 88%);
  }
  [data-artwork-mode='overlay'] .album-caption small {
    color: #f0ecf6;
    text-shadow:
      0 1px 2px #000a,
      0 0 6px #0006;
  }
  [data-artwork-mode='overlay'] .album-caption strong {
    font-weight: 600;
    text-shadow:
      0 1px 2px #000a,
      0 0 8px #0006;
  }
  .album-band.compact {
    grid-template-columns: minmax(0, 1fr);
    gap: 24px;
    padding: 22px 18px;
  }
  .compact .album-summary {
    width: min(220px, 70%);
    justify-self: center;
    overflow: visible;
  }
  .compact .album-side {
    position: static;
  }
  .compact .art-reflection {
    display: none;
  }
  .compact .album-heading h2 {
    font-size: 23px;
  }
  .compact .album-track {
    gap: 7px;
    padding-inline: 2px;
  }
  @media (hover: none) {
    .album-track .track-like,
    .album-track :global(.track-stars .star) {
      opacity: 1;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .album-band.late,
    .album-band:before,
    .album-band:after,
    .art-reflection,
    .album-bar > div,
    .open-theater span,
    .album-bar > div > *,
    .album-track,
    .album-track .track-like {
      transition: none;
    }
  }
</style>
