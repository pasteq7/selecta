<script lang="ts">
  import type { UpdateStatus } from './lib/updates';

  // The path an update takes, as four quiet steps on one line: found, downloaded, prepared (verified,
  // unpacked and the library backed up), restarted. The line fills as each step completes.
  let { status, restarting = false }: { status: UpdateStatus; restarting?: boolean } = $props();

  const STEPS = ['Found', 'Download', 'Prepare', 'Restart'];

  const percent = $derived(status.total ? Math.min(100, Math.floor((status.downloaded * 100) / status.total)) : null);
  /** Steps finished, and how far along the line toward the next one (0–1). */
  const done = $derived(restarting ? 3 : status.phase === 'ready' ? 3 : status.phase === 'preparing' ? 2 : 1);
  const active = $derived(restarting || status.phase === 'downloading' || status.phase === 'preparing');
  const fill = $derived.by(() => {
    if (restarting) return 1;
    if (status.phase === 'downloading') return (percent ?? 4) / 100 / 3;
    if (status.phase === 'preparing') return 1 / 3 + 0.6 / 3;
    return (done - 1) / 3;
  });
  const mb = (bytes: number) => (bytes / 1048576).toFixed(1);
  const detail = $derived.by(() => {
    if (restarting) return 'Restarting. Selecta closes and opens again in a few seconds.';
    switch (status.phase) {
      case 'available':
        return 'Ready to download. Playback keeps going while it does.';
      case 'downloading':
        return status.total ? `Downloading · ${mb(status.downloaded)} of ${mb(status.total)} MB` : 'Downloading…';
      case 'preparing':
        return 'Verifying the download and backing up your library.';
      case 'ready':
        return 'Ready. It installs when you quit Selecta, or restart now.';
      default:
        return '';
    }
  });
</script>

<div class="progress" role="group" aria-label="Update progress">
  <div class="track" style:--fill={fill}>
    <div class="line"><span></span></div>
    {#each STEPS as label, i}<div
        class="step"
        class:done={i < done}
        class:current={i === done}
        class:working={i === done && active}
        style:--at={i / 3}
      >
        <span class="dot"></span>
        <span class="label">{label}</span>
      </div>{/each}
  </div>
  <p class="detail" role="status" aria-live="polite">
    {detail}{#if status.phase === 'downloading' && percent !== null}<span class="pct">{percent}%</span>{/if}
  </p>
</div>

<style>
  .progress {
    padding: 22px 6px 4px;
  }
  .track {
    position: relative;
    height: 40px;
    margin: 0 22px;
  }
  .line {
    position: absolute;
    top: 5px;
    left: 0;
    right: 0;
    height: 2px;
    border-radius: 2px;
    background: var(--line);
    overflow: hidden;
  }
  .line span {
    display: block;
    height: 100%;
    width: calc(var(--fill) * 100%);
    background: var(--accent);
    border-radius: inherit;
    transition: width 0.6s cubic-bezier(0.22, 1, 0.36, 1);
  }
  .step {
    position: absolute;
    top: 0;
    left: calc(var(--at) * 100%);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 9px;
    transform: translateX(-50%);
  }
  .dot {
    box-sizing: border-box;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    border: 2px solid var(--line);
    background: var(--canvas);
    transition:
      background 0.4s,
      border-color 0.4s,
      box-shadow 0.4s;
  }
  .label {
    font-size: 11px;
    letter-spacing: 0.02em;
    color: var(--muted);
    white-space: nowrap;
    transition: color 0.4s;
  }
  .done .dot {
    border-color: var(--accent);
    background: var(--accent);
  }
  .current .dot {
    border-color: var(--accent);
  }
  .current .label,
  .done .label {
    color: var(--ink);
  }
  .working .dot {
    animation: breathe 2.4s ease-in-out infinite;
  }
  @keyframes breathe {
    0%,
    100% {
      box-shadow: 0 0 0 0 color-mix(in srgb, var(--accent) 45%, transparent);
    }
    50% {
      box-shadow: 0 0 0 6px color-mix(in srgb, var(--accent) 0%, transparent);
    }
  }
  .detail {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    margin: 8px 0 0;
    font-size: 12px;
    line-height: 1.6;
    color: var(--muted);
  }
  .pct {
    font-variant-numeric: tabular-nums;
    color: var(--ink);
  }
  @media (prefers-reduced-motion: reduce) {
    .line span,
    .dot,
    .label {
      transition: none;
    }
    .working .dot {
      animation: none;
      box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 30%, transparent);
    }
  }
</style>
