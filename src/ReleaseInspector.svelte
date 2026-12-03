<script lang="ts">
  import Icon from './Icon.svelte';
  import { subscribePrograms } from './lib/programChanges';
  import { invoke } from '@tauri-apps/api/core';
  import { onMount, onDestroy, untrack } from 'svelte';
  import { message, type Root } from './lib/types';
  import type { DiscoveryRecord, ReleasePage } from './lib/discovery';
  import type { Program, RunDestination, TransferStatus } from './lib/transfers';
  import DestinationPicker from './DestinationPicker.svelte';
  let {
    record,
    roots,
    previewId,
    previewTrackKey,
    previewBusy,
    onpreview,
    onclose,
    onrun,
    onprograms,
    onsave,
    playable = !!record.catalog.preview,
    source = '',
  }: {
    playable?: boolean;
    source?: string;
    record: DiscoveryRecord;
    roots: Root[];
    previewId: string | null;
    previewTrackKey: string | null;
    previewBusy: boolean;
    onpreview: (record: DiscoveryRecord, key?: string) => Promise<boolean>;
    onclose: () => void;
    onrun: (id: number) => void;
    onprograms: () => void;
    onsave: () => void;
  } = $props();
  let tracks = $state<ReleasePage | null>(null),
    trackError = $state(''),
    trackLoading = $state(false),
    offset = $state(0),
    link = $state<{ url: string; exact: boolean; label: string } | null>(null),
    linkLoading = $state(false),
    error = $state(''),
    notice = $state(''),
    programs = $state<Program[]>([]),
    program = $state(localStorage.getItem('selecta.defaultProgram') ?? ''),
    targets = $state<RunDestination[]>([]),
    selected = $state<RunDestination | null>(null),
    targetsLoaded = $state(false),
    sending = $state(false),
    mapping = $state('');
  let epoch = 0,
    trackEpoch = 0,
    linkEpoch = 0,
    lastCatalog = '';
  async function act<T>(kind: string, data: object = {}): Promise<T> {
    return invoke('discovery_action', { action: { kind, ...data } });
  }
  async function loadTracks(retry = false, at = 0) {
    const token = ++trackEpoch,
      id = record.id;
    trackLoading = true;
    trackError = '';
    try {
      const page = await act<ReleasePage>('releaseTracks', { id, offset: at, retry });
      if (token === trackEpoch) {
        tracks = page;
        offset = at;
      }
    } catch (e) {
      if (token === trackEpoch) trackError = message(e);
    } finally {
      if (token === trackEpoch) trackLoading = false;
    }
  }
  async function resolve() {
    const token = ++linkEpoch,
      id = record.id;
    linkLoading = true;
    try {
      const value = await act<typeof link>('resolve', { id });
      if (token === linkEpoch) link = value;
    } catch (e) {
      if (token === linkEpoch) error = message(e);
    } finally {
      if (token === linkEpoch) linkLoading = false;
    }
  }
  async function setup() {
    const token = epoch,
      id = record.id;
    const results = await Promise.allSettled([
      invoke<TransferStatus>('transfer_status'),
      act<{ choices: RunDestination[] }>('runTargets', { id }),
    ]);
    if (token !== epoch) return;
    const [p, t] = results;
    if (p.status === 'fulfilled') {
      programs = p.value.programs;
      if (!programs.some((p) => String(p.id) === program)) program = String(programs[0]?.id ?? '');
    } else error = message(p.reason);
    if (t.status === 'fulfilled') {
      targets = t.value.choices;
      selected = targets[0] ?? null;
    } else error = message(t.reason);
    targetsLoaded = true;
  }
  async function refreshPrograms() {
    const token = epoch;
    try {
      const next = (await invoke<TransferStatus>('transfer_status')).programs;
      if (token !== epoch) return;
      programs = next;
      const preferred = localStorage.getItem('selecta.defaultProgram');
      if (preferred && next.some((p) => String(p.id) === preferred)) program = preferred;
      else if (!next.some((p) => String(p.id) === program)) program = String(next[0]?.id ?? '');
    } catch (e) {
      if (token === epoch) error = message(e);
    }
  }
  $effect(() => {
    const key = [
      record.id,
      record.catalog.id,
      record.catalog.provider,
      record.catalog.country,
      record.catalog.checkedAt,
    ].join('|');
    if (key !== lastCatalog) {
      lastCatalog = key;
      untrack(() => {
        void loadTracks();
        if (!linkLoading && !link?.exact) void resolve();
      });
    }
  });
  onMount(() => {
    void setup();
    return subscribePrograms(() => void refreshPrograms());
  });
  onDestroy(() => {
    epoch++;
    trackEpoch++;
    linkEpoch++;
  });
  async function send() {
    if (!selected || !program || !link?.exact || sending) return;
    const token = epoch,
      id = record.id;
    sending = true;
    error = '';
    try {
      const run = await act<number>('send', {
        id,
        programId: Number(program),
        rootId: selected.rootId,
        destination: selected.destination,
      });
      localStorage.setItem('selecta.defaultProgram', program);
      onrun(run);
      if (token === epoch) notice = 'Queued. Activity stays available below while you explore.';
    } catch (e) {
      if (token === epoch) error = message(e);
    } finally {
      sending = false;
    }
  }
  async function confirm() {
    const token = epoch;
    try {
      await act('confirmLink', { id: record.id, url: mapping });
      if (token === epoch) await resolve();
    } catch (e) {
      if (token === epoch) error = message(e);
    }
  }
  async function copyLink() {
    const token = epoch;
    try {
      await act('copy', { id: record.id });
      if (token === epoch) notice = 'Provider link copied.';
    } catch (e) {
      if (token === epoch) error = message(e);
    }
  }
  async function openLink(kind = 'amazon') {
    try {
      await act('open', { id: record.id, linkKind: kind });
    } catch (e) {
      error = message(e);
    }
  }
