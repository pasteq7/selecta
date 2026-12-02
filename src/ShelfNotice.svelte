<script lang="ts">
  import { fly } from 'svelte/transition';
  import './discovery-shared.css';

  // Short status toast pinned to the bottom of the Discover/Wishlist pane, with an optional Undo.
  let {
    notice,
    hidden = false,
    canUndo,
    motion,
    onundo,
  }: { notice: string; hidden?: boolean; canUndo: boolean; motion: number; onundo: () => void } = $props();
</script>

{#if notice && !hidden}<div
    class="feedback shelf-notice dsc"
    role="status"
    transition:fly={{ y: 10, duration: 200 * motion }}
  >
    {notice}{#if canUndo}<button onclick={onundo}>Undo</button>{/if}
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
  .shelf-notice {
    position: sticky;
    bottom: 12px;
    z-index: 20;
    width: max-content;
    max-width: calc(100% - 20px);
    margin: 16px auto 0;
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 9px 16px;
    border-radius: 999px;
    box-shadow: 0 10px 28px #0005;
    border: 1px solid var(--line);
  }
  .shelf-notice button {
    padding: 0;
    background: transparent;
    border: 0;
    color: var(--accent);
    font-weight: 500;
  }
</style>
