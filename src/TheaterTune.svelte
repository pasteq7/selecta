<script lang="ts">
  import { onDestroy } from 'svelte';
  import {
    EFFECTS,
    KNOBS,
    QUEUES,
    CONTROLS,
    SIZES,
    SPECTRUM_HEIGHT,
    SPECTRUM_STYLES,
    BLUR_MAX,
    defaultTune,
    type EffectId,
    type QueueMode,
    type Tune,
    type View,
  } from './lib/theaterSettings';

  // Theater's settings popover: controls and spectrum, queue style, background effect, artwork blur and the effect's knobs.
  let {
    fx = $bindable(),
    tunes = $bindable(),
    blur = $bindable(),
    view = $bindable(),
    queueMode = $bindable(),
    onqueuemode,
    onpreview,
  }: {
    /** The pointer or focus entered (true) or left (false) the spectrum options. */
    onpreview: (on: boolean) => void;
    fx: EffectId;
    tunes: Record<string, Tune>;
    blur: number;
    view: View;
    queueMode: QueueMode;
    /** The queue style was changed (the drawer should close). */
    onqueuemode: () => void;
  } = $props();
  const tune = $derived(tunes[fx]);
  // Spectrum options only matter while it can show.
  const spectrumOn = $derived(view.spectrum && view.controls === 'auto');
  let hovering = false,
    focused = false;
  const sync = () => onpreview(hovering || focused);
  onDestroy(() => onpreview(false));
  // Sections fold to one line that shows the current choice; which ones are open is remembered.
  const SECTIONS = ['controls', 'spectrum', 'size', 'queue', 'background'] as const;
  type Section = (typeof SECTIONS)[number];
  const OPEN_KEY = 'selecta.theaterTuneOpen';
  function loadOpen(): Record<Section, boolean> {
    let saved: unknown = [];
    try {
      saved = JSON.parse(localStorage.getItem(OPEN_KEY) ?? '[]');
    } catch {
      /* private mode: all folded */
    }
    const list = Array.isArray(saved) ? saved : [];
    return Object.fromEntries(SECTIONS.map((id) => [id, list.includes(id)])) as Record<Section, boolean>;
  }
  let open = $state(loadOpen());
  function toggle(id: Section) {
    open[id] = !open[id];
    // Folding the spectrum options ends their preview, even if the pointer never left them.
    if (id === 'spectrum' && !open[id]) ((hovering = false), (focused = false), sync());
    try {
      localStorage.setItem(OPEN_KEY, JSON.stringify(SECTIONS.filter((s) => open[s])));
    } catch {
      /* private mode: remembered for this popover only */
    }
  }
  const pct = (v: number) => `${Math.round(v * 100)}%`;
</script>

