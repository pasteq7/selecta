<script lang="ts">
  import { tick } from 'svelte';
  import Icon from './Icon.svelte';
  import { duration, type Session } from './lib/types';
  import SeekBar from './SeekBar.svelte';

  // Theater's bottom bar: always the player bar's Minimal layout (Previous, Play, Next, seek bar, volume), plus a
  // ⋯ More tray (toggles, Queue) and a lit Leave Theater button at the far right. Theater owns the session and native calls.
  let {
    session,
    position,
    volume,
    busy,
    locked,
    playing,
    transport,
    onscrub,
    onseek,
    onscrubend,
    onvolume,
    onvolumewheel,
    queueToggle,
    showQueue,
    ontogglequeue,
    oneq,
    onclose,
  }: {
    session: Session | null;
    /** Playback position in seconds as shown (follows the pointer while scrubbing). */
    position: number;
    volume: number;
    /** A command is running. */
    busy: boolean;
    /** Controls are disabled (busy, or a preview is playing). */
    locked: boolean;
    playing: boolean;
    transport: (kind: string, data?: Record<string, unknown>) => void;
    onscrub: (seconds: number) => void;
    onseek: (seconds: number) => void;
    onscrubend: () => void;
    onvolume: (value: number) => void;
    onvolumewheel: (event: WheelEvent) => void;
    /** The queue is a drawer that can be toggled (not docked, not off). */
    queueToggle: boolean;
    showQueue: boolean;
    ontogglequeue: () => void;
    oneq: () => void;
    onclose: () => void;
  } = $props();

  type MoreItem = {
    id: string;
    icon: string;
    label: string;
    pressed?: boolean;
    badge?: string;
    disabled?: boolean;
    /** Stay open after choosing (toggles). */
    keep?: boolean;
    run: () => void;
  };
  const moreItems = $derived.by(() => {
    const s = session;
    const items: MoreItem[] = [
      {
        id: 'shuffle',
        icon: 'shuffle',
        label: 'Shuffle',
        pressed: !!s?.shuffled,
        disabled: locked,
        keep: true,
        run: () => transport('shuffle', { enabled: !session?.shuffled }),
      },
      {
        id: 'likedOnly',
        icon: 'liked-only',
        label: 'Liked only',
        pressed: !!s?.likedOnly,
        disabled: locked,
        keep: true,
        run: () => transport('likedOnly', { enabled: !session?.likedOnly }),
      },
      {
        id: 'repeat',
        icon: 'repeat',
        label: s?.repeat === 'one' ? 'Repeat one' : s?.repeat === 'all' ? 'Repeat all' : 'Repeat',
        pressed: !!s && s.repeat !== 'off',
        badge: s?.repeat === 'one' ? '1' : undefined,
        disabled: locked,
        keep: true,
        run: () =>
          transport('repeat', { mode: session?.repeat === 'off' ? 'all' : session?.repeat === 'all' ? 'one' : 'off' }),
      },
      {
        id: 'eq',
        icon: 'equalizer',
        label: 'Equalizer',
        pressed: !!s?.equalizerEnabled,
        disabled: busy,
        run: oneq,
      },
    ];
    if (queueToggle) items.push({ id: 'queue', icon: 'queue', label: 'Queue', pressed: showQueue, run: ontogglequeue });
    return items;
  });
  let moreOpen = $state(false);
  let moreButton = $state<HTMLButtonElement>();
  let moreTray = $state<HTMLElement>();
  function chooseMore(item: MoreItem) {
    if (!item.keep) moreOpen = false;
    item.run();
  }
  async function openMore() {
    moreOpen = !moreOpen;
    if (!moreOpen) return;
    await tick();
    moreTray?.querySelector<HTMLButtonElement>('button:not(:disabled)')?.focus();
  }
  function moreKey(event: KeyboardEvent) {
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
    event.preventDefault();
    const buttons = Array.from(moreTray?.querySelectorAll<HTMLButtonElement>('button:not(:disabled)') ?? []);
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    const step = event.key === 'ArrowRight' ? 1 : -1;
    buttons[(at + step + buttons.length) % buttons.length]?.focus();
  }
  // While open, a click outside closes the tray and Esc closes it before leaving Theater (Theater skips its own
  // Escape while the tray is in the page).
  $effect(() => {
    if (!moreOpen) return;
    const outside = (event: PointerEvent) => {
      const target = event.target as Node;
      if (!moreTray?.contains(target) && !moreButton?.contains(target)) moreOpen = false;
    };
    const escape = async (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || document.querySelector('dialog[open]')) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      const refocus = !!moreTray?.contains(document.activeElement);
      moreOpen = false;
      await tick();
      if (refocus) moreButton?.focus();
    };
    document.addEventListener('pointerdown', outside, true);
    document.addEventListener('keydown', escape, true);
    return () => {
      document.removeEventListener('pointerdown', outside, true);
      document.removeEventListener('keydown', escape, true);
    };
  });
