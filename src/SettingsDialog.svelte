<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { Root } from './lib/types';
  import AppearanceSettings from './AppearanceSettings.svelte';
  import ExtrasSettings from './ExtrasSettings.svelte';
  import Icon from './Icon.svelte';
  import ProgramSettings from './ProgramSettings.svelte';
  import StorageSettings from './StorageSettings.svelte';
  import UpdateSettings from './UpdateSettings.svelte';

  // The modal Settings dialog: a section list plus the open section. Library and Playback come from the app
  // shell, AI providers from Discovery (which owns provider state); the rest are self-contained.
  let {
    open = $bindable(false),
    section = $bindable('library'),
    error = $bindable(''),
    notice = $bindable(''),
    errorHelp,
    roots,
    playbackSettings,
    librarySettings,
    providerSettings,
    onerror,
  }: {
    open?: boolean;
    section?: string;
    error?: string;
    notice?: string;
    /** One-line advice shown under the error. */
    errorHelp: string;
    roots: Root[];
    playbackSettings: Snippet;
    librarySettings: Snippet;
    providerSettings: Snippet;
    onerror: (e: unknown) => void;
  } = $props();

  const SECTIONS = [
    ['library', 'Library'],
    ['extras', 'Extras'],
    ['playback', 'Playback'],
    ['appearance', 'Appearance'],
    ['providers', 'AI providers'],
    ['programs', 'External programs'],
    ['storage', 'Storage'],
    ['updates', 'Updates'],
  ];

  let dialog = $state<HTMLDialogElement>();
  // The open flag lives in the shared store; keep the native <dialog> in step with it.
  $effect(() => {
    if (!dialog) return;
    if (open && !dialog.open) dialog.showModal();
    else if (!open && dialog.open) dialog.close();
  });
</script>

<dialog
  class="settings-dialog"
  bind:this={dialog}
  aria-labelledby="settings-title"
  onclose={() => (open = false)}
  onpointerdown={(e) => {
    if (e.target === e.currentTarget) dialog?.close();
  }}
>
  {#if open}
    <header>
      <h1 id="settings-title">Settings</h1>
      <button class="icon-button" aria-label="Close settings" title="Close (Esc)" onclick={() => dialog?.close()}>
        <Icon name="close" size={16} />
      </button>
    </header>
    <div class="settings-body">
      {#if error}<div class="feedback error" role="alert">
          <button class="dismiss-error icon-button" onclick={() => (error = '')} aria-label="Dismiss discovery error">
            <Icon name="close" size={14} />
          </button><strong>{error}</strong>
          <p class="error-help">{errorHelp}</p>
        </div>{/if}
      <div class="settings-layout">
        <nav class="settings-nav" aria-label="Settings sections">
          {#each SECTIONS as [value, label]}<button
              aria-current={section === value ? 'page' : undefined}
              onclick={() => {
                section = value;
                notice = '';
                error = '';
              }}
            >
              {label}
            </button>{/each}
        </nav>
        <div class="settings-content">
          {#if section === 'appearance'}<AppearanceSettings {onerror} />
          {:else if section === 'playback'}{@render playbackSettings()}
          {:else if section === 'library'}{@render librarySettings()}
          {:else if section === 'extras'}<ExtrasSettings />
          {:else if section === 'providers'}{@render providerSettings()}
          {:else if section === 'programs'}<ProgramSettings {roots} />
          {:else if section === 'storage'}<StorageSettings />
          {:else if section === 'updates'}<UpdateSettings />{/if}
        </div>
      </div>
      {#if notice}<div class="feedback" role="status">{notice}</div>{/if}
    </div>
  {/if}
</dialog>

<style>
  .settings-dialog {
    box-sizing: border-box;
    width: min(1040px, calc(100vw / var(--font-scale, 1) - 40px));
    height: min(720px, calc(100vh / var(--font-scale, 1) - 60px));
    max-width: none;
    max-height: none;
    padding: 0;
    overflow: hidden;
    color: var(--ink);
    background: var(--canvas);
    border: 1px solid var(--line);
    border-radius: 12px;
    box-shadow: 0 20px 70px #0007;
  }
  .settings-dialog[open] {
    display: flex;
    flex-direction: column;
  }
  .settings-dialog::backdrop {
    background: #0009;
    backdrop-filter: blur(4px);
  }
  .settings-dialog > header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 16px 12px 22px;
    border-bottom: 1px solid var(--line);
  }
  .settings-dialog h1 {
    font-size: 17px;
    font-weight: 450;
    letter-spacing: -0.5px;
    margin: 0;
  }
  .settings-body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 22px;
  }
  .settings-layout {
    display: grid;
    grid-template-columns: 160px minmax(0, 1fr);
    gap: 32px;
  }
  .settings-nav {
    display: flex;
    flex-direction: column;
    gap: 5px;
    align-self: start;
    position: sticky;
    top: 0;
  }
  button {
    background: var(--field);
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 8px 11px;
    color: var(--ink);
    font: inherit;
    font-size: 11px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    transition:
      background 0.15s,
      color 0.15s;
  }
  button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .icon-button {
    border: 0;
    background: transparent;
    padding: 6px;
    border-radius: 50%;
    color: var(--muted);
    justify-content: center;
    line-height: 0;
  }
  .icon-button:hover {
    background: var(--panel);
    color: var(--ink);
  }
  .settings-nav button {
    text-align: left;
    padding: 11px 12px;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: 13px;
  }
  .settings-nav button[aria-current='page'] {
    background: var(--panel);
    color: var(--accent);
  }
  .settings-content {
    min-width: 0;
  }
  .settings-content > :global(.card) {
    margin-top: 0;
    border: 0;
    padding: 22px;
    background: none;
  }
  .settings-content :global(.library-settings) {
    padding: 22px;
  }
  .feedback {
    padding: 12px 14px;
    background: var(--panel);
    border-radius: 8px;
    font-size: 12px;
    overflow-wrap: anywhere;
    margin-bottom: 14px;
  }
  .feedback.error {
    border-left: 3px solid var(--error);
  }
  .feedback.error strong {
    display: block;
    font-weight: 500;
    color: var(--error);
    padding-right: 28px;
  }
  .feedback button.dismiss-error {
    float: right;
    margin: -4px -6px 0 0;
  }
  .error-help {
    color: var(--muted);
    margin: 6px 0 10px;
  }
  @media (max-width: 900px) {
    .settings-layout {
      grid-template-columns: minmax(0, 1fr);
      gap: 20px;
    }
    .settings-nav {
      position: static;
      flex-direction: row;
      flex-wrap: wrap;
      gap: 3px;
    }
    .settings-nav button {
      font-size: 12px;
      padding: 8px;
    }
  }
</style>
