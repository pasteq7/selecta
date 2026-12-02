<script lang="ts">
  import Icon from './Icon.svelte';
  import './discovery-shared.css';

  // Result count plus the "only playable" filter and the preview-listening controls.
  let {
    hidden,
    label,
    withPreviews = $bindable(false),
    listening,
    canListen,
    returnable,
    onlisten,
    onstop,
  }: {
    hidden: boolean;
    label: string;
    withPreviews: boolean;
    listening: boolean;
    canListen: boolean;
    returnable: boolean;
    onlisten: () => void;
    onstop: () => void;
  } = $props();
</script>

<div class="result-toolbar dsc" {hidden}>
  <span>{label}</span>
  <div class="result-actions">
    <button
      class="icon-button toggle"
      aria-pressed={withPreviews}
      title="Only playable"
      aria-label="With previews"
      onclick={() => (withPreviews = !withPreviews)}
    >
      <Icon name="headphones" size={15} />
    </button>{#if listening}<button class="play-all on" onclick={onstop}>
        <Icon name="stop" size={13} /><span>Back to finds</span>
      </button>{:else}<button class="play-all" disabled={!canListen} onclick={onlisten}>
        <Icon name="play" size={13} /><span>Play previews</span>
      </button>{/if}{#if returnable && !listening}<button class="play-all" onclick={onstop}>
        <span>Return to your music</span>
      </button>{/if}
  </div>
</div>

<style>
  .result-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    flex-wrap: wrap;
    margin: 0 0 16px;
    color: var(--muted);
    font-size: 11px;
  }
  .result-toolbar[hidden] {
    display: none;
  }
  .result-toolbar > span {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .result-actions {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .toggle[aria-pressed='true'] {
    color: var(--accent);
    background: var(--panel);
  }
  .play-all {
    border: 0;
    background: var(--panel);
    border-radius: 999px;
    padding: 7px 14px;
    color: var(--ink);
  }
  .play-all:not(:disabled):hover {
    background: var(--field);
  }
  .play-all.on {
    color: var(--accent);
  }
</style>
