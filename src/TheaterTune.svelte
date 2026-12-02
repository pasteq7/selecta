<script lang="ts">
  import {
    EFFECTS,
    KNOBS,
    QUEUES,
    BLUR_MAX,
    defaultTune,
    type EffectId,
    type QueueMode,
    type Tune,
  } from './lib/theaterSettings';

  // Theater's settings popover: queue style, background effect, artwork blur and the effect's knobs.
  let {
    fx = $bindable(),
    tunes = $bindable(),
    blur = $bindable(),
    queueMode = $bindable(),
    onqueuemode,
  }: {
    fx: EffectId;
    tunes: Record<string, Tune>;
    blur: number;
    queueMode: QueueMode;
    /** The queue style was changed (the drawer should close). */
    onqueuemode: () => void;
  } = $props();
  const tune = $derived(tunes[fx]);
</script>

<div class="tune chrome" role="group" aria-label="Theater settings">
  <h2>Queue</h2>
  <div class="effects">
    {#each QUEUES as q (q.id)}<button
        class:on={q.id === queueMode}
        aria-pressed={q.id === queueMode}
        onclick={() => ((queueMode = q.id), onqueuemode())}
      >
        {q.label}
      </button>{/each}
  </div>
  <h2>Background</h2>
  <div class="effects">
    {#each EFFECTS as e (e.id)}<button class:on={e.id === fx} aria-pressed={e.id === fx} onclick={() => (fx = e.id)}>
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
</div>

<style>
  .tune {
    position: absolute;
    top: 60px;
    right: 12px;
    z-index: 3;
    width: min(280px, calc(100cqw - 24px));
    display: grid;
    gap: 10px;
    padding: 12px;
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
  .note {
    margin: 0;
    color: var(--muted);
  }
  .tune .reset {
    justify-self: start;
    color: var(--muted);
  }
</style>
