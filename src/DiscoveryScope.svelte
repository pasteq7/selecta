<script lang="ts">
  import Busy from './Busy.svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { onDestroy, tick } from 'svelte';
  import { dismissible } from './lib/dismissible';
  import type { Playlist, Root } from './lib/types';
  let {
    choice,
    label,
    roots,
    onchoose,
  }: { choice: string; label: string; roots: Root[]; onchoose: (value: string, label: string) => void } = $props();
  let opened = $state(false),
    search = $state(''),
    genres = $state<string[]>([]),
    folders = $state<{ id: number; label: string }[]>([]),
    playlists = $state<Playlist[]>([]),
    offset = $state(0),
    busy = $state(false),
    error = $state(''),
    room = $state(420),
    above = $state(false);
  let epoch = 0,
    timer: ReturnType<typeof setTimeout> | undefined;
  let picker: HTMLDetailsElement;
  onDestroy(() => {
    epoch++;
    clearTimeout(timer);
  });
  async function load() {
    const token = ++epoch;
    busy = true;
    error = '';
    try {
      const [g, f, p] = await Promise.all([
        invoke<string[]>('library_facets', { request: { kind: 'genre', prefix: search, offset: 0 } }),
        // Single folders only while searching: a big library has thousands, and they buried genres and playlists.
        search.trim()
          ? invoke<typeof folders>('discovery_action', {
              action: { kind: 'folders', rootId: null, offset, prefix: search },
            })
          : Promise.resolve([]),
        invoke<Playlist[]>('collection_action', { action: { kind: 'playlists' } }),
      ]);
      if (token === epoch) {
        genres = g;
        folders = f;
        playlists = p.filter((x) => x.count > 0);
      }
    } catch (e) {
      if (token === epoch) error = String(e);
    } finally {
      if (token === epoch) busy = false;
    }
  }
  /**
   * Fits the list to the space the scroll area actually shows, so its end is never hidden behind the
   * player bar: below the picker when that leaves enough room, otherwise above it if that has more.
   */
  function fit() {
    const box = picker.getBoundingClientRect();
    const scale = box.height / Math.max(1, picker.offsetHeight) || 1;
    let top = 0,
      bottom = innerHeight;
    for (let node = picker.parentElement; node; node = node.parentElement) {
      if (getComputedStyle(node).overflowY === 'visible') continue;
      const clip = node.getBoundingClientRect();
      top = Math.max(top, clip.top);
      bottom = Math.min(bottom, clip.bottom);
    }
    // The player bar is fixed over the bottom of the page rather than beside it.
    const bar = document.querySelector('.player-bar')?.getBoundingClientRect();
    if (bar?.height) bottom = Math.min(bottom, bar.top);
    const gap = 12 * scale;
    const below = (bottom - box.bottom - gap) / scale,
      over = (box.top - top - gap) / scale;
    above = below < 260 && over > below;
    room = Math.max(160, Math.min(440, above ? over : below));
  }
  function searchChanged() {
    offset = 0;
    epoch++;
    clearTimeout(timer);
    timer = setTimeout(() => void load(), 180);
  }
  const shownPlaylists = $derived(
    playlists.filter((p) => p.name.toLocaleLowerCase().includes(search.trim().toLocaleLowerCase()))
  );
  function choose(value: string, text: string) {
    onchoose(value, text);
    opened = false;
    picker.open = false;
    void tick().then(() => picker.querySelector('summary')?.focus());
  }
</script>

<svelte:window onresize={() => opened && fit()} />
<details
  class="scope-picker"
  use:dismissible
  bind:this={picker}
  bind:open={opened}
  ontoggle={(event) => {
    if (event.currentTarget.open) {
      fit();
      void load();
      picker.querySelector('input')?.focus();
    }
  }}
