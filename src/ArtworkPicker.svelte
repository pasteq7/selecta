<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Thumbnail from './Thumbnail.svelte';
  import { message, type Group } from './lib/types';
  type Choice = { id: string; source: string; title: string; artist: string; artKey: string };
  let { album, onclose, onsaved }: { album: Group; onclose: () => void; onsaved: (note: string | null) => void } =
    $props();
  let dialog: HTMLDialogElement;
  let query = $state('');
  let busy = $state(false);
  let applying = $state('');
  let searched = $state(false);
  let error = $state('');
  let failed = $state<string[]>([]);
  let choices = $state<Choice[]>([]);
  let active = true;
  async function search() {
    busy = true;
    error = '';
    failed = [];
    try {
      const r = await invoke<{ choices: Choice[]; failed: string[] }>('collection_action', {
        action: { kind: 'artworkSearch', key: album.key, query },
      });
      if (active) {
        choices = r.choices;
        failed = r.failed;
        searched = true;
      }
    } catch (e) {
      if (active) {
        error = message(e);
        searched = true;
        choices = [];
      }
    } finally {
      if (active) busy = false;
    }
  }
  async function select(id: string) {
    busy = true;
    applying = id;
    error = '';
    try {
      const note = await invoke<string | null>('collection_action', {
        action: { kind: 'artworkSelect', key: album.key, id },
      });
      if (active) onsaved(note);
    } catch (e) {
      if (active) error = message(e);
    } finally {
      if (active) {
        busy = false;
        applying = '';
      }
    }
  }
  async function chooseFile() {
    busy = true;
    error = '';
    try {
      const r = await invoke<{ note: string | null } | null>('collection_action', {
        action: { kind: 'artworkFile', key: album.key },
      });
      if (active && r) onsaved(r.note);
    } catch (e) {
      if (active) error = message(e);
    } finally {
      if (active) busy = false;
    }
  }
  async function useBytes(file: File) {
    if (busy) return;
    if (!file.type.startsWith('image/')) {
      error = 'That is not an image file.';
      return;
    }
    if (file.size > 10 * 1024 * 1024) {
      error = 'Image is larger than 10 MB.';
      return;
    }
    busy = true;
    applying = 'file';
    error = '';
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      let binary = '';
      for (let i = 0; i < bytes.length; i += 32768) binary += String.fromCharCode(...bytes.subarray(i, i + 32768));
      const note = await invoke<string | null>('collection_action', {
        action: { kind: 'artworkData', key: album.key, data: btoa(binary) },
      });
      if (active) onsaved(note);
    } catch (e) {
      if (active) error = message(e);
    } finally {
      if (active) {
        busy = false;
        applying = '';
      }
    }
  }
  function paste(event: ClipboardEvent) {
    const file = [...(event.clipboardData?.files ?? [])].find((f) => f.type.startsWith('image/'));
    if (file) {
      event.preventDefault();
      void useBytes(file);
    }
  }
  // Native file drops are delivered by Rust while this picker is open; poll for the outcome.
  async function watch() {
    try {
      const r = await invoke<{ ok: boolean; note?: string | null; error?: string } | null>('collection_action', {
        action: { kind: 'artworkWatch', key: album.key },
      });
      if (!active || !r) return;
      if (r.ok) onsaved(r.note ?? null);
      else error = r.error ?? 'The dropped image could not be used.';
    } catch {}
  }
  onMount(() => {
    const timer = setInterval(() => !document.hidden && void watch(), 400);
    void watch();
    window.addEventListener('paste', paste);
    query = `${album.artist ?? ''} ${album.label}`.trim();
    dialog.showModal();
    if (query) void search();
    return () => {
      active = false;
      clearInterval(timer);
      window.removeEventListener('paste', paste);
      void invoke('collection_action', { action: { kind: 'artworkWatch', key: null } }).catch(() => {});
    };
  });
</script>

<dialog
  bind:this={dialog}
  oncancel={(event) => {
    if (busy) event.preventDefault();
    else onclose();
  }}
  aria-labelledby="artwork-title"
