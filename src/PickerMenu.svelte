<script lang="ts" generics="K extends string">
  // A heading that doubles as a choice: "Albums ⌄", "Genres ⌄". Plain text until hovered; opens a small menu.
  // The options stay in the DOM (hidden while closed) so the current choice is always one focus away.
  let {
    options,
    value,
    label,
    size = 'title',
    disabled = false,
    onpick,
  }: {
    options: [K, string][];
    value: K;
    label: string;
    size?: 'title' | 'heading';
    disabled?: boolean;
    onpick: (value: K) => void;
  } = $props();

  let open = $state(false);
  let menu = $state<HTMLElement>();
  let button = $state<HTMLButtonElement>();
  const current = $derived(options.find(([key]) => key === value)?.[1] ?? '');

  function show() {
    open = true;
    void Promise.resolve().then(() => menu?.querySelector<HTMLButtonElement>('[aria-checked="true"]')?.focus());
  }
  function close(restore: boolean) {
    open = false;
    if (restore) button?.focus();
  }
  function choose(next: K) {
    close(open);
    if (next !== value) onpick(next);
  }
  function key(e: KeyboardEvent) {
    const items = Array.from(menu?.querySelectorAll<HTMLButtonElement>('button') ?? []);
    const at = items.indexOf(document.activeElement as HTMLButtonElement);
    const move = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: items.length - 1 }[e.key];
    if (move !== undefined) {
      e.preventDefault();
      items[(move + items.length) % items.length]?.focus();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      close(true);
    } else if (e.key === 'Tab') close(false);
  }
  $effect(() => {
    if (!open) return;
    const outside = (e: PointerEvent) => {
      if (e.target instanceof Node && !menu?.contains(e.target) && !button?.contains(e.target)) close(false);
    };
    document.addEventListener('pointerdown', outside, true);
    return () => document.removeEventListener('pointerdown', outside, true);
  });
</script>

<div class="picker {size}">
  <button
    bind:this={button}
    class="current"
    aria-haspopup="menu"
    aria-expanded={open}
    {disabled}
    title={`Choose ${label.toLowerCase()}`}
    onclick={() => (open ? close(false) : show())}
  >
    {current}<span class="chevron" class:open aria-hidden="true"></span>
  </button>
  <!-- svelte-ignore a11y_interactive_supports_focus -->
  <div class="menu" role="menu" aria-label={label} hidden={!open} bind:this={menu} onkeydown={key}>
    {#each options as [key, text] (key)}<button
        role="menuitemradio"
        aria-checked={key === value}
        tabindex={key === value ? 0 : -1}
        onclick={() => choose(key)}
      >
        {text}
      </button>{/each}
  </div>
</div>

<style>
  .picker {
    position: relative;
    min-width: 0;
  }
  .current {
    display: inline-flex;
    align-items: center;
    gap: 9px;
    max-width: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--ink);
    font-weight: 600;
    letter-spacing: -0.3px;
  }
  .title .current {
    font-size: 20px;
  }
  .heading .current {
    font-size: 15px;
  }
  .current:hover,
  .current:focus-visible,
  .current[aria-expanded='true'] {
    background: transparent;
    color: var(--ink);
  }
  /* A drawn chevron, quiet until the heading is hovered. */
  .chevron {
    width: 6px;
    height: 6px;
    margin-top: -4px;
    border-right: 1.5px solid currentColor;
    border-bottom: 1.5px solid currentColor;
    opacity: 0.35;
    transform: rotate(45deg);
    transition:
      opacity 0.15s,
      transform 0.15s;
  }
  .current:hover .chevron,
  .current:focus-visible .chevron,
  .chevron.open {
    opacity: 0.8;
  }
  .chevron.open {
    margin-top: 2px;
    transform: rotate(225deg);
  }
  .menu {
    position: absolute;
    top: calc(100% + 8px);
    left: -8px;
    z-index: 36;
    display: grid;
    min-width: 160px;
    padding: 4px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--panel);
    box-shadow: 0 10px 30px #0004;
    animation: menu-in 0.12s ease-out;
  }
  .menu[hidden] {
    display: none;
  }
  @keyframes menu-in {
    from {
      opacity: 0;
      transform: translateY(-3px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .menu {
      animation: none;
    }
    .chevron {
      transition: none;
    }
  }
</style>
