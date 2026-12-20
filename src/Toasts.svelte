<script lang="ts">
  import { dismissToast, toasts } from './lib/toast.svelte';
</script>

<div class="toasts" aria-live="polite" aria-atomic="false">
  {#each toasts.list as t (t.id)}
    <div class="toast {t.kind}" role={t.kind === 'error' ? 'alert' : 'status'}>
      <span class="dot" aria-hidden="true"></span>
      <span class="text">{t.text}</span>
      {#if t.action}{@const action = t.action}<button
          class="action"
          onclick={() => {
            dismissToast(t.id);
            action.run();
          }}
        >
          {action.label}
        </button>{/if}
      <button aria-label="Dismiss" onclick={() => dismissToast(t.id)}>×</button>
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    right: 16px;
    bottom: 96px;
    z-index: 60;
    display: flex;
    flex-direction: column;
    gap: 8px;
    align-items: flex-end;
    pointer-events: none;
    max-width: min(380px, calc(100vw - 32px));
  }
  .toast {
    pointer-events: auto;
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 9px 8px 9px 12px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 8px;
    box-shadow: 0 6px 20px rgb(0 0 0 / 0.3);
    color: var(--ink);
    font-size: 12px;
    line-height: 1.4;
    animation: toast-in 0.18s ease-out;
  }
  .dot {
    flex: none;
    width: 6px;
    height: 6px;
    margin-top: 5px;
    border-radius: 50%;
    background: var(--muted);
  }
  .toast.success .dot,
  .toast.info .dot {
    background: var(--accent);
  }
  .toast.warning .dot {
    background: var(--muted);
  }
  .toast.error {
    border-color: var(--error);
  }
  .toast.error .dot {
    background: var(--error);
  }
  .text {
    flex: 1;
    overflow-wrap: anywhere;
  }
  button {
    flex: none;
    background: transparent;
    color: var(--muted);
    padding: 0 6px;
    line-height: 1.2;
  }
  .action {
    color: var(--accent);
    font-weight: 600;
    line-height: inherit;
  }
  @keyframes toast-in {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .toast {
      animation: none;
    }
  }
</style>
