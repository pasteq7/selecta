<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { act, type Change, type Changes } from './lib/phone.svelte';
  import { plural } from './lib/statsFormat';
  import { message } from './lib/types';
  // The songs behind the phone page's one sentence: what the next sync changes, or what the last one could not copy.
  let {
    target = 0,
    changes = null,
    failed = [],
    onclose,
  }: { target?: number; changes?: Changes | null; failed?: [string, string][]; onclose: () => void } = $props();

  const counts = $derived(
    (
      [
        ['add', 'To add'],
        ['move', 'To move'],
        ['replace', 'To update'],
        ['remove', 'To remove'],
        ['lists', 'Playlists'],
      ] as [Change, string][]
    )
      .map(([key, name]) => ({ key, name, count: changes?.[key] ?? 0 }))
      .filter((c) => c.count)
  );
  let picked = $state<Change | null>(null);
  const shown = $derived(counts.find((c) => c.key === picked) ?? counts[0]);

  const PAGE = 200;
  let rows = $state<{ title: string; detail: string }[]>([]);
  let error = $state('');
  let asked = 0;
  async function list(next = false) {
    const mine = ++asked;
    if (!shown) return;
    error = '';
    try {
      const found = await act<typeof rows>('changes', {
        target,
        change: shown.key,
        offset: next ? rows.length : 0,
      });
      if (mine === asked) rows = next ? [...rows, ...found] : found;
    } catch (e) {
      if (mine === asked) error = message(e);
    }
  }
  $effect(() => {
    void [shown?.key, shown?.count];
    void untrack(() => list());
  });
  // Nothing left to show: the library changed, or a sync started elsewhere.
  $effect(() => {
    if (!failed.length && !counts.length) onclose();
  });
  let done = $state<HTMLButtonElement>();
  onMount(() => done?.focus());
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    }
  }}
/>
<div
  class="scrim"
  role="presentation"
  onpointerdown={(e) => {
    if (e.target === e.currentTarget) onclose();
  }}
>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="phone-changes-title">
    <h2 id="phone-changes-title">{failed.length ? 'Songs that could not be copied' : 'What the next sync changes'}</h2>
    {#if failed.length}<ul>
        {#each failed as [name, why], i (i)}<li><span>{name}</span><small class="why">{why}</small></li>{/each}
      </ul>{:else}
      <div class="kinds" role="group" aria-label="Changes">
        {#each counts as c (c.key)}<button
            aria-pressed={c.key === shown?.key}
            onclick={() => {
              picked = c.key;
              rows = [];
            }}
          >
            {c.name} <strong>{c.count.toLocaleString()}</strong>
          </button>{/each}
      </div>
      <ul>
        {#each rows as r, i (i)}<li><span>{r.title}</span><small>{r.detail}</small></li>{/each}
        {#if error}<li role="alert">
            {error}
          </li>{:else if rows.length && rows.length % PAGE === 0 && rows.length < (shown?.count ?? 0)}<li>
            <button class="quiet" onclick={() => void list(true)}>Show more</button>
          </li>{/if}
      </ul>
      {#if changes?.unavailable}<p>
          {plural(changes.unavailable, 'song')} can't be copied now: the music folder is not available on this PC.
        </p>{/if}
    {/if}
    <div class="end"><button bind:this={done} class="primary" onclick={onclose}>Done</button></div>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 70;
    display: grid;
    place-items: center;
    background: #0007;
  }
  .dialog {
    display: grid;
    gap: 14px;
    width: min(480px, calc(100vw - 32px));
    padding: 20px;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--panel);
    box-shadow: 0 20px 60px #0008;
  }
  h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
  .kinds {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .kinds button {
    padding: 6px 12px;
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
    font-size: 12.5px;
  }
  .kinds button[aria-pressed='true'] {
    background: var(--field);
    color: var(--ink);
  }
  ul {
    height: min(320px, 45vh);
    margin: 0;
    padding: 4px 0;
    border-radius: 8px;
    background: var(--field);
    list-style: none;
    overflow: auto;
  }
  li {
    display: grid;
    padding: 6px 12px;
    font-size: 13px;
  }
  li > * {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  li small {
    color: var(--muted);
    font-size: 11.5px;
  }
  li .why {
    white-space: normal;
  }
  p {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
    line-height: 1.5;
  }
  .end {
    display: flex;
    justify-content: flex-end;
  }
  .end button {
    padding: 8px 18px;
  }
</style>
