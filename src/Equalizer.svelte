<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Icon from './Icon.svelte';
  import { message } from './lib/types';
  import type { EqFilter, EqSettings, EqView } from './lib/types';
  let { onclose, onchange }: { onclose: () => void; onchange: (enabled: boolean) => void } = $props();
  let modal: HTMLDialogElement;
  let view = $state<EqView | null>(null);
  let draft = $state<EqSettings | null>(null);
  let error = $state('');
  let sending = $state(false);
  let closing = $state(false);
  let editingName = $state(false);
  let name = $state('');
  let selected = $state('');
  let nameInput = $state<HTMLInputElement>();
  let target: EqSettings | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let flight: Promise<boolean> | null = null;
  let generation = 0;
  let managing = false;
  let importing = $state(false);
  let pasted = $state('');
  const kinds: { value: EqFilter['kind']; label: string }[] = [
    { value: 'peak', label: 'Peak' },
    { value: 'lowShelf', label: 'Low shelf' },
    { value: 'highShelf', label: 'High shelf' },
  ];
  const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));
  const frequencies = ['31', '63', '125', '250', '500', '1k', '2k', '4k', '8k', '16k'];
  const centers = [31.25, 62.5, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
  const builtins = [
    { name: 'Flat', bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] },
    { name: 'Warm', bands: [1.5, 2, 1.5, 0.5, 0, -0.5, -1, -1, -0.5, -0.5] },
    { name: 'Vocal focus', bands: [-2, -1.5, -1, 0, 1, 2, 2, 1, 0, -0.5] },
    { name: 'Detail', bands: [0, 0, -0.5, -1, -0.5, 0, 1, 1.5, 2, 1.5] },
  ];
  const db = (n: number) => `${n > 0 ? '+' : ''}${n.toFixed(1)}`;
  let curve = $derived(
    view?.response
      .filter(([f]) => f < view!.sampleRate / 2)
      .map(
        ([f, g], i) =>
          `${i ? 'L' : 'M'}${((Math.log10(f / 20) / 3) * 640 + 24).toFixed(2)},${((18 - Math.max(-36, Math.min(18, g))) / 54) * 116 + 8}`
      )
      .join(' ') ?? ''
  );
  function accept(next: EqView, replace = true) {
    view = next;
    if (replace) draft = structuredClone(next.settings);
    onchange(next.settings.enabled);
  }
  function change(patch: Partial<EqSettings>) {
    if (!draft) return;
    generation++;
    draft = { ...draft, ...patch };
    error = '';
    target = structuredClone($state.snapshot(draft));
    clearTimeout(timer);
    timer = setTimeout(() => void flush(), 65);
  }
  function band(index: number, value: number) {
    if (!draft || !Number.isFinite(value)) return;
    const bands = [...draft.bands];
    bands[index] = Math.max(-12, Math.min(12, value));
    selected = '';
    change({ bands });
  }
  function setFilter(index: number, patch: Partial<EqFilter>) {
    if (!draft || Object.values(patch).some((v) => typeof v === 'number' && !Number.isFinite(v))) return;
    const filters = draft.filters.map((f, i) => (i === index ? { ...f, ...patch } : f));
    selected = '';
    change({ filters });
  }
  function addFilter(frequency = 1000, gain = 0) {
    if (!draft || draft.filters.length >= 16) return;
    selected = '';
    sel = draft.filters.length;
    change({ filters: [...draft.filters, { kind: 'peak', frequency, gain, q: 1 }] });
  }
  function removeFilter(index: number) {
    if (!draft) return;
    selected = '';
    sel = Math.max(0, Math.min(sel, draft.filters.length - 2));
    change({ filters: draft.filters.filter((_, i) => i !== index) });
  }
  // Graph geometry: 20 Hz–20 kHz on a log axis, +18…-36 dB.
  const xOf = (f: number) => (Math.log10(f / 20) / 3) * 640 + 24;
  const yOf = (g: number) => ((18 - g) / 54) * 116 + 8;
  let sel = $state(0);
  let graph = $state<SVGSVGElement>();
  let dragging = $state(-1);
  let si = $derived(draft ? Math.max(0, Math.min(sel, draft.filters.length - 1)) : 0);
  function pointAt(e: PointerEvent) {
    const m = graph!.getScreenCTM();
    if (!m) return { frequency: 1000, gain: 0 };
    const p = new DOMPoint(e.clientX, e.clientY).matrixTransform(m.inverse());
    const frequency = Math.round(20 * 10 ** (((p.x - 24) / 640) * 3));
    const gain = Math.round((18 - ((p.y - 8) / 116) * 54) * 10) / 10;
    return { frequency: clamp(frequency, 20, 20000), gain: clamp(gain, -20, 20) };
  }
  function nodeDown(e: PointerEvent, i: number) {
    e.stopPropagation();
    sel = i;
    dragging = i;
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
  }
  function nodeMove(e: PointerEvent) {
    if (dragging >= 0) setFilter(dragging, pointAt(e));
  }
  function nodeKey(e: KeyboardEvent, i: number) {
    if (!draft) return;
    const f = draft.filters[i];
    const step = e.shiftKey ? 3 : 1;
    if (e.key === 'ArrowLeft') setFilter(i, { frequency: clamp(Math.round(f.frequency / 1.06 ** step), 20, 20000) });
    else if (e.key === 'ArrowRight')
      setFilter(i, { frequency: clamp(Math.round(f.frequency * 1.06 ** step), 20, 20000) });
    else if (e.key === 'ArrowUp') setFilter(i, { gain: clamp(Math.round((f.gain + 0.5 * step) * 10) / 10, -20, 20) });
    else if (e.key === 'ArrowDown') setFilter(i, { gain: clamp(Math.round((f.gain - 0.5 * step) * 10) / 10, -20, 20) });
    else if (e.key === 'Delete' || e.key === 'Backspace') removeFilter(i);
    else return;
    e.preventDefault();
  }
  function nodeWheel(e: WheelEvent, i: number) {
    if (!draft) return;
    e.preventDefault();
    const q = draft.filters[i].q * (e.deltaY < 0 ? 1.1 : 1 / 1.1);
    setFilter(i, { q: clamp(Math.round(q * 100) / 100, 0.1, 10) });
  }
  const hz = (f: number) => (f >= 1000 ? `${+(f / 1000).toFixed(2)}k` : `${f}`);
  async function importText() {
    if (!(await flush())) return;
    sending = true;
    error = '';
    generation++;
    try {
      accept(await invoke<EqView>('equalizer_action', { action: { kind: 'importText', text: pasted } }));
      selected = '';
      importing = false;
      pasted = '';
    } catch (e) {
      error = message(e);
    } finally {
      sending = false;
    }
  }
  function preamp(value: number) {
    if (!Number.isFinite(value)) return;
    selected = '';
    change({ preamp: Math.max(-24, Math.min(12, value)) });
  }
  async function flush(): Promise<boolean> {
    clearTimeout(timer);
    if (flight) {
      const ok = await flight;
      return ok ? flush() : false;
    }
    if (!target) return true;
    flight = (async () => {
      sending = true;
      try {
        while (target) {
          const settings = target;
          target = null;
          const next = await invoke<EqView>('equalizer_action', { action: { kind: 'apply', settings } });
          accept(next, !target);
        }
        return true;
      } catch (e) {
        target = null;
        error = message(e);
        return false;
      } finally {
        sending = false;
        flight = null;
      }
    })();
    return flight;
  }
  function choose(value: string) {
    selected = value;
    const builtin = builtins.find((p) => `builtin:${p.name}` === value);
    const saved = view?.presets.find((p) => `saved:${p.name}` === value);
    if (builtin) change({ mode: 'graphic', bands: [...builtin.bands], preamp: 0, autoHeadroom: true });
    else if (saved) change({ ...saved.settings, enabled: draft?.enabled ?? false });
  }
  async function preset(kind: 'savePreset' | 'deletePreset') {
    if (managing) return;
    managing = true;
    if (!(await flush())) {
      managing = false;
      return;
    }
    sending = true;
    error = '';
    generation++;
    const presetName = kind === 'savePreset' ? name.trim() : selected.slice(6);
    flight = (async () => {
      try {
        accept(await invoke<EqView>('equalizer_action', { action: { kind, name: presetName } }), !target);
        if (!target) selected = kind === 'savePreset' ? `saved:${presetName}` : '';
        editingName = false;
        name = '';
        return true;
      } catch (e) {
        error = message(e);
        return false;
      } finally {
        sending = false;
        flight = null;
      }
    })();
    await flight;
    managing = false;
    if (target) void flush();
  }
  async function close() {
    if (closing) return;
    closing = true;
    if (await flush()) {
      onclose();
    } else closing = false;
  }
  onMount(() => {
    let active = true;
    modal.showModal();
    const refresh = (initial = false) => {
      if (sending || target || flight) return;
      const token = generation;
      void invoke<EqView>('equalizer_action', { action: { kind: 'status' } })
        .then((next) => {
          if (active && token === generation) accept(next, initial);
        })
        .catch((e) => {
          if (active && token === generation) error = message(e);
        });
    };
    refresh(true);
    const poll = setInterval(() => !document.hidden && refresh(), 2000);
    return () => {
      active = false;
      clearTimeout(timer);
      clearInterval(poll);
    };
  });
