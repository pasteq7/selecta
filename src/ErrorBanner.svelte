<script lang="ts">
  import { fly } from 'svelte/transition';
  import Icon from './Icon.svelte';
  import './discovery-shared.css';

  // Dismissible discovery error with a short hint and (on the Discover tab) retry actions.
  let {
    error,
    help,
    hidden = false,
    actions,
    busy,
    motion,
    ondismiss,
    onretry,
    onconfigure,
    onactivity,
  }: {
    error: string;
    help: string;
    hidden?: boolean;
    actions: boolean;
    busy: boolean;
    motion: number;
    ondismiss: () => void;
    onretry: () => void;
    onconfigure: () => void;
    onactivity: () => void;
  } = $props();
</script>

{#if error && !hidden}<div class="feedback error dsc" role="alert" transition:fly={{ y: -6, duration: 180 * motion }}>
    <button class="dismiss-error icon-button" onclick={ondismiss} aria-label="Dismiss discovery error">
      <Icon name="close" size={14} />
    </button><strong>{error}</strong>
    <p class="error-help">{help}</p>
    {#if actions}<div class="error-actions">
        <button disabled={busy} onclick={onretry}> <Icon name="refresh" size={13} />Try again </button><button
          onclick={onconfigure}
        >
          <Icon name="settings" size={13} />AI providers
        </button><button onclick={onactivity}>
          <Icon name="activity" size={13} />View activity
        </button>
      </div>{/if}
  </div>{/if}

<style>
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
  .error-actions {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .error-actions button {
    background: transparent;
    border-color: var(--line);
  }
  .error-help {
    color: var(--muted);
    margin: 6px 0 10px;
  }
</style>
