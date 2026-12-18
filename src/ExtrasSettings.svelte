<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import AnalysisStage from './AnalysisStage.svelte';
  import Scrobbling from './Scrobbling.svelte';
  import YtDlpSettings from './YtDlpSettings.svelte';
  import { pauseAnalysis, readAnalysis, watchAnalysis, type Analysis, type Stage } from './lib/analysis';
  import { lib } from './lib/library/store.svelte';
  import { setOnlineLyrics } from './lib/lyrics.svelte';
  import { popularTracks, setPopularityStyle, type PopularityStyle } from './lib/popularity.svelte';
  import { message } from './lib/types';
  // Settings > Extras: the optional features, all off until someone wants them. Library keeps what looks after the files.
  type Info = { onlineLyrics: boolean; popularTracks: boolean };
  let info = $state<Info | null>(null),
    analysis = $state<Analysis | null>(null),
    error = $state('');
  const action = <T,>(kind: string, data: Record<string, unknown> = {}) =>
    invoke<T>('collection_action', { action: { kind, ...data } });

  async function refresh() {
    try {
      info = await action<Info>('settings');
    } catch (e) {
      error = message(e);
    }
  }
  async function refreshAnalysis() {
    try {
      analysis = await readAnalysis();
    } catch {
      analysis = null;
    }
  }
  // Switches show their new state at once and go back to the saved one if saving fails.
  async function toggle(field: keyof Info, enabled: boolean, save: () => Promise<unknown>) {
    if (info) info = { ...info, [field]: enabled };
    error = '';
    try {
      await save();
    } catch (e) {
      await refresh();
      error = message(e);
    }
  }
  const findLyrics = (enabled: boolean) => toggle('onlineLyrics', enabled, () => setOnlineLyrics(enabled));
  const showPopular = (enabled: boolean) =>
    toggle('popularTracks', enabled, async () => {
      await action('popularTracks', { enabled });
      popularTracks.changes++;
      await refreshAnalysis();
    });
  function showStars(enabled: boolean) {
    lib.starRatings = enabled;
    localStorage.setItem('selecta.starRatings', String(enabled));
  }

  const scoring = $derived.by((): Stage | null => {
    const p = analysis?.popularity;
    if (!p?.enabled || !p.total) return null;
    return {
      label: 'Score the whole library',
      about:
        "Scores every album now instead of when you open it. Sends each album's artist and title to Deezer, a few seconds apart.",
      note: p.missing ? `${p.missing.toLocaleString()} without scores` : '',
      done: p.total - p.pending,
      total: p.total,
      unit: 'albums',
      paused: p.paused,
      toggle: async (paused) => {
        try {
          analysis = await pauseAnalysis('popularityPaused', paused);
        } catch (e) {
          error = message(e);
        }
      },
      state: p.paused ? 'paused' : !p.pending ? 'done' : p.active ? 'working' : 'waiting',
    };
  });

  onMount(() => {
    void refresh();
    return watchAnalysis(refreshAnalysis);
  });
</script>

<section class="card" aria-label="Extras settings">
  <h2>Extras</h2>
  <p class="intro">Optional features, off until you turn them on.</p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <div class="group">
    <label class="row">
      <div>
        <strong>Find lyrics online</strong>
        <p>
          Asks LRCLIB (lrclib.net) when your files have no lyrics, or none that follow the music. Sends the song's
          artist, title, album and length.
        </p>
      </div>
      <input
        aria-label="Find lyrics online"
        type="checkbox"
        role="switch"
        disabled={!info}
        checked={info?.onlineLyrics ?? false}
        onchange={(e) => findLyrics(e.currentTarget.checked)}
      />
    </label>
  </div>
  <div class="group">
    <label class="row">
      <div>
        <strong>Show popular tracks</strong>
        <p>
          Marks the tracks of an open album, and of a release in Discover, that are popular on Deezer (deezer.com).
          Opening an album sends its artist and title.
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
    {#if info?.popularTracks}<div class="sub">
        <label class="row">
          <div>
            <strong>Display</strong>
            <p>A flame on up to three standout tracks, or a bar on every track.</p>
          </div>
          <select
            aria-label="Popularity display"
            value={popularTracks.style}
            onchange={(e) => setPopularityStyle(e.currentTarget.value as PopularityStyle)}
          >
            <option value="top">Flame on top tracks</option><option value="bars">Bar on every track</option>
          </select>
        </label>
        {#if scoring}<AnalysisStage stage={scoring} />{/if}
      </div>{/if}
  </div>
  <div class="group">
    <label class="row">
      <div>
        <strong>Star ratings</strong>
        <p>Rate tracks in track lists, from their right-click menu, or with the 1–5 keys (0 clears).</p>
      </div>
      <input
        aria-label="Star ratings"
        type="checkbox"
        role="switch"
        checked={lib.starRatings}
        onchange={(e) => showStars(e.currentTarget.checked)}
      />
    </label>
  </div>
  <div class="group">
    <Scrobbling service="listenbrainz" />
  </div>
  <div class="group">
    <Scrobbling service="lastfm" />
  </div>
  <div class="group">
    <YtDlpSettings />
  </div>
</section>

<style>
  .card {
    min-width: 0;
    max-width: 1000px;
  }
  h2 {
    font-size: 22px;
    font-weight: 500;
    margin: 0 0 4px;
  }
  strong {
    font-weight: 500;
    font-size: 13px;
  }
  p {
    font-size: 12px;
    line-height: 1.6;
    color: var(--muted);
    margin: 3px 0 0;
  }
  .intro {
    margin: 0 0 16px;
  }
  .error {
    color: var(--error);
    margin: 0 0 14px;
  }
  .group {
    padding: 8px 0;
    border-top: 1px solid var(--line);
  }
  .row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    padding: 12px 0;
    cursor: pointer;
  }
  .row > div {
    min-width: 0;
    max-width: 480px;
  }
  .row > :is(select, input) {
    flex: none;
  }
  /* Options that only exist while the switch above is on sit indented under it. */
  .sub {
    margin: 2px 0 6px 2px;
    padding-left: 14px;
    border-left: 2px solid var(--line);
  }
  select {
    padding: 8px 12px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--field);
    font-size: 12px;
  }
  @media (max-width: 650px) {
    .row {
      flex-wrap: wrap;
    }
  }
</style>