</script>

<dialog
  class="equalizer"
  bind:this={modal}
  aria-labelledby="eq-title"
  oncancel={(e) => {
    e.preventDefault();
    void close();
  }}
  onclick={(e) => {
    if (e.target === modal) {
      const r = modal.getBoundingClientRect();
      if (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom) void close();
    }
  }}
  onkeydown={(e) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      void close();
    }
  }}
>
  <header>
    <h2 id="eq-title"><Icon name="equalizer" size={16} />Equalizer</h2>
    <div class="header-actions">
      {#if draft}<button
          class="power"
          class:enabled={draft.enabled}
          role="switch"
          aria-checked={draft.enabled}
          aria-label="Enable equalizer"
          onclick={() => change({ enabled: !draft!.enabled })}
        >
          <span></span>{draft.enabled ? 'On' : 'Off'}
        </button>{/if}
      <button class="close" aria-label="Close equalizer" disabled={closing} onclick={() => void close()}>×</button>
    </div>
  </header>
  {#if draft && view}
    <div class="preset-row">
      <select aria-label="Equalizer preset" value={selected} onchange={(e) => choose(e.currentTarget.value)}>
        <option value="">Custom curve</option><optgroup label="Essentials">
          {#each builtins as p}<option value={`builtin:${p.name}`}>{p.name}</option>{/each}
        </optgroup>{#if view.presets.length}<optgroup label="Your presets">
            {#each view.presets as p}<option value={`saved:${p.name}`}>{p.name}</option>{/each}
          </optgroup>{/if}
      </select>
      <div class="preset-actions">
        <button
          disabled={sending || view.presets.length >= 12}
          onclick={async () => {
            editingName = !editingName;
            await tick();
            nameInput?.focus();
          }}
        >
          Save preset
        </button>
        {#if selected.startsWith('saved:')}<button
            class="quiet"
            disabled={sending}
            onclick={() => void preset('deletePreset')}
          >
            Delete
          </button>{/if}
        <button
          class="quiet"
          onclick={() => {
            selected = draft?.mode === 'parametric' ? '' : 'builtin:Flat';
            change({ bands: Array(10).fill(0), filters: [], preamp: 0, autoHeadroom: true });
          }}
        >
          Reset
        </button>
      </div>
    </div>
    {#if editingName}<form
        class="save-preset"
        onsubmit={(e) => {
          e.preventDefault();
          void preset('savePreset');
        }}
      >
        <input
          bind:this={nameInput}
          aria-label="Preset name"
          placeholder="Name this sound"
          maxlength="40"
          bind:value={name}
        /><button type="submit" disabled={sending || !name.trim()}>Save</button><button
          type="button"
          class="quiet"
          onclick={() => (editingName = false)}
        >
          Cancel
        </button>
      </form>{/if}
    <div class="mode-row">
      <div class="segmented" role="radiogroup" aria-label="Equalizer type">
        {#each [['graphic', 'Graphic'], ['parametric', 'Parametric']] as [value, label]}<button
            role="radio"
            aria-checked={draft.mode === value}
            class:on={draft.mode === value}
            onclick={() => change({ mode: value as EqSettings['mode'] })}
          >
            {label}
          </button>{/each}
      </div>
      <button class="quiet" disabled={sending} aria-expanded={importing} onclick={() => (importing = !importing)}>
        Paste AutoEQ…
      </button>
    </div>
    {#if importing}<form
        class="import"
        onsubmit={(e) => {
          e.preventDefault();
          void importText();
        }}
      >
        <textarea
          aria-label="Parametric EQ text"
          rows="5"
          maxlength="65536"
          placeholder={'Preamp: -6.2 dB\nFilter 1: ON LSC Fc 105 Hz Gain 5.5 dB Q 0.70\nFilter 2: ON PK Fc 2600 Hz Gain -3.1 dB Q 1.85'}
          bind:value={pasted}></textarea>
        <p class="hint">
          Paste an Equalizer APO or AutoEQ “ParametricEQ.txt” (PK, LSC and HSC filters). It replaces the current curve
          and turns the equalizer on.
        </p>
        <div>
          <button type="submit" disabled={sending || !pasted.trim()}>Import</button><button
            type="button"
            class="quiet"
            onclick={() => (importing = false)}
          >
            Cancel
          </button>
        </div>
      </form>{/if}
    <section class="response" class:bypassed={!draft.enabled} aria-label="Equalizer frequency response">
      <svg
        bind:this={graph}
        viewBox="0 0 688 140"
        class:interactive={draft.mode === 'parametric'}
        role={draft.mode === 'parametric' ? 'group' : 'img'}
        onpointermove={nodeMove}
        onpointerup={() => (dragging = -1)}
        onpointercancel={() => (dragging = -1)}
        onpointerdown={(e) => {
          if (draft?.mode === 'parametric') {
            const p = pointAt(e);
            addFilter(p.frequency, p.gain);
          }
        }}
        aria-label={`Combined response with ${db(view.effectivePreamp)} dB preamp${draft.enabled ? '' : '; currently bypassed'}`}
      >
        <defs>
          <linearGradient id="eq-fill" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stop-color="var(--accent)" stop-opacity=".16" /><stop
              offset="100%"
              stop-color="var(--accent)"
              stop-opacity="0"
            />
          </linearGradient>
        </defs>{#each [12, 0, -12, -24] as g}<line
            x1="24"
            x2="664"
            y1={((18 - g) / 54) * 116 + 8}
            y2={((18 - g) / 54) * 116 + 8}
            class:zero={g === 0}
          /><text x="684" y={((18 - g) / 54) * 116 + 11} text-anchor="end">
            {g > 0 ? '+' : ''}{g}
          </text>{/each}{#each [100, 1000, 10000] as f}<line
            x1={(Math.log10(f / 20) / 3) * 640 + 24}
            x2={(Math.log10(f / 20) / 3) * 640 + 24}
            y1="8"
            y2="124"
            class="vertical"
          /><text x={(Math.log10(f / 20) / 3) * 640 + 24} y="138" text-anchor="middle">
            {f >= 1000 ? `${f / 1000}k` : f}
          </text>{/each}<path
          d={`${curve} L${((Math.log10(Math.min(20000, view.sampleRate / 2) / 20) / 3) * 640 + 24).toFixed(2)},124 L24,124 Z`}
          fill="url(#eq-fill)"
        /><path d={curve} class="curve" />{#if draft.mode === 'parametric'}{#each draft.filters as f, i}<g
              class="node"
              class:on={i === si}
              class:unavailable={f.frequency >= view.sampleRate / 2}
              role="slider"
              tabindex="0"
              aria-label={`Filter ${i + 1} handle`}
              aria-valuetext={`${hz(f.frequency)} Hz, ${db(f.gain)} dB, Q ${f.q}`}
              aria-valuenow={f.gain}
              onpointerdown={(e) => nodeDown(e, i)}
              onkeydown={(e) => nodeKey(e, i)}
              onfocus={() => (sel = i)}
              onwheel={(e) => nodeWheel(e, i)}
            >
              <circle cx={xOf(f.frequency)} cy={yOf(clamp(f.gain, -36, 18))} r="12" class="hit" /><circle
                cx={xOf(f.frequency)}
                cy={yOf(clamp(f.gain, -36, 18))}
                r="5"
              /><text x={xOf(f.frequency)} y={yOf(clamp(f.gain, -36, 18)) + 2.6} text-anchor="middle">{i + 1}</text>
            </g>{/each}{/if}
      </svg>
    </section>
    {#if draft.mode === 'parametric'}<div class="parametric" aria-label="Parametric filters">
        <label class="pf-preamp">
          Preamp <input
            type="number"
            min="-24"
            max="12"
            step=".1"
            value={draft.preamp}
            aria-label="Preamp gain in dB"
            onchange={(e) => {
              if (e.currentTarget.value !== '') preamp(e.currentTarget.valueAsNumber);
            }}
          /> dB
        </label>
        <div class="chips" role="tablist" aria-label="Filters">
          {#each draft.filters as f, i}<button
              role="tab"
              aria-selected={i === si}
              class:on={i === si}
              class:unavailable={f.frequency >= view.sampleRate / 2}
              onclick={() => (sel = i)}
            >
              <b>{i + 1}</b>{hz(f.frequency)} Hz<span>{db(f.gain)}</span>
            </button>{/each}<button
            class="add"
            disabled={draft.filters.length >= 16}
            title="Add filter"
            aria-label="Add filter"
            onclick={() => addFilter()}
          >
            + Add
          </button>
        </div>
        {#if !draft.filters.length}<p class="hint">
            Click the graph to place a filter, then drag it: left/right for frequency, up/down for gain, scroll for Q.
            Or paste an AutoEQ profile.
          </p>
        {:else}{@const f = draft.filters[si]}
          <div class="pf" class:unavailable={f.frequency >= view.sampleRate / 2}>
            <div class="segmented kind" role="radiogroup" aria-label={`Filter ${si + 1} type`}>
              {#each kinds as k}<button
                  role="radio"
                  aria-checked={f.kind === k.value}
                  class:on={f.kind === k.value}
                  onclick={() => setFilter(si, { kind: k.value })}
                >
                  {k.label}
                </button>{/each}
            </div>
            <label>
              <span>Frequency</span>
              <i>
                <input
                  type="number"
                  min="20"
                  max="20000"
                  step="1"
                  value={f.frequency}
                  aria-label={`Filter ${si + 1} frequency in Hz`}
                  onchange={(e) => setFilter(si, { frequency: clamp(e.currentTarget.valueAsNumber, 20, 20000) })}
                />Hz
              </i>
            </label>
            <label>
              <span>Gain</span>
              <i>
                <input
                  type="number"
                  min="-20"
                  max="20"
                  step=".1"
                  value={f.gain}
                  aria-label={`Filter ${si + 1} gain in dB`}
                  onchange={(e) => setFilter(si, { gain: clamp(e.currentTarget.valueAsNumber, -20, 20) })}
                />dB
              </i>
            </label>
            <label>
              <span>Q</span>
              <i>
                <input
                  type="number"
                  min="0.1"
                  max="10"
                  step=".01"
                  value={f.q}
                  aria-label={`Filter ${si + 1} Q`}
                  onchange={(e) => setFilter(si, { q: clamp(e.currentTarget.valueAsNumber, 0.1, 10) })}
                />
              </i>
            </label>
            <button class="quiet remove" aria-label={`Remove filter ${si + 1}`} onclick={() => removeFilter(si)}>
              Remove
            </button>
          </div>
          <p class="hint">
            Drag a handle on the graph · scroll over it for Q · arrow keys nudge · click empty space to add.
          </p>
        {/if}
      </div>{:else}
      <div class="eq-faders">
        <div class="band preamp-band">
          <input
            class="band-value"
            type="number"
            min="-24"
            max="12"
            step=".1"
            value={draft.preamp}
            aria-label="Preamp gain in dB"
            oninput={(e) => {
              if (e.currentTarget.value !== '') preamp(e.currentTarget.valueAsNumber);
            }}
          />
          <div class="fader">
            <span class="center-tick"></span><input
              id="eq-preamp"
              class="preamp-slider"
              aria-label="Equalizer preamp"
              aria-valuetext={`${db(draft.preamp)} dB`}
              type="range"
              min="-24"
              max="12"
              step=".1"
              value={draft.preamp}
              oninput={(e) => preamp(e.currentTarget.valueAsNumber)}
              ondblclick={() => preamp(0)}
            />
          </div>
          <label class="frequency" for="eq-preamp">Preamp</label>
        </div>
        <div class="bands" aria-label="Ten equalizer bands">
          {#each frequencies as label, i}<div class="band" class:unavailable={centers[i] >= view.sampleRate / 2}>
              <input
                class="band-value"
                type="number"
                min="-12"
                max="12"
                step=".1"
                value={draft.bands[i]}
                aria-label={`${label} Hz gain in dB`}
                oninput={(e) => {
                  if (e.currentTarget.value !== '') band(i, e.currentTarget.valueAsNumber);
                }}
                disabled={centers[i] >= view.sampleRate / 2}
              />
              <div class="fader">
                <span class="center-tick"></span><input
                  class="band-slider"
                  aria-label={`${label} Hz equalizer band`}
                  aria-valuetext={`${db(draft.bands[i])} dB`}
                  type="range"
                  min="-12"
                  max="12"
                  step=".1"
                  value={draft.bands[i]}
                  style={`--band-fill:${((draft.bands[i] + 12) / 24) * 100}%`}
                  oninput={(e) => band(i, e.currentTarget.valueAsNumber)}
                  ondblclick={() => band(i, 0)}
                  disabled={centers[i] >= view.sampleRate / 2}
                />
              </div>
              <span class="frequency">{label}</span>
            </div>{/each}
        </div>
      </div>{/if}
    <div class="headroom">
      <label>
        <input
          aria-label="Automatic EQ headroom"
          type="checkbox"
          role="switch"
          checked={draft.autoHeadroom}
          onchange={(e) => change({ autoHeadroom: e.currentTarget.checked })}
        />Auto headroom
      </label><span class="effective-preamp">
        {draft.enabled ? 'Applied' : 'When enabled'}
        {db(view.effectivePreamp)} dB
      </span>
    </div>
    {#if !draft.autoHeadroom && view.peakDb + view.effectivePreamp > 0.01}<p class="warning" role="status">
        This curve can clip. Lower the preamp or enable Auto headroom.
      </p>{/if}
    {#if view.sampleRate < 40000}<p class="hint">
        Filters at or above the source’s Nyquist frequency are inactive.
      </p>{/if}
    <footer>
      <span class="signal">
        <span class:live={draft.enabled}></span>{view.sourceActive ? '' : 'Response at '}{(
          view.sampleRate / 1000
        ).toLocaleString(undefined, { maximumFractionDigits: 1 })} kHz{draft.enabled
          ? ' · 64-bit filters'
          : ' · Bypassed'}
      </span><span role="status">{sending ? 'Applying…' : error ? 'Change not applied' : 'Saved automatically'}</span>
    </footer>
  {:else}<p class="loading" role="status">Loading…</p>{/if}
  {#if error}<div class="eq-error" role="alert">
      {error}
      <div>
        <button
          onclick={() => {
            if (draft) change({ ...draft });
            else
              void invoke<EqView>('equalizer_action', { action: { kind: 'status' } })
                .then((next) => {
                  accept(next);
                  error = '';
                })
                .catch((e) => (error = message(e)));
          }}
        >
          Retry
        </button><button class="quiet" onclick={onclose}>Close</button>
      </div>
    </div>{/if}
</dialog>

<style>
  .equalizer {
    box-sizing: border-box;
    width: min(640px, calc(100vw / var(--font-scale, 1) - 24px));
    max-height: calc(100vh / var(--font-scale, 1) - 24px);
    padding: 14px 18px 12px;
    border: 1px solid var(--line);
    border-radius: 14px;
    background: var(--panel);
    color: var(--ink);
    box-shadow: 0 20px 70px #0006;
    overflow: auto;
    overscroll-behavior: contain;
  }
  .equalizer::backdrop {
    background: #0b0919a6;
    backdrop-filter: blur(6px);
  }
  header,
  .header-actions,
  .preset-row,
  .preset-actions,
  .headroom,
  footer {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  header {
    justify-content: space-between;
    margin-bottom: 12px;
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 15px;
    font-weight: 600;
    letter-spacing: -0.2px;
    margin: 0;
  }
  h2 :global(svg) {
    color: var(--accent);
  }
  button {
    font: inherit;
    font-size: 11px;
    color: var(--ink);
    padding: 6px 10px;
    border: 1px solid var(--line);
    background: var(--field);
    border-radius: 6px;
    cursor: pointer;
    white-space: nowrap;
  }
  button:hover:not(:disabled) {
    border-color: var(--muted);
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .quiet {
    background: transparent;
    color: var(--muted);
    border-color: transparent;
  }
  .close {
    font-size: 18px;
    line-height: 1;
    width: 26px;
    height: 26px;
    padding: 0;
    background: transparent;
    border: 0;
    color: var(--muted);
  }
  .power {
    display: flex;
    align-items: center;
    gap: 6px;
    border-radius: 20px;
    min-width: 56px;
    justify-content: center;
  }
  .power > span {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--muted);
  }
  .power.enabled {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    color: var(--accent);
    border-color: color-mix(in srgb, var(--accent) 35%, var(--line));
  }
  .power.enabled > span {
    background: var(--accent);
  }
  .preset-row {
    margin-bottom: 10px;
  }
  .preset-actions {
    gap: 2px;
    flex-shrink: 0;
  }
  select,
  .save-preset input {
    background: var(--field);
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 6px 10px;
    font: inherit;
    font-size: 12px;
    color: var(--ink);
    min-width: 0;
  }
  select {
    flex: 1;
    text-overflow: ellipsis;
  }
  .save-preset {
    display: flex;
    gap: 6px;
    margin-bottom: 10px;
  }
  .save-preset input {
    flex: 1;
  }
  .response {
    background: color-mix(in srgb, var(--field) 55%, transparent);
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 6px 8px 2px;
    margin-bottom: 10px;
  }
  .response svg {
    display: block;
    width: 100%;
    max-height: 110px;
    overflow: visible;
  }
  svg line {
    stroke: var(--line);
    stroke-width: 0.65;
    stroke-dasharray: 3 5;
  }
  svg line.zero {
    stroke: var(--muted);
    stroke-dasharray: none;
    opacity: 0.4;
  }
  svg line.vertical {
    opacity: 0.5;
  }
  svg text {
    fill: var(--muted);
    font-size: 8px;
  }
  .curve {
    fill: none;
    stroke: var(--accent);
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .bypassed .curve {
    stroke: var(--muted);
    stroke-dasharray: 4 4;
    opacity: 0.7;
  }
  .eq-faders {
    display: grid;
    grid-template-columns: 48px minmax(0, 1fr);
    gap: 8px;
  }
  .preamp-band {
    align-self: start;
    padding-right: 8px;
    border-right: 1px solid var(--line);
  }
  .preamp-band .center-tick {
    top: 33.333333%;
  }
  .bands {
    display: grid;
    grid-template-columns: repeat(10, minmax(0, 1fr));
    gap: 4px;
    min-width: 0;
  }
  .band {
    display: flex;
    flex-direction: column;
    align-items: center;
    min-width: 0;
    gap: 4px;
  }
  .band-value {
    width: 100%;
    max-width: 44px;
    min-width: 0;
    padding: 3px 0;
    border: 1px solid transparent;
    background: transparent;
    color: var(--ink);
    border-radius: 5px;
    font-family: inherit;
    font-size: 10px;
    text-align: center;
    font-variant-numeric: tabular-nums;
    appearance: textfield;
  }
  .band-value::-webkit-inner-spin-button {
    appearance: none;
  }
  .band-value:hover,
  .band-value:focus {
    border-color: var(--line);
    background: var(--field);
  }
  .fader {
    height: 110px;
    position: relative;
    display: grid;
    place-items: center;
    width: 100%;
  }
  .band input:is(.band-slider, .preamp-slider) {
    writing-mode: vertical-lr;
    direction: rtl;
    width: 22px;
    height: 110px;
    margin: 0;
    position: relative;
    z-index: 1;
  }
  :is(.band-slider, .preamp-slider)::-webkit-slider-runnable-track {
    width: 3px;
    height: 100%;
    background: linear-gradient(to top, var(--line) 0 50%, color-mix(in srgb, var(--accent) 38%, var(--line)) 50% 100%);
  }
  :is(.band-slider, .preamp-slider)::-webkit-slider-thumb {
    width: 18px;
    height: 8px;
    margin: 0 0 0 -7.5px;
    border-radius: 3px;
    background: var(--ink);
    box-shadow: 0 1px 5px #0004;
  }
  :is(.band-slider, .preamp-slider):hover::-webkit-slider-thumb {
    background: var(--accent);
    box-shadow: 0 0 0 4px color-mix(in srgb, var(--accent) 12%, transparent);
  }
  .preamp-slider::-webkit-slider-runnable-track {
    background: linear-gradient(
      to top,
      var(--line) 0 66.666667%,
      color-mix(in srgb, var(--accent) 38%, var(--line)) 66.666667% 100%
    );
  }
  .center-tick {
    position: absolute;
    left: calc(50% - 10px);
    right: calc(50% - 10px);
    height: 1px;
    top: 50%;
    background: var(--line);
  }
  .frequency {
    font-size: 10px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .unavailable {
    opacity: 0.35;
  }
  .headroom {
    justify-content: space-between;
    margin-top: 10px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
  }
  .headroom label {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
    cursor: pointer;
  }
  .headroom input {
    margin: 0;
  }
  .effective-preamp {
    font-size: 10px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .hint,
  .warning {
    font-size: 10px;
    line-height: 1.5;
    margin: 6px 0 0;
    color: var(--muted);
  }
  .warning {
    color: var(--error);
  }
  footer {
    justify-content: space-between;
    margin-top: 10px;
    font-size: 10px;
    color: var(--muted);
  }
  .signal {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .signal > span {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--muted);
  }
  .signal > span.live {
    background: var(--accent);
  }
  .eq-error {
    font-size: 12px;
    color: var(--error);
    line-height: 1.5;
    padding: 10px 0 0;
  }
  .eq-error > div {
    display: flex;
    gap: 6px;
    margin-top: 6px;
  }
  .loading {
    color: var(--muted);
    font-size: 12px;
    margin: 24px 0;
  }
  .mode-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 10px;
  }
  .segmented {
    display: inline-flex;
    padding: 2px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--field);
  }
  .segmented button {
    border: 0;
    border-radius: 6px;
    padding: 4px 12px;
    font-size: 11px;
    background: transparent;
    color: var(--muted);
  }
  .segmented button.on {
    background: var(--panel);
    color: var(--ink);
    box-shadow: 0 1px 3px #0002;
  }
  .import {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-bottom: 10px;
  }
  .import textarea {
    font:
      11px/1.5 Consolas,
      monospace;
    background: var(--field);
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 6px 8px;
    color: var(--ink);
    resize: vertical;
  }
  .import div {
    display: flex;
    gap: 6px;
  }
  .parametric {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .pf-preamp {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    align-self: flex-end;
    font-size: 11px;
    color: var(--muted);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .chips button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 9px;
    border-radius: 20px;
    font-variant-numeric: tabular-nums;
  }
  .chips button b {
    display: grid;
    place-items: center;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    font-size: 9px;
    background: var(--line);
  }
  .chips button span {
    color: var(--muted);
  }
  .chips button.on {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }
  .chips button.on b {
    background: var(--accent);
    color: var(--panel);
  }
  .chips .add {
    border-style: dashed;
    color: var(--muted);
    background: transparent;
  }
  .pf {
    display: grid;
    grid-template-columns: auto repeat(3, minmax(0, 1fr)) auto;
    gap: 10px;
    align-items: end;
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: color-mix(in srgb, var(--field) 45%, transparent);
  }
  .pf label {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 10px;
    color: var(--muted);
  }
  .pf label i {
    display: flex;
    align-items: center;
    gap: 4px;
    font-style: normal;
    font-size: 11px;
  }
  .pf .kind {
    align-self: end;
  }
  .parametric input {
    width: 100%;
    min-width: 0;
    box-sizing: border-box;
    background: var(--field);
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 5px 6px;
    font: inherit;
    font-size: 12px;
    color: var(--ink);
    font-variant-numeric: tabular-nums;
  }
  .pf-preamp input {
    width: 72px;
  }
  .response svg.interactive {
    max-height: 190px;
    cursor: crosshair;
    touch-action: none;
  }
  .node {
    cursor: grab;
    outline: none;
  }
  .node:active {
    cursor: grabbing;
  }
  .node circle {
    fill: var(--panel);
    stroke: var(--accent);
    stroke-width: 1.5;
  }
  .node circle.hit {
    fill: transparent;
    stroke: none;
  }
  .node.on circle:not(.hit),
  .node:focus-visible circle:not(.hit) {
    fill: var(--accent);
  }
  .node:hover circle:not(.hit) {
    stroke-width: 2.5;
  }
  .node text {
    fill: var(--ink);
    font-size: 6px;
    font-weight: 600;
    pointer-events: none;
  }
  .node.on text {
    fill: var(--panel);
  }
  @media (max-width: 560px) {
    .pf {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
    .pf .kind {
      grid-column: 1 / -1;
      justify-self: start;
    }
    .pf .remove {
      grid-column: 1 / -1;
    }
  }
  @media (max-width: 560px) {
    .equalizer {
      padding: 12px 12px 10px;
      border-radius: 10px;
    }
    .preset-row {
      flex-wrap: wrap;
    }
    .preset-actions {
      width: 100%;
      justify-content: flex-end;
    }
    .bands {
      grid-template-columns: repeat(5, minmax(0, 1fr));
      gap: 12px 6px;
    }
    .fader,
    .band input:is(.band-slider, .preamp-slider) {
      height: 76px;
    }
    .eq-faders {
      grid-template-columns: 40px minmax(0, 1fr);
    }
    .preamp-band {
      align-self: stretch;
      padding-right: 6px;
    }
    .preamp-band .fader {
      flex: 1;
    }
    .preamp-band input.preamp-slider {
      height: 100%;
    }
    footer {
      flex-wrap: wrap;
    }
  }
</style>
