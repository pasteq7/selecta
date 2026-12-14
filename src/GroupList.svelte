<script lang="ts">
  import Skeleton from './Skeleton.svelte';
  // Expandable list used for the Artists and Folders collection views.
  import Thumbnail from './Thumbnail.svelte';
  import TrackTable from './TrackTable.svelte';
  import type { Group, Page, View } from './lib/types';

  let {
    groups,
    view,
    expanded,
    inline,
    inlineLoading,
    inlineError,
    inlineOffset,
    recursive = $bindable(),
    currentId,
    loading,
    blocked,
    ontoggle,
    onexpand,
    onplay,
    onlike,
    onedit,
    onenqueue,
  }: {
    groups: Group[];
    view: View;
    expanded: string | null;
    inline: Page | null;
    inlineLoading: boolean;
    inlineError: string;
    inlineOffset: number;
    recursive: boolean;
    currentId: number | null;
    loading: boolean;
    /** True while a playback request is preparing or a verification job runs. */
    blocked: boolean;
    ontoggle: (group: Group) => void;
    onexpand: (group: Group, at?: number) => void;
    onplay: (shuffle: boolean, id: number | null, group: Group) => void;
    onlike: (id: number, liked: boolean) => void;
    onedit: (id: number) => void;
    onenqueue: (id: number) => void;
  } = $props();
</script>

{#each groups as group (group.key)}<div class="group">
    <div class="group-row">
      <button
        class="group-open"
        data-key={group.key}
        aria-expanded={expanded === group.key}
        aria-label={`Expand ${group.label}`}
        onclick={() => ontoggle(group)}
        disabled={loading}
      >
        <span class="chevron">{expanded === group.key ? '⌄' : '›'}</span><Thumbnail
          artKey={group.artKey}
          label={group.label}
        /><span class="group-copy">
          <strong>{group.label}</strong><small title={group.detail}>{group.detail}</small>
        </span><span class="group-count">
          {group.year ?? ''}<small>{group.count.toLocaleString()} tracks</small>
        </span>
      </button><button
        class="group-play"
        aria-label={`Play ${group.label}`}
        disabled={blocked || !group.count}
        onclick={() => onplay(false, null, group)}
      >
        ▶
      </button>
    </div>
    {#if expanded === group.key}<div class="inline">
        <div class="inline-heading">
          <span>
            {view === 'folders' ? 'Indexed folder contents' : 'Tracks in this group'}
          </span>{#if view === 'folders'}<label>
              <input type="checkbox" bind:checked={recursive} onchange={() => onexpand(group)} /> Include subfolders
            </label>{/if}<button
            class="quiet"
            disabled={blocked || inlineLoading || !inline?.matchingTracks}
            onclick={() => onplay(false, null, group)}
          >
            Play this group
          </button><button
            class="quiet"
            disabled={blocked || inlineLoading || !inline?.matchingTracks}
            onclick={() => onplay(true, null, group)}
          >
            Shuffle this group
          </button>
        </div>
        {#if inlineLoading}<Skeleton count={Math.min(group.count, 8)} label="Loading tracks" />{:else if inlineError}<p
            class="inline-error"
            role="alert"
          >
            {inlineError}
          </p>{:else if inline?.tracks.length}<TrackTable
            tracks={inline.tracks}
            {currentId}
            disabled={blocked}
            onplay={(id) => onplay(false, id, group)}
            {onlike}
            {onedit}
            {onenqueue}
          />{:else}<p class="inline-empty">
            No tracks directly in this folder{view === 'folders' && !recursive ? '. Try Include subfolders.' : '.'}
          </p>{/if}{#if inline && inline.total > 50}<div class="inline-pages">
            <span>
              {inlineOffset + 1}–{Math.min(inlineOffset + 50, inline.total)} of {inline.total.toLocaleString()}
            </span><button
              class="quiet"
              disabled={inlineLoading || inlineOffset === 0}
              onclick={() => onexpand(group, inlineOffset - 50)}
            >
              ← Previous tracks
            </button><button
              class="quiet"
              disabled={inlineLoading || inlineOffset + 50 >= inline.total}
              onclick={() => onexpand(group, inlineOffset + 50)}
            >
              Next tracks →
            </button>
          </div>{/if}
      </div>{/if}
  </div>{/each}

<style>
  .group {
    border-bottom: 1px solid var(--panel);
  }
  .group-row {
    display: flex;
    align-items: center;
    padding-right: 12px;
  }
  .group-open {
    background: transparent;
    display: flex;
    align-items: center;
    gap: 13px;
    border-radius: 0;
    width: 100%;
    min-width: 0;
    text-align: left;
    padding: 12px 13px;
  }
  .chevron {
    color: var(--muted);
    font-size: 20px;
    width: 12px;
  }
  .group-copy {
    flex: 1;
    min-width: 0;
  }
  .group-copy strong {
    display: block;
    font-size: 13px;
    font-weight: 500;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    color: var(--ink);
  }
  .group-copy small {
    display: block;
    font-size: 10px;
    color: var(--muted);
    margin-top: 7px;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .group-count {
    font-size: 10px;
    color: var(--muted);
    min-width: 64px;
    text-align: right;
  }
  .group-count small {
    display: block;
    font-size: 10px;
    color: var(--muted);
    margin-top: 5px;
  }
  .group-play {
    background: transparent;
    font-size: 12px;
    color: var(--muted);
    padding: 11px;
  }
  .inline {
    background: var(--panel);
    border-top: 1px solid var(--line);
  }
  .inline-heading {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    padding: 7px 15px 7px 35px;
    font-size: 10px;
    color: var(--muted);
  }
  .inline-heading label {
    display: flex;
    gap: 5px;
    align-items: center;
  }
  .inline-empty,
  .inline-error {
    font-size: 12px;
    padding: 10px 25px;
    color: var(--muted);
  }
  .inline-pages {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 8px;
    padding: 7px 14px;
    color: var(--muted);
    font-size: 10px;
  }
  .inline-pages span {
    margin-right: auto;
  }
</style>
