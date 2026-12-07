<script lang="ts">
  import Icon from './Icon.svelte';
  import { lib } from './lib/library/store.svelte';
  import { clearFilter, clearFilters, type FilterField } from './lib/library/navigation';

  // Every filter narrowing the library, whichever way it was set (sidebar, Show artist, Show album, Layout),
  // each with its own ×, and Show all to go back to the whole library in one click.
  const QUALITY: Record<string, string> = {
    lossless: 'Lossless',
    hires: 'Hi-res',
    lossy: 'Lossy',
    accurate: 'AccurateRip verified',
    ripissues: 'Rips with problems',
    suspect: 'Possible lossy source',
  };
  const chips = $derived.by(() => {
    const out: { field: FilterField; kind: string; value: string }[] = [];
    if (lib.genre || lib.unknownGenre)
      out.push({ field: 'genre', kind: 'Genre', value: lib.unknownGenre ? 'Unknown genre' : lib.genre });
    if (lib.artist) out.push({ field: 'artist', kind: 'Artist', value: lib.artist });
    if (lib.composer) out.push({ field: 'composer', kind: 'Composer', value: lib.composer });
    if (lib.conductor) out.push({ field: 'conductor', kind: 'Conductor', value: lib.conductor });
    if (lib.albumKey) out.push({ field: 'album', kind: 'Album', value: lib.albumLabel || 'One album' });
    if (lib.rootId !== null)
      out.push({ field: 'root', kind: 'Folder', value: lib.selectedRoot?.label ?? 'One folder' });
    if (lib.quality)
      out.push({ field: 'quality', kind: 'Quality', value: QUALITY[lib.quality] ?? lib.quality.toUpperCase() });
    if (lib.yearFrom || lib.yearTo)
      out.push({ field: 'years', kind: 'Years', value: `${lib.yearFrom || '…'}–${lib.yearTo || '…'}` });
    if (lib.minRating > 0) out.push({ field: 'rating', kind: 'Rating', value: `${lib.minRating}★ and up` });
    if (lib.missingArtwork) out.push({ field: 'artwork', kind: 'Artwork', value: 'Missing' });
    return out;
  });
</script>

{#if chips.length}<div class="filter-bar" role="group" aria-label="Active filters">
    {#each chips as c (c.field)}<span class="filter-chip">
        <span class="kind">{c.kind}</span><span class="value" title={c.value}>{c.value}</span><button
          aria-label={`Remove ${c.kind.toLowerCase()} filter ${c.value}`}
          title="Remove this filter"
          disabled={lib.locked}
          onclick={() => clearFilter(c.field)}
        >
          <Icon name="close" size={11} />
        </button>
      </span>{/each}<button
      class="show-all"
      title="Remove every filter and the search, and show the whole library"
      disabled={lib.locked}
      onclick={clearFilters}
    >
      Show all
    </button>
  </div>{/if}

<style>
  .filter-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    padding: 0 0 8px;
  }
  .filter-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 320px;
    padding: 3px 4px 3px 11px;
    border-radius: 999px;
    background: var(--panel);
    border: 1px solid var(--line);
    font-size: 12px;
  }
  .kind {
    color: var(--muted);
  }
  .value {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-weight: 500;
  }
  .filter-chip button {
    display: inline-flex;
    padding: 4px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
  }
  .filter-chip button:hover:not(:disabled) {
    background: var(--field);
    color: var(--ink);
  }
  .show-all {
    border: 0;
    background: transparent;
    padding: 5px 8px;
    font-size: 12px;
    color: var(--accent);
  }
  .show-all:hover:not(:disabled) {
    text-decoration: underline;
    text-underline-offset: 3px;
  }
</style>
