<script lang="ts">
  /**
   * Five clickable stars. Clicking the current rating clears it when `clearable`; arrow keys and
   * 0–5 change it from the keyboard. `focusable` false keeps the stars out of the tab order, for
   * rows where the keyboard rates through the context menu and the global 0–5 keys instead.
   */
  let {
    value,
    onchange,
    label = 'Rating',
    clearable = true,
    focusable = true,
    size = 17,
    class: className = '',
  }: {
    value: number;
    onchange: (rating: number) => void;
    label?: string;
    clearable?: boolean;
    focusable?: boolean;
    size?: number;
    class?: string;
  } = $props();

  let hover = $state(0);
  let group: HTMLElement | undefined = $state();
  const low = $derived(clearable ? 0 : 1);

  function set(n: number) {
    const next = Math.max(low, Math.min(5, n));
    if (next !== value) onchange(next);
    if (focusable) queueMicrotask(() => group?.querySelectorAll<HTMLElement>('.star')[Math.max(next, 1) - 1]?.focus());
  }

  function key(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    const step = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 }[e.key];
    if (step) set(value + step);
    else if (/^[0-5]$/.test(e.key)) set(Number(e.key));
    else if (e.key === 'Home') set(low);
    else if (e.key === 'End') set(5);
    else return;
    // Handled here: the global 0–5 shortcut must not rate a second time.
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<!-- The stars themselves take focus (one at a time, like radio buttons), not the group. -->
<!-- svelte-ignore a11y_interactive_supports_focus -->
<span
  bind:this={group}
  class={['stars', className]}
  class:previewing={hover > 0}
  class:rated={value > 0}
  role="radiogroup"
  aria-label={label}
  style:--star-size={`${size}px`}
  onpointerleave={() => (hover = 0)}
>
  {#each [1, 2, 3, 4, 5] as n (n)}<button
      type="button"
      class="star"
      class:on={n <= value}
      class:lit={n <= hover}
      role="radio"
      aria-checked={n === value}
      aria-label={`${n} ${n === 1 ? 'star' : 'stars'}`}
      title={clearable && n === value ? 'Clear rating' : `${n} ${n === 1 ? 'star' : 'stars'}`}
      tabindex={focusable && n === Math.max(value, 1) ? 0 : -1}
      onpointerenter={() => (hover = n)}
      onclick={(e) => {
        e.stopPropagation();
        set(clearable && n === value ? 0 : n);
      }}
      onkeydown={key}
    >
      ★
    </button>{/each}
</span>

<style>
  .stars {
    display: inline-flex;
    align-items: center;
  }
  .star {
    padding: 0 1px;
    border: 0;
    font-size: var(--star-size);
    line-height: 1;
    background: none;
    color: color-mix(in srgb, var(--muted) 45%, transparent);
    cursor: pointer;
    transition:
      color 0.12s,
      opacity 0.12s;
  }
  .star.on {
    color: var(--accent);
  }
  /* While pointing, the stars show what a click would set. */
  .previewing .star {
    color: color-mix(in srgb, var(--muted) 45%, transparent);
  }
  .previewing .star.lit {
    color: color-mix(in srgb, var(--accent) 75%, transparent);
  }
  .star:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
    border-radius: 3px;
  }
</style>