{#snippet head(id: Section, title: string, summary: string | undefined)}<h2>
    <button class="head" aria-expanded={open[id]} aria-controls={`tune-${id}`} onclick={() => toggle(id)}>
      <svg class="chevron" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6" /></svg>
      <span class="title">{title}</span>
      {#if !open[id] && summary}<span class="summary">{summary}</span>{/if}
    </button>
  </h2>{/snippet}

{#snippet size(s: (typeof SIZES)[number] | typeof SPECTRUM_HEIGHT, disabled: boolean)}<label>
    <span>{s.label}</span><input
      type="range"
      min={s.min}
      max={s.max}
      step="0.05"
      value={view[s.key]}
      {disabled}
      aria-label={s.key === 'spectrumHeight' ? 'Spectrum height' : s.label}
      oninput={(e) => (view[s.key] = Number(e.currentTarget.value))}
      ondblclick={() => (view[s.key] = 1)}
      title="Double-click to reset"
    />
  </label>{/snippet}

<div class="tune chrome" role="group" aria-label="Theater settings">
  {@render head('controls', 'Controls', CONTROLS.find((c) => c.id === view.controls)?.label)}
  {#if open.controls}<div class="body" id="tune-controls">
      <div class="effects">
        {#each CONTROLS as c (c.id)}<button
            class:on={c.id === view.controls}
            aria-pressed={c.id === view.controls}
            onclick={() => (view.controls = c.id)}
          >
            {c.label}
          </button>{/each}
      </div>
    </div>{/if}
  {@render head(
    'spectrum',
    'Spectrum',
    spectrumOn ? SPECTRUM_STYLES.find((s) => s.id === view.spectrumStyle)?.label : 'Off'
  )}
  <!-- While the pointer or focus is in these options, Theater previews the spectrum in its real place. -->
  {#if open.spectrum}<div
      class="body"
      id="tune-spectrum"
      role="group"
      aria-label="Spectrum"
      onpointerenter={() => ((hovering = true), sync())}
      onpointerleave={() => ((hovering = false), sync())}
      onfocusin={() => ((focused = true), sync())}
      onfocusout={(e) => {
        focused = e.currentTarget.contains(e.relatedTarget as Node | null);
        sync();
      }}
    >
      <label class="check">
        <input
          type="checkbox"
          checked={view.spectrum}
          disabled={view.controls === 'always'}
          onchange={(e) => (view.spectrum = e.currentTarget.checked)}
        /><span>Show while controls are hidden</span>
      </label>
      <div class="effects">
        {#each SPECTRUM_STYLES as s (s.id)}<button
            class:on={s.id === view.spectrumStyle}
            aria-pressed={s.id === view.spectrumStyle}
            disabled={!spectrumOn}
            onclick={() => (view.spectrumStyle = s.id)}
          >
            {s.label}
          </button>{/each}
      </div>
      {@render size(SPECTRUM_HEIGHT, !spectrumOn)}
    </div>{/if}
  {@render head('size', 'Size', `Cover ${pct(view.cover)} · Text ${pct(view.text)}`)}
  {#if open.size}<div class="body" id="tune-size">
      {#each SIZES as s (s.key)}{@render size(s, false)}{/each}
    </div>{/if}
  {@render head('queue', 'Queue', QUEUES.find((q) => q.id === queueMode)?.label)}
  {#if open.queue}<div class="body" id="tune-queue">
      <div class="effects">
        {#each QUEUES as q (q.id)}<button
            class:on={q.id === queueMode}
            aria-pressed={q.id === queueMode}
            onclick={() => ((queueMode = q.id), onqueuemode())}
          >
            {q.label}
          </button>{/each}
      </div>
    </div>{/if}
  {@render head('background', 'Background', EFFECTS.find((e) => e.id === fx)?.label)}
  {#if open.background}<div class="body" id="tune-background">
      <div class="effects">
        {#each EFFECTS as e (e.id)}<button
            class:on={e.id === fx}
            aria-pressed={e.id === fx}
            onclick={() => (fx = e.id)}
          >
            {e.label}
          </button>{/each}
      </div>
      <label>
        <span>Artwork blur</span><input
          type="range"
          min="0"
          max={BLUR_MAX}
          step="0.05"
          value={blur}
          aria-label="Artwork blur"
          oninput={(e) => (blur = Number(e.currentTarget.value))}
        />
      </label>
      {#if fx === 'none'}<p class="note">
          Static backdrop: the blurred cover only.
        </p>{:else}{#each KNOBS as k (k.key)}<label>
            <span>{k.label}</span><input
              type="range"
              min={k.min}
              max={k.max}
              step="0.05"
              value={tune[k.key]}
              aria-label={`${k.label} for ${fx}`}
              oninput={(e) => (tunes[fx][k.key] = Number(e.currentTarget.value))}
            />
          </label>{/each}
        <button class="reset" onclick={() => (tunes[fx] = defaultTune(fx))}>
          Reset {EFFECTS.find((e) => e.id === fx)?.label}
        </button>{/if}
    </div>{/if}
</div>

<style>
  .tune {
    position: absolute;
    top: 60px;
    right: 12px;
    z-index: 3;
    width: min(280px, calc(100cqw - 24px));
    display: grid;
    gap: 2px;
    padding: 6px;
    font-size: 12px;
    background: color-mix(in srgb, var(--field) 88%, transparent);
    border: 1px solid var(--line);
    border-radius: 10px;
    backdrop-filter: blur(8px);
  }
  .tune {
    max-height: calc(100cqh - 72px);
    overflow: auto;
  }
  .tune .head {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    padding: 7px 6px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--muted);
    font: inherit;
    letter-spacing: inherit;
    text-transform: inherit;
    text-align: left;
  }
  .tune .head:hover {
    background: rgb(255 255 255 / 0.06);
  }
  .chevron {
    width: 12px;
    height: 12px;
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.5;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: transform 0.15s;
  }
  .head[aria-expanded='true'] .chevron {
    transform: rotate(90deg);
  }
  .summary {
    margin-left: auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink);
    font-size: 12px;
    font-weight: 400;
    letter-spacing: normal;
    text-transform: none;
  }
  .tune .body {
    display: grid;
    gap: 10px;
    padding: 2px 6px 10px;
  }
  .tune h2 {
    margin: 0;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .tune .effects {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .tune .effects button,
  .tune .reset {
    padding: 4px 10px;
    font-size: 12px;
    border-radius: 14px;
    background: transparent;
    border: 1px solid var(--line);
    color: var(--ink);
  }
  .tune .effects button:disabled {
    opacity: 0.5;
  }
  .tune .effects .on {
    background: color-mix(in srgb, var(--accent) 22%, transparent);
    color: var(--accent);
    border-color: var(--accent);
  }
  .tune label {
    display: grid;
    gap: 2px;
    color: var(--muted);
  }
  .tune input {
    width: 100%;
  }
  .tune .check {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--ink);
  }
  .tune .check input {
    width: auto;
    margin: 0;
    accent-color: var(--accent);
  }
  .tune label:has(input:disabled) {
    opacity: 0.5;
  }
  .note {
    margin: 0;
    color: var(--muted);
  }
  .tune .reset {
    justify-self: start;
    color: var(--muted);
  }
  @media (prefers-reduced-motion: reduce) {
    .chevron {
      transition: none;
    }
  }
</style>
