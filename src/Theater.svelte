<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { fade, fly } from 'svelte/transition';
  import { artworkPalette, knownPalette, type RGB } from './lib/palette';
  import Thumbnail from './Thumbnail.svelte';
  import { readyArtwork, whenArtworkReady } from './lib/thumbnails';
  import { menuUnder } from './lib/menuUnder';
  import Icon from './Icon.svelte';
  import TheaterSpectrum from './TheaterSpectrum.svelte';
  import TheaterSmoke from './TheaterSmoke.svelte';
  import TheaterFx from './TheaterFx.svelte';
  import TheaterControls from './TheaterControls.svelte';
  import TheaterTune from './TheaterTune.svelte';
  import Lyrics from './Lyrics.svelte';
  import LyricsEmpty from './LyricsEmpty.svelte';
  import {
    fetchLyrics,
    lyricsView,
    peekLyrics,
    setLyricsOpen,
    setOnlineLyrics,
    type Lyrics as LyricsData,
  } from './lib/lyrics.svelte';
  import {
    loadFx,
    loadBlur,
    loadQueueMode,
    loadView,
    type EffectId,
    type QueueMode,
    type Tune,
    type View,
  } from './lib/theaterSettings';
  import { creditLine } from './lib/credits';
  import { driftAt } from './lib/theaterDrift';
  import { type Session, type QueuePage } from './lib/types';
  let {
    session,
    queue,
    busy = false,
    transport,
    onjump,
    position,
    onscrub,
    onseek,
    onscrubend,
    onlike,
    volume,
    onvolume,
    oneq,
    onclose,
  }: {
    oneq: () => void;
    session: Session | null;
    queue: QueuePage | null;
    busy?: boolean;
    transport: (kind: string, data?: Record<string, unknown>) => void;
    /** Play the track at this queue position. */
    onjump: (position: number) => void;
    position: number;
    onscrub: (seconds: number) => void;
    onseek: (seconds: number) => void;
    onscrubend: () => void;
    onlike: (id: number, liked: boolean) => void;
    volume: number;
    onvolume: (value: number) => void;
    onclose: () => void;
  } = $props();
  let idle = $state(false);
  // The effects start once the entry morph is done, so mounting them does not stall its first frames.
  let settled = $state(false);
  let showQueue = $state(false);
  let showTune = $state(false);
  const initial = loadFx();
  let fx = $state<EffectId>(initial.effect);
  let tunes = $state<Record<string, Tune>>(initial.tunes);
  const tune = $derived(tunes[fx]);
  $effect(() => {
    const saved = JSON.stringify({ effect: fx, tunes });
    try {
      localStorage.setItem('selecta.theaterFx2', saved);
    } catch {
      /* private mode: settings just last for this session */
    }
  });
  let blur = $state(loadBlur());
  $effect(() => {
    const saved = JSON.stringify(blur);
    try {
      localStorage.setItem('selecta.theaterBlur2', saved);
    } catch {
      /* private mode: settings just last for this session */
    }
  });
  let view = $state<View>(loadView());
  $effect(() => {
    const saved = JSON.stringify(view);
    try {
      localStorage.setItem('selecta.theaterView', saved);
    } catch {
      /* private mode: settings just last for this session */
    }
  });
  // With the controls pinned they (and the cursor) never hide, so the spectrum, which takes their place, never shows.
  const hidden = $derived(idle && view.controls === 'auto');
  // When the spectrum can never show, its row goes and the cover takes the room.
  const spectrumOn = $derived(view.spectrum && view.controls === 'auto');
  // While the spectrum options are being edited, the controls step aside and the spectrum shows as a live preview.
  let previewing = $state(false);
  const peek = $derived(previewing && spectrumOn);
  let queueMode = $state<QueueMode>(loadQueueMode());
  $effect(() => {
    const saved = JSON.stringify({ queueMode });
    try {
      localStorage.setItem('selecta.theaterLayout', saved);
    } catch {
      /* private mode: settings just last for this session */
    }
  });
  let width = $state(1200);
  // A docked queue needs room; on a narrow window it falls back to the drawer.
  const docked = $derived(queueMode === 'docked' && width >= 760);
  const queueOpen = $derived(docked || showQueue);
  // The Queue toggle is only needed for a drawer; a docked queue is always open.
  const queueToggle = $derived(!docked);
  const toggleQueue = () => ((showQueue = !showQueue), (showTune = false));
  const lyricsId = $derived(session?.preview ? 0 : (session?.current?.id ?? 0));
  // With lyrics on, a song that has none keeps the full cover and a quiet "No lyrics" line under the title
  // instead of an empty panel. Turning lyrics on (or opening Theater with them on) starts in the lyrics layout
  // unless the song is already known to have none; while the next song loads, the layout stays as it was.
  // Either way the first frame is the right layout, with no detour through the other one.
  let hasLyrics = $state(false);
  let wasOpen = false;
  let lyricsSynced = $state(true);
  let lyricsSource = $state('');
  let lyricsSearchable = $state(false);
  // "Find online…" opens a small card under the top-right buttons: what it turns on and what it sends.
  let askOnline = $state(false);
  let turningOn = $state(false);
  async function turnOnOnline() {
    turningOn = true;
    try {
      await setOnlineLyrics(true);
      askOnline = false;
      lyricsAttempt++;
    } catch {
      /* the card stays open */
    } finally {
      turningOn = false;
    }
  }
  let lyricsLoading = $state(false);
  let lyricsAttempt = $state(0);
  $effect(() => {
    const id = lyricsId;
    void lyricsAttempt;
    if (!lyricsView.open || id <= 0) {
      hasLyrics = false;
      lyricsLoading = false;
      wasOpen = false;
      return;
    }
    const apply = (l: LyricsData) => {
      hasLyrics = l.lines.length > 0;
      lyricsSynced = l.synced;
      lyricsSource = l.source;
      lyricsSearchable = l.searchable;
    };
    const ready = peekLyrics(id);
    if (!wasOpen && !ready) hasLyrics = true;
    wasOpen = true;
    if (ready) {
      apply(ready);
      lyricsLoading = false;
      return;
    }
    let active = true;
    lyricsLoading = true;
    fetchLyrics(id)
      .then((l) => active && apply(l))
      .catch(() => active && (hasLyrics = false))
      .finally(() => active && (lyricsLoading = false));
    return () => {
      active = false;
    };
  });
  const lyricsOn = $derived(lyricsView.open && hasLyrics);
  const lyricsHint = $derived(lyricsView.open && !hasLyrics && lyricsId > 0);
  // Timed lyrics show themselves by moving; untimed ones get one quiet word, with the details in its tooltip.
  const unsynced = $derived(lyricsOn && !lyricsSynced);
  const sourceName = (source: string) =>
    source === 'file' ? 'the .lrc file beside the track' : source === 'online' ? 'LRCLIB' : 'the track’s tags';
  // An open drawer takes its own column when there is room, so art and controls re-centre beside it.
  const side = $derived(docked || (queueOpen && width >= 900));
  let timer: ReturnType<typeof setTimeout> | undefined;
  let root: HTMLElement;
  const playing = $derived(!!session?.player.running && !session.player.paused);
  const locked = $derived(busy || !!session?.preview);
  // The artwork the cover, bleed and backdrop show. On a track change it moves to the new album only once that art is
  // decoded, so their cross-fades go from one picture to the next instead of through an empty frame.
  // Theater opens with the playing cover and its colours already in place: starting empty would cross-fade the blank
  // placeholder, blown up to the whole backdrop, into the cover.
  const entryArt = untrack(() => session?.current?.artKey ?? null);
  const entryImage = entryArt && readyArtwork(entryArt);
  let heldArt = $state<string | null>(entryArt);
  const seed = $derived(heldArt === entryArt ? entryImage : null);
  $effect(() => {
    const key = session?.current?.artKey ?? null;
    if (!key || !untrack(() => heldArt)) {
      heldArt = key;
      return;
    }
    return whenArtworkReady(key, Math.min(innerWidth - 84, innerHeight - 222), () => (heldArt = key));
  });
  // Album colours tint the controls, spectrum, light bloom and like badge; Theater's own neutral accent is the fallback.
  // They follow the held cover, not the track, so the old cover never sits in the new album's colours.
  let palette = $state<RGB[]>(untrack(() => (session?.preview ? [] : knownPalette(entryArt))));
  $effect(() => {
    const key = session?.preview ? null : heldArt;
    if (!key) {
      palette = [];
      return;
    }
    return artworkPalette(key, (p) => (palette = p));
  });
  // Text on the accent (play button) is dark or light by the album colour's luminance.
  const onArt = ([r, g, b]: RGB) => (0.2126 * r + 0.7152 * g + 0.0722 * b > 140 ? '#14131a' : '#fff');
  const tint = $derived(
    palette.length
      ? `--art-1:rgb(${palette[0].join(',')});--art-2:rgb(${palette[1].join(',')});--accent:var(--art-1);--on-accent:${onArt(palette[0])}`
      : '--art-1:var(--accent);--art-2:var(--accent)'
  );
  // Scroll over the volume control to nudge it, like the player bar.
  function volumeWheel(event: WheelEvent) {
    if (busy || event.ctrlKey || !event.deltaY) return;
    event.preventDefault();
    onvolume(volume - Math.sign(event.deltaY) * 2);
  }
  // Scrolling over the cover or background also sets volume; panels and controls keep their own scrolling.
  function stageWheel(event: WheelEvent) {
    if ((event.target as Element)?.closest?.('.tools, .tune, .online-card, .upcoming, .controls, .lyrics-pane')) return;
    volumeWheel(event);
  }
  // Double-click the cover or background to leave, like leaving full screen; panels and controls keep theirs.
  function stageDoubleClick(event: MouseEvent) {
    if (
      (event.target as Element)?.closest?.(
        '.drag-bar, .tools, .tune, .online-card, .upcoming, .controls, .lyrics-pane, .lyrics-hint, button, input'
      )
    )
      return;
    window.getSelection()?.removeAllRanges();
    onclose();
  }
  // kick: a hit just landed (decays in ~0.2 s); lift: how intense this section is compared with the rest of the song.
  // The effects read `live` every frame. CSS only uses --loud and --lift, on the halo, bleed and edge: they are set on
  // those alone (on the root they would restyle all of Theater, queue and lyrics included), rounded and only when
  // changed. An effect's frames carry the writes; without one they go out at most ~30 times a second (a trailing
  // write keeps the last value).
  const live = { bass: 0, mid: 0, high: 0, loud: 0, kick: 0, lift: 0, mood: 0.35, tension: 0, burst: 0, beat: 0 };
  let halo: HTMLElement, bleed: HTMLElement, edge: HTMLElement;
  let cssAt = 0,
    cssTimer = 0,
    cssLoud = '',
    cssLift = '';
  const writeCss = () => {
    cssTimer = 0;
    cssAt = performance.now();
    if (!halo || !bleed || !edge) return;
    const loud = live.loud.toFixed(2),
      lift = live.lift.toFixed(2);
    if (loud !== cssLoud) {
      cssLoud = loud;
      for (const node of [halo, bleed, edge]) node.style.setProperty('--loud', loud);
    }
    if (lift !== cssLift) {
      cssLift = lift;
      for (const node of [halo, bleed]) node.style.setProperty('--lift', lift);
    }
  };
  const reduce = matchMedia('(prefers-reduced-motion:reduce)').matches;
  let drift: HTMLElement, sheen: HTMLElement;
  let drifted = 0,
    frameAt = -Infinity;
  // The background effect drew a frame: move what changes slowly around it in the same one.
  const effectFrame = (now: number) => {
    if (!reduce) {
      drifted += Math.min(0.1, Math.max(0, (now - frameAt) / 1000));
      if (drift) drift.style.transform = driftAt(drifted);
    }
    frameAt = now;
    writeCss();
  };
  const levels = (l: typeof live) => {
    Object.assign(live, l);
    if (cssTimer || performance.now() - frameAt < 250) return;
    const wait = 33 - (performance.now() - cssAt);
    if (wait <= 0) writeCss();
    else cssTimer = window.setTimeout(writeCss, wait);
  };
  function wake() {
    idle = false;
    clearTimeout(timer);
    timer = setTimeout(() => {
      if (
        !root?.contains(document.activeElement) ||
        !(document.activeElement as HTMLElement)?.matches?.(':focus-visible')
      )
        idle = true;
    }, 3000);
  }
  // Liking the current track (from anywhere) plays a small reward: heart pop with a ring, and one glow on the cover.
  let pulse = $state(0);
  let seen = { id: -1, fav: false };
  $effect(() => {
    const cur = session?.preview ? null : session?.current;
    const id = cur?.id ?? -1;
    const fav = !!cur?.favorite;
    if (id === seen.id && fav && !seen.fav) pulse++;
    seen = { id, fav };
  });
  onMount(() => {
    wake();
    const settle = setTimeout(() => (settled = true), 420);
    // Glass sheen: one faint highlight sweeps across the cover now and then, like light on a framed print. It only
    // animates during the sweep; in between it rests outside the cover and costs nothing.
    const sweep = reduce
      ? undefined
      : setInterval(() => {
          sheen?.animate([{ transform: 'translateX(-78%)' }, { transform: 'translateX(18%)' }], {
            duration: 9600,
            easing: 'ease-in-out',
          });
        }, 32000);
    // Capture phase, like the queue panel, so Escape leaves Theater before the app sees it.
    const escape = (event: KeyboardEvent) => {
      const typing = (event.target as Element)?.closest?.('input,textarea,select,[contenteditable=true]');
      if (
        event.code === 'KeyL' &&
        !event.ctrlKey &&
        !event.altKey &&
        !event.metaKey &&
        !typing &&
        !document.querySelector('dialog[open],.context-menu')
      ) {
        event.preventDefault();
        setLyricsOpen(!lyricsView.open);
        wake();
      } else if (event.key === 'Escape' && !document.querySelector('dialog[open],.context-menu,.more-tray')) {
        event.preventDefault();
        event.stopImmediatePropagation();
        if (askOnline) askOnline = false;
        else if (showTune) showTune = false;
        else if (showQueue && !docked) showQueue = false;
        else onclose();
      } else wake();
    };
    document.addEventListener('keydown', escape, true);
    return () => {
      clearTimeout(settle);
      clearInterval(sweep);
      clearTimeout(timer);
      clearTimeout(cssTimer);
      document.removeEventListener('keydown', escape, true);
    };
  });
