<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import Icon from './Icon.svelte';
  import { lib } from './lib/library/store.svelte';
  import { act, sourceKey, sourceName, sourceTag, type Source } from './lib/phone.svelte';
  import { LIBRARY_CHANGED, onPush } from './lib/push';
  import { message } from './lib/types';
  // The music to keep on the phone: liked tracks and playlists to tick, and anything else behind one line that opens a
  // finder. What is found there joins the list.
  let {
    sources,
    disabled = false,
    onchange,
  }: { sources: Source[]; disabled?: boolean; onchange: (sources: Source[]) => void } = $props();

  const chosen = $derived(new Set(sources.map(sourceKey)));
  function toggle(source: Source) {
    const key = sourceKey(source);
    onchange(chosen.has(key) ? sources.filter((s) => sourceKey(s) !== key) : [...sources, source]);
  }

  // What was ticked when the page opened comes first, so rows never move under the pointer.
  const first = untrack(() => new Set(sources.map(sourceKey)));
  const playlists = $derived<Source[]>(lib.playlists.map((p) => ({ kind: 'playlist', id: p.id })));
  // The entire library, genres, artists and albums, and playlists that are gone. Unticked ones stay until the page is
  // opened again.
  let others = $state<Source[]>([]);
  $effect.pre(() => {
    const listed = new Set(lib.playlists.map((p) => `playlist:${p.id}`));
    const extra = sources.filter((s) => s.kind !== 'liked' && !listed.has(sourceKey(s)));
    untrack(() => {
      const known = new Set(others.map(sourceKey));
      const fresh = extra.filter((s) => !known.has(sourceKey(s)));
      if (fresh.length) others = [...others, ...fresh];
    });
  });
  const own = $derived<Source[]>([
    { kind: 'liked' },
    ...playlists.filter((p) => first.has(sourceKey(p))),
    ...others.filter((s) => s.kind !== 'playlist' || !lib.playlists.some((p) => p.id === s.id)),
    ...playlists.filter((p) => !first.has(sourceKey(p))),
  ]);

  const library: Source = { kind: 'library' };
  // Playlists know how many songs they have; the rest is counted.
  let counts = $state<Record<string, number>>({});
  async function count() {
    const rows: Source[] = [{ kind: 'liked' }, library, ...$state.snapshot(others).filter((s) => s.kind !== 'library')];
    try {
      const found = await act<number[]>('count', { sources: rows });
      counts = Object.fromEntries(rows.map((s, i) => [sourceKey(s), found[i]]));
    } catch {
      // The list works without its numbers.
    }
  }
  $effect(() => {
    void others;
    void count();
  });
  const songs = (s: Source) =>
    s.kind === 'playlist' ? lib.playlists.find((p) => p.id === s.id)?.count : counts[sourceKey(s)];

  type Kind = 'genre' | 'artist' | 'album';
  const kinds: [Kind, string][] = [
    ['genre', 'Genres'],
    ['artist', 'Artists'],
    ['album', 'Albums'],
  ];
  let finding = $state(false);
  let kind = $state<Kind | null>(null);
  let text = $state('');
  let field = $state<HTMLInputElement>();
  let opener = $state<HTMLButtonElement>();

  const PAGE = 50;
  let found = $state<{ source: Source; count: number }[]>([]);
  let more = $state(false);
  let searched = $state(false);
  let error = $state('');
  let asked = 0;
  async function find(next = false) {
    const mine = ++asked;
    error = '';
    try {
      const rows = await act<typeof found>('find', { of: kind, text, offset: next ? found.length : 0 });
      if (mine !== asked) return;
      found = next ? [...found, ...rows] : rows;
      more = rows.length === PAGE;
    } catch (e) {
      if (mine === asked) error = message(e);
    } finally {
      if (mine === asked) searched = true;
    }
  }
  const picking = $derived(finding && !kind && !text.trim());
  $effect(() => {
    void [kind, text];
    if (!finding) return;
    if (picking) {
      asked++;
      found = [];
      more = searched = false;
      return;
    }
    const timer = setTimeout(() => void untrack(() => find()), text ? 150 : 0);
    return () => clearTimeout(timer);
  });
  function open(next: Kind | null) {
    finding = true;
    kind = next;
    text = '';
    found = [];
    more = searched = false;
    void tick().then(() => field?.focus());
  }
  function back() {
    if (kind) return open(null);
    finding = false;
    text = '';
    void tick().then(() => opener?.focus());
  }
  onMount(() => {
    let timer: ReturnType<typeof setTimeout>;
    const unpush = onPush(LIBRARY_CHANGED, () => {
      clearTimeout(timer);
      timer = setTimeout(() => void count(), 1000);
    });
    return () => {
      clearTimeout(timer);
      unpush();
    };
  });
  const looking = $derived(kind ? `Find in ${kind}s` : 'Find a genre, artist or album');
</script>

