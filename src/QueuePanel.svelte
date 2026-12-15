<script lang="ts">
  import { onMount, tick } from 'svelte';
  import Icon from './Icon.svelte';
  import Thumbnail from './Thumbnail.svelte';
  import { creditLine } from './lib/credits';
  import { duration, type Session, type QueuePage } from './lib/types';

  // The playback queue popover: header with mix title and pin, shuffle / liked-only / repeat toggles, the current
  // page of rows with move and remove actions, and a pager. PlayerBar owns the session and the native calls.
  let {
    session,
    queue,
    offset = $bindable(null),
    mixTitle = null,
    mixSaved = false,
    busy,
    ignoreOutside,
    onclose,
    onload,
    onedit,
    ontransport,
    onsavemix,
  }: {
    session: Session | null;
    queue: QueuePage | null;
    /** First row of the page asked for; null for the page holding the playing track. */
    offset?: number | null;
    /** Title when the queue still is what the playlist maker played, else null. */
    mixTitle?: string | null;
    mixSaved?: boolean;
    /** A command is running or playback controls are blocked. */
    busy: boolean;
    /** True for a click target that should not count as "outside" (the button that opens the panel). */
    ignoreOutside: (target: Node) => boolean;
    onclose: () => void;
    /** Reload the page at `offset`. */
    onload: () => Promise<void>;
    onedit: (kind: string, data?: Record<string, unknown>) => void;
    ontransport: (kind: string, data?: Record<string, unknown>) => void;
    onsavemix: () => void;
  } = $props();

  let panel = $state<HTMLElement>();
  const first = $derived(offset ?? queue?.offset ?? 0);
  // Pinned: the queue stays open when clicking elsewhere (Esc and × still close it).
  let pinned = $state(readPinned());
  function readPinned() {
    try {
      return localStorage.getItem('selecta.queuePinned') === '1';
    } catch {
      return false;
    }
  }
  function setPinned(value: boolean) {
    pinned = value;
    try {
      localStorage.setItem('selecta.queuePinned', value ? '1' : '0');
    } catch {
      /* preference only */
    }
  }
  function positionQueue(node: HTMLElement) {
    const header = document.querySelector<HTMLElement>('.titlebar'),
      player = document.querySelector<HTMLElement>('.player-bar');
    if (!header || !player) return;
    const update = () => {
      const scale = player.getBoundingClientRect().height / player.clientHeight;
      node.style.top = `${header.getBoundingClientRect().bottom / scale + 8}px`;
      node.style.bottom = `${player.clientHeight + 12}px`;
    };
    const observer = new ResizeObserver(update);
    observer.observe(header);
    observer.observe(player);
    update();
    return {
      destroy() {
        observer.disconnect();
      },
    };
  }
  function dismissQueue(node: HTMLElement) {
    const pointer = (event: PointerEvent) => {
      if (!pinned && event.target instanceof Node && !node.contains(event.target) && !ignoreOutside(event.target))
        onclose();
    };
    document.addEventListener('pointerdown', pointer);
    return {
      destroy() {
        document.removeEventListener('pointerdown', pointer);
      },
    };
  }
  // On open: show the page holding the playing track, scrolled to it, and focus the panel.
  onMount(() => {
    offset = null;
    void onload().then(async () => {
      await tick();
      panel?.querySelector('.queue-row.current')?.scrollIntoView({ block: 'center' });
    });
    void tick().then(() => panel?.querySelector<HTMLButtonElement>('button')?.focus());
  });
</script>

<section
  use:positionQueue
  use:dismissQueue
  bind:this={panel}
  class="queue-panel"
  id="playback-queue"
  aria-label="Playback queue"
