<script lang="ts">
  import { fade } from 'svelte/transition';
  import DiscoveryOptions from './DiscoveryOptions.svelte';
  import DiscoveryScope from './DiscoveryScope.svelte';
  import Icon from './Icon.svelte';
  import { dismissible } from './lib/dismissible';
  import type { Provider } from './lib/discovery';
  import type { DiscoveryReference, Root } from './lib/types';
  import './discovery-shared.css';

  // "From my library" controls: what the AI starts from (scope, Liked only), then how far to wander,
  // an optional direction, the Find button (whose menu picks albums or tracks) and the options popover.
  const DISTANCES = [
    ['safe', 'Familiar', 'Same genres and scenes as your music; artists you own are welcome'],
    ['adjacent', 'Further', 'One step out: neighbouring styles, scenes and eras'],
    ['wildcard', 'Wild', 'Artists you don’t own, mostly from genres outside your library'],
  ];
  const WANTS = [
    ['albums', 'Albums', 'Whole albums and EPs'],
    ['tracks', 'Tracks', 'Single tracks'],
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
    /** What to find: 'albums' or 'tracks'. */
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
  const tracks = $derived(want === 'tracks');
  let kindMenu = $state<HTMLDetailsElement>();
  function pickKind(value: string) {
    if (kindMenu) kindMenu.open = false;
    kindMenu?.querySelector('summary')?.focus();
    if (value !== want) onwant(value);
  }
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
      title={likedOnly
        ? 'Sending only the tracks you liked here, not every album'
        : 'Send only the tracks you liked here instead of every album'}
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
    <div class="find-split">
      <button class="primary find-records" disabled={!canGenerate} onclick={ongenerate}>
        {#if generationBusy}<span class="spinner" aria-hidden="true"></span>{:else}<Icon
            name="sparkle"
            size={14}
          />{/if}<span>
          {generationBusy ? 'Finding…' : `${hasRecords ? 'More' : 'Find'} ${tracks ? 'tracks' : 'albums'}`}
        </span>
      </button>
      <details class="find-kind" bind:this={kindMenu} use:dismissible>
        <summary class="primary" aria-label="Find albums or tracks" title="Albums or tracks">
          <span class="chevron" aria-hidden="true"></span>
        </summary>
        <div class="kind-menu" role="menu" aria-label="Find">
          {#each WANTS as [value, label, hint] (value)}<button
              role="menuitemradio"
              aria-checked={(value === 'tracks') === tracks}
              onclick={() => pickKind(value)}
            >
              <strong>{label}</strong><small>{hint}</small>
            </button>{/each}
        </div>
      </details>
    </div>
    {#if generationBusy}<button class="icon-button" aria-label="Cancel discovery" title="Cancel" onclick={oncancel}>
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
  /* The Find button and its albums/tracks menu read as one pill split by a hairline. */
  .find-split {
    position: relative;
    display: flex;
  }
  .find-split .find-records {
    padding: 8px 12px 8px 16px;
    font-size: 12px;
    border-radius: 999px 0 0 999px;
  }
  .find-kind > summary {
    list-style: none;
    display: flex;
    align-items: center;
    height: 100%;
    padding: 0 12px 0 10px;
    border-radius: 0 999px 999px 0;
    box-shadow: inset 1px 0 0 color-mix(in srgb, var(--on-accent) 30%, transparent);
  }
  .find-kind > summary::-webkit-details-marker {
    display: none;
  }
  .find-kind > summary:hover {
    filter: brightness(1.08);
  }
  .chevron {
    width: 6px;
    height: 6px;
    margin-top: -3px;
    border-right: 1.5px solid currentColor;
    border-bottom: 1.5px solid currentColor;
    transform: rotate(45deg);
    transition: transform 0.15s;
  }
  .find-kind[open] .chevron {
    margin-top: 3px;
    transform: rotate(225deg);
  }
  .kind-menu {
    position: absolute;
    top: calc(100% + 6px);
    left: 0;
    z-index: 11;
    display: grid;
    min-width: 200px;
    padding: 4px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--panel);
    box-shadow: 0 10px 30px #0004;
    animation: dsc-pop 0.14s ease-out;
    transform-origin: top left;
  }
  .kind-menu button {
    display: grid;
    gap: 2px;
    justify-items: start;
    text-align: left;
    border: 0;
    border-radius: 7px;
    background: transparent;
    padding: 7px 10px 7px 26px;
    position: relative;
  }
  .kind-menu button:hover {
    background: var(--field);
  }
  .kind-menu strong {
    font-weight: 500;
    font-size: 12px;
    color: var(--ink);
  }
  .kind-menu button[aria-checked='true']::before {
    content: '';
    position: absolute;
    left: 10px;
    top: 11px;
    width: 4px;
    height: 8px;
    border-right: 1.5px solid var(--accent);
    border-bottom: 1.5px solid var(--accent);
    transform: rotate(45deg);
  }
  @media (prefers-reduced-motion: reduce) {
    .kind-menu {
      animation: none;
    }
    .chevron {
      transition: none;
    }
  }
  @media (max-width: 760px) {
    .direction {
      flex-basis: 100%;
    }
  }
</style>
