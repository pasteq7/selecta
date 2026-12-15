<script lang="ts">
  import Icon from './Icon.svelte';
  import { dismissible } from './lib/dismissible';
  import { PROVIDERS, type Provider } from './lib/discovery';
  import { REGIONS } from './lib/discoveryView';
  import { message } from './lib/types';
  import { ytDlpElapsed, ytDlpProgress, ytdlp } from './lib/ytdlp.svelte';
  import './discovery-shared.css';

  // The gear popover next to "Find records": result count, store region, AI provider, YouTube fallback.
  let {
    count = $bindable(8),
    country = $bindable('US'),
    provider,
    youtube,
    youtubeReady,
    ontune,
    onregion,
    onprovider,
    onyoutube,
    oninstallytdlp,
    onconfigure,
    onactivity,
  }: {
    count: number;
    country: string;
    provider: Provider;
    youtube: boolean;
    youtubeReady: boolean;
    ontune: () => void;
    onregion: () => void;
    onprovider: (provider: Provider) => void;
    onyoutube: (on: boolean) => void;
    oninstallytdlp: () => Promise<void>;
    onconfigure: () => void;
    onactivity: () => void;
  } = $props();

  // Turning the fallback on without yt-dlp asks once, in the row, before winget installs it.
  let ytAsking = $state(false),
    ytError = $state('');
  // Settings can install it meanwhile: then there is nothing left to ask.
  const ytConfirm = $derived(ytAsking && !youtubeReady && !ytdlp.change);
  const ytNote = $derived(
    ytDlpProgress() ||
      ytError ||
      (youtubeReady ? 'Plays a YouTube match when no store clip exists.' : 'Needs yt-dlp. Switch on to install it.')
  );
  function toggleYoutube(input: HTMLInputElement) {
    if (input.checked && !youtubeReady) {
      input.checked = false;
      ytError = '';
      ytAsking = true;
      return;
    }
    onyoutube(input.checked);
  }
  async function installYtDlp() {
    ytAsking = false;
    ytError = '';
    try {
      await oninstallytdlp();
    } catch (e) {
      ytError = message(e);
    }
  }
</script>

<details class="discovery-options dsc" use:dismissible>
  <summary aria-label="Discovery options" title="Options"><Icon name="sliders" size={16} /></summary>
  <div class="options-content">
    <div class="option-row">
      <span>Records</span>
      <div class="stepper">
        <button
          class="icon-button"
          aria-label="Fewer records"
          disabled={count <= 1}
          onclick={() => {
            count = Math.max(1, count - 1);
            ontune();
          }}
        >
          −
        </button><input
          aria-label="Discovery result count"
          type="number"
          min="1"
          max="24"
          bind:value={count}
          oninput={ontune}
        /><button
          class="icon-button"
          aria-label="More records"
          disabled={count >= 24}
          onclick={() => {
            count = Math.min(24, count + 1);
            ontune();
          }}
        >
          +
        </button>
      </div>
    </div>
    <div class="option-row">
      <span>Store region</span><select aria-label="Catalog region" bind:value={country} onchange={onregion}>
        {#each REGIONS as [value, label]}<option {value}>{label}</option>{/each}
      </select>
    </div>
    <div class="option-row">
      <span>AI</span><select
        aria-label="Discovery provider"
        value={provider}
        onchange={(e) => onprovider(e.currentTarget.value as Provider)}
      >
        {#each PROVIDERS as p (p.id)}<option value={p.id}>{p.label}{'local' in p ? ' · local' : ''}</option>{/each}
      </select>
    </div>
    <label class="switch-row">
      <span>
        <strong>YouTube fallback</strong><small class:error={!!ytError && !ytdlp.change} aria-live="polite">
          {ytNote}
        </small>{#if ytdlp.change}<small>
            {ytDlpElapsed()} · can take several minutes
          </small>{/if}
      </span><input
        type="checkbox"
        role="switch"
        aria-label="YouTube fallback"
        checked={youtube && youtubeReady}
        disabled={ytConfirm || !!ytdlp.change}
        onchange={(e) => toggleYoutube(e.currentTarget)}
      />
    </label>
    {#if ytConfirm}
      <div class="yt-confirm" role="group" aria-label="Install yt-dlp">
        <small>
          Installs yt-dlp for your account with winget, accepting its terms. With the FFmpeg and Deno it needs, that is
          a download of up to 275 MB.
        </small>
        <div>
          <button class="text-action" onclick={() => (ytAsking = false)}>Cancel</button><button
            class="primary"
            onclick={installYtDlp}
          >
            Install
          </button>
        </div>
      </div>
    {/if}
    <div class="option-links">
      <button class="text-action" onclick={onconfigure}> <Icon name="settings" size={13} />Providers </button><button
        class="text-action"
        onclick={onactivity}
      >
        <Icon name="activity" size={13} />Usage
      </button>
    </div>
  </div>
</details>

<style>
  input[type='number'] {
    width: 75px;
  }
  input[type='checkbox'] {
    accent-color: var(--accent);
  }
  .discovery-options {
    position: absolute;
    top: 4px;
    right: 0;
  }
  .discovery-options > summary {
    list-style: none;
    display: flex;
  }
  .discovery-options > summary::-webkit-details-marker {
    display: none;
  }
  .discovery-options[open] > summary {
    color: var(--ink);
    background: var(--panel);
  }
  .options-content {
    position: absolute;
    right: 0;
    top: calc(100% + 6px);
    z-index: 11;
    width: min(320px, calc(100vw / var(--font-scale, 1) - 60px));
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 10px;
    padding: 14px;
    box-shadow: 0 18px 40px #0004;
    display: grid;
    gap: 12px;
    animation: dsc-pop 0.16s ease-out;
    transform-origin: top right;
  }
  .option-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    font-size: 12px;
    color: var(--muted);
  }
  .option-row select {
    max-width: 170px;
    font-size: 12px;
  }
  .stepper {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .stepper input {
    width: 46px;
    text-align: center;
    padding: 6px 2px;
    -moz-appearance: textfield;
    appearance: textfield;
  }
  .stepper input::-webkit-inner-spin-button {
    appearance: none;
  }
  .stepper .icon-button {
    width: 26px;
    height: 26px;
    font-size: 15px;
    line-height: 1;
  }
  .switch-row {
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
    cursor: pointer;
  }
  .switch-row > span {
    display: grid;
    gap: 3px;
  }
  .switch-row strong {
    font-weight: 500;
    color: var(--ink);
    font-size: 12px;
  }
  .switch-row small {
    font-size: 10.5px;
    line-height: 1.5;
  }
  .switch-row small.error {
    color: var(--error);
  }
  .yt-confirm {
    display: grid;
    gap: 8px;
    margin-top: -4px;
  }
  .yt-confirm small {
    font-size: 10.5px;
    line-height: 1.5;
    color: var(--muted);
  }
  .yt-confirm div {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 12px;
  }
  .yt-confirm .primary {
    font-size: 12px;
    padding: 4px 12px;
  }
  .option-links {
    display: flex;
    gap: 14px;
  }
  .text-action {
    border: 0;
    background: transparent;
    padding: 0;
    color: var(--muted);
  }
  .text-action:hover {
    color: var(--ink);
  }
  @media (prefers-reduced-motion: reduce) {
    .options-content {
      transition: none;
      animation: none;
    }
  }
</style>