>
  <summary aria-label="Discovery scope">
    <strong>{label || 'Choose a genre, playlist or folder'}</strong><span aria-hidden="true">⌄</span>
  </summary>
  <div class="scope-popover" class:above style:max-height="{room}px">
    <input
      aria-label="Search discovery scopes"
      placeholder="Search genres, playlists and folders…"
      bind:value={search}
      oninput={searchChanged}
    />
    {#if error}<p role="alert">{error} <button onclick={load}>Retry</button></p>{/if}
    {#if busy}<Busy size="small" label="Loading scopes" />{/if}
    <section aria-label="Genres">
      <h2>Genres</h2>
      {#each genres as genre}<button
          data-scope={`genre:${genre}`}
          aria-pressed={choice === `genre:${genre}`}
          onclick={() => choose(`genre:${genre}`, genre || 'Unknown genre')}
        >
          {genre || 'Unknown genre'}
        </button>{/each}
    </section>
    {#if shownPlaylists.length}<section aria-label="Playlists">
        <h2>Playlists</h2>
        {#each shownPlaylists as playlist (playlist.id)}<button
            data-scope={`playlist:${playlist.id}`}
            aria-pressed={choice === `playlist:${playlist.id}`}
            onclick={() => choose(`playlist:${playlist.id}`, playlist.name)}
          >
            {playlist.name}
            <small>
              {playlist.count.toLocaleString()}
              {playlist.count === 1 ? 'track' : 'tracks'}{playlist.smart ? ' · smart' : playlist.mix ? ' · mix' : ''}
            </small>
          </button>{/each}
      </section>{/if}
    <section aria-label="Music folders">
      <h2>Music folders</h2>
      {#each roots.filter((r) => r.label.toLocaleLowerCase().includes(search.toLocaleLowerCase())) as root}<button
          data-scope={`root:${root.id}`}
          aria-pressed={choice === `root:${root.id}`}
          onclick={() => choose(`root:${root.id}`, root.label)}
        >
          {root.label} <small>All subfolders</small>
        </button>{/each}{#each folders as folder}<button
          data-scope={`folder:${folder.id}`}
          aria-pressed={choice === `folder:${folder.id}`}
          onclick={() => choose(`folder:${folder.id}`, folder.label)}
        >
          {folder.label}
        </button>{/each}
      {#if !search.trim() && roots.length}<p class="hint">Search to pick a single folder.</p>{/if}
    </section>
    {#if search.trim() && (offset || folders.length >= 50)}<div class="scope-pages">
        <button
          disabled={!offset || busy}
          onclick={() => {
            offset = Math.max(0, offset - 50);
            void load();
          }}
        >
          Previous folders
        </button><button
          disabled={folders.length < 50 || busy}
          onclick={() => {
            offset += 50;
            void load();
          }}
        >
          More folders
        </button>
      </div>{/if}
    {#if !busy && !genres.length && !folders.length && !playlists.length && !roots.length}<p>
        No indexed music yet. Add and scan a music folder in Settings.
      </p>{/if}
  </div>
</details>

<style>
  .scope-picker {
    position: relative;
    min-width: 0;
    max-width: 100%;
  }
  summary {
    display: flex;
    gap: 10px;
    align-items: center;
    justify-content: space-between;
    cursor: pointer;
    list-style: none;
    font-size: 13px;
    padding: 9px 14px;
    min-width: 170px;
    border-radius: 999px;
    background: var(--panel);
  }
  summary:hover {
    background: var(--field);
  }
  summary > span {
    color: var(--muted);
  }
  summary strong {
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 24ch;
  }
  summary::-webkit-details-marker {
    display: none;
  }
  .scope-popover {
    position: absolute;
    top: calc(100% + 6px);
    left: 0;
    z-index: 12;
    width: min(390px, calc(100vw / var(--font-scale, 1) - 70px));
    overflow: auto;
    overscroll-behavior: contain;
    animation: dsc-pop 0.16s ease-out;
    padding: 14px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 12px;
    box-shadow: 0 18px 40px #0004;
  }
  .scope-popover.above {
    top: auto;
    bottom: calc(100% + 6px);
  }
  .scope-popover input {
    width: 100%;
    padding: 9px;
    background: var(--field);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 5px;
    font: inherit;
    font-size: 13px;
  }
  .scope-popover section {
    display: grid;
    gap: 2px;
  }
  .scope-popover h2 {
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 1px;
    color: var(--muted);
    font-weight: 500;
    margin: 15px 7px 6px;
  }
  .scope-popover button {
    text-align: left;
    font-size: 12px;
    background: transparent;
    color: var(--ink);
    border: 0;
    padding: 8px 7px;
    overflow-wrap: anywhere;
  }
  .scope-popover button[aria-pressed='true'] {
    background: var(--field);
    color: var(--accent);
  }
  .scope-popover button:hover {
    background: var(--field);
  }
  .scope-popover small {
    font-size: 10px;
    color: var(--muted);
    margin-left: 8px;
  }
  .scope-popover p.hint {
    margin: 2px 7px 0;
    font-size: 11px;
    line-height: 1.4;
  }
  .scope-pages {
    display: flex;
    justify-content: space-between;
    border-top: 1px solid var(--line);
    margin-top: 10px;
    padding-top: 8px;
  }
  .scope-pages button {
    font-size: 11px;
    color: var(--muted);
  }
  .scope-popover p {
    font-size: 12px;
    color: var(--muted);
    line-height: 1.7;
  }
</style>
