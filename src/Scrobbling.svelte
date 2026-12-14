<script lang="ts">
  import Busy from './Busy.svelte';
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { message } from './lib/types';
  let { blocked = false }: { blocked?: boolean } = $props();
  type Status = { enabled: boolean; user: string | null; queued: number; error: string; lastSubmitted: number | null };
  let status = $state<Status | null>(null);
  let token = $state('');
  let busy = $state(false);
  let error = $state('');

  async function act(action: Record<string, unknown>) {
    busy = true;
    error = '';
    try {
      status = await invoke<Status>('collection_action', { action });
    } catch (e) {
      error = message(e);
    } finally {
      busy = false;
    }
  }
  async function save() {
    const value = token;
    await act({ kind: 'scrobbleToken', token: value });
    if (!error) token = '';
  }
  onMount(() => {
    void act({ kind: 'scrobbleStatus' });
    const poll = setInterval(() => {
      if (!busy) void act({ kind: 'scrobbleStatus' });
    }, 10000);
    return () => clearInterval(poll);
  });
</script>

<section class="card" aria-labelledby="scrobble-title">
  <h3 id="scrobble-title">Scrobbling (ListenBrainz)</h3>
  <p>
    Off by default. When on, each play that counts (half the track, or 4 minutes) is sent to ListenBrainz with its
    artist, title, album, start time and length. File paths and names are never sent. Plays are queued here and retried
    if you're offline. Pausing history also pauses scrobbling.
  </p>
  {#if status}
    {#if status.user}
      <label class="enable">
        <input
          type="checkbox"
          role="switch"
          disabled={blocked || busy}
          checked={status.enabled}
          onchange={(e) => void act({ kind: 'scrobbleEnabled', enabled: e.currentTarget.checked })}
        />
        Send plays to ListenBrainz as <strong>{status.user}</strong>
      </label>
      <p class="state" role="status">
        {status.queued} waiting to send{status.lastSubmitted
          ? ` · last sent ${new Date(status.lastSubmitted * 1000).toLocaleString()}`
          : ''}
      </p>
      <div class="actions">
        <button disabled={blocked || busy} onclick={() => void act({ kind: 'scrobbleForget' })}>
          Forget token and clear queue
        </button>
      </div>
    {:else}
      <label class="token">
        User token (from listenbrainz.org/settings)
        <input
          type="password"
          autocomplete="off"
          spellcheck="false"
          bind:value={token}
          disabled={blocked || busy}
          onkeydown={(e) => {
            if (e.key === 'Enter' && token.trim()) void save();
          }}
        />
      </label>
      <div class="actions">
        <button disabled={blocked || busy || !token.trim()} onclick={() => void save()}>Check and save token</button>
      </div>
    {/if}
    {#if status.error}<p class="error" role="alert">{status.error}</p>{/if}
  {:else if !error}<Busy label="Loading scrobbling" />{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</section>

<style>
  .card {
    padding-top: 20px;
    margin-top: 16px;
    border-top: 1px solid var(--line);
  }
  h3 {
    font-size: 16px;
    font-weight: 500;
    margin: 0 0 10px;
  }
  p {
    color: var(--muted);
    font-size: 12px;
    line-height: 1.7;
    max-width: 720px;
  }
  .enable,
  .token {
    display: flex;
    gap: 8px;
    font-size: 12px;
  }
  .enable {
    align-items: center;
  }
  .token {
    flex-direction: column;
    color: var(--muted);
    max-width: 420px;
  }
  .state {
    margin: 8px 0 0;
  }
  .actions {
    display: flex;
    gap: 10px;
    margin-top: 14px;
  }
  .actions button {
    background: var(--field);
    border: 1px solid var(--line);
    font-size: 12px;
  }
  .error {
    color: var(--ink);
    border-left: 3px solid var(--accent);
    padding-left: 12px;
    overflow-wrap: anywhere;
  }
</style>