>
  <div class="top">
    <header>
      <h2 id="artwork-title">Artwork for {album.label}</h2>
      <button class="close" aria-label="Close artwork search" disabled={busy} onclick={onclose}>×</button>
    </header>
    <form
      onsubmit={(event) => {
        event.preventDefault();
        void search();
      }}
    >
      <input aria-label="Artwork search" maxlength="256" placeholder="Artist and album" bind:value={query} /><button
        disabled={busy || !query.trim()}
      >
        {busy && !applying ? 'Searching…' : 'Search'}
      </button>
    </form>
    <div class="own">
      <span>Or drop an image here, paste it, or</span><button disabled={busy} onclick={chooseFile}>
        Choose file…
      </button>
    </div>
    <p class="note" class:error role="status">
      {#if error}{error}{:else if busy}{applying
          ? 'Applying cover…'
          : 'Searching…'}{:else if searched && !choices.length}No artwork found. Try just the album title.{:else if failed.length}Some
        sources did not respond.{:else}Searches Apple Music, Deezer and Cover Art Archive. Music files stay unchanged.{/if}
    </p>
  </div>
  <div class="results">
    <div class="choices" class:dim={!!applying}>
      {#each choices as choice (choice.id)}<button
          class:chosen={applying === choice.id}
          disabled={busy}
          onclick={() => select(choice.id)}
          aria-label={`Use artwork from ${choice.artist} — ${choice.title} (${choice.source})`}
          title={`${choice.title} — ${choice.artist}`}
        >
          <Thumbnail artKey={choice.artKey} label={choice.title} /><strong>{choice.title}</strong><small>
            {choice.artist}
          </small><em>{choice.source}</em>
        </button>{/each}
    </div>
  </div>
</dialog>

<style>
  dialog[open] {
    display: flex;
    flex-direction: column;
    width: min(760px, calc(100vw - 24px));
    height: min(86vh, 780px);
    padding: 0;
    overflow: hidden;
    background: var(--panel);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 14px;
  }
  dialog::backdrop {
    background: #000a;
  }
  .top {
    flex: none;
    display: grid;
    gap: 12px;
    padding: 20px clamp(16px, 4vw, 28px) 12px;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  h2 {
    min-width: 0;
    font-size: 18px;
    font-weight: 500;
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .close {
    flex: none;
    width: 30px;
    height: 30px;
    padding: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--muted);
  }
  .close:hover:not(:disabled) {
    background: var(--field);
    color: var(--ink);
  }
  form {
    display: flex;
    gap: 8px;
    margin: 0;
  }
  input {
    flex: 1;
    min-width: 0;
  }
  .own {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px 10px;
    font-size: 12px;
    color: var(--muted);
  }
  .note {
    margin: 0;
    min-height: 1.5em;
    font-size: 12px;
    line-height: 1.5;
    color: var(--muted);
  }
  .note.error {
    color: #ff8a80;
  }
  .results {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 4px clamp(16px, 4vw, 28px) 24px;
  }
  .choices {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(132px, 1fr));
    gap: 20px 16px;
  }
  .choices.dim {
    opacity: 0.7;
  }
  .choices button {
    display: grid;
    align-content: start;
    gap: 2px;
    padding: 0;
    text-align: left;
    background: transparent;
    min-width: 0;
  }
  .choices button.chosen {
    outline: 2px solid var(--accent);
    outline-offset: 3px;
    border-radius: 8px;
  }
  .choices :global(.cover) {
    width: 100%;
    height: auto;
    aspect-ratio: 1;
    border-radius: 8px;
    margin-bottom: 6px;
    transition:
      filter 0.15s,
      transform 0.15s;
  }
  .choices button:not(:disabled):hover :global(.cover),
  .choices button:focus-visible :global(.cover) {
    filter: brightness(1.1);
    transform: translateY(-2px);
  }
  .choices strong,
  .choices small,
  .choices em {
    display: block;
    min-width: 0;
    font-size: 12px;
  }
  .choices strong {
    font-weight: 500;
    line-height: 1.35;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .choices small {
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .choices em {
    font-style: normal;
    font-size: 10px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--accent);
    opacity: 0.85;
  }
  @media (prefers-reduced-motion: reduce) {
    .choices :global(.cover) {
      transition: none;
      transform: none !important;
    }
  }
</style>
