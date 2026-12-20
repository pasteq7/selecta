<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import Icon from './Icon.svelte';
  import { act, DEFAULT_FOLDER, type Place } from './lib/phone.svelte';
  import { plural } from './lib/statsFormat';
  import { message } from './lib/types';
  // Chooses the folder on the phone that Selecta copies to: typed, or picked from the folders that are there.
  let {
    place,
    folder,
    onchoose,
    onclose,
  }: { place: Place; folder: string; onchoose: (folder: string) => void; onclose: () => void } = $props();

  const clean = (path: string) =>
    path
      .split(/[/\\]/)
      .map((n) => n.trim())
      .filter(Boolean)
      .join('/');
  let typed = $state(untrack(() => folder));
  const path = $derived(clean(typed));
  const parent = $derived(path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : '');

  // The folders inside the typed one; null when it does not exist yet.
  let inside = $state<string[] | null>([]);
  let loading = $state(false);
  let error = $state('');
  let asked = 0;
  async function look(at: string) {
    const mine = ++asked;
    loading = true;
    error = '';
    try {
      const found = await act<string[] | null>('folders', { target: place.id, folder: at });
      if (mine !== asked) return;
      const order = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });
      inside = found?.filter((n) => !n.startsWith('.') && (at || n !== 'Android')).sort(order.compare) ?? null;
    } catch (e) {
      if (mine === asked) error = message(e);
    } finally {
      if (mine === asked) loading = false;
    }
  }
  const connected = $derived(!!place.storage);
  $effect(() => {
    const at = path;
    if (!connected) return;
    const timer = setTimeout(() => void look(at), 200);
    return () => clearTimeout(timer);
  });

  let input = $state<HTMLInputElement>();
  onMount(() => input?.focus());
  const same = $derived(path.toLowerCase() === folder.toLowerCase());
  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!path) return;
    if (!same) onchoose(path);
    onclose();
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    }
  }}
/>
<div
  class="scrim"
  role="presentation"
  onpointerdown={(e) => {
    if (e.target === e.currentTarget) onclose();
  }}
>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="phone-folder-title">
    <form onsubmit={submit}>
      <h2 id="phone-folder-title">Folder on {place.label}</h2>
      <div class="path">
        <button
          type="button"
          aria-label="Up one folder"
          title="Up one folder"
          disabled={!path}
          onclick={() => (typed = parent)}
        >
          ↑
        </button><input
          bind:this={input}
          bind:value={typed}
          maxlength="200"
          aria-label="Folder"
          placeholder="Type a folder, or pick one below"
          autocomplete="off"
          spellcheck="false"
        />
      </div>
      {#if connected}<div class="folders" aria-busy={loading}>
          {#if error}<p role="alert">{error}</p>{:else if inside === null}<p>
              New folder: it is made when the first song is copied.
            </p>{:else}{#each inside as name (name)}<button
                type="button"
                onclick={() => (typed = path ? `${path}/${name}` : name)}
              >
                <Icon name="folder" size={16} /><span>{name}</span>
              </button>{:else}<p>{loading ? 'Reading the phone…' : 'No folders in here.'}</p>{/each}{/if}
        </div>{:else}<p>Connect the phone to see its folders.</p>{/if}
      <p>
        Artists and albums go straight into this folder{#if place.files && !same}. The {plural(place.files, 'song')} already
          on the phone {place.files === 1 ? 'moves' : 'move'} there with the next sync{/if}. Other files in it are left
        alone.
      </p>
      <div class="row">
        {#if path.toLowerCase() !== DEFAULT_FOLDER.toLowerCase()}<button
            type="button"
            class="quiet default"
            onclick={() => (typed = DEFAULT_FOLDER)}
          >
            Use {DEFAULT_FOLDER}
          </button>{/if}
        <button type="button" class="quiet" onclick={onclose}>Cancel</button><button
          type="submit"
          class="primary"
          disabled={!path}
        >
          Use this folder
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
    width: min(440px, calc(100vw - 32px));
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
  .path {
    display: flex;
    gap: 8px;
  }
  .path button {
    flex: none;
    width: 38px;
    padding: 0;
    background: var(--field);
  }
  .path input {
    flex: 1;
    font-size: 13px;
    padding: 9px 10px;
  }
  .folders {
    height: min(260px, 40vh);
    overflow: auto;
    padding: 4px;
    border-radius: 8px;
    background: var(--field);
  }
  .folders p {
    padding: 8px 10px;
  }
  .folders button {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    padding: 8px 10px;
    background: transparent;
    font-size: 13px;
    text-align: left;
  }
  .folders button:hover {
    background: var(--panel);
  }
  .folders button :global(svg) {
    flex: none;
    color: var(--accent);
  }
  .folders span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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
  .default {
    margin-right: auto;
    padding-left: 0 !important;
  }
</style>