{#snippet row(source: Source, n: number | undefined)}
  {@const name = sourceName(source)}
  {@const tag = kind === 'album' && finding && source.kind === 'album' ? source.artist : sourceTag(source)}
  <label class="row" class:disabled>
    <input type="checkbox" checked={chosen.has(sourceKey(source))} {disabled} onchange={() => toggle(source)} />
    <span class="name" title={tag ? `${name} · ${tag}` : name}>
      {name}{#if tag}<small>{tag}</small>{/if}
    </span>
    <span class="count">{n?.toLocaleString() ?? ''}</span>
  </label>
{/snippet}

<section class="music" aria-label="Music to keep on the phone">
  {#if finding}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="finder"
      onkeydown={(e) => {
        if (e.key !== 'Escape') return;
        e.preventDefault();
        e.stopPropagation();
        back();
      }}
    >
      <div class="search">
        <button class="back" aria-label="Back" title="Back" onclick={back}><Icon name="back" size={18} /></button>
        <input
          bind:this={field}
          bind:value={text}
          type="search"
          maxlength="128"
          aria-label={looking}
          placeholder={looking}
          autocomplete="off"
          spellcheck="false"
        />
      </div>
      <div class="rows">
        {#if picking}{@render row(library, songs(library))}{#each kinds as [key, name] (key)}<button
              class="row kind"
              onclick={() => open(key)}
            >
              {name}<Icon name="forward" size={16} />
            </button>{/each}{:else}
          {#each found as { source, count } (sourceKey(source))}{@render row(source, count)}{/each}
          {#if error}<p class="none" role="alert">{error}</p>{:else if searched && !found.length}<p class="none">
              {text.trim() ? `Nothing in the library matches “${text.trim()}”.` : 'Nothing in the library yet.'}
            </p>{/if}
          {#if more}<button class="quiet more" onclick={() => void find(true)}>Show more</button>{/if}
        {/if}
      </div>
    </div>
  {:else}
    <div class="rows">
      {#each own as source (sourceKey(source))}{@render row(source, songs(source))}{/each}
    </div>
    <button bind:this={opener} class="row add" {disabled} onclick={() => open(null)}>
      <Icon name="plus" size={18} />Genre, artist or album
    </button>
  {/if}
</section>

<style>
  .music {
    container-type: inline-size;
  }
  .music,
  .finder {
    display: flex;
    flex-direction: column;
    min-height: 0;
    max-height: 100%;
  }
  .rows {
    flex: 0 1 auto;
    min-height: 0;
    overflow: auto;
    scrollbar-gutter: stable;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 14px;
    width: 100%;
    min-height: 44px;
    padding: 0 12px;
    border-radius: 10px;
    background: transparent;
    font-size: 15px;
    text-align: left;
    cursor: pointer;
  }
  .row:hover:not(.disabled, :disabled) {
    background: color-mix(in srgb, var(--ink) 6%, transparent);
    filter: none;
  }
  .row.disabled {
    cursor: default;
  }
  /* A round tick: these are kept or not kept, there is nothing to fill in and send. */
  .row input {
    appearance: none;
    flex: none;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    margin: 0;
    padding: 0;
    border: 1.5px solid var(--muted);
    border-radius: 50%;
    background: transparent;
    cursor: inherit;
    transition:
      background 0.15s,
      border-color 0.15s;
  }
  .row input::after {
    content: '';
    width: 5px;
    height: 9px;
    margin-top: -2px;
    border: solid var(--on-accent);
    border-width: 0 1.8px 1.8px 0;
    opacity: 0;
    transform: rotate(45deg);
  }
  .row input:checked {
    border-color: var(--accent);
    background: var(--accent);
  }
  .row input:checked::after {
    opacity: 1;
  }
  .row input:disabled {
    opacity: 0.6;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name small {
    margin-left: 10px;
    color: var(--muted);
    font-size: 12px;
  }
  @container (max-width: 330px) {
    .name small {
      display: block;
      margin: 0;
      overflow: hidden;
      text-overflow: ellipsis;
    }
  }
  .count {
    flex: none;
    color: var(--muted);
    font-size: 12.5px;
    font-variant-numeric: tabular-nums;
  }
  .add {
    flex: none;
    margin-top: 4px;
    color: var(--muted);
    font-size: 14px;
  }
  .add:hover:enabled {
    color: var(--ink);
  }
  .add :global(svg) {
    flex: none;
    width: 20px;
  }
  .kind {
    justify-content: space-between;
  }
  .kind :global(svg) {
    color: var(--muted);
  }
  .search {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
    margin-bottom: 8px;
  }
  .search input {
    flex: 1;
    height: 44px;
    padding: 0 4px;
    border: 0;
    border-bottom: 1px solid var(--line);
    border-radius: 0;
    background: transparent;
    font-size: 15px;
  }
  .search input:focus {
    border-color: var(--accent);
    /* The line below it says where the caret is. */
    outline: none !important;
  }
  .back {
    display: grid;
    place-items: center;
    flex: none;
    width: 44px;
    height: 44px;
    padding: 0;
    border-radius: 10px;
    background: transparent;
    color: var(--muted);
  }
  .back:hover {
    background: color-mix(in srgb, var(--ink) 6%, transparent);
  }
  .none {
    margin: 12px;
    color: var(--muted);
    font-size: 14px;
  }
  .more {
    margin: 4px 0;
    font-size: 12px;
  }
  @media (prefers-reduced-motion: reduce) {
    .row input {
      transition: none;
    }
  }
</style>
