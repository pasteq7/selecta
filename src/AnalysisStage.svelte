<script lang="ts">
  import type { Stage } from './lib/analysis';
  // One kind of background analysis in Settings: its switch, what it is for and how far it is.
  let { stage }: { stage: Stage } = $props();
  const stateText: Record<Stage['state'], string> = {
    done: 'Done',
    working: 'Working',
    queued: 'Next',
    paused: 'Paused',
    waiting: 'Waiting',
  };
  const percent = $derived(stage.total ? Math.min(100, (stage.done / stage.total) * 100) : 0);
  const n = (v: number) => v.toLocaleString();
</script>

<div class="stage" data-state={stage.state}>
  <label>
    <strong>{stage.label}</strong>
    <span class="pill">{stateText[stage.state]}</span>
    <input
      aria-label={stage.label}
      type="checkbox"
      role="switch"
      checked={!stage.paused}
      onchange={(e) => stage.toggle(!e.currentTarget.checked)}
    />
  </label>
  <p>{stage.about}</p>
  <div
    class="bar"
    role="progressbar"
    aria-label="{stage.label} progress"
    aria-valuemin="0"
    aria-valuemax={stage.total}
    aria-valuenow={stage.done}
  >
    <span style:width="{percent}%"></span>
  </div>
  <small>
    {n(stage.done)} / {n(stage.total)}{stage.unit ? ` ${stage.unit}` : ''}{stage.note ? ` · ${stage.note}` : ''}
  </small>
</div>

<style>
  .stage {
    padding: 12px 14px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--panel);
  }
  label {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
  }
  input {
    margin-left: auto;
    flex: none;
  }
  strong {
    font-weight: 500;
    font-size: 13px;
  }
  p,
  small {
    font-size: 12px;
    line-height: 1.6;
    color: var(--muted);
  }
  p {
    max-width: 480px;
    margin: 2px 0 10px;
  }
  small {
    display: block;
    margin-top: 6px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .pill {
    font-size: 11px;
    padding: 1px 8px;
    border-radius: 999px;
    color: var(--muted);
    background: var(--field);
  }
  [data-state='working'] .pill {
    color: var(--accent, var(--ink));
  }
  [data-state='working'] .pill::before {
    content: '';
    display: inline-block;
    width: 6px;
    height: 6px;
    margin-right: 6px;
    border-radius: 50%;
    background: currentColor;
    vertical-align: 1px;
    animation: pulse 1.6s ease-in-out infinite;
  }
  .bar {
    height: 4px;
    border-radius: 2px;
    background: var(--line);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent, var(--ink));
    transition: width 0.4s ease;
  }
  [data-state='paused'] .bar span,
  [data-state='queued'] .bar span,
  [data-state='waiting'] .bar span {
    opacity: 0.45;
  }
  @keyframes pulse {
    50% {
      opacity: 0.3;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    [data-state='working'] .pill::before {
      animation: none;
    }
  }
</style>
