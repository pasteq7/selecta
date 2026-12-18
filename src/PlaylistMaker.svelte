<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Icon from './Icon.svelte';
  import PlaylistMakerFilter from './PlaylistMakerFilter.svelte';
  import CoverPicker from './CoverPicker.svelte';
  import PlaylistCover from './PlaylistCover.svelte';
  import Thumbnail from './Thumbnail.svelte';
  import { coverChoices, sameLook, usualLook, type Look } from './lib/playlistCover.svelte';
  import { motif } from './lib/sleeve';
  import { duration, longDuration, message, type Playlist } from './lib/types';
  import { lib } from './lib/library/store.svelte';
  import { openPlaylist, playRecipe, savedRecipe, saveLook, saveRecipe, updateRecipe } from './lib/library/playlists';
  import {
    autoName,
    chips,
    emptyDraft,
    filters,
    fromRecipe,
    toRecipe,
    type Draft,
    type Key,
  } from './lib/library/recipe';
  // Makes a playlist out of filters: one word per filter, each opening its choices, over a live list of the tracks.
  // Play fills the queue and saves nothing; Save keeps a playlist that fills itself from the filters.
  let {
    start = {},
    menu = null,
    playlist = null,
    onclose,
  }: {
    /** What is already chosen when it opens. */
    start?: Partial<Draft>;
    /** A filter that opens with the window. */
    menu?: Key | null;
    /** Edits this saved playlist. */
    playlist?: Playlist | null;
    onclose: () => void;
  } = $props();

  type Row = { id: number; title: string; artist: string; artKey: string | null; duration: number | null };
  type Result = {
    ids: number[];
    tracks: Row[];
    seconds: number;
    count?: number;
    capped?: boolean;
    total?: number;
    analysed?: number;
  };
  /** Tracks listed; the rest are counted. */
  const ROWS = 50;
  const another = () => Math.floor(Math.random() * 2 ** 31);

  let draft = $state.raw<Draft>(untrack(() => ({ ...emptyDraft(), ...start })));
  let typed = $state(untrack(() => playlist?.name ?? ''));
  let seed = $state(another());
  let rescored = $state(0);
  let loaded = $state(untrack(() => !playlist));
  let result = $state.raw<Result | null>(null);
  let looking = $state(true);
  let busy = $state(false);
  /** Why there is no list; `problem` is why Play or Save did not work. */
  let error = $state('');
  let problem = $state('');
  let trackName = $state('');
  /** How its cover looks, and whether that is being chosen. */
  let look = $state.raw<Look>(untrack(() => playlist?.look ?? usualLook()));
  let dressing = $state(false);
  const playing = untrack(() => lib.currentId);

  const names = $derived({
    track: trackName,
    playlist: (id: number) => lib.playlists.find((p) => p.id === id)?.name ?? '',
  });
  const set = $derived(chips(draft, names));
  const isSet = (key: Key) => set.some((c) => c.key === key);
  const name = $derived(autoName(draft, set));
  const varies = $derived(!!draft.mood || draft.order === 'random');
  const recipe = $derived(toRecipe(draft, seed));
  function change(patch: Partial<Draft>) {
    problem = '';
    const next = { ...draft, ...patch };
    if (next.mood?.track !== draft.mood?.track) trackName = '';
    // A mood picks at most 1,000 tracks.
    if (next.mood && next.tracks !== null) next.tracks = Math.min(next.tracks, 1000);
    draft = next;
  }

  // The live list. Only the last answer counts.
  let asked = 0;
  $effect(() => {
    const wanted = recipe;
    const shuffle = seed;
    void rescored;
    if (!loaded) return;
    const ticket = ++asked;
    looking = true;
    const timer = setTimeout(async () => {
      try {
        const found = await invoke<Result>('collection_action', {
          action:
            wanted.kind === 'mix'
              ? { kind: 'mixBuild', request: wanted.request }
              : { kind: 'smartPreview', rules: wanted.rules, seed: shuffle },
        });
        if (ticket !== asked) return;
        result = found;
        error = '';
        const lead = draft.mood?.track;
        if (lead !== undefined) trackName = found.tracks.find((t) => t.id === lead)?.title ?? trackName;
      } catch (e) {
        if (ticket !== asked) return;
        result = null;
        error = message(e);
      } finally {
        if (ticket === asked) looking = false;
      }
    }, 160);
    return () => clearTimeout(timer);
  });

  const count = $derived(result?.count ?? result?.ids.length ?? 0);
  const summary = $derived.by(() => {
    if (!result) return error ? '' : 'Looking through your library…';
    if (!count) return 'No tracks';
    const tracks = `${count.toLocaleString()}${result.capped ? '+' : ''} ${count === 1 ? 'track' : 'tracks'}`;
    return `${tracks} · ${longDuration(result.seconds)}`;
  });
  const covers = $derived(
    result
      ? [...new Set(result.tracks.flatMap((t) => (t.artKey ? [t.artKey] : [])))].slice(0, 4)
      : (playlist?.covers ?? null)
  );
  const ready = $derived(loaded && !looking && !busy && count > 0);
  const savable = $derived(loaded && !busy && !error);
  const learning = $derived(
    draft.mood && result?.total && (result.analysed ?? 0) < result.total
      ? `Still learning your music · ${Math.floor(((result.analysed ?? 0) / result.total) * 100)}% analysed`
      : ''
  );
  const empty = $derived(
    draft.popularity
      ? 'Nothing matches. Only albums with popularity scores can: open Popularity to score the others.'
      : learning
        ? 'Nothing fits yet. Selecta is still learning how your music sounds.'
        : 'Nothing matches all of this. Take a filter out to find more.'
  );

  // The menu: one word open at a time, its choices right under it and always inside the window.
  let open = $state<Key | 'ideas' | null>(null);
  let bar = $state<HTMLElement>();
  let words = $state<HTMLElement>();
  let panel = $state<HTMLElement>();
  let place = $state({ left: 0, top: 0, width: 340, height: 420 });
  const word = (key: string) => bar?.querySelector<HTMLElement>(`[data-key="${key}"]`);
  function position() {
    const at = open && word(open);
    if (!at || !bar || !dialog) return;
    const width = open === 'ideas' ? 380 : 340;
    const top = at.offsetTop + at.offsetHeight + 6;
    // Rects are in zoomed pixels (the text size), the rest in the window's own.
    const box = dialog.getBoundingClientRect();
    const below = ((box.bottom - bar.getBoundingClientRect().top) * dialog.offsetHeight) / box.height;
    place = {
      left: Math.max(0, Math.min(at.offsetLeft, bar.clientWidth - width)),
      top,
      width,
      height: Math.max(200, below - top - 14),
    };
  }
  async function toggle(key: Key | 'ideas', byKeyboard = false) {
    if (open === key) return shut();
    open = null;
    await tick();
    open = key;
    position();
    await tick();
    panel?.querySelector<HTMLElement>(byKeyboard ? '[data-first], button' : '[data-first]')?.focus();
  }
  function shut(restore = false) {
    const was = open;
    open = null;
    if (restore && was) word(was)?.focus();
  }
  /** Left and right go through the words, up and down through the choices. */
  function arrow(e: KeyboardEvent) {
    const at = document.activeElement as HTMLElement;
    const across = e.key === 'ArrowLeft' || e.key === 'ArrowRight';
    const within = across ? words : panel;
    if (!within?.contains(at)) {
      // Down steps into the choices under the open word.
      if (within && e.key === 'ArrowDown' && !at.matches('input')) {
        e.preventDefault();
        within.querySelector<HTMLElement>('button, input')?.focus();
      }
      return;
    }
    const all = [...within.querySelectorAll<HTMLElement>('button, input')];
    e.preventDefault();
    all[all.indexOf(at) + (e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : -1)]?.focus();
  }

  let dialog = $state<HTMLElement>();
  function keys(e: KeyboardEvent) {
    // The cover window is in front and has its own keys.
    if (dressing) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      if (open) shut(true);
      else onclose();
    } else if (e.key.startsWith('Arrow')) arrow(e);
    else if (e.key === 'Tab') {
      // Focus stays in the window.
      const all = [...(dialog?.querySelectorAll<HTMLElement>('button:not(:disabled), input') ?? [])];
      const edge = e.shiftKey ? all[0] : all[all.length - 1];
      const at = document.activeElement;
      if (at === edge || (e.shiftKey && at === dialog) || !dialog?.contains(at)) {
        e.preventDefault();
        (e.shiftKey ? all[all.length - 1] : all[0])?.focus();
      }
    }
  }

  async function play() {
    if (!ready || !result) return;
    busy = true;
    try {
      await playRecipe(typed.trim() || name, result.ids, recipe, sameLook(look, usualLook()) ? null : look);
      onclose();
    } catch (e) {
      problem = message(e);
    } finally {
      busy = false;
    }
  }
  async function save() {
    if (!savable) return;
    busy = true;
    const own = typed.trim();
    try {
      const id = playlist?.id ?? (await saveRecipe(own || name, recipe, !own));
      if (playlist) await updateRecipe(id, own || name, recipe, !own);
      if (!sameLook(look, playlist?.look ?? usualLook())) await saveLook(id, look);
      if (!playlist) openPlaylist(id);
      onclose();
    } catch (e) {
      problem = message(e);
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    const before = document.activeElement;
    dialog?.focus();
    if (playlist)
      savedRecipe(playlist)
        .then((saved) => {
          draft = fromRecipe(saved);
          // A name the window wrote goes on writing itself.
          if (typed === name) typed = '';
          loaded = true;
        })
        .catch((e) => {
          looking = false;
          error = message(e);
        });
    if (menu) void toggle(menu);
    return () => {
      if (before instanceof HTMLElement && before.isConnected) before.focus();
    };
  });
