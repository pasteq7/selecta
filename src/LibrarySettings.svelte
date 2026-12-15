<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import AnalysisStage from './AnalysisStage.svelte';
  import WriteTagsSwitch from './WriteTagsSwitch.svelte';
  import { pauseAnalysis, readAnalysis, watchAnalysis, type Analysis, type Stage } from './lib/analysis';
  import { message, type Root } from './lib/types';
  type Info = {
    tracks: number;
    liked: number;
    strictGrouping: boolean;
    saveArtwork: boolean;
    replaceArtwork: boolean;
    mixedArtistAlbums: number;
  };
  type Plan = {
    id: number;
    name: string;
    entries: number;
    matched: number;
    unmatched: number;
    ambiguous: number;
    duplicates: number;
    remote: number;
    examples: { file: string; status: string }[];
  };
  let {
    roots,
    scanning = false,
    busy = false,
    onadd,
    onscan,
    onchanged,
    onduplicates,
    onsplit,
  }: {
    roots: Root[];
    scanning?: boolean;
    busy?: boolean;
    onadd: () => void;
    onscan: (id: number | null) => void;
    onchanged: () => void;
    onduplicates: () => void;
    onsplit: () => void;
  } = $props();
  let info = $state<Info | null>(null),
    plan = $state<Plan | null>(null),
    pending = $state(false),
    error = $state(''),
    notice = $state(''),
    replace = $state(false),
    analysis = $state<Analysis | null>(null);
  const action = <T,>(kind: string, data: Record<string, unknown> = {}) =>
    invoke<T>('collection_action', { action: { kind, ...data } });
  async function refresh() {
    try {
      info = await action<Info>('settings');
    } catch (e) {
      error = message(e);
    }
  }
  async function choose() {
    pending = true;
    error = '';
    try {
      const next = await action<Plan | null>('chooseLikes');
      if (next) {
        plan = next;
        replace = false;
      }
    } catch (e) {
      error = message(e);
    } finally {
      pending = false;
    }
  }
  async function apply() {
    if (!plan) return;
    pending = true;
    error = '';
    try {
      await action('applyLikes', { id: plan.id, replace });
      notice = `${plan.matched.toLocaleString()} tracks liked.`;
      plan = null;
      onchanged();
      await refresh();
    } catch (e) {
      error = message(e);
    } finally {
      pending = false;
    }
  }
  async function exportLikes() {
    pending = true;
    error = '';
    notice = '';
    try {
      const r = await action<{ count: number; name: string } | null>('exportLikes');
      if (r) notice = `${r.count.toLocaleString()} liked tracks exported to ${r.name}.`;
    } catch (e) {
      error = message(e);
    } finally {
      pending = false;
    }
  }
  async function grouping(strict: boolean) {
    pending = true;
    error = '';
    try {
      info = await action<Info>('grouping', { strict });
      notice = 'Album grouping updated.';
      onchanged();
    } catch (e) {
      error = message(e);
    } finally {
      pending = false;
    }
  }
  // Quick switches show their new state at once and do not set `pending`: dimming every
  // control in the panel for the few milliseconds a save takes made the whole panel flicker.
  async function toggle(kind: string, field: 'saveArtwork' | 'replaceArtwork', enabled: boolean) {
    if (info) info = { ...info, [field]: enabled };
    error = '';
    try {
      info = await action<Info>(kind, { enabled });
    } catch (e) {
      error = message(e);
      await refresh();
    }
  }
  const saveArt = (enabled: boolean) => toggle('saveArtwork', 'saveArtwork', enabled);
  const replaceArt = (enabled: boolean) => toggle('replaceArtwork', 'replaceArtwork', enabled);
  async function refreshAnalysis() {
    try {
      analysis = await readAnalysis();
    } catch {
      analysis = null;
    }
  }
  async function pause(kind: 'analysisPaused' | 'loudnessPaused', paused: boolean) {
    try {
      analysis = await pauseAnalysis(kind, paused);
    } catch (e) {
      error = message(e);
    }
  }
  // Observed loudness throughput (tracks finished per second), for a rough time-left estimate.
  let rateMark: { at: number; left: number } | null = null,
    perSecond = $state(0);
  $effect(() => {
    const a = analysis;
    if (!a || a.loudness.paused || !a.loudness.active) {
      rateMark = null;
      return;
    }
    const now = Date.now(),
      left = a.loudness.pending;
    if (!rateMark || left > rateMark.left) rateMark = { at: now, left };
    else if (rateMark.left - left >= 3) perSecond = (rateMark.left - left) / ((now - rateMark.at) / 1000);
  });
  const remaining = (n: number) => {
    if (!perSecond) return '';
    const hours = n / perSecond / 3600;
    if (hours < 1) return `about ${Math.max(1, Math.round(hours * 60))} min left`;
    if (hours < 48) return `about ${Math.round(hours)} h left`;
    return `about ${Math.round(hours / 24)} days left`;
  };
  const stages = $derived.by((): Stage[] => {
    const a = analysis;
    if (!a || !a.total) return [];
    const l = a.loudness;
    const mood: Stage['state'] = !a.pending ? 'done' : a.paused ? 'paused' : a.active ? 'working' : 'waiting';
    const loud: Stage['state'] = !l.pending
      ? 'done'
      : l.paused
        ? 'paused'
        : l.active
          ? 'working'
          : a.pending && !a.paused
            ? 'queued'
            : 'waiting';
    return [
      {
        label: 'Mood',
        about: 'For moods in smart playlists. Reads a short clip of each track.',
        note: a.failed ? `${n(a.failed)} can't be read` : '',
        done: a.analyzed + a.failed,
        total: a.total,
        paused: a.paused,
        toggle: (p) => pause('analysisPaused', p),
        state: mood,
      },
      {
        label: 'Quality and loudness',
        about:
          'Flags fake lossless files and evens out volume when ReplayGain is on. Reads each whole track, so it is slow.',
        note:
          loud === 'queued'
            ? 'starts after Mood'
            : loud === 'working'
              ? remaining(l.pending)
              : l.failed
                ? `${n(l.failed)} can't be read`
                : '',
        done: l.total - l.pending,
        total: l.total,
        paused: l.paused,
        toggle: (p) => pause('loudnessPaused', p),
        state: loud,
      },
    ];
  });
  const n = (v: number) => v.toLocaleString();
  let wasScanning = false;
  $effect(() => {
    if (wasScanning && !scanning) void refresh();
    wasScanning = scanning;
  });
  onMount(() => {
    void refresh();
    return watchAnalysis(refreshAnalysis);
  });
