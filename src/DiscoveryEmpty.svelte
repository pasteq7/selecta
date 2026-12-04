<script lang="ts">
  import { fade } from 'svelte/transition';
  import Icon from './Icon.svelte';
  import { EXAMPLES, type EmptyKind } from './lib/discoveryView';
  import './discovery-shared.css';

  // The centred hint shown on the Discover tab before there is anything to list.
  let {
    kind,
    genres,
    motion,
    onscope,
    onexample,
    onlibrary,
  }: {
    kind: EmptyKind;
    genres: string[];
    motion: number;
    onscope: (value: string, label: string) => void;
    onexample: (text: string) => void;
    onlibrary: () => void;
  } = $props();
</script>

{#if kind === 'scope'}<div class="discover-empty dsc" in:fade={{ duration: 200 * motion }}>
    <Icon name="box" size={30} />
    <p>Choose what the AI should start from: a genre, playlist or folder.</p>
    <div class="genre-suggestions">
      {#each genres.slice(0, 8) as g}<button onclick={() => onscope(`genre:${g}`, g || 'Unknown genre')}>
          {g || 'Unknown genre'}
        </button>{/each}
    </div>
  </div>{:else if kind === 'press'}<div class="discover-empty dsc" in:fade={{ duration: 200 * motion }}>
    <Icon name="sparkle" size={30} />
    <p>Press “Find records” and AI suggests new music that fits.</p>
  </div>{:else if kind === 'ask'}<div class="discover-empty dsc" in:fade={{ duration: 200 * motion }}>
    <Icon name="sparkle" size={30} />
    <p>Describe what you are after, or try one of these.</p>
    <div class="genre-suggestions">
      {#each EXAMPLES as example}<button onclick={() => onexample(example)}>
          {example}
        </button>{/each}
    </div>
  </div>{:else if kind === 'search'}<div class="discover-empty dsc" in:fade={{ duration: 200 * motion }}>
    <Icon name="search" size={30} />
    <p>Search any artist or album.</p>
    <div class="genre-suggestions">
      <button onclick={onlibrary}><Icon name="sparkle" size={13} />Or let AI suggest music from your library</button>
    </div>
  </div>{/if}

<style>
  .discover-empty {
    margin: 70px auto;
    max-width: 520px;
    text-align: center;
    color: var(--muted);
    font-size: 14px;
    display: grid;
    justify-items: center;
    gap: 6px;
  }
  .discover-empty p {
    margin: 6px 0 10px;
  }
  .genre-suggestions {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    justify-content: center;
  }
  .genre-suggestions button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    background: var(--panel);
    border: 0;
    border-radius: 999px;
    padding: 7px 14px;
    font-size: 12px;
  }
  .genre-suggestions button:hover {
    background: var(--field);
    transform: translateY(-1px);
  }
</style>