</script>

<aside class="release-inspector" aria-label="Release previews and programs">
  <header>
    <div>
      <h2>{record.candidate.title}</h2>
      <p>
        {record.candidate.artist} · {record.catalog.year ?? record.candidate.year ?? 'Year unknown'} · {record.candidate
          .kind}
      </p>
    </div>
    <button class="close-inspector" aria-label="Close release details" onclick={onclose}>×</button>
  </header>
  <p class="reason">{record.candidate.connections[0]?.reason ?? record.candidate.reason ?? 'Explore this release.'}</p>
  {#if record.candidate.kind === 'track' && tracks?.releaseTitle}<p>From the release: {tracks.releaseTitle}</p>{/if}
  <div class="track-heading">
    <h3>Tracks</h3>
    <small>Preview clips</small>
  </div>
  {#if trackLoading}<p role="status">Loading release tracks…</p>{/if}{#if trackError}<p class="track-error">
      {trackError}
    </p>
    <button disabled={trackLoading} onclick={() => loadTracks(true)}>Retry tracks</button>{/if}
  {#if tracks}<div class="release-tracks">
      {#each tracks.tracks as track (track.key)}<button
          class:playing={previewId === record.id && previewTrackKey === track.key}
          disabled={!track.preview || previewBusy}
          aria-label={`Preview ${track.title}`}
          aria-pressed={previewId === record.id && previewTrackKey === track.key}
          onclick={() => onpreview(record, track.key)}
        >
          <Icon name={previewId === record.id && previewTrackKey === track.key ? 'pause' : 'play'} size={14} /><small>
            {track.disc > 1 ? `${track.disc}.` : ''}{track.number.toString().padStart(2, '0')}
          </small><span class="track-title">{track.title}</span><small>
            {track.preview ? 'Preview' : 'No preview'}
          </small>
        </button>{/each}
    </div>
    {#if !tracks.total}<p>
        No release track listing is available. Try the release preview below.
      </p>{/if}{#if tracks.total > 50}<div class="track-pages">
        <button disabled={trackLoading || !offset} onclick={() => loadTracks(false, Math.max(0, offset - 50))}>
          Previous tracks
        </button><small>{offset + 1}–{Math.min(offset + 50, tracks.total)} of {tracks.total}</small><button
          disabled={trackLoading || offset + 50 >= tracks.total}
          onclick={() => loadTracks(false, offset + 50)}
        >
          Next tracks
        </button>
      </div>{/if}{#if tracks.truncated}<p>Catalog listing is limited to the first 200 tracks.</p>{/if}{/if}
  {#if playable}<button class="representative" disabled={previewBusy} onclick={() => onpreview(record)}>
      <Icon name={previewId === record.id ? 'pause' : 'play'} size={13} />{previewId === record.id
        ? 'Stop preview'
        : `${record.catalog.previewTitle ?? (record.catalog.preview ? 'Matched clip' : 'Find a clip')}`}{#if source}<small>
          · {source}
        </small>{/if}
    </button>{/if}
  <section class="send-panel" aria-label="Send release to program">
    {#if linkLoading}<p role="status">Matching provider link…</p>{:else if link}<button
        class="provider-link"
        onclick={() => openLink()}
      >
        Amazon Music · {link.exact ? 'Matched release' : 'Search only'} ↗
      </button>{#if !link.exact}<p>An exact release link is needed before sending.</p>{/if}{/if}
    {#if programs.length}<label>
        External program<select aria-label="Release external program" bind:value={program}>
          {#each programs as p}<option value={String(p.id)}>{p.label}</option>{/each}
        </select>
      </label>{/if}
    {#key targetsLoaded}<DestinationPicker {roots} bind:value={selected} suggested={targets} />{/key}
    {#if programs.length}<button
        class="primary send-program"
        disabled={sending || !link?.exact || !selected || !program}
        onclick={send}
      >
        {sending ? 'Queuing…' : 'Send to program'}
      </button>{:else}<button class="primary" onclick={onprograms}>Configure external programs</button>{/if}
    <button
      class="wishlist-inspector"
      disabled={record.state === 'owned'}
      aria-pressed={record.state === 'wish'}
      onclick={onsave}
    >
      {record.state === 'owned'
        ? 'In your library'
        : record.state === 'wish'
          ? '♥ Saved to Wishlist'
          : '♡ Save to Wishlist'}
    </button>
    <details>
      <summary>Release links and details</summary>
      <p>{record.catalog.detail}</p>
      {#if link}<p class="url">{link.url}</p>
        <p>{link.label}</p>{/if}
      <div class="link-actions">
        <button disabled={linkLoading || !link} onclick={copyLink}>Copy link</button><button
          disabled={!record.catalog.url}
          onclick={() => openLink('provider')}
        >
          Open matched provider
        </button><button onclick={() => openLink('youtube')}>YouTube search</button><button
          disabled={linkLoading}
          onclick={resolve}
        >
          Retry provider link
        </button>
      </div>
      <label>
        Confirm exact Amazon Music edition<input
          aria-label="Exact release URL"
          bind:value={mapping}
          placeholder="https://music.amazon…/albums/…"
        />
      </label><button disabled={!mapping} onclick={confirm}>Confirm this edition</button><button onclick={onprograms}>
        Program settings
      </button>
    </details>
    {#if notice}<p role="status">{notice}</p>{/if}{#if error}<p class="error" role="alert">{error}</p>{/if}
  </section>
</aside>

<style>
  .release-inspector {
    animation: reveal 0.16s ease-out;
    min-width: 0;
    border-left: 1px solid var(--line);
    padding: 4px 0 20px 22px;
    align-self: start;
    position: sticky;
    top: 0;
    max-height: max(160px, calc(var(--pane-h, 100vh) - 12px));
    overflow: auto;
    overscroll-behavior: contain;
  }
  header {
    display: flex;
    align-items: start;
    justify-content: space-between;
    gap: 12px;
  }
  h2 {
    font-size: 21px;
    font-weight: 500;
    margin: 0;
    overflow-wrap: anywhere;
  }
  h3 {
    font-size: 14px;
    margin: 0;
  }
  p {
    font-size: 12px;
    color: var(--muted);
    line-height: 1.65;
    margin: 8px 0 15px;
    overflow-wrap: anywhere;
  }
  small {
    font-size: 10px;
    color: var(--muted);
  }
  button {
    font-size: 11px;
    border: 1px solid var(--line);
    background: var(--field);
    padding: 8px 10px;
  }
  .close-inspector {
    font-size: 22px;
    border: 0;
    padding: 0 5px;
    background: transparent;
  }
  .reason {
    font-style: italic;
  }
  .track-heading {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin: 18px 0 10px;
  }
  .release-tracks {
    overflow: visible;
  }
  .release-tracks button {
    display: flex;
    align-items: center;
    gap: 9px;
    border: 0;
    border-bottom: 1px solid var(--line);
    width: 100%;
    text-align: left;
    background: transparent;
    padding: 10px 5px;
  }
  .release-tracks .playing {
    background: var(--panel);
    color: var(--accent);
  }
  .track-title {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .release-tracks small:last-child {
    white-space: nowrap;
  }
  .track-pages {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    margin: 10px 0;
  }
  .representative {
    width: 100%;
    margin-top: 10px;
    background: transparent;
    color: var(--ink);
    text-align: left;
    display: flex;
    align-items: center;
    gap: 8px;
    border-radius: 6px;
  }
  .send-panel {
    display: grid;
    gap: 12px;
    border-top: 1px solid var(--line);
    margin-top: 22px;
    padding-top: 18px;
  }
  .send-panel label {
    display: grid;
    gap: 6px;
    font-size: 11px;
    color: var(--muted);
  }
  select,
  input {
    font-size: 12px;
    width: 100%;
    min-width: 0;
  }
  .provider-link {
    text-align: left;
  }
  .send-program {
    font-size: 12px;
    font-weight: 600;
    padding: 12px;
  }
  .wishlist-inspector {
    background: transparent;
  }
  .send-panel p {
    margin: 0;
  }
  .send-panel details {
    font-size: 11px;
    color: var(--muted);
  }
  details > label,
  details > button,
  details > p {
    margin-top: 12px !important;
  }
  .url {
    overflow-wrap: anywhere;
  }
  .error,
  .track-error {
    color: var(--error);
  }
  @media (max-width: 1000px) {
    .release-inspector {
      padding-left: 16px;
    }
  }
  @media (max-width: 760px) {
    .release-inspector {
      position: static;
      max-height: none;
      border-left: 0;
      border-top: 1px solid var(--line);
      padding: 20px 0;
    }
    .release-tracks {
      max-height: 240px;
    }
  }
  @keyframes reveal {
    from {
      opacity: 0;
      transform: translateX(4px);
    }
    to {
      opacity: 1;
      transform: translateX(0);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .release-inspector {
      animation: none;
    }
  }
  .release-tracks button:disabled {
    opacity: 1;
    color: var(--muted);
  }
  .link-actions {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    margin-top: 12px;
  }
</style>
