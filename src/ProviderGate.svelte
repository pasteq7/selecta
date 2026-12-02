<script lang="ts">
  import { fade } from 'svelte/transition';
  import Icon from './Icon.svelte';
  import './discovery-shared.css';

  // Shown instead of AI features until the provider list has loaded and a provider is usable.
  let {
    show,
    configReady,
    providerReady,
    motion,
    onsetup,
  }: { show: boolean; configReady: boolean; providerReady: boolean; motion: number; onsetup: () => void } = $props();
</script>

{#if show && !configReady}<p class="scope-hint dsc" role="status">
    <span class="spinner" aria-hidden="true"></span>
  </p>{:else if show && !providerReady}<div class="provider-setup dsc" in:fade={{ duration: 200 * motion }}>
    <Icon name="sparkle" size={22} />
    <div>
      <strong>Connect an AI provider</strong>
      <p>Only album metadata is sent. Audio and paths stay here.</p>
    </div>
    <button class="primary" onclick={onsetup}>Set up AI provider</button>
  </div>{/if}

<style>
  .scope-hint {
    font-size: 12px;
    color: var(--muted);
    line-height: 1.7;
  }
  .provider-setup {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 16px 18px;
    background: var(--panel);
    border-radius: 10px;
    margin-top: 18px;
    font-size: 13px;
    color: var(--accent);
  }
  .provider-setup div {
    flex: 1;
    color: var(--ink);
  }
  .provider-setup strong {
    font-weight: 500;
  }
  .provider-setup p {
    font-size: 12px;
    color: var(--muted);
    margin: 3px 0 0;
  }
  .provider-setup .primary {
    border-radius: 999px;
    padding: 8px 16px;
  }
</style>
