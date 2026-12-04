<script lang="ts">
  import { fade } from 'svelte/transition';
  import DiscoveryOptions from './DiscoveryOptions.svelte';
  import DiscoveryScope from './DiscoveryScope.svelte';
  import Icon from './Icon.svelte';
  import type { Provider } from './lib/discovery';
  import type { DiscoveryReference, Root } from './lib/types';
  import './discovery-shared.css';

  // "From my library" controls: what the AI starts from (scope, Liked only), then how far to wander,
  // what to find, an optional direction, the Find records button and the options popover.
  const DISTANCES = [
    ['safe', 'Familiar', 'Close to what you already own'],
    ['adjacent', 'Further', 'One step beyond your collection'],
    ['wildcard', 'Wild', 'Surprising picks further afield'],
  ];
  const WANTS = [
    ['', 'Any', 'Albums and tracks'],
    ['albums', 'Albums', 'Only whole albums'],
    ['tracks', 'Tracks', 'Only single tracks'],
  ];
  let {
    reference,
    scopeChoice,
    scopeLabel,
    roots,
    distance,
    want,
    likedOnly,
    direction = $bindable(''),
    count = $bindable(8),
    country = $bindable('US'),
    provider,
    youtube,
    youtubeReady,
    canGenerate,
    generationBusy,
    hasRecords,
    motion,
    onclearreference,
    onchoose,
    ondistance,
    onwant,
    onliked,
    ontune,
    ongenerate,
    oncancel,
    onregion,
    onprovider,
    onyoutube,
    oninstallytdlp,
    onconfigure,
    onactivity,
  }: {
    reference: DiscoveryReference | null;
    scopeChoice: string;
    scopeLabel: string;
    roots: Root[];
    distance: string;
    /** What to find: '' for anything, 'albums' or 'tracks'. */
    want: string;
    /** Base suggestions only on the liked tracks in the scope. */
    likedOnly: boolean;
    direction: string;
    count: number;
    country: string;
    provider: Provider;
    youtube: boolean;
    youtubeReady: boolean;
    canGenerate: boolean;
    generationBusy: boolean;
    hasRecords: boolean;
    motion: number;
    onclearreference: () => void;
    onchoose: (value: string, label: string) => void;
    ondistance: (value: string) => void;
    onwant: (value: string) => void;
    onliked: (on: boolean) => void;
    ontune: () => void;
    ongenerate: () => void;
    oncancel: () => void;
    onregion: () => void;
    onprovider: (provider: Provider) => void;
    onyoutube: (on: boolean) => void;
    oninstallytdlp: () => Promise<void>;
    onconfigure: () => void;
    onactivity: () => void;
  } = $props();
</script>

<div class="discover-bar dsc">
  <div class="basis">
    <span class="basis-label">Based on</span>{#if reference}<span
        class="reference-label"
        transition:fade={{ duration: 150 * motion }}
      >
        {reference.label}<button class="icon-button" aria-label="Clear discovery reference" onclick={onclearreference}>
          <Icon name="close" size={12} />
        </button>
      </span>{/if}<DiscoveryScope choice={scopeChoice} label={scopeLabel} {roots} {onchoose} /><button
      class="liked-only"
      class:on={likedOnly}
      aria-pressed={likedOnly}
      title="Base suggestions only on the tracks you liked here"
      onclick={() => onliked(!likedOnly)}
    >
      <Icon name="heart" size={13} filled={likedOnly} />Liked only
    </button>
  </div>
  <div class="distance" role="radiogroup" aria-label="Discovery distance">
    {#each DISTANCES as [value, label, hint]}<button
        role="radio"
        title={hint}
        aria-checked={distance === value}
        class:on={distance === value}
        onclick={() => ondistance(value)}
      >
        {label}
      </button>{/each}
  </div>
  <div class="distance want" role="radiogroup" aria-label="Find">
    {#each WANTS as [value, label, hint]}<button
        role="radio"
        title={hint}
        aria-checked={want === value}
        class:on={want === value}
        onclick={() => onwant(value)}
      >
        {label}
      </button>{/each}
  </div>
  <label class="direction">
    <input
      aria-label="Discovery direction"
      bind:value={direction}
      oninput={ontune}
      maxlength="1000"
      placeholder="Steer it (optional): mood, texture, era…"
    />
  </label>
  <div class="generate-row">
    <button class="primary find-records" disabled={!canGenerate} onclick={ongenerate}>
      {#if generationBusy}<span class="spinner" aria-hidden="true"></span>{:else}<Icon
          name="sparkle"
          size={14}
        />{/if}<span>
        {generationBusy
          ? 'Finding…'
          : hasRecords
            ? 'More picks'
            : want === 'tracks'
              ? 'Find tracks'
              : want === 'albums'
                ? 'Find albums'
                : 'Find records'}
      </span>
    </button>{#if generationBusy}<button
        class="icon-button"
        aria-label="Cancel discovery"
        title="Cancel"
        onclick={oncancel}
      >
        <Icon name="close" size={15} /><span class="sr-only">Cancel</span>
      </button>{/if}
  </div>
  <DiscoveryOptions
    bind:count
    bind:country
    {provider}
    {youtube}
    {youtubeReady}
    {ontune}
    {onregion}
    {onprovider}
    {onyoutube}
    {oninstallytdlp}
    {onconfigure}
    {onactivity}
  />
</div>

<style>
  .discover-bar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
  }
  /* The first line reads as a sentence: "Based on [Electronic] [Liked only]". */
  .basis {
    flex: 1 0 100%;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
    margin-bottom: 2px;
  }
  .basis-label {
    font-size: 13px;
    color: var(--muted);
  }
  .reference-label {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 4px 4px 4px 11px;
    border-radius: 999px;
    background: var(--panel);
    font-size: 12px;
  }
  .liked-only {
    border: 0;
    border-radius: 999px;
    background: var(--panel);
    color: var(--muted);
    padding: 9px 14px;
    font-size: 12px;
  }
  .liked-only:hover {
    color: var(--ink);
  }
  .liked-only.on {
    color: var(--accent);
    background: var(--field);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .direction {
    flex-direction: row;
    align-items: center;
    gap: 7px;
    flex: 1 1 200px;
    min-width: 160px;
    padding: 0 14px;
    border-radius: 999px;
    background: var(--panel);
    color: var(--muted);
    transition: box-shadow 0.15s;
  }
  .direction:focus-within {
    box-shadow: 0 0 0 1.5px var(--accent);
  }
  .direction input {
    border: 0;
    background: transparent;
    padding: 8px 0;
    flex: 1;
    font-size: 12px;
  }
  .direction input:focus-visible {
    outline: 0 !important;
  }
  .generate-row {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .generate-row .primary {
    padding: 8px 16px;
    font-size: 12px;
    border-radius: 999px;
  }
  @media (max-width: 760px) {
    .direction {
      flex-basis: 100%;
    }
  }
</style>
