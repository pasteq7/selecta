<script lang="ts">
  // One-click import destination: the top-level folders of each music root as chips, search for anything deeper.
  // A chip that is a genre folder (Music/Genre/…) carries its genre; artist folders (Music/Artist/…) carry none.
  import { invoke } from '@tauri-apps/api/core';
  import { onMount, onDestroy } from 'svelte';
  import { message, type Root } from './lib/types';
  import type { RunDestination, TopFolder } from './lib/transfers';
  let {
    roots,
    value = $bindable(null),
    genre = $bindable(null),
    suggested = [],
    label = 'Import into',
    hint = false,
  }: {
    roots: Root[];
    value?: RunDestination | null;
    /** The genre of the chosen folder, when it is a genre folder. */
    genre?: string | null;
    suggested?: RunDestination[];
    label?: string;
    /** Say under the chips which genre the chosen folder stands for. */
    hint?: boolean;
  } = $props();
  let folders = $state<TopFolder[]>([]),
    found = $state<RunDestination[]>([]),
    search = $state(''),
    busy = $state(false),
    error = $state('');
  let epoch = 0,
    timer: ReturnType<typeof setTimeout> | undefined;
  const key = (d: RunDestination) => `${d.rootId}:${d.destination}`;
  const many = $derived(roots.length > 1);
  function name(d: RunDestination) {
    const root = roots.find((r) => r.id === d.rootId)?.label ?? '';
    const path = d.destination || root || d.label;
    return many && d.destination ? `${path} · ${root}` : path;
  }
  const chips = $derived.by(() => {
    const seen = new Set<string>(),
      out: RunDestination[] = [];
    const q = search.trim().toLocaleLowerCase();
    for (const d of [...(value ? [value] : []), ...suggested, ...folders]) {
      const k = key(d);
      if (seen.has(k)) continue;
      seen.add(k);
      if (!q || name(d).toLocaleLowerCase().includes(q) || k === (value ? key(value) : '')) out.push(d);
    }
    return out;
  });
  const deeper = $derived(found.filter((d) => !chips.some((c) => key(c) === key(d))));
  const genres = $derived(new Map(folders.flatMap((f) => (f.genre ? [[key(f), f.genre] as const] : []))));
  $effect(() => {
    genre = value ? (genres.get(key(value)) ?? null) : null;
  });
  async function loadFolders() {
    try {
      folders = await invoke<TopFolder[]>('transfer_action', { action: { kind: 'genreFolders' } });
      if (!value) {
        const last = localStorage.getItem('selecta.lastDestination');
        value = [...suggested, ...folders].find((d) => key(d) === last) ?? suggested[0] ?? null;
      }
    } catch (e) {
      error = message(e);
    }
  }
  async function find() {
    const token = ++epoch,
      q = search.trim();
    if (q.length < 2) {
      found = [];
      busy = false;
      return;
    }
    busy = true;
    error = '';
    try {
      const lists = await Promise.all(
        roots.map((r) =>
          invoke<{ key: string; label: string }[]>('transfer_action', {
            action: { kind: 'destinations', rootId: r.id, search: q, offset: 0 },
          }).then((ds) =>
            ds
              .filter((d) => d.key)
              .slice(0, 12)
              .map((d) => ({ rootId: r.id, destination: d.key, label: `${r.label} / ${d.key}` }))
          )
        )
      );
      if (token === epoch) found = lists.flat();
    } catch (e) {
      if (token === epoch) error = message(e);
    } finally {
      if (token === epoch) busy = false;
    }
  }
  function typed() {
    clearTimeout(timer);
    timer = setTimeout(() => void find(), 220);
  }
  function pick(d: RunDestination) {
    value = d;
    search = '';
    found = [];
    try {
      localStorage.setItem('selecta.lastDestination', key(d));
    } catch {}
  }
  onMount(() => void loadFolders());
  onDestroy(() => {
    epoch++;
    clearTimeout(timer);
  });
</script>

<div class="destination-picker" role="group" aria-label={label}>
  <div class="head">
    <span>{label}</span><input
      aria-label="Find a folder"
      placeholder="Find folder…"
      bind:value={search}
      oninput={typed}
    />
  </div>
  <div class="chips">
    {#each chips as d (key(d))}<button
        type="button"
        aria-pressed={!!value && key(value) === key(d)}
        title={genres.has(key(d)) ? `${d.label} · genre folder: ${genres.get(key(d))}` : d.label}
        onclick={() => pick(d)}
      >
        {name(d)}
      </button>{/each}
    {#each roots as r}{#if !search && !chips.some((c) => c.rootId === r.id && !c.destination)}<button
          type="button"
          class="root"
          aria-pressed={!!value && value.rootId === r.id && !value.destination}
          title={r.path}
          onclick={() => pick({ rootId: r.id, destination: '', label: r.label })}
        >
          {many ? r.label : 'Root folder'}
        </button>{/if}{/each}
  </div>
  {#if deeper.length}<div class="chips deeper">
      {#each deeper as d (key(d))}<button type="button" title={d.label} onclick={() => pick(d)}>
          {name(d)}
        </button>{/each}
    </div>{/if}
  {#if hint && value}<small>
      {genre
        ? `Genre folder: the import will suggest the genre “${genre}”.`
        : 'Not a genre folder: genre tags stay as the files have them unless you set one at import.'}
    </small>{/if}
  {#if busy}<small role="status">
      Searching folders…
    </small>{:else if search.trim().length > 1 && !chips.length && !deeper.length}<small>
      No matching folder.
    </small>{/if}
  {#if !roots.length}<small>Add a music folder in Settings first.</small>{/if}
  {#if error}<small class="error" role="alert">{error}</small>{/if}
</div>

<style>
  .destination-picker {
    display: grid;
    gap: 8px;
    min-width: 0;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .head span {
    font-size: 11px;
    color: var(--muted);
  }
  .head input {
    width: 150px;
    min-width: 0;
    font-size: 11px;
    padding: 4px 8px;
    background: var(--field);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 5px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    max-height: 132px;
    overflow: auto;
  }
  .chips button {
    font-size: 11px;
    padding: 5px 11px;
    border-radius: 999px;
    border: 1px solid var(--line);
    background: transparent;
    color: var(--ink);
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chips button:hover {
    border-color: var(--muted);
  }
  .chips button[aria-pressed='true'] {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }
  .chips .root {
    color: var(--muted);
    border-style: dashed;
  }
  .deeper {
    border-top: 1px solid var(--line);
    padding-top: 8px;
  }
  small {
    font-size: 11px;
    color: var(--muted);
  }
  .error {
    color: var(--error);
  }
</style>
