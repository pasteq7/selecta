<script lang="ts">
  import Busy from './Busy.svelte';
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Icon from './Icon.svelte';
  import { lib } from './lib/library/store.svelte';
  import { duration, message, resolution, type Track } from './lib/types';
  type Group = { kind: 'copies' | 'recording'; tracks: Track[] };
  type Page = { groups: Group[]; total: number; offset: number };
  let {
    onclose,
    onplay,
    onshow,
    onfolder,
  }: {
    onclose: () => void;
    onplay: (track: Track) => void;
    onshow: (track: Track) => void;
    onfolder: (id: number) => void;
  } = $props();
  let modal: HTMLDialogElement;
  let groups = $state<Group[]>([]);
  let total = $state(0);
  let loading = $state(true);
  let error = $state('');
  let tab = $state<'all' | Group['kind']>('all');
  async function more() {
    loading = true;
    error = '';
    try {
      const page = await invoke<Page>('collection_action', {
        action: { kind: 'duplicates', offset: groups.length },
      });
      groups = [...groups, ...page.groups];
      total = page.total;
    } catch (e) {
      error = message(e);
    } finally {
      loading = false;
    }
  }
  onMount(() => {
    modal.showModal();
    void more();
  });
  const kinds = {
    copies: ['Same file', 'Same size, format and length: very likely identical copies.'],
    recording: ['Same recording', 'Same artist and title, length within 2 s: another copy, format or edition.'],
  } as const;
  const audio = (t: Track) =>
    [resolution(t), t.format.toUpperCase(), t.bitrate ? `${t.bitrate.toLocaleString()} kbps` : '']
      .filter(Boolean)
      .join(' · ');
  let shown = $derived(tab === 'all' ? groups : groups.filter((g) => g.kind === tab));
  let counts = $derived({
    copies: groups.filter((g) => g.kind === 'copies').length,
    recording: groups.filter((g) => g.kind === 'recording').length,
  });
</script>

<dialog
  bind:this={modal}
  oncancel={(e) => {
    e.preventDefault();
    onclose();
  }}
  onclick={(e) => {
    if (e.target === modal) onclose();
  }}
  aria-labelledby="duplicates-title"
  class="duplicates"
