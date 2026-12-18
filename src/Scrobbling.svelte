<script lang="ts">
  import Busy from './Busy.svelte';
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { message } from './lib/types';
  // One scrobbling service in Settings > Extras. ListenBrainz takes a pasted token; Last.fm signs in
  // through the browser. Either way, a switch once connected.
  type Service = 'listenbrainz' | 'lastfm';
  type Status = {
    enabled: boolean;
    user: string | null;
    queued: number;
    error: string;
    lastSubmitted: number | null;
    available: boolean;
    pending: boolean;
  };
  let { service }: { service: Service } = $props();
  const name = $derived(service === 'lastfm' ? 'Last.fm' : 'ListenBrainz');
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
  const refresh = () => act({ kind: 'scrobbleStatus', service });
  async function save() {
    const value = token;
    await act({ kind: 'scrobbleToken', token: value });
    if (!error) token = '';
  }
  // While a Last.fm sign-in waits in the browser, ask every few seconds whether it was allowed.
  async function finish() {
    await act({ kind: 'lastfmFinish' });
    if (error) {
      const failed = error;
      await refresh();
      error = failed;
    }
  }
  onMount(() => {
    void refresh();
    const poll = setInterval(() => {
      if (!busy && !status?.pending) void refresh();
    }, 10000);
    const signIn = setInterval(() => {
      if (!busy && status?.pending) void finish();
    }, 3000);
    return () => {
      clearInterval(poll);
      clearInterval(signIn);
    };
  });
</script>

<div class="scrobbling">
  <label class="row">
    <div>
      <strong>Scrobble to {name}</strong>
      <p>
        Sends the artist, title, album, start time and length of each play that counts (half the track, or 4 minutes),
        never file names. Plays made offline are sent later{service === 'lastfm'
          ? ', up to 14 days later; Last.fm takes nothing older'
          : ''}. Pausing history pauses this too.
      </p>
    </div>
    {#if status?.user}<input
        aria-label="Scrobble to {name}"
        type="checkbox"
        role="switch"
        disabled={busy}
        checked={status.enabled}
        onchange={(e) => void act({ kind: 'scrobbleEnabled', service, enabled: e.currentTarget.checked })}
      />{/if}
  </label>
  {#if status}
    {#if status.user}
      <p class="state" role="status">
        Connected as {status.user} · {status.queued} waiting to send{status.lastSubmitted
          ? ` · last sent ${new Date(status.lastSubmitted * 1000).toLocaleString()}`
          : ''}
      </p>
      <div class="actions">
        <button disabled={busy} onclick={() => void act({ kind: 'scrobbleForget', service })}>
          {service === 'lastfm' ? 'Disconnect and clear queue' : 'Forget token and clear queue'}
        </button>
      </div>
    {:else if service === 'lastfm'}
      {#if !status.available}
        <p class="state">This build of Selecta has no Last.fm API key.</p>
      {:else if status.pending}
        <p class="state" role="status">
          Allow Selecta on the Last.fm page that opened in your browser. This page updates by itself.
        </p>
        <div class="actions">
          <button disabled={busy} onclick={() => void act({ kind: 'lastfmConnect' })}>Open Last.fm again</button>
          <button disabled={busy} onclick={() => void act({ kind: 'lastfmCancel' })}>Cancel</button>
        </div>
      {:else}
        <div class="actions">
          <button disabled={busy} onclick={() => void act({ kind: 'lastfmConnect' })}>Connect to Last.fm</button>
        </div>
      {/if}
    {:else}
      <label class="token">
        User token (from listenbrainz.org/settings)
        <input
          type="password"
          autocomplete="off"
          spellcheck="false"
          bind:value={token}
          disabled={busy}
          onkeydown={(e) => {
            if (e.key === 'Enter' && token.trim()) void save();
          }}
        />
      </label>
      <div class="actions">
        <button disabled={busy || !token.trim()} onclick={() => void save()}>Check and save token</button>
      </div>
    {/if}
    {#if status.error}<p class="error" role="alert">{status.error}</p>{/if}
  {:else if !error}<Busy label="Loading {name} scrobbling" />{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</div>

<style>
  .row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    padding: 12px 0;
  }
  .row:has(input) {
    cursor: pointer;
  }
  .row > div {
    min-width: 0;
    max-width: 480px;
  }
  .row > input {
    flex: none;
  }
  strong {
    font-weight: 500;
    font-size: 13px;
  }
  p {
    color: var(--muted);
    font-size: 12px;
    line-height: 1.6;
    margin: 3px 0 0;
  }
  .token {
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 12px;
    color: var(--muted);
    max-width: 420px;
  }
  .actions {
    display: flex;
    gap: 10px;
    margin: 14px 0 12px;
  }
  .actions button {
    background: var(--field);
    border: 1px solid var(--line);
    font-size: 12px;
  }
  .error {
    color: var(--error);
    margin-top: 10px;
    overflow-wrap: anywhere;
  }
</style>
