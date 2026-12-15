<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { message } from './lib/types';
  // One switch for "write tag edits into the audio files", shown in Library settings.
  let { on = $bindable(true), disabled = false }: { on?: boolean; disabled?: boolean } = $props();
  let error = $state('');
  const action = (kind: string, data: Record<string, unknown> = {}) =>
    invoke<{ writeTags: boolean }>('collection_action', { action: { kind, ...data } });
  onMount(() => {
    void action('settings')
      .then((info) => (on = info.writeTags))
      .catch((e) => (error = message(e)));
  });
  // Shows the new state at once rather than dimming the switch while it saves (a flicker).
  async function set(enabled: boolean) {
    on = enabled;
    error = '';
    try {
      on = (await action('writeTags', { enabled })).writeTags;
    } catch (e) {
      error = message(e);
      on = !enabled;
    }
  }
</script>

<label class="write-tags">
  <div>
    <strong>Write tag edits to audio files</strong>
    <p>
      {on
        ? 'Edits also go into the audio file, after backing it up and checking the result.'
        : 'Edits stay in Selecta; files are not changed.'} Likes, ratings, tags and notes always stay in Selecta.
    </p>
  </div>
  <input
    type="checkbox"
    role="switch"
    aria-label="Write tag edits to audio files"
    checked={on}
    {disabled}
    onchange={(e) => void set(e.currentTarget.checked)}
  />
</label>
{#if error}<p class="err" role="alert">{error}</p>{/if}

<style>
  /* Matches the .row.check settings rows in LibrarySettings. */
  .write-tags {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    padding: 12px 0;
    cursor: pointer;
    text-transform: none;
  }
  .write-tags > div {
    min-width: 0;
    max-width: 480px;
  }
  input {
    flex: none;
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
  .err {
    color: var(--error);
    font-size: 11px;
    margin: 0;
  }
</style>
