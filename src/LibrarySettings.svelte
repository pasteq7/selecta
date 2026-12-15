<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import WriteTagsSwitch from './WriteTagsSwitch.svelte';
  import { clearLyricsCache, onlineLyrics as onlineSetting } from './lib/lyrics.svelte';
  import { popularTracks, setPopularityStyle, type PopularityStyle } from './lib/popularity.svelte';
  import { message, type Root } from './lib/types';
  import { lib } from './lib/library/store.svelte';
  type Info = {
    tracks: number;
    liked: number;
    strictGrouping: boolean;
    saveArtwork: boolean;
    replaceArtwork: boolean;
    onlineLyrics: boolean;
    popularTracks: boolean;
    mixedArtistAlbums: number;
  };
  type Analysis = {
    total: number;
    analyzed: number;
    failed: number;
    pending: number;
    paused: boolean;
    active: boolean;
    listening: boolean;
    loudness: {
      total: number;
      measured: number;
      tagged: number;
      failed: number;
      pending: number;
      paused: boolean;
      active: boolean;
    };
    popularity: {
      enabled: boolean;
      total: number;
      pending: number;
      missing: number;
      paused: boolean;
      active: boolean;
    };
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
  async function toggle(
    kind: string,
    field: 'saveArtwork' | 'replaceArtwork' | 'onlineLyrics' | 'popularTracks',
    enabled: boolean
  ): Promise<boolean> {
    if (info) info = { ...info, [field]: enabled };
    error = '';
    try {
      info = await action<Info>(kind, { enabled });
      return true;
    } catch (e) {
      error = message(e);
      await refresh();
      return false;
    }
  }
  const saveArt = (enabled: boolean) => toggle('saveArtwork', 'saveArtwork', enabled);
  const replaceArt = (enabled: boolean) => toggle('replaceArtwork', 'replaceArtwork', enabled);
  async function onlineLyrics(enabled: boolean) {
    if (!(await toggle('onlineLyrics', 'onlineLyrics', enabled)) || !info) return;
    onlineSetting.on = info.onlineLyrics;
    clearLyricsCache();
  }
  async function showPopular(enabled: boolean) {
    if (!(await toggle('popularTracks', 'popularTracks', enabled))) return;
    popularTracks.changes++;
    void refreshAnalysis();
  }
  async function refreshAnalysis() {
    try {
      analysis = await action<Analysis>('analysis');
    } catch {
      analysis = null;
    }
  }
  async function pauseAnalysis(kind: 'analysisPaused' | 'loudnessPaused' | 'popularityPaused', paused: boolean) {
    try {
      analysis = await action<Analysis>(kind, { paused });
    } catch (e) {
      error = message(e);
    }
  }
  type Stage = {
    label: string;
    about: string;
    note: string;
    done: number;
    total: number;
    /** What is counted, when it isn't tracks. */
    unit?: string;
    paused: boolean;
    toggle: (paused: boolean) => void;
    state: 'done' | 'working' | 'queued' | 'paused' | 'waiting';
  };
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
    const p = a.popularity;
    const list: Stage[] = [
      {
        label: 'Mood',
        about: 'For moods in smart playlists. Reads a short clip of each track.',
        note: a.failed ? `${n(a.failed)} can't be read` : '',
        done: a.analyzed + a.failed,
        total: a.total,
        paused: a.paused,
        toggle: (p) => pauseAnalysis('analysisPaused', p),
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
        toggle: (p) => pauseAnalysis('loudnessPaused', p),
        state: loud,
      },
    ];
    if (p.enabled)
      list.push({
        label: 'Popularity',
        about:
          'Scores every album now instead of when you open it. Sends the artist and title of each album in your library to Deezer, a few seconds apart.',
        note: p.missing ? `${n(p.missing)} without scores` : '',
        done: p.total - p.pending,
        total: p.total,
        unit: 'albums',
        paused: p.paused,
        toggle: (paused) => pauseAnalysis('popularityPaused', paused),
        state: p.paused ? 'paused' : !p.pending ? 'done' : p.active ? 'working' : 'waiting',
      });
    return list;
  });
  const stateText: Record<Stage['state'], string> = {
    done: 'Done',
    working: 'Working',
    queued: 'Next',
    paused: 'Paused',
    waiting: 'Waiting',
  };
  const pct = (s: Stage) => (s.total ? Math.min(100, (s.done / s.total) * 100) : 0);
  const n = (v: number) => v.toLocaleString();
  let wasScanning = false;
  $effect(() => {
    if (wasScanning && !scanning) void refresh();
    wasScanning = scanning;
  });
  onMount(() => {
    void refresh();
    void refreshAnalysis();
    const timer = setInterval(() => !document.hidden && void refreshAnalysis(), 4000);
    return () => clearInterval(timer);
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
    <p>
      Rescan picks up new, changed and removed files and looks for album covers again. Music files change only when you
      save a tag edit (see Tag edits below) or run an import.
    </p>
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
    <label class="row check">
      <div>
        <strong>Show popular tracks</strong>
        <p>
          Shows which tracks of an open album are popular, from Deezer's scores. Opening an album sends its artist and
          title to Deezer (deezer.com); the scores are kept in Selecta for a month. To score the whole library at once,
          turn on Popularity under Background analysis below.
        </p>
      </div>
      <input
        aria-label="Show popular tracks"
        type="checkbox"
        role="switch"
        disabled={!info}
        checked={info?.popularTracks ?? false}
        onchange={(e) => showPopular(e.currentTarget.checked)}
      />
    </label>
    {#if info?.popularTracks}<div class="row">
        <div>
          <strong>Popularity display</strong>
          <p>A flame on up to three standout tracks, or a bar on every track.</p>
        </div>
        <select
          aria-label="Popularity display"
          value={popularTracks.style}
          onchange={(e) => setPopularityStyle(e.currentTarget.value as PopularityStyle)}
        >
          <option value="top">Flame on top tracks</option><option value="bars">Bar on every track</option>
        </select>
      </div>{/if}
    <label class="row check">
      <div>
        <strong>Save downloaded artwork to album folders</strong>
        <p>
          Off: chosen artwork stays in the app cache. On: it is also written as cover.jpg when the folder is writable
          and has no cover file.
        </p>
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
        <p>
          When saving to album folders, also replace a cover.jpg or cover.png already there. The old file is kept as a
          .bak copy.
        </p>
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
    <h3>Tag edits</h3>
    <p>
      On: saving a track or album edit also writes the title, artist, album, album artist, genre, year, track and disc
      into the audio file, after backing it up and checking the result. Off: edits stay in Selecta and files are never
      changed. Likes, ratings, tags and notes always stay in Selecta.
    </p>
    <WriteTagsSwitch />
  </div>
  <div class="group">
    <h3>Lyrics</h3>
    <label class="row check">
      <div>
        <strong>Find lyrics online</strong>
        <p>
          When a track has no .lrc file beside it and no lyrics in its tags, ask LRCLIB (lrclib.net) for them. Only the
          artist, title, album and length are sent. Answers are kept in Selecta and never written into your files.
        </p>
      </div>
      <input
        aria-label="Find lyrics online"
        type="checkbox"
        role="switch"
        disabled={!info}
        checked={info?.onlineLyrics ?? false}
        onchange={(e) => onlineLyrics(e.currentTarget.checked)}
      />
    </label>
  </div>
  <div class="group">
    <h3>Background analysis</h3>
    <p>Runs at low priority and never changes your files.</p>
    {#if analysis && stages.length}<ul class="stages">
        {#each stages as s}<li data-state={s.state}>
            <label class="stage-head check">
              <strong>{s.label}</strong>
              <span class="pill">{stateText[s.state]}</span>
              <input
                aria-label={s.label}
                type="checkbox"
                role="switch"
                checked={!s.paused}
                onchange={(e) => s.toggle(!e.currentTarget.checked)}
              />
            </label>
            <p>{s.about}</p>
            <div
              class="bar"
              role="progressbar"
              aria-label="{s.label} progress"
              aria-valuemin="0"
              aria-valuemax={s.total}
              aria-valuenow={s.done}
            >
              <span style:width="{pct(s)}%"></span>
            </div>
            <small>
              {n(s.done)} / {n(s.total)}{s.unit ? ` ${s.unit}` : ''}{#if s.note}
                · {s.note}{/if}
            </small>
          </li>{/each}
      </ul>{/if}
  </div>
  <div class="group">
    <h3>Ratings</h3>
    <label class="row check">
      <div>
        <strong>Star ratings</strong>
        <p>
          Rate tracks from one to five stars: from the stars on a track row, Rate in its right-click menu, or the 1–5
          keys (0 clears) for the selected or playing track. Off: only Track Details and smart playlists show ratings.
        </p>
      </div>
      <input
        aria-label="Star ratings"
        type="checkbox"
        role="switch"
        checked={lib.starRatings}
        onchange={(e) => {
          lib.starRatings = e.currentTarget.checked;
          localStorage.setItem('selecta.starRatings', String(lib.starRatings));
        }}
      />
    </label>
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
    list-style: none;
    margin: 12px 0 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  .stages li {
    padding: 12px 14px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--panel);
  }
  .stages li p {
    max-width: 480px;
    margin: 2px 0 10px;
  }
  .stages li small {
    margin-top: 6px;
    font-variant-numeric: tabular-nums;
  }
  .stage-head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .stage-head input {
    margin-left: auto;
    flex: none;
  }
  .pill {
    font-size: 11px;
    padding: 1px 8px;
    border-radius: 999px;
    color: var(--muted);
    background: var(--field);
  }
  [data-state='working'] .pill {
    color: var(--accent, var(--ink));
  }
  [data-state='working'] .pill::before {
    content: '';
    display: inline-block;
    width: 6px;
    height: 6px;
    margin-right: 6px;
    border-radius: 50%;
    background: currentColor;
    vertical-align: 1px;
    animation: pulse 1.6s ease-in-out infinite;
  }
  .bar {
    height: 4px;
    border-radius: 2px;
    background: var(--line);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent, var(--ink));
    transition: width 0.4s ease;
  }
  [data-state='paused'] .bar span,
  [data-state='queued'] .bar span,
  [data-state='waiting'] .bar span {
    opacity: 0.45;
  }
  @keyframes pulse {
    50% {
      opacity: 0.3;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    [data-state='working'] .pill::before {
      animation: none;
    }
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
