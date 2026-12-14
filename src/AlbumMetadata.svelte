<script lang="ts">
  import Busy from './Busy.svelte';
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { message, type Group } from './lib/types';
  let { album, onclose, onsaved }: { album: Group; onclose: () => void; onsaved: () => void } = $props();
  const fields = ['genre', 'album', 'albumArtist', 'year'] as const;
  type Field = (typeof fields)[number];
  type Summary = {
    revision: number;
    review: Record<Field | 'members', string>;
    count: number;
    fields: Record<Field, { value: string | number | null; mixed: boolean }>;
  };
  const labels: Record<Field, string> = {
    genre: 'Genre',
    album: 'Album title',
    albumArtist: 'Album artist',
    year: 'Year',
  };
  let dialog: HTMLDialogElement;
  let summary = $state<Summary | null>(null);
  let values = $state<Record<Field, string>>({ genre: '', album: '', albumArtist: '', year: '' });
  let changed = $state<Record<Field, boolean>>({ genre: false, album: false, albumArtist: false, year: false });
  let busy = $state(false);
  let error = $state('');
  let notice = $state('');
  let writeTags = $state(true);
  // Genres already in the library, to pick instead of retyping. What is typed narrows them;
  // picking one shows them all again.
  let genres = $state<string[]>([]);
  let narrow = $state('');
  const fold = (s: string) => s.trim().toLocaleLowerCase();
  let facetToken = 0;
  $effect(() => {
    const prefix = narrow.trim();
    const token = ++facetToken;
    void invoke<string[]>('library_facets', { request: { kind: 'genre', prefix, offset: 0 } })
      .then((list) => {
        if (active && token === facetToken) genres = list.filter((g) => g.trim()).slice(0, 24);
      })
      .catch(() => {});
  });
  function pickGenre(name: string) {
    values.genre = name;
    changed.genre = true;
    narrow = '';
  }
  // Tag writing is set in Settings; read it here so the hint matches.
  void invoke<{ writeTags: boolean }>('collection_action', { action: { kind: 'settings' } })
    .then((info) => (writeTags = info.writeTags))
    .catch(() => {});
  let active = true;
  async function load(keepDraft = false) {
    busy = true;
    error = '';
    try {
      const result = await invoke<Summary>('collection_action', { action: { kind: 'albumMetadata', key: album.key } });
      if (active) {
        summary = result;
        for (const field of fields) {
          if (!keepDraft || !changed[field]) {
            values[field] = String(result.fields[field].value ?? '');
            changed[field] = false;
          }
        }
      }
    } catch (e) {
      if (active) error = message(e);
    } finally {
      if (active) busy = false;
    }
  }
  async function save() {
    if (!summary || busy) return;
    busy = true;
    error = '';
    notice = '';
    try {
      const patch = Object.fromEntries(
        fields
          .filter((field) => changed[field])
          .map((field) => [
            field,
            {
              value:
                values[field].trim() === '' ? null : field === 'year' ? Number(values[field]) : values[field].trim(),
            },
          ])
      );
      const result = await invoke<{ files?: { keptInApp: number; reason: string | null } }>('collection_action', {
        action: { kind: 'saveAlbumMetadata', key: album.key, review: summary.review, patch },
      });
      if (active) {
        onsaved();
        if (result?.files?.keptInApp) {
          // Saved in Selecta only for some tracks: keep the dialog open so the reason is read.
          notice = `${result.files.keptInApp} track${result.files.keptInApp === 1 ? '' : 's'} saved in Selecta only. ${result.files.reason ?? ''}`;
        } else onclose();
      }
    } catch (e) {
      if (active) error = message(e);
    } finally {
      if (active) busy = false;
    }
  }
  onMount(() => {
    dialog.showModal();
    void load();
    return () => {
      active = false;
    };
  });
</script>

<dialog
  bind:this={dialog}
  oncancel={(event) => {
    if (busy) event.preventDefault();
    else onclose();
  }}
  aria-labelledby="album-metadata-title"
