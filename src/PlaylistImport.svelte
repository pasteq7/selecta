<script lang="ts">
  import Icon from './Icon.svelte';
  import PlaylistDock from './PlaylistDock.svelte';
  import type { PlaylistTask } from './lib/types';
  // Playlist files to import: what was found of each, and what happens to a name already in use.
  type File = Extract<PlaylistTask, { kind: 'import' }>['files'][number];
  let {
    files,
    onimport,
    oncancel,
  }: {
    /** Changed in place: `on` and `replace` are the user's choices. */
    files: File[];
    onimport: (picks: { file: number; replace: boolean }[]) => Promise<void>;
    oncancel: () => void;
  } = $props();

  let shown = $state<number[]>([]);
  const picks = $derived(files.flatMap((f, file) => (f.on ? [{ file, replace: f.replace }] : [])));
  const tracks = (n: number) => `${n.toLocaleString()} ${n === 1 ? 'track' : 'tracks'}`;
  const why = { unmatched: '', ambiguous: ' (several tracks fit)', remote: ' (on the web)' };
</script>

<div class="import">
  <div class="list">
    <header>
      <h1>Import</h1>
      <button class="word" onclick={oncancel}>Cancel</button>
    </header>
    <ul>
      {#each files as f, i (i)}
        <li class:off={!f.on}>
          <div>
            <strong>{f.name}</strong>
            {#if f.error}<p>{f.error}</p>
            {:else if !f.found}<p>
                {f.missing ? `None of its ${tracks(f.missing)} are in your library` : 'It has no tracks'}
              </p>
            {:else}<p>
                {#if f.missing}{f.found.toLocaleString()} of {tracks(f.found + f.missing)},
                  <button
                    class="link"
                    aria-expanded={shown.includes(i)}
                    onclick={() => (shown = shown.includes(i) ? shown.filter((n) => n !== i) : [...shown, i])}
                  >
                    {f.missing.toLocaleString()} not found
                  </button>{:else}{tracks(f.found)}{/if}
              </p>
              {#if shown.includes(i)}<ul class="missing">
                  {#each f.examples as e, n (n)}<li>{e.label || e.file}{why[e.status]}</li>{/each}
                  {#if f.missing > f.examples.length}<li>
                      and {(f.missing - f.examples.length).toLocaleString()} more
                    </li>{/if}
                </ul>{/if}
              {#if f.on && f.taken === 'playlist'}<p>You already have a playlist with this name</p>
                <div class="two" role="radiogroup" aria-label={`${f.name}: name already used`}>
                  <button role="radio" aria-checked={!f.replace} onclick={() => (f.replace = false)}>Keep both</button>
                  <button role="radio" aria-checked={f.replace} onclick={() => (f.replace = true)}>Replace</button>
                </div>
              {:else if f.on && f.taken === 'smart'}<p>
                  You already have a smart playlist with this name, so this one gets a number
                </p>{/if}
            {/if}
          </div>
          {#if f.found}<button
              class="tick"
              role="checkbox"
              aria-checked={f.on}
              aria-label={`Import ${f.name}`}
              onclick={() => (f.on = !f.on)}
            >
              <span class="dot"><Icon name="check" size={11} /></span>
            </button>{/if}
        </li>
      {/each}
    </ul>
  </div>
</div>
<PlaylistDock count={picks.length} label="Import" run={() => onimport(picks)} />

<style>
  .import {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0 clamp(16px, 3vw, 32px) 96px;
  }
  .list {
    max-width: 720px;
    margin: 0 auto;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 76px;
  }
  h1 {
    margin: 0;
    font-size: 22px;
    font-weight: 600;
    letter-spacing: -0.4px;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .list > ul > li {
    display: flex;
    align-items: flex-start;
    gap: 20px;
    padding: 16px 0;
    border-bottom: 1px solid color-mix(in srgb, var(--line) 60%, transparent);
  }
  .list > ul > li:last-child {
    border: 0;
  }
  li > div {
    flex: 1;
    min-width: 0;
  }
  strong {
    font-size: 14px;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .off strong {
    color: var(--muted);
  }
  p {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--muted);
  }
  .link {
    padding: 0;
    border-radius: 2px;
    background: transparent;
    font-size: inherit;
    text-decoration: underline;
    text-decoration-color: var(--muted);
    text-underline-offset: 3px;
  }
  .missing {
    margin: 8px 0 4px;
    font-size: 12px;
    line-height: 1.8;
    color: var(--muted);
    overflow-wrap: anywhere;
  }
  .two {
    display: inline-flex;
    margin-top: 8px;
    padding: 3px;
    border-radius: 999px;
    background: var(--field);
  }
  .two button {
    padding: 5px 12px;
    border-radius: 999px;
    background: transparent;
    font-size: 12px;
    color: var(--muted);
  }
  .two [aria-checked='true'] {
    background: var(--panel);
    color: var(--ink);
  }
  .word {
    padding: 8px 12px;
    border-radius: 999px;
    background: transparent;
    font-size: 12px;
    color: var(--muted);
  }
  .word:hover,
  .word:focus-visible {
    background: var(--panel);
    color: var(--ink);
  }
  .tick {
    margin: -10px;
    padding: 10px;
    border-radius: 999px;
    background: transparent;
  }
  .dot {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--muted) 60%, transparent);
    color: transparent;
    transition: background 0.2s;
  }
  [aria-checked='true'] .dot {
    background: var(--accent);
    box-shadow: none;
    color: var(--on-accent);
  }
</style>
