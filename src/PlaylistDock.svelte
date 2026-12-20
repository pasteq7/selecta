<script lang="ts">
  // The bar that finishes an export or import on the Playlists page: how many are chosen, and one button.
  let { count, label, run }: { count: number; label: string; run: () => Promise<void> } = $props();
  let busy = $state(false);
  async function go() {
    busy = true;
    try {
      await run();
    } finally {
      busy = false;
    }
  }
</script>

<div class="dock">
  <span aria-live="polite">
    {count ? `${count.toLocaleString()} ${count === 1 ? 'playlist' : 'playlists'}` : 'Nothing chosen'}
  </span>
  <button disabled={!count || busy} onclick={() => void go()}>{label}</button>
</div>

<style>
  .dock {
    position: absolute;
    left: 50%;
    bottom: 20px;
    z-index: 5;
    display: flex;
    align-items: center;
    gap: 18px;
    padding: 6px 6px 6px 20px;
    border-radius: 999px;
    background: var(--panel);
    box-shadow: 0 12px 40px rgb(0 0 0 / 0.4);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    transform: translateX(-50%);
    animation: up 0.35s cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  button {
    padding: 9px 18px;
    border-radius: 999px;
    background: var(--accent);
    color: var(--on-accent);
    font-size: 13px;
    font-weight: 600;
  }
  button:disabled {
    background: var(--line);
    color: var(--muted);
    opacity: 1;
  }
  @keyframes up {
    from {
      opacity: 0;
      transform: translate(-50%, 16px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .dock {
      animation: none;
    }
  }
</style>
