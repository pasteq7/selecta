<script lang="ts">
  import { onMount } from 'svelte';
  // One small dialog for naming, renaming and deleting playlists. Deleting never touches music files.
  let {
    mode,
    name = '',
    count = 0,
    onsubmit,
    oncancel,
  }: {
    mode: 'create' | 'rename' | 'delete';
    name?: string;
    count?: number;
    onsubmit: (name: string) => void;
    oncancel: () => void;
  } = $props();
  let value = $state('');
  let input = $state<HTMLInputElement>();
  let confirm = $state<HTMLButtonElement>();
  onMount(() => {
    value = name;
    if (mode === 'delete') confirm?.focus();
    else {
      input?.focus();
      input?.select();
    }
  });
  const invalid = $derived(mode !== 'delete' && !value.trim());
  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!invalid) onsubmit(value.trim());
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      oncancel();
    }
  }}
/>
<div
  class="scrim"
  role="presentation"
  onpointerdown={(e) => {
    if (e.target === e.currentTarget) oncancel();
  }}
>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="playlist-dialog-title">
    <form onsubmit={submit}>
      <h2 id="playlist-dialog-title">
        {mode === 'create' ? 'New playlist' : mode === 'rename' ? 'Rename playlist' : 'Delete playlist?'}
      </h2>
      {#if mode === 'delete'}<p>
          “{name}” will be removed{count
            ? ` along with its ${count.toLocaleString()} track${count === 1 ? '' : 's'} list`
            : ''}. Your music files are not touched.
        </p>
      {:else}<input
          bind:this={input}
          bind:value
          maxlength="80"
          placeholder="Playlist name"
          aria-label="Playlist name"
          autocomplete="off"
        />{/if}
      <div class="row">
        <button type="button" class="quiet" onclick={oncancel}>Cancel</button><button
          bind:this={confirm}
          type="submit"
          class={mode === 'delete' ? 'danger' : 'primary'}
          disabled={invalid}
        >
          {mode === 'create' ? 'Create' : mode === 'rename' ? 'Save' : 'Delete'}
        </button>
      </div>
    </form>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 70;
    display: grid;
    place-items: center;
    background: #0007;
  }
  .dialog {
    width: min(360px, calc(100vw - 32px));
    padding: 20px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 12px;
    box-shadow: 0 20px 60px #0008;
  }
  form {
    display: grid;
    gap: 14px;
  }
  h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
  p {
    margin: 0;
    font-size: 12px;
    line-height: 1.6;
    color: var(--muted);
  }
  input {
    width: 100%;
    font-size: 13px;
    padding: 9px 10px;
  }
  .row {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  .row button {
    font-size: 12px;
    padding: 8px 14px;
  }
  .danger {
    background: #c4473f;
    color: #fff;
    font-size: 12px;
    font-weight: 600;
  }
</style>
