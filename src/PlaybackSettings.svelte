<script lang="ts">
  import Busy from './Busy.svelte';
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { message, type Session } from './lib/types';
  import { onPush, PLAYER_STATUS } from './lib/push';
  import GlobalHotkeys from './GlobalHotkeys.svelte';
  import Scrobbling from './Scrobbling.svelte';
  let { blocked = false, onerror }: { blocked?: boolean; onerror: (error: string) => void } = $props();
  let session = $state<Session | null>(null);
  let devices = $state<{ name: string; description: string }[]>([]);
  let pending = $state(false);
  let active = true;
  let refreshing = false;
  const rates = [44100, 48000, 88200, 96000, 176400, 192000, 352800, 384000];
  function show(next: Session) {
    if (!active) return;
    session = next;
    // The device list comes from mpv, so fetch it once playback has started the engine.
    if (next.player.running && !devices.length && !loadingDevices) void refreshDevices(true);
  }
  async function refresh() {
    if (refreshing || pending) return;
    refreshing = true;
    try {
      show(await invoke<Session>('library_player'));
    } catch (e) {
      if (active) onerror(message(e));
    } finally {
      refreshing = false;
    }
  }
  // Controls stay enabled while a change is applied (disabling them made the panel flicker); changes run in order.
  let queue: Promise<void> = Promise.resolve();
  function transport(kind: string, data: Record<string, unknown> = {}) {
    if (blocked) return;
    queue = queue.then(async () => {
      pending = true;
      try {
        session = await invoke<Session>('library_transport', { action: { kind, ...data } });
      } catch (e) {
        onerror(message(e));
      } finally {
        pending = false;
      }
    });
  }
  let loadingDevices = false;
  let autoFailed = false;
  async function refreshDevices(auto = false) {
    if (auto && autoFailed) return;
    loadingDevices = true;
    try {
      const next = await invoke<{ name: string; description: string }[]>('audio_devices');
      if (active) devices = next;
    } catch (e) {
      // A failed automatic fetch is not retried every second; Refresh still tries again.
      if (auto) autoFailed = true;
      onerror(message(e));
    } finally {
      loadingDevices = false;
    }
  }
  onMount(() => {
    active = true;
    void refresh();
    const unpush = onPush<Session>(PLAYER_STATUS, (next) => !refreshing && !pending && show(next));
    return () => {
      active = false;
      unpush();
    };
  });
</script>