>
  <header>
    <div class="title">
      <h2 id="duplicates-title">Duplicates</h2>
      <p>
        {#if loading && !groups.length}Scanning…{:else}{total.toLocaleString()}
          {total === 1 ? 'group' : 'groups'} · review only, files are never moved or deleted{/if}
      </p>
    </div>
    <button class="icon" aria-label="Close duplicates" onclick={onclose}><Icon name="close" size={16} /></button>
  </header>
  {#if groups.length}<div class="tabs" role="tablist" aria-label="Duplicate type">
      {#each [['all', 'All', groups.length], ['copies', 'Same file', counts.copies], ['recording', 'Same recording', counts.recording]] as [value, label, n]}<button
          role="tab"
          aria-selected={tab === value}
          class:on={tab === value}
          onclick={() => (tab = value as typeof tab)}
        >
          {label}<span>{n}</span>
        </button>{/each}
    </div>{/if}
  <div class="body">
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if lib.error}<p class="error" role="alert">{lib.error}</p>{/if}
    {#if loading && !groups.length}<Busy label="Looking for duplicates" />{/if}
    {#if !loading && !error && !groups.length}<p class="empty">
        <Icon name="box" size={28} />No duplicates found.
      </p>{/if}
    {#each shown as group}<section class="group">
        <h3 title={kinds[group.kind][1]}>
          {kinds[group.kind][0]}<span>{group.tracks.length} copies</span>
        </h3>
        {#each group.tracks as track (track.id)}<div class="row" class:current={lib.currentId === track.id}>
            <button
              class="play"
              disabled={!!lib.busy}
              aria-label={`Play ${track.title} from ${track.rootLabel}`}
              title={lib.currentId === track.id ? 'Playing' : 'Play this copy'}
              onclick={() => onplay(track)}
            >
              <Icon name={lib.currentId === track.id ? 'volume' : 'play'} size={14} />
            </button>
            <div class="copy">
              <strong>{track.title}</strong>
              <span>{track.artist} · {track.album}{track.year ? ` · ${track.year}` : ''}</span>
              <small title={`${track.rootLabel} / ${track.relative}`}>{track.rootLabel} / {track.relative}</small>
            </div>
            <div class="facts">
              <span>{audio(track)}</span><small>{track.duration ? duration(track.duration) : '—'}</small>
            </div>
            <div class="actions">
              <button class="icon" title="Show in library" aria-label="Show in library" onclick={() => onshow(track)}>
                <Icon name="search" size={14} />
              </button>
              <button
                class="icon"
                title="Open containing folder"
                aria-label="Open containing folder"
                onclick={() => onfolder(track.id)}
              >
                <Icon name="external" size={14} />
              </button>
            </div>
          </div>{/each}
      </section>{/each}
    {#if loading && groups.length}<Busy size="small" label="Loading more duplicates" />
    {:else if !loading && groups.length < total}<button class="more" onclick={() => void more()}>
        Show more
      </button>{/if}
  </div>
</dialog>

<style>
  .duplicates {
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    width: min(820px, calc(100vw / var(--font-scale, 1) - 24px));
    height: min(680px, calc(100vh / var(--font-scale, 1) - 24px));
    padding: 0;
    background: var(--panel);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 14px;
    box-shadow: 0 20px 70px #0006;
    overflow: hidden;
  }
  .duplicates:not([open]) {
    display: none;
  }
  .duplicates::backdrop {
    background: #0b0919a6;
    backdrop-filter: blur(6px);
  }
  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding: 16px 18px 10px;
  }
  h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
    letter-spacing: -0.2px;
  }
  header p {
    margin: 2px 0 0;
    font-size: 11px;
    color: var(--muted);
  }
  button {
    font: inherit;
    font-size: 11px;
    color: var(--ink);
    background: var(--field);
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 6px 10px;
    cursor: pointer;
  }
  button:hover:not(:disabled) {
    border-color: var(--muted);
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  button.icon {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    padding: 0;
    background: transparent;
    border-color: transparent;
    color: var(--muted);
  }
  button.icon:hover:not(:disabled) {
    color: var(--ink);
    background: var(--field);
  }
  .tabs {
    display: flex;
    gap: 4px;
    padding: 0 18px 10px;
    border-bottom: 1px solid var(--line);
    flex-wrap: wrap;
  }
  .tabs button {
    background: transparent;
    border-color: transparent;
    color: var(--muted);
    border-radius: 20px;
  }
  .tabs button.on {
    background: color-mix(in srgb, var(--accent) 14%, transparent);
    color: var(--accent);
  }
  .tabs span {
    margin-left: 6px;
    opacity: 0.7;
    font-variant-numeric: tabular-nums;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 6px 18px 16px;
  }
  .error {
    color: var(--error);
    font-size: 12px;
  }
  .empty {
    display: grid;
    justify-items: center;
    gap: 8px;
    margin: 60px 0;
    font-size: 12px;
    color: var(--muted);
  }
  .more {
    display: block;
    margin: 12px auto 0;
  }
  .group {
    margin-top: 12px;
    border: 1px solid var(--line);
    border-radius: 10px;
    overflow: hidden;
  }
  h3 {
    display: flex;
    justify-content: space-between;
    margin: 0;
    padding: 7px 12px;
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.5px;
    text-transform: uppercase;
    color: var(--muted);
    background: color-mix(in srgb, var(--field) 60%, transparent);
  }
  h3 span {
    font-weight: 400;
    letter-spacing: 0;
    text-transform: none;
  }
  .row {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto auto;
    grid-template-areas: 'play copy facts actions';
    align-items: center;
    gap: 12px;
    padding: 8px 12px;
    border-top: 1px solid var(--line);
  }
  .row.current {
    background: color-mix(in srgb, var(--accent) 8%, transparent);
  }
  .play {
    grid-area: play;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    padding: 0;
    border-radius: 50%;
  }
  .row.current .play {
    color: var(--accent);
    border-color: var(--accent);
  }
  .copy {
    grid-area: copy;
  }
  .facts {
    grid-area: facts;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .actions {
    grid-area: actions;
    display: flex;
  }
  .copy,
  .facts {
    display: flex;
    flex-direction: column;
    min-width: 0;
    font-size: 12px;
  }
  .copy > *,
  .facts > * {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .copy span,
  .facts span,
  small {
    color: var(--muted);
  }
  small {
    font-size: 10.5px;
  }
  @media (max-width: 620px) {
    header,
    .body {
      padding-inline: 12px;
    }
    .tabs {
      padding-inline: 12px;
    }
    .row {
      grid-template-columns: auto minmax(0, 1fr) auto;
      grid-template-areas: 'play copy actions' '. facts facts';
      gap: 4px 10px;
    }
    .facts {
      text-align: left;
      flex-direction: row;
      gap: 8px;
    }
  }
</style>
