<script lang="ts">
  import { message, type Root } from './lib/types';
  import {
    rememberOptions,
    type TransferReview,
    type TransferJob,
    type ImportDraft,
    type RunDestination,
  } from './lib/transfers';
  import DestinationPicker from './DestinationPicker.svelte';
  let {
    review,
    job,
    roots,
    onaction,
    draft = $bindable(),
  }: {
    review: TransferReview;
    job?: TransferJob;
    roots: Root[];
    selectedRoot?: number | null;
    onaction: (kind: string, data: object) => Promise<unknown>;
    draft: ImportDraft;
  } = $props();
  let pending = $state(false),
    error = $state('');
  let target = $state<RunDestination | null>(
    draft.root ? { rootId: Number(draft.root), destination: draft.destination, label: '' } : null
  );
  $effect(() => {
    draft.root = target ? String(target.rootId) : '';
    draft.destination = target?.destination ?? '';
  });
  // A genre folder suggests its genre; any other folder (artist folder, root, deeper) suggests none.
  // Once the field is edited, picking another folder leaves it alone.
  let folderGenre = $state<string | null>(null),
    genreEdited = $state(false);
  $effect(() => {
    if (!genreEdited) draft.genre = folderGenre ?? '';
  });
  const genreSet = $derived(!!draft.genre.trim());
  // Program output can only be deleted while the run's new files are still known.
  const canRemove = $derived(!review.fromRun || !!review.workingFolder);
  const title = $derived(
    job?.origin
      ? `${job.origin.artist} — ${job.origin.release}`
      : review.sources.length === 1
        ? review.sources[0].label
        : `${review.sources.length} items`
  );
  const remember = () => rememberOptions(draft, !!review.fromRun);
  async function perform(kind: string, data: object) {
    pending = true;
    error = '';
    try {
      await onaction(kind, data);
    } catch (e) {
      error = message(e);
    } finally {
      pending = false;
    }
  }
</script>

<section class="import-review" aria-label="Import review">
  <h2>{title}</h2>
  <details class="sources">
    <summary>
      {review.sources.length}
      {review.sources.length === 1 ? 'source' : 'sources'}{review.fromRun ? ' · new program output' : ''} · {draft.remove &&
      canRemove
        ? 'originals deleted after a verified import'
        : 'originals stay untouched'}
    </summary>{#each review.sources as source}<div class="source">
        <strong>{source.zip ? 'ZIP' : 'Folder'} · {source.label}</strong><small>{source.path}</small>
      </div>{/each}
  </details>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <DestinationPicker
    {roots}
    bind:value={target}
    bind:genre={folderGenre}
    suggested={job?.origin ? [job.origin.destination] : []}
  />
  <div class="genre">
    <label>
      <span>Genre</span><input
        aria-label="Genre for imported tracks"
        placeholder="Keep the files' own genres"
        maxlength="200"
        bind:value={draft.genre}
        oninput={() => (genreEdited = true)}
      />
    </label><small>
      {#if !genreSet}Genre tags stay as they are.{:else}{!genreEdited && folderGenre
          ? 'From the genre folder. '
          : ''}{draft.replaceGenre ? 'Replaces the genres the files have.' : 'Only fills in missing genres.'}{/if}
    </small>
  </div>
  <details class="options">
    <summary>
      Options{!draft.replaceGenre || !draft.clean || (draft.remove && canRemove) ? ' · changed' : ''}
    </summary><label>
      <input type="checkbox" bind:checked={draft.replaceGenre} onchange={remember} disabled={!genreSet} /> Replace genres
      the files already have
    </label><label>
      <input type="checkbox" bind:checked={draft.clean} onchange={remember} /> Remove comment tags from copies
    </label>{#if !review.fromRun}<label>
        <input type="checkbox" bind:checked={draft.remove} onchange={remember} /> Delete source folders after a verified import
      </label>{:else if review.workingFolder}<label title={review.workingFolder}>
        <input type="checkbox" bind:checked={draft.remove} onchange={remember} /> Delete the program's output folder after
        a verified import
      </label>{#if draft.remove}<small class="hint">
          Only what this run created in {review.workingFolder} is deleted, and only files that are unchanged.
        </small>{/if}{/if}
  </details>
  <footer>
    <button
      disabled={pending}
      onclick={() => perform(review.fromRun ? 'skipHandoff' : 'dismiss', { id: review.fromRun ?? review.id })}
    >
      {review.fromRun ? 'Skip import' : 'Cancel'}
    </button><button
      class="primary"
      disabled={pending || !target}
      onclick={() =>
        perform('import', {
          options: {
            reviewId: review.id,
            rootId: Number(draft.root),
            destination: draft.destination,
            genre: draft.genre.trim() || null,
            replaceGenre: draft.replaceGenre,
            cleanComments: draft.clean,
            removeSources: draft.remove && canRemove,
          },
        })}
    >
      {target ? `Import to ${target.destination.split('/').pop() || 'root'}` : 'Choose a folder'}
    </button>
  </footer>
</section>

<style>
  .import-review {
    display: grid;
    gap: 14px;
    max-width: 760px;
  }
  h2 {
    font-size: 17px;
    font-weight: 500;
    margin: 0;
    overflow-wrap: anywhere;
  }
  p,
  small,
  details {
    font-size: 11px;
    color: var(--muted);
    line-height: 1.6;
  }
  p {
    margin: 0;
  }
  summary {
    cursor: pointer;
  }
  .sources {
    margin-top: -8px;
  }
  details[open] {
    max-height: 150px;
    overflow: auto;
  }
  .source {
    padding: 6px 0;
    overflow-wrap: anywhere;
  }
  .source small {
    display: block;
  }
  .genre {
    display: grid;
    gap: 4px;
  }
  .genre label {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 11px;
    color: var(--muted);
  }
  .genre input {
    flex: 1;
    min-width: 0;
    font-size: 12px;
    padding: 5px 8px;
    background: var(--field);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 5px;
  }
  .options .hint {
    display: block;
    margin: 2px 0 0 22px;
  }
  .options label {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 6px;
  }
  button {
    font-size: 11px;
    border: 1px solid var(--line);
    background: transparent;
    padding: 7px 12px;
  }
  button.primary {
    background: var(--accent);
    color: var(--on-accent);
    border-color: var(--accent);
  }
  footer {
    position: sticky;
    bottom: -16px;
    z-index: 2;
    background: var(--field);
    padding: 8px 0;
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    border-top: 1px solid var(--line);
  }
  .error {
    color: var(--error);
  }
</style>
