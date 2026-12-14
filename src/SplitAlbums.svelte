<script lang="ts">
  import Busy from './Busy.svelte';
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Icon from './Icon.svelte';
  import Thumbnail from './Thumbnail.svelte';
  import { lib } from './lib/library/store.svelte';
  import { message } from './lib/types';
  type Choice = { value: string; count: number; codes: string };
  type Field = { name: 'album' | 'albumArtist' | 'year'; choices: Choice[] };
  type Part = {
    albumKey: string;
    tracks: number;
    album: string;
    albumArtist: string;
    year: number | null;
    artKey: string | null;
    sample: string[];
  };
  type Split = {
    id: string;
    rootLabel: string;
    folder: string;
    tracks: number;
    ids: number[];
    parts: Part[];
    fields: Field[];
    unfixable: string | null;
  };
  type Page = { splits: Split[]; total: number; offset: number };
  let {
    onclose,
    onplay,
    onsaved,
  }: { onclose: () => void; onplay: (key: string, name: string) => void; onsaved: () => void } = $props();
  const labels = { album: 'Album title', albumArtist: 'Album artist', year: 'Year' } as const;
  const why = { album: 'titles differ', albumArtist: 'album artists differ', year: 'years differ' } as const;
  const HIDDEN = 'selecta.splitAlbums.hidden';
  let modal: HTMLDialogElement;
  let splits = $state<Split[]>([]);
  let total = $state(0);
  let loading = $state(true);
  let error = $state('');
  let notice = $state('');
  let working = $state('');
  let loaded = $state(0);
  let hidden = $state<string[]>([]);
  // Chosen value for each field of each split, majority first.
  let picks = $state<Record<string, Record<string, string>>>({});
  const read = (): string[] => {
    try {
      const v = JSON.parse(localStorage.getItem(HIDDEN) ?? '[]');
      return Array.isArray(v) ? v.filter((x) => typeof x === 'string') : [];
    } catch {
      return [];
    }
  };
  const remember = (list: string[]) => {
    hidden = list;
    try {
      localStorage.setItem(HIDDEN, JSON.stringify(list.slice(-500)));
    } catch {
      /* the choice only lasts for this window */
    }
  };
  const selectable = (f: Field) => (f.name === 'year' ? f.choices : f.choices.filter((c) => c.value !== ''));
  async function more() {
    loading = true;
    error = '';
    try {
      const page = await invoke<Page>('collection_action', { action: { kind: 'splitAlbums', offset: loaded } });
      loaded += page.splits.length;
      total = page.total;
      for (const s of page.splits) {
        picks[s.id] = Object.fromEntries(s.fields.map((f) => [f.name, selectable(f)[0]?.value ?? '']));
      }
      splits = [...splits, ...page.splits];
    } catch (e) {
      error = message(e);
    } finally {
      loading = false;
    }
  }
  onMount(() => {
    hidden = read();
    modal.showModal();
    void more();
  });
  async function merge(s: Split) {
    working = s.id;
    error = notice = '';
    const chosen = picks[s.id] ?? {};
    const patch: Record<string, { value: string | number | null }> = {};
    for (const f of s.fields) {
      const v = chosen[f.name] ?? '';
      patch[f.name] = { value: f.name === 'year' ? (v === '' ? null : Number(v)) : v };
    }
    try {
      const r = await invoke<{ files?: { keptInApp: number; reason: string | null } }>('collection_action', {
        action: { kind: 'fixSplit', ids: s.ids, patch },
      });
      splits = splits.filter((x) => x.id !== s.id);
      total = Math.max(0, total - 1);
      loaded = Math.max(0, loaded - 1);
      notice = r.files?.keptInApp
        ? `Merged. ${r.files.keptInApp} track${r.files.keptInApp === 1 ? '' : 's'} saved in Selecta only. ${r.files.reason ?? ''}`
        : 'Merged into one album.';
      onsaved();
    } catch (e) {
      error = message(e);
    } finally {
      working = '';
    }
  }
  let q = $state('');
  // Searching must see every folder, not just the pages loaded so far.
  async function everything() {
    while (!loading && !error && loaded < total) await more();
  }
  const norm = (s: string) => s.normalize('NFKC').toLowerCase();
  let shown = $derived.by(() => {
    const words = norm(q).split(/\s+/).filter(Boolean);
    return splits.filter(
      (s) =>
        !hidden.includes(s.id) &&
        (!words.length ||
          words.every((w) =>
            norm(
              [s.rootLabel, s.folder, ...s.parts.flatMap((p) => [p.album, p.albumArtist, ...p.sample])].join(' ')
            ).includes(w)
          ))
    );
  });
</script>

