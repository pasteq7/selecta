<script lang="ts">
  import type { Snippet } from 'svelte';
  // One quiet line beside the phone, such as its format. It opens a small panel to change it.
  let {
    text,
    note = '',
    label,
    children,
  }: { text: string; note?: string; label: string; children: Snippet<[() => void]> } = $props();

  let open = $state(false);
  let box = $state<HTMLElement>();
  let button = $state<HTMLButtonElement>();
  function close() {
    open = false;
    button?.focus();
  }
  $effect(() => {
    if (!open) return;
    const outside = (e: Event) => {
      if (e.target instanceof Node && !box?.contains(e.target)) open = false;
    };
    document.addEventListener('pointerdown', outside, true);
    document.addEventListener('focusin', outside);
    return () => {
      document.removeEventListener('pointerdown', outside, true);
      document.removeEventListener('focusin', outside);
    };
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="option"
  bind:this={box}
  onkeydown={(e) => {
    if (e.key !== 'Escape' || !open) return;
    e.preventDefault();
    e.stopPropagation();
    close();
  }}
>
  <button
    bind:this={button}
    class="line"
    aria-haspopup="dialog"
    aria-expanded={open}
    aria-label={`${label}: ${text}${note ? `, ${note}` : ''}`}
    onclick={() => (open = !open)}
  >
    {text}{#if note}<small>{note}</small>{/if}
  </button>
  {#if open}<div class="panel" role="dialog" aria-label={label}>{@render children(close)}</div>{/if}
</div>

<style>
  .option {
    position: relative;
    max-width: 100%;
  }
  .line {
    max-width: calc(100% + 10px);
    min-height: 36px;
    margin-right: -10px;
    padding: 0 10px;
    border-radius: 8px;
    background: transparent;
    color: var(--muted);
    font-size: 14px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  small {
    display: block;
    margin: 1px 0 3px;
    font-size: 12px;
    text-align: right;
  }
  .line:hover,
  .line[aria-expanded='true'] {
    background: color-mix(in srgb, var(--ink) 6%, transparent);
    color: var(--ink);
    filter: none;
  }
  .panel {
    position: absolute;
    top: calc(100% + 6px);
    right: -10px;
    z-index: 36;
    display: grid;
    gap: 14px;
    width: min(300px, calc(50cqw - 180px));
    padding: 16px;
    border: 1px solid var(--line);
    border-radius: 14px;
    background: var(--panel);
    box-shadow: 0 10px 30px #0004;
    animation: panel-in 0.12s ease-out;
  }
  @keyframes panel-in {
    from {
      opacity: 0;
      transform: translateY(-3px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .panel {
      animation: none;
    }
  }
</style>
