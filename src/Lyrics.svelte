<script lang="ts">
  import { fetchLyrics, lineAt, type Lyrics } from './lib/lyrics.svelte';
  import { message } from './lib/types';
  import LyricsEmpty from './LyricsEmpty.svelte';
  let {
    trackId,
    position = 0,
    playing = false,
    follow = true,
    onseek,
  }: {
    trackId: number;
    /** Playback position in seconds; only used when `follow` is set. */
    position?: number;
    playing?: boolean;
    /** Follow playback (Theater, playing track): the playing line holds one place and the text glides past it. */
    follow?: boolean;
    onseek?: (seconds: number) => void;
  } = $props();
  // Lines light up slightly early, so the eye is there when the words start.
  const LEAD = 250;
  let lyrics = $state<Lyrics | null>(null);
  let error = $state('');
  let attempt = $state(0);
  // Reading ahead or back with the wheel moves the text freely; it glides back three seconds later.
  let free = $state(0);
  let dragging = $state(false);
  let release: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const id = trackId;
    void attempt;
    let active = true;
    lyrics = null;
    error = '';
    free = 0;
    if (id > 0)
      fetchLyrics(id)
        .then((l) => active && (lyrics = l))
        .catch((e) => active && (error = message(e)));
    return () => {
      active = false;
    };
  });
  const karaoke = $derived(follow && !!lyrics?.synced && lyrics.lines.length > 0);

  // A steady clock: the player reports twice a second and each report can arrive a little late, so small
  // differences are ignored and the local clock runs on; only a real jump (seek, pause, new track) resets it.
  let clock = { pos: 0, at: 0, running: false };
  const estimate = () => clock.pos + (clock.running ? (performance.now() - clock.at) / 1000 : 0);
  let now = $state(0);
  $effect(() => {
    const reported = position;
    const running = playing;
    if (running !== clock.running || Math.abs(reported - estimate()) > 0.4)
      clock = { pos: reported, at: performance.now(), running };
    now = estimate();
  });
  const current = $derived(karaoke && lyrics ? lineAt(lyrics.lines, now * 1000 + LEAD) : -1);
  // Wake exactly when the next line is due rather than polling.
  $effect(() => {
    if (!karaoke || !playing || !lyrics) return;
    const next = lyrics.lines[current + 1];
    if (!next) return;
    const timer = setTimeout(() => (now = estimate()), Math.max(16, next.ms - LEAD - now * 1000 + 5));
    return () => clearTimeout(timer);
  });

  // The list moves as one piece with a GPU transform, holding the playing line about a third of the way down.
  let list = $state<HTMLElement>();
  let height = $state(0);
  let shift = $state(0);
  $effect(() => {
    if (!karaoke || !list || !height) return;
    const line = list.children[Math.max(0, current)] as HTMLElement | undefined;
    if (line) shift = height * 0.34 - (line.offsetTop + line.offsetHeight / 2);
  });
  function wheel(event: WheelEvent) {
    if (!list) return;
    event.preventDefault();
    dragging = true;
    free = Math.max(-list.offsetHeight - shift + height * 0.3, Math.min(height * 0.7 - shift, free - event.deltaY));
    clearTimeout(release);
    release = setTimeout(() => ((dragging = false), (free = 0)), 3000);
  }
  $effect(() => () => clearTimeout(release));
</script>

{#if karaoke && lyrics}<div
    bind:clientHeight={height}
    class="lyrics karaoke"
    role="region"
    aria-label="Lyrics"
    onwheel={wheel}
  >
    <ol bind:this={list} class:dragging style:transform="translate3d(0, {shift + free}px, 0)">
      {#each lyrics.lines as line, i}<li
          class:on={i === current}
          class:past={i < current}
          style:--distance={Math.min(4, Math.abs(i - Math.max(0, current)))}
        >
          {#if onseek}<button
              title="Play from here"
              onclick={(e) => {
                // A mouse click leaves no focus ring; keyboard focus keeps it.
                if (e.detail) e.currentTarget.blur();
                free = 0;
                dragging = false;
                onseek?.(line.ms / 1000);
              }}
            >
              {line.text || '♪'}
            </button>{:else}<span>{line.text || '♪'}</span>{/if}
        </li>{/each}
    </ol>
  </div>{:else}<div class="lyrics plain" role="region" aria-label="Lyrics">
    {#if error}<p class="note">{error}</p>
    {:else if !lyrics}<LyricsEmpty searching={trackId > 0} onretry={() => attempt++} />
    {:else if !lyrics.lines.length}<LyricsEmpty searchable={lyrics.searchable} onretry={() => attempt++} />
    {:else}
      {#if !follow}<p class="source">
          From {lyrics.source === 'file'
            ? 'the .lrc file beside the track'
            : lyrics.source === 'online'
              ? 'LRCLIB'
              : 'the track’s tags'}{lyrics.synced ? '' : ' · not synced'}
        </p>{/if}
      {#each lyrics.lines as line}<p class:gap={!line.text}>{line.text}</p>{/each}
    {/if}
  </div>{/if}

<style>
  .lyrics {
    height: 100%;
    line-height: 1.3;
  }
  /* Karaoke: no scrollbar; the list glides, easing out like a page settling. */
  .karaoke {
    position: relative;
    overflow: hidden;
  }
  ol {
    position: relative;
    margin: 0;
    padding: 0;
    list-style: none;
    transition: transform 0.6s cubic-bezier(0.22, 1, 0.36, 1);
    will-change: transform;
  }
  ol.dragging {
    transition: transform 0.12s linear;
  }
  li {
    padding: 0.3em 0;
    /* Lines further from the playing one fade a little more. Only opacity and transform animate. */
    opacity: calc(0.6 - var(--distance) * 0.06);
    transform-origin: var(--lyrics-origin, left) center;
    transform: scale(0.94);
    transition:
      opacity 0.45s ease,
      transform 0.5s cubic-bezier(0.22, 1, 0.36, 1);
  }
  li.past {
    opacity: 0.32;
  }
  li.on {
    opacity: 1;
    transform: none;
  }
  li:hover:not(.on) {
    opacity: 0.85;
  }
  li button,
  li span {
    display: block;
    width: 100%;
    margin: 0;
    padding: 0;
    border: 0;
    border-radius: 0;
    background: none;
    color: #fff;
    font: inherit;
    text-align: inherit;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    cursor: pointer;
  }
  li span {
    cursor: default;
  }
  /* Plain lyrics, or a track that is only being viewed: ordinary text that scrolls by hand. */
  .plain {
    overflow: auto;
    scrollbar-width: thin;
    overscroll-behavior: contain;
    padding: 0 4px;
  }
  .plain p {
    margin: 0;
    padding: 3px 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .plain .gap {
    min-height: 0.8em;
  }
  .plain .note,
  .plain .source {
    color: var(--muted);
    font-size: 12px;
    font-weight: 400;
  }
  .plain .source {
    margin-bottom: 10px;
    font-size: 11px;
    letter-spacing: 0.02em;
    opacity: 0.8;
  }
  @media (prefers-reduced-motion: reduce) {
    ol,
    li {
      transition: none;
    }
  }
</style>
