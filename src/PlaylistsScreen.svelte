<script lang="ts">
  import Icon from './Icon.svelte';
  import PlaylistCover from './PlaylistCover.svelte';
  import PlaylistDock from './PlaylistDock.svelte';
  import PlaylistImport from './PlaylistImport.svelte';
  import { savePlaylists } from './lib/library/navigation';
  import { applyImport, chooseImport, exportPlaylist, exportPlaylists } from './lib/library/playlistFiles';
  import { lib, type MenuItem } from './lib/library/store.svelte';
  import { drawnStyle, isSmart } from './lib/playlistCover.svelte';
  import { playlistMotif } from './lib/sleeve';
  import type { Playlist, PlaylistOrder } from './lib/types';
  // Playlists tab: every playlist as a cover tile, smart ones below. Right-click a tile for its menu
  // (data-side="playlist"). Exporting several turns the same grid into a choice; an import that needs
  // a decision takes its place (`lib.playlistTask`).
  let {
    playlists,
    size,
    scroll,
    onscrolled,
    disabled,
    onopen,
    onplay,
    onnew,
    onmake,
    onmenu,
  }: {
    playlists: Playlist[];
    size: number;
    /** Where the grid was left; it opens there again. */
    scroll: number;
    onscrolled: (top: number) => void;
    disabled: boolean;
    onopen: (id: number) => void;
    onplay: (id: number) => void;
    onnew: () => void;
    /** Opens the playlist maker. */
    onmake: () => void;
    onmenu: (actions: MenuItem[], origin: HTMLElement) => void;
  } = $props();

  const orders: [PlaylistOrder, string][] = [
    ['name', 'Name'],
    ['newest', 'Newest'],
    ['tracks', 'Most tracks'],
  ];
  // The list comes sorted by name; ids only grow, so the highest is the newest.
  const sorted = $derived(
    lib.playlistOrder === 'newest'
      ? [...playlists].sort((a, b) => b.id - a.id)
      : lib.playlistOrder === 'tracks'
        ? [...playlists].sort((a, b) => b.count - a.count)
        : playlists
  );
  const task = $derived(lib.playlistTask);
  const exporting = $derived(task?.kind === 'export' ? task : null);
  const filled = $derived(playlists.filter((p) => p.count));
  const chosen = $derived(exporting ? filled.filter((p) => !exporting.off.includes(p.id)) : []);
  // An empty playlist has nothing to export.
  const visible = $derived(exporting ? sorted.filter((p) => p.count) : sorted);
  const sections = $derived(
    [
      { label: 'Playlists', items: visible.filter((p) => !isSmart(p)) },
      { label: 'Smart playlists', items: visible.filter(isSmart) },
    ].filter((s) => s.items.length)
  );

  let moreButton = $state<HTMLElement>();
  function more(origin: HTMLElement) {
    onmenu(
      [
        { label: 'Import…', run: () => void chooseImport() },
        ...(filled.length ? [{ label: 'Export…', run: () => (lib.playlistTask = { kind: 'export', off: [] }) }] : []),
        ...orders.map(([order, label], i) => ({
          label,
          heading: i ? undefined : 'Sort by',
          radio: true,
          checked: () => lib.playlistOrder === order,
          run: () => {
            lib.playlistOrder = order;
            savePlaylists();
          },
        })),
      ],
      origin
    );
  }
  const leave = () => (lib.playlistTask = null);
  // Back on the covers, however it ended: the keyboard is where it was before.
  let away = false;
  $effect(() => {
    if (away && !task) moreButton?.focus();
    away = !!task;
  });
  function toggle(id: number) {
    if (!exporting) return;
    exporting.off = exporting.off.includes(id) ? exporting.off.filter((n) => n !== id) : [...exporting.off, id];
  }
  async function save() {
    const done =
      chosen.length === 1
        ? await exportPlaylist(chosen[0].id, chosen[0].name)
        : await exportPlaylists(chosen.map((p) => p.id));
    if (done) leave();
  }
  // Coming back from another tab: put the grid back where it was left. Tiles keep their size before their
  // covers load, so the height is right at once; a few frames cover a late layout.
  function keepScroll(node: HTMLElement) {
    const target = scroll;
    let restoring = target > 0;
    let tries = 0;
    let frame = 0;
    const settle = () => {
      node.scrollTop = target;
      if (Math.abs(node.scrollTop - target) > 1 && tries++ < 12) frame = requestAnimationFrame(settle);
      else restoring = false;
    };
    if (restoring) settle();
    const remember = () => {
      if (!restoring) onscrolled(node.scrollTop);
    };
    node.addEventListener('scroll', remember, { passive: true });
    return {
      destroy() {
        cancelAnimationFrame(frame);
        node.removeEventListener('scroll', remember);
      },
    };
  }
  const tracks = (n: number) => `${n.toLocaleString()} ${n === 1 ? 'track' : 'tracks'}`;
