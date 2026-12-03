<script lang="ts">
  import { message, type Root } from './lib/types';
  import type { TransferReview, TransferJob, ImportDraft, RunDestination } from './lib/transfers';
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
  const title = $derived(
    job?.origin
      ? `${job.origin.artist} — ${job.origin.release}`
      : review.sources.length === 1
        ? review.sources[0].label
        : `${review.sources.length} items`
  );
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
      {review.sources.length === 1 ? 'source' : 'sources'}{review.fromRun ? ' · new program output' : ''} · originals stay
      untouched
    </summary>{#each review.sources as source}<div class="source">
        <strong>{source.zip ? 'ZIP' : 'Folder'} · {source.label}</strong><small>{source.path}</small>
      </div>{/each}
  </details>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <DestinationPicker {roots} bind:value={target} suggested={job?.origin ? [job.origin.destination] : []} />
  <details class="options">
    <summary>Options{!draft.genre || !draft.clean || draft.remove ? ' · changed' : ''}</summary><label>
      <input type="checkbox" bind:checked={draft.genre} /> Tag genre from folder name
    </label><label>
      <input type="checkbox" bind:checked={draft.clean} /> Remove comment tags from copies
    </label>{#if !review.fromRun}<label>
        <input type="checkbox" bind:checked={draft.remove} /> Delete source folders after a verified import
      </label>{/if}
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
            genreFromDestination: draft.genre,
            cleanComments: draft.clean,
            removeSources: draft.remove,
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
