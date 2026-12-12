<script lang="ts">
  import Icon from './Icon.svelte';
  import ThemePreview from './ThemePreview.svelte';
  import { appearance, isLight, themeInfo, PRESETS } from './lib/appearance.svelte';

  // The theme gallery, opened from Appearance: every theme as a live miniature. Picking one applies it at once, so
  // the gallery itself (drawn in the app's colours) shows the result; Custom closes it to reach its colour pickers.
  let { open = $bindable(false), onpick }: { open?: boolean; onpick: (theme: string) => void } = $props();

  type Filter = 'all' | 'dark' | 'light';
  let filter = $state<Filter>('all');
  let dialog = $state<HTMLDialogElement>();
  let grid = $state<HTMLElement>();

  const themes = $derived([
    ...Object.entries(PRESETS)
      .filter(([, p]) => filter === 'all' || (filter === 'light') === isLight(p.background))
      .map(([key]) => key),
    ...(filter === 'all' ? ['album', 'custom'] : []),
  ]);

  $effect(() => {
    if (!dialog) return;
    if (open && !dialog.open) {
      dialog.showModal();
      // Start on the chosen theme, so arrow keys move on from it.
      grid?.querySelector<HTMLElement>('[aria-pressed="true"]')?.focus();
    } else if (!open && dialog.open) dialog.close();
  });

  function pick(theme: string) {
    onpick(theme);
    if (theme === 'custom') open = false;
  }

  // Arrow keys move between cards in reading order, up and down by a whole row.
  function move(e: KeyboardEvent) {
    const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: 0, ArrowDown: 0, Home: -Infinity, End: Infinity }[e.key];
    if (step === undefined || !grid) return;
    const cards = [...grid.querySelectorAll<HTMLElement>('button.theme')];
    const at = cards.indexOf(document.activeElement as HTMLElement);
    if (at < 0) return;
    const columns = getComputedStyle(grid).gridTemplateColumns.split(' ').length;
    const delta = e.key === 'ArrowUp' ? -columns : e.key === 'ArrowDown' ? columns : step;
    const next = Math.max(0, Math.min(cards.length - 1, at + delta));
    e.preventDefault();
    cards[next].focus();
  }
</script>

<dialog
  class="theme-browser"
  bind:this={dialog}
  aria-labelledby="theme-browser-title"
  onclose={() => (open = false)}
  onpointerdown={(e) => {
    if (e.target === e.currentTarget) dialog?.close();
  }}
>
  {#if open}
    <header>
      <h2 id="theme-browser-title">Themes</h2>
      <div class="filter" role="group" aria-label="Show">
        {#each [['all', 'All'], ['dark', 'Dark'], ['light', 'Light']] as [value, label] (value)}<button
            aria-pressed={filter === value}
            onclick={() => (filter = value as Filter)}
          >
            {label}
          </button>{/each}
      </div>
      <button class="close" aria-label="Close themes" title="Close (Esc)" onclick={() => (open = false)}>
        <Icon name="close" size={16} />
      </button>
    </header>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="grid" bind:this={grid} onkeydown={move}>
      {#each themes as theme (theme)}
        {@const info = themeInfo(theme)}
        <button class="theme" aria-pressed={appearance.theme === theme} onclick={() => pick(theme)}>
          <span class="frame"><ThemePreview {theme} /></span>
          <span class="label">
            <b>{info.label}</b>
            {#if appearance.theme === theme}<svg class="check" viewBox="0 0 16 16" aria-hidden="true">
                <path d="M3.5 8.5l3 3 6-7" />
              </svg>{/if}
          </span>
          <small>{info.note}</small>
        </button>
      {/each}
    </div>
  {/if}
</dialog>

<style>
  .theme-browser {
    box-sizing: border-box;
    width: min(880px, calc(100vw / var(--font-scale, 1) - 64px));
    /* A fixed height, so the header stays put when a filter shows fewer themes. */
    height: min(640px, calc(100vh / var(--font-scale, 1) - 80px));
    max-height: none;
    max-width: none;
    padding: 0;
    overflow: hidden;
    color: var(--ink);
    background: var(--canvas);
    border: 1px solid var(--line);
    border-radius: 12px;
    box-shadow: 0 24px 80px #0008;
  }
  .theme-browser[open] {
    display: flex;
    flex-direction: column;
    animation: rise 0.18s cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  .theme-browser::backdrop {
    background: #0006;
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(6px) scale(0.99);
    }
  }
  header {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 14px 14px 14px 22px;
  }
  h2 {
    margin: 0;
    font-size: 17px;
    font-weight: 450;
    letter-spacing: -0.3px;
  }
  .filter {
    display: flex;
    gap: 2px;
    padding: 2px;
    margin-left: auto;
    background: var(--field);
    border: 1px solid var(--line);
    border-radius: 7px;
  }
  .filter button {
    padding: 4px 12px;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .filter button:hover {
    color: var(--ink);
  }
  .filter button[aria-pressed='true'] {
    background: var(--panel);
    color: var(--ink);
  }
  .close {
    display: grid;
    place-items: center;
    padding: 6px;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }
  .close:hover {
    background: var(--panel);
    color: var(--ink);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: 18px 16px;
    align-content: start;
    padding: 8px 22px 24px;
    overflow: auto;
  }
  .theme {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    padding: 0;
    border: 0;
    background: none;
    color: var(--ink);
    font: inherit;
    text-align: left;
    border-radius: 8px;
    cursor: pointer;
  }
  .frame {
    display: block;
    margin-bottom: 8px;
    border-radius: 8px;
    /* Ring drawn outside the miniature, so its colours are never covered. */
    box-shadow:
      0 0 0 1px var(--line),
      0 1px 3px #0002;
    transition:
      box-shadow 0.15s,
      transform 0.15s;
  }
  .theme:hover .frame {
    transform: translateY(-2px);
    box-shadow:
      0 0 0 1px var(--muted),
      0 6px 18px #0003;
  }
  .theme[aria-pressed='true'] .frame {
    box-shadow:
      0 0 0 2px var(--canvas),
      0 0 0 4px var(--accent);
  }
  /* The app-wide focus outline (base.css) rings the whole card. */
  .theme:focus-visible {
    outline-offset: 5px;
  }
  .label {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  b {
    font-size: 13px;
    font-weight: 450;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .check {
    flex: none;
    width: 14px;
    height: 14px;
    fill: none;
    stroke: var(--accent);
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  small {
    font-size: 11.5px;
    line-height: 1.4;
    color: var(--muted);
  }
  @media (prefers-reduced-motion: reduce) {
    .theme-browser[open] {
      animation: none;
    }
    .frame {
      transition: none;
    }
    .theme:hover .frame {
      transform: none;
    }
  }
</style>