<section class="playback-settings card" aria-label="Playback settings">
  <h2>Playback</h2>
  {#if session}
    <div class="group">
      <h3>Output</h3>
      <div class="row">
        <span class="text"><b>Device</b></span>
        <span class="control">
          <select
            aria-label="Output device"
            disabled={blocked || !devices.length}
            value={session.device}
            onchange={(e) =>
              transport('device', { name: e.currentTarget.value, exclusive: session?.exclusive ?? false })}
          >
            {#if !devices.length}<option value={session.device}>
                {session.device === 'auto' ? 'System default' : session.device}
              </option>{:else if !devices.some((d) => d.name === 'auto')}<option value="auto">
                System default
              </option>{/if}
            {#each devices as device}<option value={device.name}>{device.description}</option>{/each}
          </select>
          <button disabled={blocked || !session.player.running} onclick={() => refreshDevices()}>Refresh</button>
        </span>
      </div>
      <label class="row">
        <span class="text"><b>Exclusive mode</b><small>Skip the Windows mixer (if the device allows it).</small></span>
        <input
          type="checkbox"
          role="switch"
          disabled={blocked || !session.player.running}
          checked={session.exclusive}
          onchange={(e) => transport('device', { name: session?.device ?? 'auto', exclusive: e.currentTarget.checked })}
        />
      </label>
      <div class="row">
        <span class="text"><b>Sample rate</b></span>
        <select
          aria-label="Output sample rate"
          disabled={blocked || session.direct}
          value={session.outputRate}
          onchange={(e) => transport('outputRate', { rate: Number(e.currentTarget.value) })}
        >
          <option value={0}>Match each track</option>
          {#each rates as r}<option value={r}>Always {+(r / 1000).toFixed(1)} kHz</option>{/each}
        </select>
      </div>
      <div class="row">
        <span class="text">
          <b>Audio buffer</b><small>
            Crackles or dropouts (often on Bluetooth)? Use a larger buffer, and try Always 48 kHz above.
          </small>
        </span>
        <select
          aria-label="Audio buffer"
          disabled={blocked}
          value={session.audioBufferMs}
          onchange={(e) => transport('audioBuffer', { ms: Number(e.currentTarget.value) })}
        >
          <option value={200}>Small (0.2 s)</option>
          <option value={500}>Normal (0.5 s)</option>
          <option value={1000}>Large (1 s)</option>
          <option value={1500}>Larger (1.5 s)</option>
          <option value={2000}>Largest (2 s)</option>
        </select>
      </div>
      <label class="row">
        <span class="text">
          <b>Direct output</b><small>
            Untouched audio: no volume, ReplayGain, EQ, crossfeed or fades. Set the level on your DAC.
          </small>
        </span>
        <input
          type="checkbox"
          role="switch"
          disabled={blocked}
          checked={session.direct}
          onchange={(e) => transport('direct', { enabled: e.currentTarget.checked })}
        />
      </label>
      <details>
        <summary>What the engine is outputting</summary>
        <pre>{JSON.stringify(
            {
              output: session.player.output,
              device: session.player.device,
              exclusiveRequested: session.player.exclusiveRequested,
              source: session.player.sourceParams,
              outputFormat: session.player.audioParams,
            },
            null,
            2
          )}</pre>
      </details>
    </div>

    <div class="group">
      <h3>Loudness</h3>
      {#if session.direct}<p class="paused">Off while Direct output is on.</p>{/if}
      <div class="row">
        <span class="text"><b>ReplayGain</b><small>Evens out volume between tracks.</small></span>
        <select
          aria-label="ReplayGain"
          value={session.gain}
          disabled={blocked || session.direct}
          onchange={(e) => transport('gain', { mode: e.currentTarget.value })}
        >
          <option value="off">Off</option><option value="track">Per track</option><option value="album">
            Per album
          </option>
        </select>
      </div>
      <div class="row">
        <span class="text"><b>Preamp</b></span>
        <select
          aria-label="ReplayGain preamp"
          value={String(Math.round(session.gainPreamp))}
          disabled={blocked || session.direct || session.gain === 'off'}
          onchange={(e) =>
            transport('gainOptions', { preamp: Number(e.currentTarget.value), clip: session?.gainClip ?? true })}
        >
          {#each Array.from({ length: 31 }, (_, i) => i - 15) as db}<option value={String(db)}>
              {db > 0 ? `+${db}` : db === 0 ? '0' : `−${-db}`} dB
            </option>{/each}
        </select>
      </div>
      <label class="row">
        <span class="text"><b>Prevent clipping</b></span>
        <input
          type="checkbox"
          role="switch"
          disabled={blocked || session.direct || session.gain === 'off'}
          checked={session.gainClip}
          onchange={(e) =>
            transport('gainOptions', { preamp: session?.gainPreamp ?? 0, clip: e.currentTarget.checked })}
        />
      </label>
    </div>

    <div class="group">
      <h3>Between tracks</h3>
      <label class="row">
        <span class="text"><b>Gapless</b><small>No pause between tracks.</small></span>
        <input
          type="checkbox"
          role="switch"
          disabled={blocked}
          checked={session.gapless}
          onchange={(e) => transport('gapless', { enabled: e.currentTarget.checked })}
        />
      </label>
      <div class="row">
        <span class="text">
          <b>Crossfade</b>{#if session.gapless}<small>Turn off Gapless to use it.</small>{/if}
        </span>
        <select
          aria-label="Fade between tracks"
          disabled={blocked || session.gapless || session.direct}
          value={session.fadeSecs}
          onchange={(e) => transport('fade', { seconds: Number(e.currentTarget.value) })}
        >
          <option value={0}>Off</option>
          {#each [1, 2, 3, 4, 5, 6, 8, 10, 12] as s}<option value={s}>{s} s</option>{/each}
        </select>
      </div>
    </div>

    <div class="group">
      <h3>Headphones</h3>
      <div class="row">
        <span class="text"><b>Crossfeed</b><small>Makes wide stereo easier on the ears.</small></span>
        <select
          aria-label="Headphone crossfeed"
          disabled={blocked || session.direct}
          value={session.crossfeed}
          onchange={(e) => transport('crossfeed', { profile: e.currentTarget.value })}
        >
          <option value="off">Off</option>
          <option value="default">Gentle</option>
          <option value="cmoy">Medium</option>
          <option value="jmeier">Strong</option>
        </select>
      </div>
    </div>

    <div class="group">
      <h3>Library and queue</h3>
      <label class="row">
        <span class="text">
          <b>Jump to the playing track</b><small>Scroll the library when a new track starts.</small>
        </span>
        <input
          type="checkbox"
          role="switch"
          disabled={blocked}
          checked={session.follow}
          onchange={(e) => transport('follow', { enabled: e.currentTarget.checked })}
        />
      </label>
      <label class="row">
        <span class="text"><b>Restore queue on launch</b><small>Paused where you left off.</small></span>
        <input
          type="checkbox"
          role="switch"
          disabled={blocked}
          checked={session.resume}
          onchange={(e) => transport('resume', { enabled: e.currentTarget.checked })}
        />
      </label>
    </div>
    <p class="hint">Space plays or pauses. Media keys work while Selecta has focus.</p>
  {:else}<Busy label="Loading playback settings" />{/if}
  <GlobalHotkeys {blocked} />
  <Scrobbling {blocked} />
</section>

<style>
  .card {
    min-width: 0;
    max-width: 1000px;
  }
  h2 {
    font-size: 22px;
    font-weight: 500;
    margin: 0 0 8px;
  }
  .group {
    padding: 14px 0 6px;
    border-bottom: 1px solid var(--line);
  }
  h3 {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
    margin: 0 0 4px;
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    min-height: 40px;
    padding: 4px 0;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  b {
    font-size: 13px;
    font-weight: 400;
  }
  small,
  .paused,
  .hint,
  details {
    font-size: 12px;
    color: var(--muted);
    line-height: 1.5;
  }
  .paused {
    margin: 0 0 4px;
  }
  .hint {
    margin: 14px 0 0;
  }
  .control {
    display: flex;
    gap: 8px;
    min-width: 0;
  }
  select {
    max-width: 260px;
    padding: 6px 8px;
    background: var(--field);
    border: 1px solid var(--line);
    border-radius: 5px;
  }
  input[type='checkbox'] {
    flex: none;
  }
  button {
    padding: 6px 10px;
    background: var(--field);
    border: 1px solid var(--line);
    border-radius: 5px;
    font-size: 12px;
  }
  details {
    margin: 6px 0 8px;
  }
  summary {
    cursor: pointer;
  }
  pre {
    font:
      11px/1.7 Consolas,
      monospace;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  button:disabled,
  select:disabled,
  input:disabled {
    opacity: 0.45;
  }
  label.row:has(input:disabled) .text {
    opacity: 0.55;
  }
</style>
