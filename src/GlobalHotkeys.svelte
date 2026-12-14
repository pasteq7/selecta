<script lang="ts">
  import Busy from './Busy.svelte';
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { message } from './lib/types';
  let { blocked = false }: { blocked?: boolean } = $props();
  type Binding = { modifiers: number; key: string };
  type Config = { enabled: boolean; bindings: (Binding | null)[] };
  type Status = { config: Config; active: boolean; error: string | null };
  const actions = [
    'Play/Pause',
    'Next Track',
    'Previous Track',
    'Stop',
    'Volume Up',
    'Volume Down',
    'Mute',
    'Like Current Track',
    'Toggle Theater',
    'Toggle Lyrics',
  ];
  const keys = [
    ...Array.from({ length: 26 }, (_, i) => [`Key${String.fromCharCode(65 + i)}`, String.fromCharCode(65 + i)]),
    ...Array.from({ length: 10 }, (_, i) => [`Digit${i}`, String(i)]),
    ...Array.from({ length: 24 }, (_, i) => [`F${i + 1}`, `F${i + 1}`]).filter(([key]) => key !== 'F12'),
    ...[
      'Space',
      'Enter',
      'Home',
      'End',
      'PageUp',
      'PageDown',
      'ArrowLeft',
      'ArrowRight',
      'ArrowUp',
      'ArrowDown',
      'Insert',
      'Delete',
    ].map((key) => [key, key.replace('Arrow', '')]),
    ['MediaPlayPause', 'Media Play/Pause'],
    ['MediaTrackNext', 'Media Next'],
    ['MediaTrackPrevious', 'Media Previous'],
    ['MediaStop', 'Media Stop'],
    ['AudioVolumeUp', 'Volume Up key'],
    ['AudioVolumeDown', 'Volume Down key'],
    ['AudioVolumeMute', 'Mute key'],
  ];
  function modifiers(value: number) {
    return ['Alt', 'Ctrl', 'Shift', 'Win'].filter((_, i) => value & (1 << i)).join(' + ') || 'None';
  }
  let config = $state<Config | null>(null),
    saved = $state(''),
    pending = $state(false),
    error = $state(''),
    notice = $state('');
  let active = $state(false);
  const dirty = $derived(config !== null && JSON.stringify(config) !== saved);
  async function load() {
    pending = true;
    error = '';
    try {
      const status = await invoke<Status>('global_hotkeys');
      config = status.config;
      saved = JSON.stringify(config);
      active = status.active;
      error = status.error ?? '';
    } catch (e) {
      error = message(e);
    } finally {
      pending = false;
    }
  }
  async function save() {
    if (!config || pending || blocked) return;
    pending = true;
    error = '';
    notice = '';
    try {
      const status = await invoke<Status>('global_hotkeys', { config: $state.snapshot(config) });
      config = status.config;
      saved = JSON.stringify(config);
      active = status.active;
      notice = active ? 'Global shortcuts saved and active.' : 'Global shortcuts saved and disabled.';
    } catch (e) {
      error = message(e);
    } finally {
      pending = false;
    }
  }
  function key(index: number, value: string) {
    if (!config) return;
    config.bindings[index] = value ? { modifiers: config.bindings[index]?.modifiers ?? 3, key: value } : null;
    notice = '';
  }
  onMount(() => {
    void load();
  });
</script>

<section class="global-hotkeys" aria-labelledby="global-hotkeys-heading">
  <h3 id="global-hotkeys-heading">Global hotkeys</h3>
  <p>
    Control Selecta while another app is focused or Selecta is minimized. Selecta must remain running. Volume shortcuts
    change Selecta’s volume by 5%. Toggle Theater brings Selecta up and switches between Theater and Full view; Toggle
    Lyrics opens Theater with lyrics, or shows and hides them there.
  </p>
  {#if config}
    <label class="enable">
      <input
        aria-label="Enable global hotkeys"
        type="checkbox"
        role="switch"
        bind:checked={config.enabled}
        disabled={pending || blocked}
      /> Enable global hotkeys
    </label>
    <div class="bindings">
      {#each actions as action, index}
        <div class="binding">
          <span>{action}</span>
          <label>
            <span class="sr-only">{action} modifiers</span><select
              aria-label={`${action} modifiers`}
              value={config.bindings[index]?.modifiers ?? 3}
              disabled={pending || blocked || !config.bindings[index]}
              onchange={(e) => {
                if (config?.bindings[index]) config.bindings[index]!.modifiers = Number(e.currentTarget.value);
                notice = '';
              }}
            >
              {#each Array.from({ length: 16 }, (_, i) => i) as value}<option {value}>{modifiers(value)}</option>{/each}
            </select>
          </label>
          <label>
            <span class="sr-only">{action} key</span><select
              aria-label={`${action} key`}
              value={config.bindings[index]?.key ?? ''}
              disabled={pending || blocked}
              onchange={(e) => key(index, e.currentTarget.value)}
            >
              <option value="">Unassigned</option>{#each keys as [value, label]}<option {value}>{label}</option>{/each}
            </select>
          </label>
        </div>
      {/each}
    </div>
    <p>
      Ordinary keys need Ctrl, Alt or Win. Function and media keys can be used alone. Each action needs a different
      combination. Windows may reserve some combinations.
    </p>
    <div class="actions">
      <button disabled={pending || blocked || (!dirty && !error)} onclick={save}>Save global hotkeys</button><button
        disabled={pending || blocked || !dirty}
        onclick={load}
      >
        Discard changes
      </button><span role="status">
        {dirty ? 'Unsaved changes' : notice || (active ? 'Global hotkeys are active.' : 'Global hotkeys are disabled.')}
      </span>
    </div>
  {:else if pending}<Busy label="Loading global hotkeys" />{:else}<button disabled={pending || blocked} onclick={load}>
      Retry loading hotkeys
    </button>{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</section>

<style>
  .global-hotkeys {
    border-top: 1px solid var(--line);
    margin-top: 22px;
    padding-top: 20px;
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
  .enable {
    display: flex;
    align-items: center;
    gap: 9px;
    margin: 16px 0;
    font-size: 13px;
  }
  .bindings {
    max-width: 690px;
    display: grid;
    gap: 10px;
  }
  .binding {
    display: grid;
    grid-template-columns: minmax(110px, 1fr) minmax(100px, 1fr) minmax(120px, 1.2fr);
    gap: 12px;
    align-items: center;
    font-size: 12px;
  }
  label {
    min-width: 0;
  }
  select {
    width: 100%;
    font-size: 12px;
    background: var(--field);
  }
  .actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 16px;
  }
  .actions button {
    background: var(--field);
    border: 1px solid var(--line);
    font-size: 12px;
  }
  .actions span {
    font-size: 12px;
    color: var(--muted);
  }
  .error {
    color: var(--ink);
    border-left: 3px solid var(--accent);
    padding-left: 12px;
    overflow-wrap: anywhere;
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }
  @media (max-width: 540px) {
    .binding {
      grid-template-columns: 1fr 1fr;
      gap: 6px;
    }
    .binding > span {
      grid-column: 1/-1;
    }
  }
</style>
