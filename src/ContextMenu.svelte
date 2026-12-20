<script lang="ts">
  import { onMount, tick } from 'svelte';
  type Item = {
    label: string;
    run?: () => void;
    submenu?: Item[];
    danger?: boolean;
    separated?: boolean;
    checked?: () => boolean;
    /** Tooltip while checked. */
    checkedTitle?: string;
    /** One of several choices, of which one is checked. */
    radio?: boolean;
    /** Stays open when chosen, for choices made a few at a time. */
    keep?: boolean;
    /** Small title above this item, where a new group starts. */
    heading?: string;
  };
  let {
    x,
    y,
    title,
    actions,
    onclose,
  }: { x: number; y: number; title: string; actions: Item[]; onclose: (restore?: boolean) => void } = $props();
  let menu = $state<HTMLDivElement>();
  let left = $state(0);
  let top = $state(0);
  // A submenu replaces the list in place (with a Back row) so it stays keyboard friendly and never leaves the screen.
  let nested = $state<{ title: string; items: Item[] } | null>(null);
  const shown = $derived(nested?.items ?? actions);
  const heading = $derived(nested?.title ?? title);
  $effect(() => {
    void x;
    void y;
    void tick().then(() => {
      if (!menu) return;
      const zoom = parseFloat(getComputedStyle(document.body).zoom) || 1;
      left = Math.max(4, Math.min(x / zoom, innerWidth / zoom - menu.offsetWidth - 8));
      top = Math.max(4, Math.min(y / zoom, innerHeight / zoom - menu.offsetHeight - 8));
      menu.querySelector('button')?.focus();
    });
  });
  onMount(() => {
    const outside = (event: PointerEvent) => {
      if (event.target instanceof Node && !menu?.contains(event.target)) onclose(false);
    };
    document.addEventListener('pointerdown', outside, true);
    return () => document.removeEventListener('pointerdown', outside, true);
  });
  function choose(item: Item) {
    if (item.submenu) {
      nested = { title: item.label.replace(/…$/, ''), items: item.submenu };
      void tick().then(() => {
        if (!menu) return;
        const zoom = parseFloat(getComputedStyle(document.body).zoom) || 1;
        top = Math.max(4, Math.min(top, innerHeight / zoom - menu.offsetHeight - 8));
        menu.querySelectorAll('button')[1]?.focus();
      });
      return;
    }
    if (!item.keep) onclose(true);
    item.run?.();
  }
  function back() {
    nested = null;
    void tick().then(() => menu?.querySelector('button')?.focus());
  }
  function key(event: KeyboardEvent) {
    const buttons = Array.from(menu?.querySelectorAll('button') ?? []);
    const current = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) {
      event.preventDefault();
      const next =
        event.key === 'Home'
          ? 0
          : event.key === 'End'
            ? buttons.length - 1
            : (current + (event.key === 'ArrowDown' ? 1 : -1) + buttons.length) % buttons.length;
      buttons[next]?.focus();
    }
    if (event.key === 'ArrowLeft' && nested) {
      event.preventDefault();
      back();
    }
    if (event.key === 'ArrowRight' && current >= 0) {
      const item = shown[nested ? current - 1 : current];
      if (item?.submenu) {
        event.preventDefault();
        choose(item);
      }
    }
    if (event.key === 'Escape' || event.key === 'Tab') {
      event.preventDefault();
      event.stopPropagation();
      onclose(true);
    }
  }
</script>

<div
  class="context-menu"
  role="menu"
  aria-label={`Actions for ${heading}`}
  bind:this={menu}
  style:left={`${left}px`}
  style:top={`${top}px`}
  onkeydown={key}
  tabindex="-1"
>
  <small>{heading}</small>{#if nested}<button role="menuitem" class="back" onclick={back}>
      <span aria-hidden="true">‹</span> Back
    </button>{/if}{#each shown as item}{@const checked = item.checked?.()}{#if item.heading}<small class="separated">
        {item.heading}
      </small>{/if}<button
      role={item.checked ? (item.radio ? 'menuitemradio' : 'menuitemcheckbox') : 'menuitem'}
      aria-checked={item.checked ? !!checked : undefined}
      class:danger={item.danger}
      class:separated={item.separated}
      aria-haspopup={item.submenu ? 'menu' : undefined}
      title={checked ? item.checkedTitle : undefined}
      onclick={() => choose(item)}
    >
      <span>{item.label}</span>{#if item.submenu}<span class="more" aria-hidden="true">›</span>{:else if checked}<span
          class="check"
          aria-hidden="true"
        >
          ✓
        </span>{/if}
    </button>{/each}
</div>

<style>
  .context-menu {
    position: fixed;
    z-index: 60;
    width: 230px;
    max-height: calc(100vh / var(--font-scale, 1) - 16px);
    overflow: auto;
    padding: 5px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 10px;
    box-shadow: 0 14px 40px #0006;
  }
  .context-menu small {
    display: block;
    padding: 7px 9px 6px;
    font-size: 10px;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .context-menu button {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    width: 100%;
    padding: 8px 10px;
    background: transparent;
    text-align: left;
    border: 0;
    border-radius: 6px;
    font-size: 12px;
  }
  .context-menu button span:first-child {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .context-menu .separated {
    margin-top: 5px;
    position: relative;
  }
  .context-menu .separated:before {
    content: '';
    position: absolute;
    left: 8px;
    right: 8px;
    top: -3px;
    height: 1px;
    background: var(--line);
  }
  /* Room for its line, which the clipped heading would otherwise cut off. */
  .context-menu small.separated {
    overflow: visible;
  }
  .context-menu button.back {
    color: var(--muted);
  }
  .context-menu button.danger {
    color: #e5736b;
  }
  .context-menu .more {
    color: var(--muted);
  }
  .context-menu .check {
    flex: none;
    color: var(--accent);
    font-weight: 600;
  }
  .context-menu button:hover,
  .context-menu button:focus {
    background: var(--line);
  }
</style>