</script>

<svelte:window onkeydowncapture={keys} onresize={position} />
{#if dressing}<CoverPicker
    name={typed.trim() || name}
    {covers}
    motif={motif(draft)}
    smart
    {look}
    choices={() => coverChoices({ ids: result?.ids ?? [] })}
    onsave={(next) => {
      look = next;
      dressing = false;
    }}
    onclose={() => (dressing = false)}
  />{/if}

<div
  class="scrim"
  role="presentation"
  onpointerdown={(e) => {
    if (e.target === e.currentTarget) onclose();
  }}
>
  <div
    bind:this={dialog}
    class="maker"
    role="dialog"
    aria-modal="true"
    aria-label={playlist ? `Edit ${playlist.name}` : 'New smart playlist'}
    tabindex="-1"
    onpointerdown={(e) => {
      const at = e.target as HTMLElement;
      if (open && !panel?.contains(at) && !at.closest('[data-key]')) shut();
    }}
    onkeydown={(e) => {
      // Plain keys here are not the library's shortcuts (0–5 rate, Space plays).
      if (!e.ctrlKey && !e.altKey && !e.metaKey) e.stopPropagation();
    }}
  >
    <header>
      <button class="sleeve" aria-label="Change cover" title="Change cover" onclick={() => (dressing = true)}>
        <PlaylistCover name={typed.trim() || name} {covers} motif={motif(draft)} smart {look} />
        <span class="edit" aria-hidden="true"><Icon name="edit" size={14} /></span>
      </button>
      <div class="lead">
        <input
          class="name"
          bind:value={typed}
          placeholder={name}
          title={typed || name}
          aria-label="Name"
          maxlength="80"
          autocomplete="off"
          spellcheck="false"
        />
        <p class:dim={looking} aria-live="polite">{summary}</p>
      </div>
      <button class="close" aria-label="Close" onclick={onclose}><Icon name="close" size={18} /></button>
    </header>

    <div class="menu" bind:this={bar}>
      <div class="words" bind:this={words} role="toolbar" aria-label="Filters">
        {#each [['ideas', 'Ideas'] as const, ...filters] as [key, label] (key)}<button
            data-key={key}
            class:ideas={key === 'ideas'}
            class:set={key !== 'ideas' && isSet(key)}
            class:open={open === key}
            aria-expanded={open === key}
            onclick={(e) => void toggle(key, e.detail === 0)}
          >
            {label}
          </button>{/each}
      </div>
      {#if open}<div
          bind:this={panel}
          class="panel"
          role="group"
          aria-label={open === 'ideas' ? 'Ideas' : filters.find(([k]) => k === open)?.[1]}
          style:left={`${place.left}px`}
          style:top={`${place.top}px`}
          style:width={`${place.width}px`}
          style:max-height={`${place.height}px`}
        >
          <PlaylistMakerFilter
            {open}
            {draft}
            {playing}
            editing={playlist?.id ?? null}
            onset={change}
            onscored={() => rescored++}
            ondone={() => shut(true)}
          />
        </div>{/if}
    </div>

    <div class="chips">
      {#each set as chip (chip.id)}<span class="chip">
          {#if chip.key}{@const key = chip.key}<button
              class="what"
              data-key={key}
              title={chip.text}
              onclick={(e) => void toggle(key, e.detail === 0)}
            >
              {chip.text}
            </button>{:else}<span class="what" title={chip.text}>{chip.text}</span>{/if}<button
            class="off"
            aria-label={`Remove ${chip.text}`}
            onclick={() => change(chip.clear)}
          >
            <Icon name="close" size={13} />
          </button>
        </span>{/each}
    </div>

    <div class="list">
      {#if error}<p class="note" role="alert">{error}</p>
      {:else if result && !count}<p class="note">{empty}</p>
      {:else if result}<ol class:dim={looking} aria-label="Tracks">
          {#each result.tracks.slice(0, ROWS) as t, i (t.id)}<li>
              <span class="n">{i + 1}</span>
              <span class="art"><Thumbnail artKey={t.artKey} label={t.title} small /></span>
              <span class="title">{t.title}</span>
              <span class="artist">{t.artist}</span>
              <span class="time">{t.duration ? duration(t.duration) : ''}</span>
            </li>{/each}
          {#if count > ROWS}<li class="rest">and {(count - ROWS).toLocaleString()} more</li>{/if}
        </ol>{/if}
    </div>

    <footer>
      <span class="status" class:wrong={!!problem} role="status">{problem || learning}</span>
      {#if varies}<button class="plain" disabled={!ready} onclick={() => (seed = another())}>Shuffle again</button>{/if}
      {#if set.length}<button class="plain" onclick={() => change(emptyDraft())}>Clear all</button>{/if}
      {#if playlist}
        <button class="second" disabled={!ready} onclick={() => void play()}>Play</button>
        <button class="first" disabled={!savable} onclick={() => void save()}>Save changes</button>
      {:else}
        <button class="second" disabled={!savable} onclick={() => void save()}>Save playlist</button>
        <button class="first" disabled={!ready} onclick={() => void play()}><Icon name="play" size={16} />Play</button>
      {/if}
    </footer>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 70;
    display: grid;
    grid-template-rows: minmax(0, 1fr);
    /* Not auto: a long title in the list would widen the column, and the window with it. */
    grid-template-columns: minmax(0, 1fr);
    place-items: center;
    padding: 24px;
    background: color-mix(in srgb, var(--canvas) 45%, #000a);
  }
  .maker {
    width: min(1000px, 100%);
    height: min(640px, 100%);
    display: flex;
    flex-direction: column;
    padding: 26px 32px 22px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 20px;
    box-shadow: 0 30px 80px #0007;
    animation: rise 0.2s ease-out;
  }
  .maker:focus-visible {
    outline: none;
  }

  header {
    flex: none;
    display: flex;
    align-items: center;
    gap: 20px;
  }
  .sleeve {
    position: relative;
    flex: none;
    width: 84px;
    padding: 0;
    background: transparent;
  }
  .edit {
    position: absolute;
    right: 5px;
    bottom: 5px;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: #000a;
    color: #fff;
    opacity: 0.75;
  }
  .sleeve:hover .edit,
  .sleeve:focus-visible .edit {
    opacity: 1;
  }
  .art :global(.cover) {
    width: 100%;
    height: 100%;
    border: 0;
    border-radius: 0;
  }
  .lead {
    flex: 1;
    min-width: 0;
  }
  .name {
    width: calc(100% + 8px);
    margin: 0 0 0 -8px;
    padding: 2px 8px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    font-size: 26px;
    font-weight: 600;
    letter-spacing: -0.4px;
    text-overflow: ellipsis;
    transition: background 0.15s;
  }
  .name::placeholder {
    color: var(--ink);
  }
  .name:hover {
    background: color-mix(in srgb, var(--ink) 4%, transparent);
  }
  .name:focus {
    outline: none !important;
    background: var(--field);
  }
  .name:focus::placeholder {
    color: var(--muted);
  }
  .lead p {
    min-height: 1.4em;
    margin: 3px 0 0;
    font-size: 14px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    transition: opacity 0.2s;
  }
  .dim {
    opacity: 0.55;
  }
  .close {
    flex: none;
    align-self: flex-start;
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    margin: -8px -14px 0 0;
    padding: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
  }
  .close:hover {
    background: color-mix(in srgb, var(--ink) 7%, transparent);
    color: var(--ink);
  }

  .menu {
    flex: none;
    position: relative;
    z-index: 2;
    margin: 18px -11px 0;
  }
  .words {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
  }
  .words button {
    height: 36px;
    padding: 0 11px;
    border-radius: 8px;
    background: transparent;
    color: var(--muted);
    font-size: 14px;
    transition:
      background 0.12s,
      color 0.12s;
  }
  .words button:hover {
    color: var(--ink);
    filter: none;
  }
  .words button.set {
    color: var(--ink);
  }
  .words button.open {
    background: var(--field);
    color: var(--ink);
  }
  .words button.ideas {
    color: var(--accent);
  }
  .panel {
    position: absolute;
    overflow-y: auto;
    padding: 10px;
    background: var(--field);
    border: 1px solid var(--line);
    border-radius: 14px;
    box-shadow: 0 18px 40px #0006;
    scrollbar-width: thin;
    animation: drop 0.14s ease-out;
  }

  .chips {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    min-height: 34px;
    max-height: 74px;
    margin: 10px 0 14px;
    overflow-y: auto;
    scrollbar-width: thin;
  }
  .chip {
    display: flex;
    align-items: center;
    max-width: 320px;
    height: 34px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--accent) 18%, var(--panel));
    font-size: 14px;
  }
  .chip button {
    height: 34px;
    background: transparent;
    font-size: 14px;
  }
  .chip button:focus-visible {
    outline-offset: -2px;
  }
  .chip .what {
    min-width: 0;
    padding: 0 0 0 14px;
    overflow: hidden;
    border-radius: 999px 0 0 999px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chip .off {
    flex: none;
    display: grid;
    place-items: center;
    width: 32px;
    padding: 0;
    border-radius: 999px;
    color: var(--muted);
  }
  .chip .off:hover {
    color: var(--ink);
  }

  .list {
    flex: 1;
    min-height: 0;
    display: flex;
    border-block: 1px solid var(--line);
  }
  ol {
    flex: 1;
    min-width: 0;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
    scrollbar-width: thin;
    transition: opacity 0.2s;
  }
  li {
    display: flex;
    align-items: center;
    gap: 16px;
    height: 50px;
    padding-right: 8px;
    font-size: 14px;
  }
  li + li {
    border-top: 1px solid var(--line);
  }
  .n {
    flex: none;
    width: 22px;
    text-align: right;
    font-size: 13px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .art {
    flex: none;
    display: grid;
    width: 38px;
    height: 38px;
    overflow: hidden;
    border-radius: 5px;
  }
  .title,
  .artist {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .title {
    flex: 1.4 1 0;
  }
  .artist {
    flex: 1 1 0;
    color: var(--muted);
  }
  .time {
    flex: none;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .rest {
    justify-content: center;
    font-size: 13px;
    color: var(--muted);
  }
  .note {
    max-width: 380px;
    margin: auto;
    text-align: center;
    font-size: 14px;
    line-height: 1.6;
    color: var(--muted);
  }

  footer {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    padding-top: 18px;
  }
  .status {
    flex: 1 1 0;
    min-width: 0;
    font-size: 13px;
    color: var(--muted);
  }
  .status.wrong {
    color: var(--error);
  }
  footer button {
    flex: none;
    border-radius: 999px;
    font-size: 14px;
    white-space: nowrap;
  }
  .plain {
    padding: 10px 12px;
    background: transparent;
    color: var(--muted);
  }
  .plain:hover:enabled {
    color: var(--ink);
  }
  .second {
    padding: 11px 18px;
    background: var(--field);
  }
  .first {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 11px 22px;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
  @keyframes drop {
    from {
      opacity: 0;
      transform: translateY(-4px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .maker,
    .panel {
      animation: none;
    }
  }
</style>