</script>

<div class="controls chrome" style:view-transition-name="theater-controls">
  <div class="buttons">
    <button
      class="previous"
      aria-label="Previous track"
      title="Previous track"
      disabled={locked || !session?.selectionCount}
      onclick={() => transport('previous')}
    >
      <Icon name="previous" size={22} />
    </button>
    <button
      class="play"
      aria-label={playing ? 'Pause music' : 'Resume music'}
      disabled={busy || (!session?.selectionCount && !session?.preview)}
      onclick={() => transport(playing ? 'pause' : 'play')}
    >
      <Icon name={playing ? 'pause' : 'play'} size={26} />
    </button>
    <button
      class="next"
      aria-label="Next track"
      title="Next track"
      disabled={locked || !session?.selectionCount}
      onclick={() => transport('next')}
    >
      <Icon name="next" size={22} />
    </button>
    <div class="output">
      <div class="volume" title={`Volume ${volume}% - scroll to adjust`} onwheel={onvolumewheel}>
        <button
          aria-label={session?.muted ? 'Unmute' : 'Mute'}
          title={session?.muted ? 'Unmute' : 'Mute'}
          disabled={busy}
          onclick={() => transport('mute')}
        >
          <Icon name={session?.muted ? 'muted' : 'volume'} size={19} />
        </button><input
          aria-label="Theater volume"
          aria-valuetext={`${volume}%`}
          type="range"
          min="0"
          max="100"
          step="1"
          value={volume}
          style={`--range-fill:${volume}%`}
          disabled={busy}
          oninput={(e) => onvolume(Number(e.currentTarget.value))}
        />
      </div>
      <span class="end">
        <span class="more-wrap">
          <button
            bind:this={moreButton}
            class="more"
            class:lit={showQueue}
            aria-label="More controls"
            title="More"
            aria-haspopup="true"
            aria-expanded={moreOpen}
            onclick={openMore}
          >
            <Icon name="more" size={20} />
          </button>{#if moreOpen}<!-- svelte-ignore a11y_interactive_supports_focus -->
            <div
              bind:this={moreTray}
              class="more-tray"
              role="toolbar"
              aria-label="More controls"
              tabindex="-1"
              onkeydown={moreKey}
            >
              {#each moreItems as item (item.id)}<button
                  class:on={item.pressed}
                  aria-label={item.label}
                  aria-pressed={item.pressed ?? undefined}
                  title={item.label}
                  disabled={item.disabled}
                  onclick={() => chooseMore(item)}
                >
                  <Icon name={item.icon} size={18} filled={item.pressed} />{#if item.badge}<span class="badge">
                      {item.badge}
                    </span>{/if}
                </button>{/each}
            </div>{/if}
        </span>
        <button class="leave" aria-label="Leave Theater" title="Leave Theater (Esc)" onclick={onclose}>
          <Icon name="collapse" size={20} />
        </button>
      </span>
    </div>
  </div>
  <div class="timeline">
    <span>{duration(Math.floor(position))}</span><SeekBar
      value={position}
      max={Math.max(0.01, (session?.player.duration ?? 0) - 0.01)}
      disabled={!!session?.preview || !session?.player.running}
      oninput={onscrub}
      onchange={onseek}
      onrelease={onscrubend}
    /><span>{duration(session?.player.duration ?? 0)}</span>
  </div>
</div>

<style>
  :is(button, input):disabled {
    transition: opacity 0s 0.4s;
  }
  .controls {
    position: relative;
    display: grid;
    gap: 4px;
    padding: 10px clamp(16px, 5cqw, 64px) 14px;
    max-width: 880px;
    width: 100%;
    margin: 0 auto;
    isolation: isolate;
  }
  /* A quiet veil behind the controls so they read over busy smoke: a light frost and a faint dark tint with no
     edge or border, feathered into the scene so it is felt more than seen. Fades with the controls. */
  .controls::before {
    content: '';
    position: absolute;
    inset: -10px clamp(0px, 3cqw, 32px) -6px;
    z-index: -1;
    pointer-events: none;
    background: color-mix(in srgb, var(--art-1) 8%, rgb(11 11 16 / 0.3));
    backdrop-filter: blur(14px) saturate(1.1);
    mask-image: radial-gradient(ellipse closest-side, #000 55%, transparent);
  }
  .timeline {
    display: flex;
    align-items: center;
    gap: 12px;
    font-size: 11px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  /* Like the player bar: Previous, Play, Next centred; volume, More and Leave Theater (far right) at the right edge without
     pushing transport off centre. */
  .buttons {
    display: grid;
    /* The side columns never shrink below their content, so the output group can't run into Next. */
    grid-template-columns: minmax(min-content, 1fr) auto auto auto minmax(min-content, 1fr);
    align-items: center;
    column-gap: clamp(8px, 1.6cqw, 18px);
  }
  .previous {
    grid-column: 2;
  }
  .output {
    grid-column: 5;
    justify-self: end;
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .buttons button {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 38px;
    height: 38px;
    padding: 0;
    background: transparent;
    color: var(--ink);
    border-radius: 50%;
  }
  /* Leave Theater is the player bar's Theater button switched on: lit and glowing in the album colour.
     No filter or transition here: animating those re-layers the webview and makes the blurred panels flicker. */
  .buttons :is(.leave, .more.lit) {
    isolation: isolate;
    color: var(--accent);
  }
  .buttons :is(.leave, .more.lit)::before {
    content: '';
    position: absolute;
    inset: -4px;
    z-index: -1;
    border-radius: 50%;
    background: radial-gradient(closest-side, color-mix(in srgb, var(--accent) 30%, transparent), transparent);
    pointer-events: none;
  }
  .buttons .more:not(.lit) {
    color: color-mix(in srgb, var(--ink) 70%, transparent);
  }
  .buttons .play {
    width: 50px;
    height: 50px;
    background: var(--accent);
    color: var(--on-accent);
    box-shadow: 0 0 22px color-mix(in srgb, var(--accent) 35%, transparent);
  }
  .volume {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .volume button {
    color: var(--muted);
  }
  .volume input {
    width: clamp(60px, 7cqw, 96px);
    margin-right: 6px;
  }
  .more-wrap {
    position: relative;
    display: flex;
  }
  .more-tray {
    position: absolute;
    right: -6px;
    bottom: calc(100% + 12px);
    z-index: 5;
    display: flex;
    gap: 2px;
    padding: 5px;
    background: color-mix(in srgb, var(--panel) 92%, transparent);
    backdrop-filter: blur(14px);
    border: 1px solid color-mix(in srgb, var(--line) 70%, transparent);
    border-radius: 14px;
    box-shadow: 0 10px 30px rgb(0 0 0 / 0.28);
  }
  .more-tray button {
    width: 34px;
    height: 34px;
    border-radius: 10px;
    color: var(--muted);
  }
  .more-tray button:hover:not(:disabled),
  .more-tray button:focus-visible {
    color: var(--ink);
    background: color-mix(in srgb, var(--ink) 8%, transparent);
  }
  .more-tray button.on {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 13%, transparent);
  }
  .more-tray button:disabled {
    opacity: 0.3;
  }
  .more-tray .badge {
    position: absolute;
    top: 2px;
    right: 2px;
    min-width: 12px;
    height: 12px;
    font-size: 8px;
    font-weight: 700;
    line-height: 12px;
    text-align: center;
    border-radius: 6px;
    background: var(--accent);
    color: var(--on-accent);
  }
  .end {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  /* Narrow (a small window, or the column beside an open queue): the output group no longer fits beside centred
     transport, so it splits. Volume takes the left, More and Leave Theater the right, and Previous, Play, Next stay
     centred under the cover and title. */
  @container (max-width:560px) {
    .buttons {
      column-gap: 10px;
    }
    .output {
      display: contents;
    }
    .volume {
      grid-row: 1;
      grid-column: 1;
      justify-self: start;
    }
    .end {
      grid-row: 1;
      grid-column: 5;
      justify-self: end;
    }
    .volume input {
      width: 56px;
    }
  }
  /* Very narrow: the mute button stays; scroll over it still sets the volume. */
  @container (max-width:400px) {
    .volume input {
      display: none;
    }
  }
</style>