</script>

<section class="library-settings" aria-label="Library settings">
  <h2>Library</h2>
  {#if error}<p role="alert">{error}</p>{/if}{#if notice}<p role="status">{notice}</p>{/if}
  <div class="group">
    <div class="head">
      <h3>Music folders</h3>
      <div class="buttons">
        <button disabled={busy || scanning} onclick={onadd}>Add folder</button><button
          disabled={scanning || !roots.length}
          onclick={() => onscan(null)}
        >
          {scanning ? 'Scanning…' : 'Rescan all'}
        </button>
      </div>
    </div>
    <p>Rescan picks up new, changed and removed files and looks for album covers again.</p>
    {#each roots as root}<div class="root">
        <div>
          <strong>{root.label}</strong><small title={root.path}>{root.path}</small>{#if root.error}<small class="bad">
              {root.error}
            </small>{/if}
        </div>
        <span>{root.tracks.toLocaleString()} tracks</span><button disabled={scanning} onclick={() => onscan(root.id)}>
          Rescan
        </button>
      </div>{:else}<p>No music folders yet.</p>{/each}
    {#if info}<small>{info.tracks.toLocaleString()} tracks · {info.liked.toLocaleString()} liked</small>{/if}
  </div>
  <div class="group">
    <h3>Albums</h3>
    <div class="row">
      <div>
        <strong>Grouping</strong>
        <p>Folder-based keeps a release together when artist or year tags vary.</p>
      </div>
      <select
        aria-label="Album grouping"
        disabled={pending || !info}
        value={info?.strictGrouping ? 'strict' : 'folder'}
        onchange={(e) => grouping(e.currentTarget.value === 'strict')}
      >
        <option value="folder">By folder and title</option><option value="strict">Strict tags</option>
      </select>
    </div>
    <div class="row">
      <div>
        <strong>Duplicates</strong>
        <p>Lists copies of the same file and other versions of the same recording. Review only; nothing is deleted.</p>
      </div>
      <button onclick={onduplicates}>Find duplicates…</button>
    </div>
    <div class="row">
      <div>
        <strong>Split albums</strong>
        <p>Finds one album shown as several, explains why, and merges it with one click.</p>
      </div>
      <button onclick={onsplit}>Find split albums…</button>
    </div>
  </div>
  <div class="group">
    <h3>Files</h3>
    <p>Music files change only when you save a tag edit or run an import.</p>
    <WriteTagsSwitch />
    <label class="row check">
      <div>
        <strong>Save downloaded artwork to album folders</strong>
        <p>Writes the artwork you choose as cover.jpg when the folder has no cover file. Off: it stays in Selecta.</p>
      </div>
      <input
        aria-label="Save downloaded artwork to album folders"
        type="checkbox"
        role="switch"
        disabled={!info}
        checked={info?.saveArtwork ?? false}
        onchange={(e) => saveArt(e.currentTarget.checked)}
      />
    </label>
    <label class="row check">
      <div>
        <strong>Replace existing folder cover</strong>
        <p>Also replaces a cover.jpg or cover.png already there. The old file is kept as a .bak copy.</p>
      </div>
      <input
        aria-label="Replace existing folder cover"
        type="checkbox"
        role="switch"
        disabled={!info || !info.saveArtwork}
        checked={info?.replaceArtwork ?? false}
        onchange={(e) => replaceArt(e.currentTarget.checked)}
      />
    </label>
  </div>
  <div class="group">
    <h3>Background analysis</h3>
    <p>Runs at low priority and never changes your files.</p>
    {#if stages.length}<div class="stages">
        {#each stages as stage}<AnalysisStage {stage} />{/each}
      </div>{/if}
  </div>
  <div class="group">
    <h3>Liked tracks</h3>
    <div class="row">
      <div>
        <strong>Export all liked tracks</strong>
        <p>Save every liked track as an M3U8 playlist you can import again here or open in another player.</p>
      </div>
      <button disabled={pending || !info?.liked} onclick={exportLikes}>Export playlist</button>
    </div>
    <div class="row">
      <div>
        <strong>Import from playlist</strong>
        <p>Choose an M3U or M3U8 file. Only unambiguous matches in your library are liked.</p>
      </div>
      <button disabled={pending} onclick={choose}>Choose playlist</button>
    </div>
    {#if plan}<section class="playlist-review" aria-label="Review liked playlist">
        <h3>{plan.name}</h3>
        <div class="match-summary">
          <strong>{plan.matched.toLocaleString()} matched</strong><span>{plan.unmatched} missing</span><span>
            {plan.ambiguous} ambiguous
          </span><span>{plan.duplicates} duplicates</span>{#if plan.remote}<span>
              {plan.remote} stream URLs skipped
            </span>{/if}
        </div>
        {#if plan.examples.length}<details>
            <summary>Review unmatched entries</summary>{#each plan.examples as example}<p>
                {example.file} · {example.status}
              </p>{/each}
          </details>{/if}
        <label class="replace">
          <input aria-label="Replace current likes" type="checkbox" bind:checked={replace} /> Replace current likes with this
          playlist
        </label>{#if replace}<p>Existing likes outside the matched playlist will be removed.</p>{/if}
        <div class="actions">
          <button class="primary" disabled={pending || !plan.matched} onclick={apply}>
            {replace ? 'Replace likes' : 'Add matched likes'}
          </button><button disabled={pending} onclick={() => (plan = null)}>Cancel</button>
        </div>
      </section>{/if}
  </div>
</section>

<style>
  h2 {
    font-size: 22px;
    font-weight: 500;
    margin: 0 0 20px;
  }
  h3 {
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--muted);
    margin: 0;
  }
  strong {
    font-weight: 500;
    font-size: 13px;
  }
  p,
  small {
    font-size: 12px;
    line-height: 1.6;
    color: var(--muted);
    margin: 3px 0 0;
  }
  small {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .bad {
    color: var(--error);
  }
  .group {
    padding: 20px 0;
    border-top: 1px solid var(--line);
  }
  .head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }
  .buttons {
    display: flex;
    gap: 8px;
  }
  .group > h3 {
    margin-bottom: 6px;
  }
  .root,
  .row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    padding: 12px 0;
  }
  .root > div,
  .row > div {
    min-width: 0;
    max-width: 480px;
  }
  .root > span {
    margin-left: auto;
    font-size: 12px;
    color: var(--muted);
    white-space: nowrap;
  }
  .row > select,
  .row > button,
  .row > input {
    flex: none;
  }
  .check {
    cursor: pointer;
  }
  button,
  select {
    padding: 8px 12px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--field);
    font-size: 12px;
  }
  .stages {
    margin-top: 12px;
    display: grid;
    gap: 8px;
  }
  .playlist-review {
    padding: 18px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--panel);
    margin-top: 8px;
  }
  .match-summary {
    display: flex;
    flex-wrap: wrap;
    gap: 14px;
    font-size: 12px;
    margin: 14px 0;
    color: var(--muted);
  }
  .match-summary strong {
    color: var(--ink);
  }
  .replace {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    margin: 18px 0;
  }
  .actions {
    display: flex;
    gap: 8px;
  }
  details {
    font-size: 12px;
    color: var(--muted);
  }
  [role='alert'] {
    color: var(--error);
  }
  button:disabled {
    opacity: 0.45;
  }
  @media (max-width: 650px) {
    .row,
    .root {
      flex-wrap: wrap;
    }
  }
</style>