<dialog
  bind:this={modal}
  oncancel={(e) => {
    e.preventDefault();
    onclose();
  }}
  onclick={(e) => {
    if (e.target === modal) onclose();
  }}
  aria-labelledby="split-title"
  class="split"
>
  <header>
    <div class="title">
      <h2 id="split-title">Split albums</h2>
      <p>
        {#if loading && !splits.length}Scanning…{:else}{shown.length.toLocaleString()}
          {shown.length === 1 ? 'folder' : 'folders'} where one album is indexed as several{/if}
      </p>
    </div>
    <button class="icon" aria-label="Close split albums" onclick={onclose}><Icon name="close" size={16} /></button>
  </header>
  <div class="search">
    <Icon name="search" size={14} />
    <input
      type="search"
      placeholder="Search folder, album, artist or track"
      aria-label="Search split albums"
      bind:value={q}
      oninput={() => void everything()}
    />
  </div>
  {#if error || lib.error || notice}<div class="messages">
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      {#if lib.error}<p class="error" role="alert">{lib.error}</p>{/if}
      {#if notice}<p class="notice" role="status">{notice}</p>{/if}
    </div>{/if}
  <div class="body">
    {#if loading && !splits.length}<Busy label="Looking for split albums" />{/if}
    {#if !loading && !error && !shown.length}<p class="empty">
        <Icon name="box" size={28} />{q ? 'Nothing matches your search.' : 'No split albums found.'}
      </p>{/if}
    {#each shown as s (s.id)}<section class="card" aria-busy={working === s.id} inert={working === s.id}>
        <div class="top">
          <div>
            <strong title={`${s.rootLabel} / ${s.folder}`}>{s.folder.split('/').pop()}</strong>
            <small title={`${s.rootLabel} / ${s.folder}`}>{s.rootLabel} / {s.folder}</small>
          </div>
          <span class="count">{s.tracks} tracks · {s.parts.length} albums</span>
        </div>
        <div class="parts">
          {#each s.parts as p (p.albumKey)}<div class="part">
              <button
                class="play"
                disabled={!!lib.busy}
                aria-label={`Play ${p.album}`}
                title="Play this part"
                onclick={() => onplay(p.albumKey, p.album)}
              >
                <Icon name="play" size={12} />
              </button>
              <Thumbnail artKey={p.artKey} label={p.album} small />
              <div class="what">
                <strong>{p.album}</strong>
                <span>{p.albumArtist}{p.year ? ` · ${p.year}` : ''}</span>
                <small>{p.sample.join(' · ')}{p.tracks > p.sample.length ? ' …' : ''}</small>
              </div>
              <span class="n">{p.tracks}</span>
            </div>{/each}
        </div>
        {#if s.fields.length}
          <p class="why">
            Kept apart because {s.fields.map((f) => why[f.name]).join(' and ')}. Pick what they should all say:
          </p>
          {#each s.fields as f (f.name)}
            {@const options = selectable(f)}
            {#if options.length}<fieldset>
                <legend>{labels[f.name]}</legend>
                <div class="choices">
                  {#each options as c (c.value)}<label class:on={picks[s.id]?.[f.name] === c.value}>
                      <input type="radio" name={`${s.id}-${f.name}`} value={c.value} bind:group={picks[s.id][f.name]} />
                      <span class="v" class:none={!c.value}>{c.value || 'none'}</span><span class="c">{c.count}</span>
                      {#if c.codes && options.length > 1}<small class="codes">{c.codes}</small>{/if}
                    </label>{/each}
                </div>
              </fieldset>{/if}
          {/each}
        {:else if s.unfixable}<p class="why">{s.unfixable}</p>{/if}
        <div class="foot">
          <button class="quiet" onclick={() => remember([...hidden, s.id])} title="Hide this folder from the list">
            Not split
          </button>
          {#if s.fields.length}<button class="go" disabled={!!working || !!lib.busy} onclick={() => void merge(s)}>
              {working === s.id ? 'Merging…' : `Merge ${s.tracks} tracks into one album`}
            </button>{/if}
        </div>
      </section>{/each}
    {#if loading && splits.length}<Busy size="small" label="Loading more split albums" />
    {:else if !loading && loaded < total && !q}<button class="more" onclick={() => void more()}>Show more</button>{/if}
  </div>
</dialog>

<style>
  .split {
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    width: min(760px, calc(100vw / var(--font-scale, 1) - 24px));
    height: min(680px, calc(100vh / var(--font-scale, 1) - 24px));
    padding: 0;
    background: var(--panel);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 14px;
    box-shadow: 0 20px 70px #0006;
    overflow: clip;
  }
  .split:not([open]) {
    display: none;
  }
  .split::backdrop {
    background: #0b0919a6;
    backdrop-filter: blur(6px);
  }
  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding: 16px 18px 10px;
    border-bottom: 1px solid var(--line);
  }
  h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
    letter-spacing: -0.2px;
  }
  header p {
    margin: 2px 0 0;
    font-size: 11px;
    color: var(--muted);
  }
  button {
    font: inherit;
    font-size: 11px;
    color: var(--ink);
    background: var(--field);
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 6px 10px;
    cursor: pointer;
  }
  button:hover:not(:disabled) {
    border-color: var(--muted);
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  button.icon {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    padding: 0;
    background: transparent;
    border-color: transparent;
    color: var(--muted);
  }
  button.icon:hover:not(:disabled) {
    color: var(--ink);
    background: var(--field);
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 6px 18px 16px;
  }
  .messages {
    margin: 8px 18px 0;
  }
  .messages p {
    margin: 0;
    padding: 7px 10px;
    font-size: 12px;
    border: 1px solid currentColor;
    border-radius: 8px;
    background: color-mix(in srgb, currentColor 8%, transparent);
  }
  .messages p + p {
    margin-top: 6px;
  }
  .error {
    color: var(--error);
  }
  .notice {
    color: var(--accent);
  }
  .empty {
    display: grid;
    justify-items: center;
    gap: 8px;
    margin: 60px 0;
    font-size: 12px;
    color: var(--muted);
  }
  .more {
    display: block;
    margin: 12px auto 0;
  }
  .card {
    margin-top: 12px;
    border: 1px solid var(--line);
    border-radius: 10px;
    overflow: hidden;
  }
  .card[aria-busy='true'] {
    opacity: 0.6;
    cursor: progress;
  }
  .top {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 12px;
    padding: 10px 12px;
    background: color-mix(in srgb, var(--field) 60%, transparent);
  }
  .top > div {
    display: flex;
    flex-direction: column;
    min-width: 0;
    font-size: 12px;
  }
  .top strong,
  .what > * {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .top small {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    flex: none;
    font-size: 10.5px;
    color: var(--muted);
  }
  small {
    font-size: 10.5px;
    color: var(--muted);
  }
  .part {
    display: grid;
    grid-template-columns: auto auto minmax(0, 1fr) auto;
    align-items: center;
    gap: 10px;
    padding: 7px 12px;
    border-top: 1px solid var(--line);
  }
  .play {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border-radius: 50%;
  }
  .what {
    display: flex;
    flex-direction: column;
    min-width: 0;
    font-size: 12px;
  }
  .what span {
    color: var(--muted);
  }
  .n {
    font-size: 11px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .why {
    margin: 0;
    padding: 10px 12px 2px;
    border-top: 1px solid var(--line);
    font-size: 11px;
    color: var(--muted);
  }
  fieldset {
    margin: 0;
    padding: 6px 12px 2px;
    border: 0;
    min-width: 0;
  }
  legend {
    padding: 0;
    margin-bottom: 4px;
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.5px;
    text-transform: uppercase;
    color: var(--muted);
  }
  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  label {
    position: relative;
    display: inline-flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 8px;
    max-width: 100%;
    padding: 6px 10px;
    font-size: 12px;
    border: 1px solid var(--line);
    border-radius: 8px;
    cursor: pointer;
  }
  label:hover {
    border-color: var(--muted);
  }
  label.on {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }
  label:has(input:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  label input {
    position: absolute;
    inset: 0;
    margin: 0;
    opacity: 0;
    pointer-events: none;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 10px 18px 0;
    padding: 0 10px;
    color: var(--muted);
    background: var(--field);
    border: 1px solid var(--line);
    border-radius: 8px;
  }
  .search:focus-within {
    border-color: var(--accent);
  }
  .search input {
    flex: 1;
    min-width: 0;
    padding: 8px 0;
    font: inherit;
    font-size: 12px;
    color: var(--ink);
    background: transparent;
    border: 0;
    outline: 0;
  }
  .v {
    overflow-wrap: anywhere;
  }
  .v.none {
    font-style: italic;
    color: var(--muted);
  }
  .c {
    font-size: 10.5px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .codes {
    flex-basis: 100%;
    font-family: ui-monospace, monospace;
  }
  .foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 10px 12px;
  }
  .quiet {
    background: transparent;
    border-color: transparent;
    color: var(--muted);
  }
  .go {
    color: var(--accent);
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }
  @media (max-width: 620px) {
    header,
    .body {
      padding-inline: 12px;
    }
    .search,
    .messages {
      margin-inline: 12px;
    }
    .top {
      flex-direction: column;
      gap: 2px;
    }
    .go {
      flex: 1;
    }
  }
</style>
