<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { untrack } from 'svelte';
  import Icon from './Icon.svelte';
  import { lib } from './lib/library/store.svelte';
  import type { Source } from './lib/phone.svelte';
  import { message } from './lib/types';
  // The music to keep on the phone: liked tracks, and any playlists, genres and artists.
  let {
    sources,
    disabled = false,
    onchange,
  }: { sources: Source[]; disabled?: boolean; onchange: (sources: Source[]) => void } = $props();

  type Kind = 'playlist' | 'genre' | 'artist';
  const kinds: [Kind, string][] = [
    ['playlist', 'Playlists'],
    ['genre', 'Genres'],
    ['artist', 'Artists'],
  ];
  let kind = $state<Kind>('playlist');
  let find = $state('');

  const key = (s: Source) => (s.kind === 'liked' ? 'liked' : `${s.kind}:${s.kind === 'playlist' ? s.id : s.name}`);
  const chosen = $derived(new Set(sources.map(key)));
  const label = (s: Source) =>
    s.kind === 'liked'
      ? 'Liked tracks'
      : s.kind === 'playlist'
        ? (lib.playlists.find((p) => p.id === s.id)?.name ?? 'Deleted playlist')
        : s.name || `Unknown ${s.kind}`;
  function toggle(source: Source) {
    const k = key(source);
    onchange(chosen.has(k) ? sources.filter((s) => key(s) !== k) : [...sources, source]);
  }

  // Genres and artists come from the library, 50 at a time, as you type.
  const PAGE = 50;
  let names = $state<string[]>([]);
  let more = $state(false);
  let error = $state('');
  let asked = 0;
  async function list(next = false) {
    const mine = ++asked;
    error = '';
    try {
      const found = await invoke<string[]>('library_facets', {
        request: { kind, prefix: find, offset: next ? names.length : 0 },
      });
      if (mine !== asked) return;
      names = next ? [...names, ...found] : found;
      more = found.length === PAGE;
    } catch (e) {
      if (mine === asked) error = message(e);
    }
  }
  $effect(() => {
    void [kind, find];
    if (kind === 'playlist') return;
    const timer = setTimeout(() => untrack(() => void list()), find ? 150 : 0);
    return () => clearTimeout(timer);
  });
  const plain = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
  const playlists = $derived(lib.playlists.filter((p) => plain(p.name).includes(plain(find.trim()))));
  const rows = $derived<{ source: Source; detail: string }[]>(
    kind === 'playlist'
      ? playlists.map((p) => ({
          source: { kind: 'playlist', id: p.id },
          detail: `${p.smart ? 'Smart · ' : p.mix ? 'Mix · ' : ''}${p.count.toLocaleString()}`,
        }))
      : names.map((name) => ({ source: { kind: kind as 'genre' | 'artist', name }, detail: '' }))
  );
  const count = (k: Kind) => sources.filter((s) => s.kind === k).length;
</script>

<section class="phone-music" aria-labelledby="phone-music">
  <header>
    <h2 id="phone-music">Music to keep on the phone</h2>
    {#if sources.length}<div class="chosen">
        {#each sources as s (key(s))}<button
            class="chip"
            {disabled}
            aria-label={`Remove ${label(s)}`}
            title={`Remove ${label(s)}`}
            onclick={() => toggle(s)}
          >
            <span>{label(s)}</span><Icon name="close" size={12} />
          </button>{/each}
      </div>{/if}
  </header>
  <label class="row liked">
    <input type="checkbox" checked={chosen.has('liked')} {disabled} onchange={() => toggle({ kind: 'liked' })} /><Icon
      name="heart"
      size={16}
      filled
    /><span class="name">Liked tracks</span>
  </label>
  <div class="pick">
    <div class="kinds" role="group" aria-label="Choose from">
      {#each kinds as [k, name] (k)}<button
          aria-pressed={kind === k}
          onclick={() => {
            kind = k;
            find = '';
            names = [];
            more = false;
          }}
        >
          {name}{#if count(k)}<small>{count(k)}</small>{/if}
        </button>{/each}
    </div>
    <input
      type="search"
      aria-label={`Find ${kind}s`}
      placeholder={`Find ${kind}s`}
      spellcheck="false"
      bind:value={find}
    />
  </div>
  <div class="list">
    {#each rows as { source, detail } (key(source))}<label class="row">
        <input type="checkbox" checked={chosen.has(key(source))} {disabled} onchange={() => toggle(source)} /><span
          class="name"
          title={label(source)}
        >
          {label(source)}
        </span>{#if detail}<small>{detail}</small>{/if}
      </label>{:else}<p class="none">
        {error || (find.trim() ? `No ${kind} matches “${find.trim()}”.` : `No ${kind}s yet.`)}
      </p>{/each}
    {#if more && kind !== 'playlist'}<button class="quiet more" onclick={() => void list(true)}>Show more</button>{/if}
  </div>
</section>

<style>
  .phone-music {
    display: flex;
    flex-direction: column;
    min-height: 0;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--field);
    overflow: hidden;
  }
  header {
    padding: 16px 18px 12px;
  }
  h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
  }
  .chosen {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 10px;
    max-height: 92px;
    overflow: auto;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 220px;
    padding: 4px 8px 4px 10px;
    border-radius: 999px;
    font-size: 12px;
    background: color-mix(in srgb, var(--accent) 18%, transparent);
  }
  .chip span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 36px;
    padding: 0 18px;
    font-size: 13px;
    cursor: pointer;
  }
  .row:hover {
    background: color-mix(in srgb, var(--ink) 5%, transparent);
  }
  .row input {
    flex: none;
    margin: 0;
  }
  .row small {
    margin-left: auto;
    flex: none;
    color: var(--muted);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .liked {
    min-height: 42px;
    border-block: 1px solid var(--line);
  }
  .liked :global(svg) {
    flex: none;
    color: var(--accent);
  }
  .pick {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding: 12px 18px;
  }
  .pick input {
    flex: 1 1 140px;
    padding: 6px 10px;
    font-size: 12px;
  }
  .kinds {
    display: flex;
    gap: 2px;
    padding: 2px;
    border-radius: 8px;
    background: var(--panel);
  }
  .kinds button {
    padding: 5px 11px;
    background: transparent;
    color: var(--muted);
    font-size: 12px;
  }
  .kinds button[aria-pressed='true'] {
    background: var(--field);
    color: var(--ink);
  }
  .kinds small {
    margin-left: 5px;
    color: var(--accent);
  }
  .list {
    flex: 1;
    min-height: 120px;
    overflow: auto;
    padding-bottom: 10px;
  }
  .none {
    margin: 12px 18px;
    color: var(--muted);
    font-size: 12px;
  }
  .more {
    margin: 4px 12px;
  }
</style>
