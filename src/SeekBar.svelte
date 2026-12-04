<script lang="ts">
  // A playback position slider. The line, its fill and the thumb are drawn here and moved with
  // transforms on their own compositor layers, so the playhead glides smoothly. The browser's own
  // range thumb, drawn between pixels as it moves, looked like it was pulsing. An invisible range
  // input lies on top and stays the control: pointer, keyboard, focus and screen readers.
  let {
    value,
    max,
    disabled = false,
    thumb = 'dot',
    line = true,
    height = 18,
    oninput,
    onchange,
    onrelease,
  }: {
    /** Position in seconds. */
    value: number;
    max: number;
    disabled?: boolean;
    /** `dot`: always shown; `hover`: a dot shown while pointed at, focused or dragged; `bar`: a slim bar, likewise. */
    thumb?: 'dot' | 'hover' | 'bar';
    /** Draw the line and its fill (off when a waveform behind the slider shows them). */
    line?: boolean;
    height?: number;
    oninput: (seconds: number) => void;
    onchange: (seconds: number) => void;
    /** The pointer was released or the drag cancelled. */
    onrelease?: () => void;
  } = $props();
  const fraction = $derived(max > 0 ? Math.min(1, Math.max(0, value / max)) : 0);
</script>

<div class="seekbar {thumb}" class:disabled style:height={`${height}px`}>
  {#if line}<span class="line" aria-hidden="true">
      <span class="fill" style:transform={`scaleX(${fraction})`}></span>
    </span>{/if}
  <span class="rail" aria-hidden="true" style:transform={`translateX(${fraction * 100}%)`}>
    <span class="thumb"></span>
  </span>
  <input
    aria-label="Playback position"
    type="range"
    min="0"
    {max}
    step="any"
    {value}
    {disabled}
    oninput={(e) => oninput(Number(e.currentTarget.value))}
    onchange={(e) => onchange(Number(e.currentTarget.value))}
    onpointerup={onrelease}
    onpointercancel={onrelease}
  />
</div>

<style>
  .seekbar {
    --thumb: 12px;
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
  }
  .seekbar.bar {
    --thumb: 4px;
  }
  .line {
    position: absolute;
    left: 0;
    right: 0;
    top: 50%;
    height: 4px;
    margin-top: -2px;
    border-radius: 4px;
    overflow: hidden;
    background: var(--line);
    pointer-events: none;
  }
  .fill {
    position: absolute;
    inset: 0;
    background: var(--accent);
    transform-origin: left center;
    will-change: transform;
  }
  /* The thumb's centre travels the width less one thumb, as the range input's own does. */
  .rail {
    position: absolute;
    top: 0;
    bottom: 0;
    left: calc(var(--thumb) / 2);
    right: calc(var(--thumb) / 2);
    pointer-events: none;
    will-change: transform;
  }
  .thumb {
    position: absolute;
    top: 50%;
    left: -6px;
    width: 12px;
    height: 12px;
    margin-top: -6px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 0 1px #0001;
    transition:
      box-shadow 0.15s,
      opacity 0.15s,
      transform 0.12s;
  }
  .seekbar:hover:not(.disabled) .thumb {
    box-shadow: 0 0 0 4px color-mix(in srgb, var(--accent) 15%, transparent);
  }
  .bar .thumb {
    top: 0;
    left: -2px;
    width: 4px;
    height: 100%;
    margin-top: 0;
    border-radius: 2px;
  }
  /* Hidden until pointed at, focused or dragged. */
  .hover .thumb {
    transform: scale(0);
  }
  .bar .thumb {
    opacity: 0;
  }
  .hover:is(:hover, :has(input:focus-visible), :has(input:active)):not(.disabled) .thumb {
    transform: scale(1);
  }
  .bar:is(:hover, :has(input:focus-visible), :has(input:active)) .thumb {
    opacity: 1;
  }
  .seekbar input {
    position: relative;
    flex: 1;
    width: 100%;
    height: 100%;
    margin: 0;
  }
  .seekbar input::-webkit-slider-runnable-track {
    height: 100%;
    background: transparent;
  }
  .seekbar input::-webkit-slider-thumb {
    width: var(--thumb);
    height: 100%;
    margin-top: 0;
    opacity: 0;
  }
  .seekbar input:disabled {
    cursor: default;
  }
</style>
