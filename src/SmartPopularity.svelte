<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { message } from './lib/types';
  import { popularTracks } from './lib/popularity.svelte';
  // In the playlist maker's Popularity choices, and under Order while it needs Deezer's scores: says which albums have
  // them, and can start scoring the rest. `onscored` runs when more albums got theirs.
  let { onscored }: { onscored: () => void } = $props();

  type Progress = { enabled: boolean; total: number; pending: number; missing: number; paused: boolean };
  let progress = $state<Progress | null>(null);
  let starting = $state(false);
  let error = $state('');

  const n = (v: number) => v.toLocaleString();
  const running = $derived(!!progress && progress.enabled && !progress.paused);
  const text = $derived.by(() => {
    if (!progress) return '';
    const { total, pending, missing } = progress;
    const some = `${n(total - pending)} of ${n(total)} albums`;
    if (pending && running) return `Scoring your library: ${some} so far. The playlist fills up as it goes.`;
    if (pending) return `Only scored albums can be ranked: ${some} so far.`;
    return missing ? `No scores on Deezer for ${n(missing)} of ${n(total)} albums.` : '';
  });

  function take(next: Progress) {
    const more = !!progress && (next.pending !== progress.pending || next.missing !== progress.missing);
    progress = next;
    if (more) onscored();
  }
  const read = async () =>
    take((await invoke<{ popularity: Progress }>('collection_action', { action: { kind: 'analysis' } })).popularity);

  async function scoreAll() {
    starting = true;
    error = '';
    try {
      if (!progress?.enabled) {
        await invoke('collection_action', { action: { kind: 'popularTracks', enabled: true } });
        popularTracks.changes++;
      }
      await invoke('collection_action', { action: { kind: 'popularityPaused', paused: false } });
      await read();
    } catch (e) {
      error = message(e);
    } finally {
      starting = false;
    }
  }

  onMount(() => {
    read().catch(() => {});
    const timer = setInterval(() => {
      if (running && progress?.pending) read().catch(() => {});
    }, 4000);
    return () => clearInterval(timer);
  });
</script>

{#if text}<div class="note">
    <p>{text}</p>
    {#if progress?.pending && !running}<p>
        Scoring the rest sends the artist and title of each album in your library to Deezer, about one every 3 seconds.{progress.enabled
          ? ''
          : ' It also turns on Show popular tracks in Settings > Library.'}
      </p>
      <button type="button" disabled={starting} onclick={() => void scoreAll()}>Score my library</button>{/if}
    {#if error}<p role="alert">{error}</p>{/if}
  </div>{/if}

<style>
  .note {
    display: grid;
    gap: 6px;
    justify-items: start;
    margin-top: 4px;
    font-size: 12px;
    color: var(--muted);
  }
  p {
    margin: 0;
    font-variant-numeric: tabular-nums;
  }
  button {
    margin-top: 2px;
    padding: 6px 12px;
    font-size: 12px;
    color: var(--ink);
    background: var(--panel);
    border-radius: 999px;
  }
</style>