</script>

{#snippet cover(p: Playlist)}<PlaylistCover
    name={p.name}
    covers={p.covers}
    motif={playlistMotif(p)}
    smart={isSmart(p)}
    look={p.look}
    titled
  />{/snippet}
{#snippet caption(p: Playlist)}<span class="name" title={p.name}>{p.name}</span>
  <small>{p.count ? tracks(p.count) : 'Empty'}</small>{/snippet}

<div class="page">
  {#if task?.kind === 'import'}
    <PlaylistImport files={task.files} onimport={(picks) => applyImport(task.id, picks)} oncancel={leave} />
  {:else if !playlists.length}
    <div class="first">
      <h1>Your first playlist</h1>
      <p>Start one here, or right-click any track and add it.</p>
      <div>
        <button class="main" onclick={onnew}>New playlist</button>
        <button class="word" onclick={onmake}>Smart playlist</button>
        <button class="word" onclick={() => void chooseImport()}>Import</button>
      </div>
    </div>
  {:else}
    <div class="playlists" class:exporting use:keepScroll>
      <header>
        {#if exporting}
          <div>
            <h1>Export</h1>
            <p>{chosen.length ? 'Click a cover to leave it out' : 'Click the covers you want'}</p>
          </div>
          <div class="actions">
            <button
              class="word"
              onclick={() => (exporting.off = chosen.length === filled.length ? filled.map((p) => p.id) : [])}
            >
              {chosen.length === filled.length ? 'Clear' : 'All'}
            </button><button class="word" onclick={leave}>Cancel</button>
          </div>
        {:else}
          <h1>Playlists</h1>
          <div class="actions">
            <button
              class="smart"
              title="Choose a mood, a genre, what you like or never played, then play it or keep it"
              onclick={onmake}
            >
              <Icon name="sparkle" size={14} /> Smart playlist
            </button><button class="round" aria-label="New playlist" title="New playlist" onclick={onnew}>
              <Icon name="plus" size={18} />
            </button><button
              class="round"
              aria-label="More actions for playlists"
              title="More"
              aria-haspopup="menu"
              bind:this={moreButton}
              onclick={(e) => more(e.currentTarget)}
            >
              <Icon name="more" size={18} />
            </button>
          </div>
        {/if}
      </header>

      {#each sections as section (section.label)}
        {#if section.label !== 'Playlists'}<h2>{section.label}</h2>{/if}
        <div class="grid" style:--tile={`${size}px`}>
          {#each section.items as p (p.id)}
            {#if exporting}
              <button class="tile pick" aria-pressed={!exporting.off.includes(p.id)} onclick={() => toggle(p.id)}>
                <span class="frame">{@render cover(p)}</span>
                <span class="caption">
                  <span>{@render caption(p)}</span>
                  <span class="dot"><Icon name="check" size={11} /></span>
                </span>
              </button>
            {:else}
              <div class="tile">
                <div class="frame" class:stacked={drawnStyle(p.look, isSmart(p), p.covers ?? []) === 'stack'}>
                  <button
                    class="art"
                    data-side="playlist"
                    data-id={p.id}
                    data-label={p.name}
                    aria-label={`Open ${p.name}`}
                    onclick={() => onopen(p.id)}
                  >
                    {@render cover(p)}
                  </button>{#if p.count}<button
                      class="play"
                      aria-label={`Play ${p.name}`}
                      title={`Play ${p.name}`}
                      {disabled}
                      onclick={() => onplay(p.id)}
                    >
                      <Icon name="play" size={14} />
                    </button>{/if}
                </div>
                {@render caption(p)}
              </div>
            {/if}
          {/each}
        </div>
      {/each}
    </div>
    {#if exporting}<PlaylistDock
        count={chosen.length}
        label={chosen.length === 1 ? 'Save file' : 'Choose folder'}
        run={save}
      />{/if}
  {/if}
</div>

<style>
  .page {
    position: relative;
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
  }
  .playlists {
    flex: 1;
    min-height: 0;
    overflow: auto;
    /* The same page margin as Recent: independent of the collection padding setting. */
    padding: 0 clamp(16px, 3vw, 32px) 32px;
  }
  /* The last row can scroll clear of the bar. */
  .playlists.exporting {
    padding-bottom: 96px;
  }
  /* One height for both views, so the covers stay where they are. */
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    min-height: 76px;
  }
  h1 {
    margin: 0;
    font-size: 22px;
    font-weight: 600;
    letter-spacing: -0.4px;
  }
  header p {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--muted);
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: none;
  }
  .smart {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 8px 15px 8px 12px;
    border-radius: 999px;
    font-size: 12px;
    font-weight: 600;
  }
  .smart :global(svg) {
    color: var(--accent);
  }
  .round {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    padding: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
  }
  .word {
    padding: 8px 12px;
    border-radius: 999px;
    background: transparent;
    font-size: 12px;
    color: var(--muted);
  }
  .round:hover,
  .round:focus-visible,
  .word:hover,
  .word:focus-visible {
    background: var(--panel);
    color: var(--ink);
  }
  h2 {
    margin: 40px 0 0;
    font-size: 14px;
    font-weight: 600;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(var(--tile), 1fr));
    gap: 28px 22px;
  }
  h2 + .grid {
    margin-top: 14px;
  }
  .tile {
    display: grid;
    gap: 2px;
    min-width: 0;
  }
  .frame {
    position: relative;
    margin-bottom: 8px;
  }
  .art {
    display: block;
    width: 100%;
    padding: 0;
    border: 0;
    border-radius: var(--artwork-radius, 8px);
    background: transparent;
    transition: transform 0.15s;
  }
  .art:hover,
  .art:focus-visible {
    background: transparent;
    transform: translateY(-2px);
  }
  /* The keyboard focus ring follows the front cover of a stack, not the square around it. */
  :global(:root[data-input='keyboard']) .stacked .art:focus-visible {
    outline: none !important;
  }
  :global(:root[data-input='keyboard']) .stacked .art:focus-visible :global(.first) {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .play {
    position: absolute;
    right: 8px;
    bottom: 8px;
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: var(--accent);
    color: var(--on-accent);
    box-shadow: 0 2px 8px #0005;
    opacity: 0;
    transform: translateY(4px);
    transition:
      opacity 0.15s,
      transform 0.15s;
  }
  /* The front cover of a stack ends short of the frame. */
  .stacked .play {
    right: calc(14% + 8px);
  }
  .tile:hover .play:enabled,
  .play:focus-visible {
    opacity: 1;
    transform: none;
  }
  /* Exporting: what is left out fades; its tick sits by the name, never on the cover. */
  .pick {
    padding: 0;
    border-radius: var(--artwork-radius, 8px);
    background: transparent;
    font: inherit;
    text-align: left;
  }
  .pick:hover {
    filter: none;
  }
  .pick .frame {
    transition:
      opacity 0.3s,
      filter 0.3s,
      transform 0.3s cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  .pick[aria-pressed='false'] .frame {
    opacity: 0.2;
    filter: saturate(0.2);
    transform: scale(0.97);
  }
  .pick[aria-pressed='false']:hover .frame {
    opacity: 0.4;
  }
  .pick[aria-pressed='false'] .name {
    color: var(--muted);
  }
  .caption {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .caption > span:first-child {
    display: grid;
    flex: 1;
    gap: 2px;
    min-width: 0;
  }
  .dot {
    display: grid;
    flex: none;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--muted) 60%, transparent);
    color: transparent;
    transition: background 0.2s;
  }
  [aria-pressed='true'] .dot {
    background: var(--accent);
    box-shadow: none;
    color: var(--on-accent);
  }
  .name {
    overflow: hidden;
    font-size: 13px;
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tile small {
    font-size: 11px;
    color: var(--muted);
  }
  .first {
    display: grid;
    flex: 1;
    align-content: center;
    justify-items: center;
    gap: 6px;
    padding: 24px;
    text-align: center;
  }
  .first p {
    margin: 0;
    font-size: 13px;
    color: var(--muted);
  }
  .first div {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 6px;
    margin-top: 16px;
  }
  .main {
    padding: 8px 18px;
    border-radius: 999px;
    background: var(--accent);
    color: var(--on-accent);
    font-size: 12px;
    font-weight: 600;
  }
  @media (prefers-reduced-motion: reduce) {
    .pick .frame {
      transition: none;
    }
  }
</style>