>
  <header>
    <div class="queue-lead">
      <h2 title={mixTitle ?? undefined}>{mixTitle ?? 'Queue'}</h2>
      <span>
        {#if queue?.total}{queue.total.toLocaleString()}
          {queue.total === 1 ? 'track' : 'tracks'}{#if session?.current}
            · playing {(queue.index + 1).toLocaleString()}{/if}{:else}Empty{/if}
      </span>
    </div>
    {#if mixTitle !== null}<button
        class="queue-save"
        disabled={mixSaved}
        title={mixSaved ? 'Saved as a playlist' : 'Keep this as a playlist that fills itself'}
        onclick={() => onsavemix()}
      >
        {mixSaved ? 'Saved' : 'Save'}
      </button>{/if}<button
      class="queue-icon pin"
      aria-label="Pin queue"
      aria-pressed={pinned}
      title={pinned ? 'Unpin (close when clicking elsewhere)' : 'Pin (stay open when clicking elsewhere)'}
      onclick={() => setPinned(!pinned)}
    >
      <Icon name="pin" size={15} />
    </button><button
      class="queue-icon"
      aria-label="Stop music"
      title="Stop"
      disabled={busy || !session?.player.running}
      onclick={() => ontransport('stop')}
    >
      <Icon name="stop" size={16} />
    </button><button class="queue-icon close" aria-label="Close queue" title="Close" onclick={onclose}>×</button>
  </header>
  <div class="queue-modes">
    <button
      aria-label="Toggle shuffle"
      aria-pressed={session?.shuffled ?? false}
      disabled={busy || session?.preview}
      onclick={() => ontransport('shuffle', { enabled: !session?.shuffled })}
    >
      <Icon name="shuffle" size={15} /> Shuffle
    </button><button
      aria-label="Toggle liked only"
      aria-pressed={session?.likedOnly ?? false}
      disabled={busy || session?.preview}
      onclick={() => ontransport('likedOnly', { enabled: !session?.likedOnly })}
    >
      <Icon name="liked-only" size={15} filled={session?.likedOnly ?? false} /> Liked only
    </button><button
      aria-label="Repeat mode"
      aria-pressed={!!session && session.repeat !== 'off'}
      disabled={busy || session?.preview}
      onclick={() =>
        ontransport('repeat', { mode: session?.repeat === 'off' ? 'all' : session?.repeat === 'all' ? 'one' : 'off' })}
    >
      <Icon name="repeat" size={15} />
      {session?.repeat === 'one' ? 'Repeat one' : session?.repeat === 'all' ? 'Repeat all' : 'Repeat'}
    </button>
    <span class="grow"></span>
    <button class="clear" disabled={busy || !queue?.total || session?.preview} onclick={() => onedit('clearUpcoming')}>
      Clear upcoming
    </button>
  </div>
  {#if queue?.rows.length}<ol class="queue-list">
      {#each queue.rows as row (row.position)}<li
          class="queue-row"
          class:current={row.position === session?.selectionIndex}
          class:played={!!session && row.position < session.selectionIndex}
        >
          <button
            class="queue-title"
            title={row.track ? `Play ${row.track.title}` : undefined}
            disabled={busy || session?.preview}
            data-track-id={row.track?.id}
            data-origin="queue"
            data-title={row.track?.title}
            data-liked={row.track?.favorite}
            data-rating={row.track?.rating}
            data-artist={row.track?.artist}
            data-album={row.track?.album}
            data-album-key={row.track?.albumKey}
            onclick={() => onedit('jump', { position: row.position })}
          >
            <span class="n">
              {#if row.position === session?.selectionIndex}<Icon
                  name={session?.player.paused ? 'pause' : 'play'}
                  size={12}
                />{:else}{row.number + 1}{/if}
            </span>
            <Thumbnail artKey={row.track?.artKey ?? null} label={row.track?.title ?? ''} small />
            <span class="name">
              <b>{row.track?.title ?? `Unavailable track ${row.id}`}</b><small>
                {row.track ? creditLine(row.track.artist, row.track.albumArtist) : 'Removed from library'}
              </small>
            </span>
            <span class="time">{row.track ? duration(row.track.duration) : ''}</span>
          </button>
          <span class="row-actions">
            <button
              aria-label={`Move queue item ${row.number + 1} up`}
              title="Move up"
              disabled={busy || row.above === null || session?.preview}
              onclick={() => onedit('move', { from: row.position, to: row.above })}
            >
              ↑
            </button><button
              aria-label={`Move queue item ${row.number + 1} down`}
              title="Move down"
              disabled={busy || row.below === null || session?.preview}
              onclick={() => onedit('move', { from: row.position, to: row.below })}
            >
              ↓
            </button><button
              aria-label={`Remove queue item ${row.number + 1}`}
              title="Remove"
              disabled={busy || session?.preview}
              onclick={() => onedit('remove', { position: row.position })}
            >
              ×
            </button>
          </span>
        </li>{/each}
    </ol>{:else}<p>Nothing queued. Play an album or playlist, or add tracks from your library.</p>{/if}
  {#if queue && queue.total > 50}<footer>
      <button
        class="queue-icon"
        aria-label="Previous 50"
        disabled={!first}
        onclick={() => {
          offset = Math.max(0, first - 50);
          void onload();
        }}
      >
        ‹
      </button>
      <span>
        {(first + 1).toLocaleString()}–{Math.min(first + 50, queue.total).toLocaleString()} of
        {queue.total.toLocaleString()}
      </span>
      <button
        class="queue-icon"
        aria-label="Next 50"
        disabled={first + 50 >= queue.total}
        onclick={() => {
          offset = first + 50;
          void onload();
        }}
      >
        ›
      </button>
    </footer>{/if}
</section>

<style>
  .queue-panel {
    position: fixed;
    top: 58px;
    right: 18px;
    bottom: 96px;
    width: min(440px, calc(100vw / var(--font-scale, 1) - 36px));
    display: flex;
    flex-direction: column;
    background: color-mix(in srgb, var(--panel) 90%, transparent);
    backdrop-filter: blur(28px) saturate(1.1);
    border: 1px solid color-mix(in srgb, var(--line) 80%, transparent);
    border-radius: 14px;
    z-index: 25;
    box-shadow: 0 20px 70px #0006;
    overflow: hidden;
  }
  .queue-icon.pin[aria-pressed='true'] {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .queue-panel header {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 14px 10px 10px 18px;
  }
  .queue-lead {
    flex: 1;
    display: grid;
    gap: 1px;
    min-width: 0;
  }
  .queue-panel h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
    letter-spacing: -0.2px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .queue-lead span {
    font-size: 11px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .queue-save {
    flex: none;
    padding: 5px 11px;
    border: 1px solid var(--line);
    border-radius: 999px;
    background: transparent;
    color: var(--ink);
    font-size: 11px;
  }
  .queue-save:disabled {
    color: var(--muted);
  }
  .queue-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    padding: 0;
    background: transparent;
    color: var(--muted);
    font-size: 18px;
    line-height: 1;
  }
  .queue-icon:hover:enabled {
    color: var(--ink);
    background: color-mix(in srgb, var(--ink) 7%, transparent);
    filter: none;
  }
  .queue-icon.close {
    font-size: 20px;
  }
  .queue-modes {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    padding: 0 14px 12px 16px;
    border-bottom: 1px solid var(--line);
  }
  .queue-modes button {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 11px;
    border-radius: 999px;
    background: var(--field);
    color: var(--muted);
    font-size: 12px;
    white-space: nowrap;
  }
  .queue-modes button[aria-pressed='true'] {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .queue-modes .grow {
    flex: 1;
  }
  .queue-modes .clear {
    padding: 5px 4px;
    background: transparent;
    font-size: 11px;
  }
  .queue-modes .clear:hover:enabled {
    color: var(--ink);
  }
  .queue-list {
    flex: 1;
    min-height: 0;
    overflow: auto;
    overscroll-behavior: contain;
    list-style: none;
    margin: 0;
    padding: 6px 6px 8px;
  }
  .queue-row {
    position: relative;
    border-radius: 7px;
  }
  .queue-row:hover {
    background: color-mix(in srgb, var(--ink) 5%, transparent);
  }
  .queue-row.current {
    background: color-mix(in srgb, var(--accent) 13%, transparent);
  }
  .queue-row.played .queue-title {
    opacity: 0.7;
  }
  .queue-title {
    display: grid;
    grid-template-columns: 22px 36px minmax(0, 1fr) auto;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 5px 10px 5px 6px;
    border-radius: 7px;
    background: transparent;
    color: var(--ink);
    text-align: left;
  }
  .queue-title:disabled {
    opacity: 1;
  }
  .queue-title:hover:enabled {
    filter: none;
  }
  .queue-row .n {
    display: flex;
    justify-content: flex-end;
    font-size: 11px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .queue-row.current .n,
  .queue-row.current .name b {
    color: var(--accent);
  }
  .queue-row .name {
    display: grid;
    min-width: 0;
  }
  .queue-row .name b,
  .queue-row .name small {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .queue-row .name b {
    font-size: 13px;
    font-weight: 500;
  }
  .queue-row .name small {
    font-size: 11px;
    color: var(--muted);
  }
  .queue-row .time {
    font-size: 11px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  /* Move/remove appear over the duration on hover or keyboard focus. */
  .row-actions {
    position: absolute;
    top: 50%;
    right: 6px;
    display: flex;
    gap: 1px;
    transform: translateY(-50%);
    opacity: 0;
    pointer-events: none;
    transition: opacity 0.12s;
  }
  .queue-row:hover .row-actions,
  .queue-row:focus-within .row-actions {
    opacity: 1;
    pointer-events: auto;
  }
  .queue-row:hover .time,
  .queue-row:focus-within .time {
    visibility: hidden;
  }
  .row-actions button {
    width: 26px;
    height: 26px;
    padding: 0;
    background: transparent;
    color: var(--muted);
    font-size: 14px;
    line-height: 1;
  }
  .row-actions button:hover:enabled {
    color: var(--ink);
    filter: none;
    background: color-mix(in srgb, var(--ink) 9%, transparent);
  }
  .queue-panel footer {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 6px 10px;
    border-top: 1px solid var(--line);
    font-size: 11px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .queue-panel p {
    margin: 12px 16px;
    padding: 24px;
    text-align: center;
    font-size: 12px;
    line-height: 1.6;
    color: var(--muted);
    border: 1px dashed var(--line);
    border-radius: 12px;
  }
  button:disabled {
    opacity: 0.45;
    transition: opacity 0s 0.4s;
  }
  @media (max-width: 480px) {
    .queue-panel {
      bottom: 132px;
    }
  }
</style>