</script>

<svelte:window bind:innerWidth={width} />
<div
  bind:this={root}
  class="theater"
  class:docked
  class:side
  class:still={fx === 'none'}
  class:soft={blur >= 1}
  class:idle={hidden}
  class:no-spectrum={!spectrumOn}
  class:peek
  style={tint}
  style:--cover-scale={view.cover}
  style:--text-scale={view.text}
  style:--spectrum-scale={view.spectrumHeight}
  role="dialog"
  aria-label="Theater view"
  aria-modal="true"
  tabindex="-1"
  onpointermove={wake}
  onpointerdown={wake}
  onwheel={stageWheel}
  ondblclick={stageDoubleClick}
>
  <div class="backdrop" style:--blur="{blur}px" aria-hidden="true">
    <div bind:this={drift} class="drift">
      {#key heldArt}<div class="layer" in:fade={{ duration: 1200 }} out:fade={{ duration: 1200 }}>
          {#if session?.current}<Thumbnail artKey={heldArt} label={session.current.album} {seed} />{/if}
        </div>{/key}
    </div>
    {#key fx}{#if fx === 'none' || !settled}{:else if fx === 'smoke'}<TheaterSmoke
          {live}
          {palette}
          {playing}
          {...tune}
          onframe={effectFrame}
        />{:else}<TheaterFx kind={fx} {live} {palette} {playing} {...tune} onframe={effectFrame} />{/if}{/key}
  </div>
  <!-- The top edge works like the title bar: drag to move the window, double-click to maximize or restore. -->
  <div class="drag-bar" data-tauri-drag-region aria-hidden="true"></div>
  <div class="tools chrome">
    <button
      aria-label={lyricsView.open ? 'Hide lyrics' : 'Show lyrics'}
      aria-pressed={lyricsView.open}
      title="Lyrics (L)"
      onclick={() => setLyricsOpen(!lyricsView.open)}
    >
      <Icon name="lyrics" size={19} />
    </button>
    <button
      aria-label="Theater settings"
      aria-pressed={showTune}
      aria-expanded={showTune}
      title="Theater settings"
      onclick={() => ((showTune = !showTune), (showQueue = false), (askOnline = false))}
    >
      <Icon name="sliders" size={19} />
    </button>
  </div>
  {#if showTune}<TheaterTune
      bind:fx
      bind:tunes
      bind:blur
      bind:view
      bind:queueMode
      onqueuemode={() => (showQueue = false)}
      onpreview={(on) => (previewing = on)}
    />{/if}
  {#if askOnline}<div
      class="online-card"
      role="dialog"
      aria-labelledby="online-card-title"
      transition:fly={{ y: -6, duration: 180 }}
    >
      <h2 id="online-card-title">Find lyrics online</h2>
      <p>Selecta will ask LRCLIB (lrclib.net) for lyrics when a song has none, or none that follow the music.</p>
      <p class="sends">It sends each song’s artist, title, album and length. Nothing else, and no account.</p>
      <p class="where">Applies to all songs. Turn it off anytime in Settings › Extras.</p>
      <div class="card-actions">
        <button class="turn-on" disabled={turningOn} onclick={turnOnOnline}>
          {turningOn ? 'Turning on…' : 'Turn on'}
        </button><button class="not-now" onclick={() => (askOnline = false)}>Not now</button>
      </div>
    </div>{/if}
  {#snippet like()}{#if session?.current && !session.preview}<button
        class="like"
        class:liked={session.current.favorite}
        aria-label={session.current.favorite ? 'Unlike current track' : 'Like current track'}
        aria-pressed={session.current.favorite}
        disabled={busy}
        onclick={() => {
          if (session?.current) onlike(session.current.id, !session.current.favorite);
        }}
      >
        {#key pulse}<span class="glyph" class:pop={pulse > 0 && session.current.favorite}>
            {session.current.favorite ? '♥' : '♡'}
          </span>{#if pulse > 0 && session.current.favorite}<i class="ring"></i>{/if}{/key}
      </button>{/if}{/snippet}
  <div class="stage" class:with-lyrics={lyricsOn}>
    <div class="stack">
      <div class="frame" aria-hidden="true">
        <div bind:this={halo} class="halo"></div>
        <div bind:this={bleed} class="bleed">
          <div class="blurred">
            {#key session?.preview ? null : heldArt}<div
                class="layer"
                in:fade={{ duration: 900 }}
                out:fade={{ duration: 900 }}
              >
                {#if session?.current && !session.preview}<Thumbnail artKey={heldArt} label="" {seed} />{/if}
              </div>{/key}
          </div>
        </div>
        <div
          class="art"
          style:view-transition-name="theater-cover"
          data-track-id={session?.preview ? undefined : session?.current?.id}
          data-liked={session?.current?.favorite}
          data-rating={session?.current?.rating}
          data-title={session?.current?.title}
          data-artist={session?.current?.artist}
          data-album={session?.current?.album}
          data-album-key={session?.current?.albumKey}
        >
          <span bind:this={edge} class="edge"></span><span bind:this={sheen} class="sheen"
          ></span>{#key pulse}{#if pulse > 0}<span class="flash"
              ></span>{/if}{/key}{#key session?.preview ? 'preview' : heldArt}<div
              class="layer"
              in:fade={{ duration: 700 }}
              out:fade={{ duration: 500 }}
            >
              {#if session?.preview}<span class="preview"><Icon name="play" size={64} /></span>{:else}<Thumbnail
                  artKey={heldArt}
                  label={session?.current?.album ?? ''}
                  {seed}
                />{/if}
            </div>{/key}
        </div>
      </div>
      <p class="credit" aria-live="polite">
        {#if session?.preview}<strong>{session.previewLabel ?? 'Preview'}</strong><span>
            Preview clip
          </span>{:else if session?.current}{@const by = creditLine(
            session.current.artist,
            session.current.albumArtist
          )}{#key session.current.id}<strong
              in:fade={{ duration: 500 }}
              data-track-id={session.current.id}
              data-liked={session.current.favorite}
              data-rating={session.current.rating}
              data-title={session.current.title}
              data-artist={session.current.artist}
              data-album={session.current.album}
              data-album-key={session.current.albumKey}
            >
              {session.current.title}
            </strong>{#if by}<button
                class="by"
                in:fade={{ duration: 500 }}
                data-side="artist"
                data-label={session.current.artist}
                aria-haspopup="menu"
                title={`${by}: show, play or follow`}
                onclick={menuUnder}
              >
                {by}
              </button>{/if}{/key}{@render like()}{:else}<strong>Your music, ready.</strong><span>
            Choose an album to get started.
          </span>{/if}
      </p>
      {#if lyricsHint}<div class="lyrics-hint" in:fade={{ duration: 400, delay: 150 }}>
          <LyricsEmpty
            searching={lyricsLoading}
            searchable={lyricsSearchable}
            onask={() => ((askOnline = true), (showTune = false))}
            onretry={() => lyricsAttempt++}
          />
        </div>{:else if unsynced}<div class="lyrics-hint" in:fade={{ duration: 400, delay: 150 }}>
          <LyricsEmpty
            note="Not synced"
            tip={`These lyrics from ${sourceName(lyricsSource)} have no timestamps, so they don’t follow the song.`}
          />
        </div>{/if}
    </div>
    {#if lyricsOn}<div class="lyrics-pane" in:fade={{ duration: 250 }}>
        <Lyrics trackId={lyricsId} {position} {playing} onseek={locked ? undefined : onseek} />
      </div>{/if}
  </div>
  {#if queueOpen}<ol
      class="upcoming"
      aria-label="Playback queue"
      transition:fly={{ x: 24, duration: docked ? 0 : 250 }}
    >
      {#if queue?.rows.length}{#each queue.rows as row (row.position)}<li
            class:current={row.position === session?.selectionIndex}
          >
            <button disabled={locked} onclick={() => onjump(row.position)}>
              <span>{row.number + 1}</span><strong>{row.track?.title ?? `Unavailable track ${row.id}`}</strong><small>
                {row.track ? creditLine(row.track.artist, row.track.albumArtist) : ''}
              </small>
            </button>
          </li>{/each}{:else}<li class="empty">Nothing queued.</li>{/if}
    </ol>{/if}
  <!-- Stays mounted when turned off: its analysis also drives the backdrop effects and the cover's glow. -->
  <TheaterSpectrum
    active={(hidden || peek) && spectrumOn}
    look={view.spectrumStyle}
    {playing}
    position={session?.player.position ?? 0}
    length={session?.player.duration ?? 0}
    trackId={session?.preview ? 0 : (session?.current?.id ?? 0)}
    {palette}
    onlevels={levels}
  />
  <TheaterControls
    {session}
    {position}
    {volume}
    {busy}
    {locked}
    {playing}
    {transport}
    {onscrub}
    {onseek}
    {onscrubend}
    {onvolume}
    onvolumewheel={volumeWheel}
    {queueToggle}
    {showQueue}
    ontogglequeue={toggleQueue}
    {oneq}
    {onclose}
  />
</div>

<style>
  /* Theater has its own dark look whatever the app theme; the accent comes from the artwork (set inline). */
  .theater {
    --ink: #f3f2f7;
    --muted: rgb(255 255 255 / 0.64);
    --line: rgb(255 255 255 / 0.2);
    --panel: color-mix(in srgb, var(--art-2) 12%, #141419);
    --field: color-mix(in srgb, var(--art-2) 10%, #0d0d12);
    --canvas: #08080b;
    --accent: #e4e3ec;
    --on-accent: #14131a;
    /* The spectrum is its own row between the cover and the controls, so the cover never has to guess around it. */
    /* The Spectrum height setting scales both parts; a taller row leaves a little less room for the cover. */
    --spectrum-h: calc(clamp(28px, 5cqh, 48px) * var(--spectrum-scale, 1));
    /* It only shows while the controls are hidden, so it hangs down into their space: lower and taller,
       without taking room from the cover. Kept under the controls' own height (about 98px). */
    --spectrum-drop: min(calc(clamp(36px, 8cqh, 80px) * var(--spectrum-scale, 1)), 88px);
    /* Larger text takes its extra height from the cover, so the title never pushes the controls down. */
    --text-room: calc((var(--text-scale, 1) - 1) * 22px);
    color-scheme: dark;
    position: fixed;
    inset: 0;
    z-index: 40;
    container-type: size;
    display: flex;
    flex-direction: column;
    background: var(--canvas);
    color: var(--ink);
    overflow: hidden;
  }
  .theater.idle {
    cursor: none;
  }
  .theater.no-spectrum {
    --spectrum-h: 0px;
  }
  /* The controls' frost blurs whatever moves behind them on every frame. Artwork blurred by 1px or more (16 times that
     on screen) is already softer than the frost makes it, so there the tint alone does. */
  .theater.soft :global(.controls::before) {
    backdrop-filter: none;
  }
  .theater.peek :global(.controls) {
    opacity: 0;
    pointer-events: none;
  }
  /* Every command briefly disables all controls while it runs; delay the dimming so clicks don't make
     the whole UI blink. Controls that stay disabled still dim after the delay. */
  .theater button:disabled {
    transition: opacity 0s 0.4s;
  }
  .theater.idle :global(.chrome) {
    opacity: 0;
    pointer-events: none;
  }
  :global(.chrome) {
    transition: opacity 0.3s;
  }
  .backdrop {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
  }
  .backdrop .layer {
    position: absolute;
    inset: 0;
  }
  /* Moved by lib/theaterDrift.ts. Its own GPU layer, so moving it never repaints the blurred cover. */
  .drift {
    position: absolute;
    inset: 0;
    will-change: transform;
  }
  .theater.still .drift {
    transform: none !important;
    will-change: auto;
  }
  @property --art-1 {
    syntax: '<color>';
    inherits: true;
    initial-value: transparent;
  }
  @property --art-2 {
    syntax: '<color>';
    inherits: true;
    initial-value: transparent;
  }
  .theater {
    --side: 0px;
    padding-right: var(--side);
    box-sizing: border-box;
    transition:
      --art-1 3s,
      --art-2 3s,
      padding-right 0.35s ease;
  }
  .theater.side {
    --side: 368px;
  }
  .theater.docked {
    --side: 260px;
  }
  /* The cover stays still and carries a soft glow in the album colour. */
  /* Intense sections slowly widen and brighten the halo; it never flashes on hits. */
  /* Halo, bleed and edge change with the music many times a second, so each is its own GPU layer whose opacity (and
     scale) is all that moves. The blurs sit on a child that stays still: they are drawn once, not on every frame. */
  .halo {
    position: absolute;
    inset: -5%;
    opacity: min(1, calc(0.08 + var(--loud, 0) * 0.35 + var(--lift, 0) * 0.25));
    transform: scale(calc(1 + var(--lift, 0) * 0.1));
    will-change: opacity, transform;
    pointer-events: none;
  }
  .halo::before {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: 14px;
    background: radial-gradient(closest-side, color-mix(in srgb, var(--art-1) 75%, transparent), transparent);
    filter: blur(28px);
  }
  .backdrop :global(.cover) {
    position: absolute;
    left: 50%;
    top: 50%;
    width: 120px;
    height: 120px;
    border: 0;
    border-radius: 0;
    transform: translate(-50%, -50%) scale(16);
    filter: blur(var(--blur, 1.2px)) brightness(0.62) saturate(1.4);
  }
  .drag-bar {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 34px;
    z-index: 1;
  }
  .tools {
    position: absolute;
    top: 12px;
    right: 12px;
    z-index: 3;
    display: flex;
    gap: 8px;
  }
  .tools button {
    width: 38px;
    height: 38px;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    background: color-mix(in srgb, var(--field) 70%, transparent);
    border-radius: 50%;
  }
  .tools button[aria-pressed='true'] {
    color: var(--accent);
  }
  /* Artwork takes every pixel the title and controls don't need. */
  .stage {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: clamp(10px, 3cqh, 32px) clamp(10px, 3cqw, 32px) 0;
  }
  .frame {
    position: relative;
    width: min(100%, 100cqh - 176px - var(--spectrum-h), 100cqw - 20px);
    aspect-ratio: 1;
  }
  /* A docked queue is a full-height column on the right that stays put when the controls hide;
     the rest of Theater centres in what is left, and the tool buttons move beside it. */
  .theater.docked .tools,
  .theater.docked :global(.tune) {
    right: 272px;
  }
  .theater.docked .upcoming {
    top: 0;
    right: 0;
    bottom: 0;
    width: 260px;
    padding: 10px 0;
    border: 0;
    border-left: 1px solid var(--line);
    border-radius: 0;
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--art-1) 26%, #0b0b10 74%),
      color-mix(in srgb, var(--art-2) 20%, #0b0b10 80%)
    );
    border-left-color: color-mix(in srgb, var(--art-1) 40%, transparent);
    box-shadow: none;
    opacity: 1;
    pointer-events: auto;
  }
  .theater.docked .upcoming button:hover:not(:disabled) {
    background: color-mix(in srgb, var(--art-1) 18%, transparent);
  }
  .theater.docked .upcoming button {
    padding: 7px 14px;
  }
  /* Colour bleed: a heavily blurred copy of the cover lights the smoke around it; brighter with loudness. */
  .bleed {
    position: absolute;
    inset: -3%;
    pointer-events: none;
    mix-blend-mode: screen;
    opacity: min(1, calc(0.2 + var(--loud, 0) * 0.25 + var(--lift, 0) * 0.15));
    will-change: opacity;
  }
  .bleed .blurred {
    position: absolute;
    inset: 0;
    filter: blur(38px) saturate(1.5);
  }
  .bleed .layer {
    position: absolute;
    inset: 0;
  }
  .bleed :global(.cover) {
    width: 100%;
    height: 100%;
    border: 0;
    border-radius: 0;
  }
  /* Edge light: a hairline rim in the album colour that brightens with the music. */
  .edge {
    position: absolute;
    inset: 0;
    z-index: 2;
    border-radius: 8px;
    pointer-events: none;
    box-shadow:
      inset 0 0 0 1px color-mix(in srgb, var(--art-1) 65%, #fff),
      inset 0 0 22px color-mix(in srgb, var(--art-1) 55%, transparent);
    opacity: calc(0.1 + var(--loud, 0) * 0.4);
    will-change: opacity;
  }
  /* Glass sheen, a band of light wider than the cover: it rests with the band off the left edge, and the script
     sweeps it across. */
  .sheen {
    position: absolute;
    inset: 0 auto 0 0;
    width: 250%;
    z-index: 2;
    pointer-events: none;
    background: linear-gradient(110deg, transparent 42%, rgba(255, 255, 255, 0.09) 50%, transparent 58%);
    transform: translateX(-78%);
  }
  .art {
    position: relative;
    width: 100%;
    height: 100%;
    box-shadow: 0 20px 70px #0008;
    border-radius: 8px;
    overflow: hidden;
  }
  .art .layer {
    position: absolute;
    inset: 0;
  }
  .art :global(.cover),
  .preview {
    width: 100%;
    height: 100%;
    border: 0;
    border-radius: 0;
    font-size: clamp(40px, 12cqw, 140px);
  }
  .preview {
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--panel);
    color: var(--accent);
  }
  /* Queue is a quiet side drawer, closed until asked for. With room it is a column of its own
     (the art and controls re-centre beside it); on a narrow window it floats over the stage. */
  .upcoming {
    position: absolute;
    top: 60px;
    right: 12px;
    bottom: 12px;
    z-index: 2;
    width: min(340px, calc(100% - 24px));
    margin: 0;
    padding: 6px 0;
    list-style: none;
    overflow: auto;
    scrollbar-width: thin;
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--art-1) 18%, rgb(11 11 16 / 0.62)),
      color-mix(in srgb, var(--art-2) 14%, rgb(11 11 16 / 0.7))
    );
    border: 1px solid color-mix(in srgb, var(--art-1) 30%, rgb(255 255 255 / 0.1));
    border-radius: 12px;
    box-shadow: 0 20px 60px #0006;
    backdrop-filter: blur(18px) saturate(1.2);
    transition: opacity 0.3s;
  }
  .theater.idle:not(.side) .upcoming {
    opacity: 0;
    pointer-events: none;
  }
  .upcoming button {
    display: grid;
    grid-template-columns: 28px minmax(0, 1fr);
    gap: 2px 8px;
    align-items: center;
    width: 100%;
    text-align: left;
    background: transparent;
    border-radius: 0;
    padding: 7px 12px;
    font-size: 12px;
  }
  .upcoming button:hover:not(:disabled) {
    background: color-mix(in srgb, var(--art-1) 16%, transparent);
  }
  .upcoming span {
    color: var(--muted);
    grid-row: 1/3;
  }
  .upcoming strong,
  .upcoming small {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 400;
  }
  .upcoming small {
    color: var(--muted);
    font-size: 11px;
  }
  .upcoming .current button {
    background: color-mix(in srgb, var(--accent) 16%, transparent);
    color: var(--accent);
  }
  .upcoming .current strong {
    font-weight: 600;
  }
  .empty {
    padding: 16px;
    color: var(--muted);
    font-size: 12px;
  }
  /* Track credit under the cover: one fixed place and size whether the controls are shown or hidden.
     The cover is the largest that fits, scaled down by the Cover size setting. */
  .stack {
    width: calc(
      min(100%, 100cqh - 176px - var(--text-room) - var(--spectrum-h), 100cqw - 20px) * var(--cover-scale, 1)
    );
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
  }
  .stack .frame {
    width: 100%;
  }
  /* A small cover doesn't cut the title short: it may run wider than the cover, centred under it. */
  .credit {
    margin: 0;
    max-width: max(100%, min(100cqw - 40px, 560px * var(--text-scale, 1)));
    display: flex;
    justify-content: center;
    align-items: baseline;
    gap: 8px;
    color: #fff;
    font-size: calc(14px * var(--text-scale, 1));
    white-space: nowrap;
    text-shadow: 0 1px 6px #0007;
  }
  .credit strong {
    font-weight: 600;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .credit span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    opacity: 0.72;
  }
  .credit .by {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    padding: 0;
    border: 0;
    background: none;
    font: inherit;
    color: inherit;
    opacity: 0.72;
    text-decoration: underline transparent;
    text-underline-offset: 3px;
  }
  .credit .by:hover,
  .credit .by:focus-visible {
    opacity: 1;
    text-decoration-color: currentColor;
  }
  .credit strong + span::before,
  .credit strong + .by::before {
    content: '–';
    margin-right: 8px;
    opacity: 0.6;
  }
  /* Heart beside the track name: in the controls normally, in the quiet line while they are hidden. */
  .like {
    align-self: center;
    margin-left: 2px;
    padding: 0 2px;
    border: 0;
    background: none;
    color: #ffffffb3;
    font-size: calc(18px * var(--text-scale, 1));
    line-height: 1;
    cursor: pointer;
    text-shadow: 0 1px 6px #0007;
    transition:
      color 0.2s,
      transform 0.2s;
  }
  .like {
    position: relative;
  }
  .glyph {
    display: inline-block;
  }
  .glyph.pop {
    animation: heart-pop 0.5s cubic-bezier(0.3, 1.3, 0.5, 1);
  }
  .ring {
    position: absolute;
    left: 50%;
    top: 50%;
    width: 100%;
    aspect-ratio: 1;
    margin: -50% 0 0 -50%;
    border-radius: 50%;
    box-shadow: 0 0 0 1px var(--art-1, #fff);
    pointer-events: none;
    animation: heart-ring 0.9s ease-out forwards;
  }
  /* On like: a band of light sweeps across the cover and the rim flares in the album colour, then both fade. */
  .flash {
    position: absolute;
    inset: 0;
    z-index: 3;
    pointer-events: none;
    background: linear-gradient(105deg, transparent 42%, #ffffff40 50%, transparent 58%) no-repeat;
    background-size: 300% 100%;
    box-shadow:
      inset 0 0 0 1px color-mix(in srgb, var(--art-1) 70%, #fff),
      inset 0 0 28px color-mix(in srgb, var(--art-1) 45%, transparent);
    opacity: 0;
    animation: cover-flash 1.6s cubic-bezier(0.4, 0, 0.2, 1) forwards;
  }
  @keyframes heart-pop {
    0% {
      transform: scale(0.75);
    }
    60% {
      transform: scale(1.22);
    }
    100% {
      transform: scale(1);
    }
  }
  @keyframes heart-ring {
    from {
      transform: scale(0.9);
      opacity: 0.6;
    }
    to {
      transform: scale(2.2);
      opacity: 0;
    }
  }
  @keyframes cover-flash {
    0% {
      opacity: 0;
      background-position: 100% 0;
    }
    25% {
      opacity: 1;
    }
    100% {
      opacity: 0;
      background-position: 0 0;
    }
  }
  .like:hover:not(:disabled) {
    color: #fff;
    transform: scale(1.15);
  }
  .like.liked {
    color: var(--art-1, #fff);
    filter: brightness(1.4);
  }
  /* Lyrics: beside the cover (cover and title on the left, lyrics using the full height on the right); on a
     narrow window the cover goes, the title becomes a header and the lyrics fill everything below it. */
  .stage.with-lyrics {
    gap: clamp(24px, 5cqw, 80px);
  }
  .stage.with-lyrics .stack {
    flex: none;
    width: calc(min(100cqh - 190px - var(--text-room), 40cqw) * var(--cover-scale, 1));
  }
  /* Beside the lyrics the title stays within the cover's column. */
  .stage.with-lyrics .credit {
    max-width: 100%;
  }
  .online-card {
    position: absolute;
    top: 60px;
    right: 12px;
    z-index: 3;
    width: min(300px, calc(100cqw - 24px));
    display: grid;
    gap: 8px;
    padding: 16px;
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink);
    background: color-mix(in srgb, var(--field) 90%, transparent);
    border: 1px solid var(--line);
    border-radius: 14px;
    box-shadow: 0 18px 50px #0007;
    backdrop-filter: blur(16px);
  }
  .online-card h2 {
    margin: 0 0 2px;
    font-size: 14px;
    font-weight: 600;
  }
  .online-card p {
    margin: 0;
  }
  .online-card .sends,
  .online-card .where {
    color: var(--muted);
    font-size: 12px;
  }
  .card-actions {
    display: flex;
    align-items: center;
    gap: 14px;
    margin-top: 6px;
  }
  .turn-on {
    padding: 6px 16px;
    border: 0;
    border-radius: 999px;
    background: var(--accent);
    color: var(--on-accent);
    font: inherit;
    font-weight: 600;
  }
  .not-now {
    padding: 0;
    border: 0;
    background: none;
    color: var(--muted);
    font: inherit;
  }
  .not-now:hover {
    color: var(--ink);
  }
  .theater.docked .online-card {
    right: 272px;
  }
  /* Over bright artwork the quiet line still needs to read: brighter than the usual muted text, firm shadow. */
  .lyrics-hint {
    --muted: rgb(255 255 255 / 0.86);
    margin-top: -4px;
    display: flex;
    justify-content: center;
    text-shadow:
      0 1px 2px #000b,
      0 0 14px #0009;
  }
  .lyrics-pane {
    position: relative;
    flex: 0 1 620px;
    align-self: stretch;
    min-width: 0;
    font-size: calc(clamp(20px, 2.3cqw, 34px) * var(--text-scale, 1));
    font-weight: 700;
    letter-spacing: -0.01em;
    text-align: left;
    text-shadow: 0 1px 3px #0009;
    /* Lines fade in and out at the top and bottom edges instead of being cut. */
    mask-image: linear-gradient(transparent, #000 12%, #000 84%, transparent);
  }
  .lyrics-pane :global(.lyrics) {
    position: absolute;
    inset: 0;
    height: auto;
  }
  @container (max-width: 760px) {
    .stage.with-lyrics {
      flex-direction: column;
      align-items: stretch;
      gap: 4px;
      padding: 40px 20px 0;
    }
    .stage.with-lyrics .frame {
      display: none;
    }
    .stage.with-lyrics .stack {
      width: auto;
      align-items: flex-start;
      padding-right: 100px; /* clear of the Theater tool buttons */
    }
    .stage.with-lyrics .credit {
      justify-content: flex-start;
    }
    .stage.with-lyrics .lyrics-pane {
      flex: 1 1 0;
      min-height: 0;
      font-size: calc(clamp(20px, 5.4cqw, 28px) * var(--text-scale, 1));
    }
  }
  @container (max-height:360px) {
    .credit {
      display: none;
    }
    .stack {
      width: calc(min(100%, 100cqh - 110px - var(--spectrum-h)) * var(--cover-scale, 1));
    }
  }
  @media (prefers-reduced-motion: reduce) {
    :global(.chrome),
    .upcoming {
      transition: none;
    }
    .halo {
      transform: none;
    }
    .glyph.pop,
    .ring,
    .flash {
      animation: none;
    }
    .ring {
      display: none;
    }
  }
</style>