>
  <header>
    <div>
      <h2 id="album-metadata-title">{album.label}</h2>
      <p class="sub">Album metadata · applies to {summary?.count ?? album.count} tracks</p>
    </div>
    <button type="button" class="close" aria-label="Close album metadata" disabled={busy} onclick={onclose}>×</button>
  </header>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if notice}<p class="error" role="status">{notice}</p>{/if}
  {#if !summary && busy}<Busy label="Loading album metadata" />{/if}
  {#if summary}
    <form
      onsubmit={(event) => {
        event.preventDefault();
        void save();
      }}
    >
      <div class="fields">
        {#each fields as field}
          <div class="field" class:on={changed[field]} class:wide={field === 'genre'}>
            <div class="label-row">
              <label for={`album-${field}`}>
                {labels[field]}{#if summary.fields[field].mixed}<small> · mixed</small>{/if}
              </label>
              <label class="apply" title="Only checked fields are written">
                <input
                  type="checkbox"
                  disabled={busy}
                  bind:checked={changed[field]}
                  aria-label={`Apply ${labels[field].toLowerCase()} to album`}
                />Apply
              </label>
            </div>
            {#if field === 'year'}<input
                id={`album-${field}`}
                aria-label={`Album ${labels[field].toLowerCase()}`}
                type="number"
                min="0"
                max="9999"
                step="1"
                disabled={busy}
                value={values[field]}
                oninput={(event) => {
                  values[field] = event.currentTarget.value;
                  changed[field] = true;
                }}
              />
            {:else}<input
                id={`album-${field}`}
                aria-label={`Album ${labels[field].toLowerCase()}`}
                maxlength="512"
                disabled={busy}
                bind:value={values[field]}
                oninput={(event) => {
                  changed[field] = true;
                  if (field === 'genre') narrow = event.currentTarget.value;
                }}
                placeholder={summary.fields[field].mixed ? 'Multiple values — kept unless changed' : ''}
              />{/if}
            {#if field === 'genre' && genres.length}
              <div class="genres" role="group" aria-label="Genres in your library">
                {#each genres as name (name)}<button
                    type="button"
                    class="genre"
                    class:picked={fold(name) === fold(values.genre)}
                    aria-pressed={fold(name) === fold(values.genre)}
                    disabled={busy}
                    onclick={() => pickGenre(name)}
                  >
                    {name}
                  </button>{/each}
              </div>
            {/if}
          </div>
        {/each}
      </div>
      <p class="hint">
        {writeTags
          ? 'Only checked fields change, and are written into every track’s file. Clearing a checked field only undoes edits kept in Selecta.'
          : 'Only checked fields change. Clearing a checked field restores each track’s original value.'}
      </p>
      <footer>
        <button type="button" class="quiet" disabled={busy} onclick={() => void load(true)}>Reload</button><button
          type="submit"
          class="primary"
          disabled={busy || !fields.some((field) => changed[field])}
        >
          {busy ? 'Saving…' : 'Save changes'}
        </button>
      </footer>
    </form>
  {:else if !busy}<button onclick={() => void load(true)}>Reload metadata</button>{/if}
</dialog>

<style>
  dialog {
    box-sizing: border-box;
    background: var(--panel);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 14px;
    width: min(460px, calc(100vw - 24px));
    max-height: calc(100vh - 24px);
    overflow: auto;
    padding: 16px 18px;
    box-shadow: 0 20px 70px #0006;
  }
  dialog::backdrop {
    background: #0b0919a6;
    backdrop-filter: blur(6px);
  }
  header,
  footer,
  .label-row {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    align-items: center;
  }
  header {
    align-items: flex-start;
    margin-bottom: 12px;
  }
  header > div {
    min-width: 0;
  }
  h2 {
    font-size: 15px;
    font-weight: 600;
    letter-spacing: -0.2px;
    margin: 0;
    overflow-wrap: anywhere;
  }
  p {
    margin: 0;
  }
  .sub,
  small,
  .hint {
    color: var(--muted);
    font-size: 11px;
    line-height: 1.5;
  }
  .sub {
    margin-top: 2px;
  }
  .hint {
    margin: 10px 0 0;
  }
  .error {
    color: var(--error);
    font-size: 12px;
    margin-bottom: 8px;
  }
  .fields {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px 12px;
  }
  .field {
    min-width: 0;
  }
  .field.wide {
    grid-column: 1 / -1;
  }
  .genres {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin-top: 6px;
    max-height: 76px;
    overflow-y: auto;
  }
  .genres .genre {
    font-size: 10.5px;
    padding: 2px 8px;
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
  }
  .genres .genre:hover:not(:disabled) {
    border-color: var(--accent);
    color: var(--ink);
  }
  .genres .genre.picked {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-ink, #fff);
  }
  label {
    font-size: 11px;
    color: var(--muted);
  }
  .label-row {
    margin-bottom: 4px;
  }
  .apply {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 10px;
    cursor: pointer;
  }
  .apply input {
    margin: 0;
  }
  .field.on > .label-row > label:first-child {
    color: var(--accent);
  }
  input:not([type='checkbox']) {
    display: block;
    width: 100%;
    box-sizing: border-box;
    padding: 7px 9px;
    font: inherit;
    font-size: 12px;
    background: var(--field);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 6px;
  }
  input:not([type='checkbox']):focus {
    outline: none;
    border-color: var(--accent);
  }
  button {
    font: inherit;
    font-size: 11px;
    background: var(--field);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 6px 12px;
    cursor: pointer;
  }
  button.quiet {
    background: transparent;
    color: var(--muted);
    border-color: transparent;
  }
  button.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-ink, #fff);
  }
  .close {
    font-size: 18px;
    line-height: 1;
    width: 26px;
    height: 26px;
    padding: 0;
    background: transparent;
    border: 0;
    color: var(--muted);
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  footer {
    margin-top: 14px;
  }
  @media (max-width: 440px) {
    dialog {
      padding: 14px;
    }
    .fields {
      grid-template-columns: 1fr;
    }
  }
</style>
