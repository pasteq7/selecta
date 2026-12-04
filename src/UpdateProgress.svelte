<script lang="ts">
  import type { UpdateStatus } from './lib/updates';

  // The bar an update shows while it works: a measured bar with megabytes while it downloads, a moving bar while
  // it is verified and the library backed up, and while Selecta restarts.
  let { status, restarting = false }: { status: UpdateStatus; restarting?: boolean } = $props();

  const percent = $derived(
    status.phase === 'downloading' && status.total
      ? Math.min(100, Math.floor((status.downloaded * 100) / status.total))
      : null
  );
  const mb = (bytes: number) => (bytes / 1048576).toFixed(1);
  const label = $derived.by(() => {
    if (restarting) return 'Restarting Selecta…';
    if (status.phase === 'preparing') return 'Verifying the update and backing up your library…';
    if (status.total) return `${mb(status.downloaded)} MB of ${mb(status.total)} MB`;
    return status.downloaded ? `${mb(status.downloaded)} MB` : 'Starting download…';
  });
</script>

<div class="progress">
  <div
    class="bar"
    class:indeterminate={percent === null}
    role="progressbar"
    aria-label="Update progress"
    aria-valuemin={0}
    aria-valuemax={100}
    aria-valuenow={percent ?? undefined}
    aria-valuetext={label}
  >
    <span style:width={percent === null ? null : `${percent}%`}></span>
  </div>
  <p class="meta">
    <span>{label}</span>{#if percent !== null}<span class="pct">{percent}%</span>{/if}
  </p>
</div>

<style>
  .progress {
    margin-top: 16px;
  }
  .bar {
    position: relative;
    height: 6px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--ink) 10%, var(--field));
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--accent);
    transition: width 0.4s ease-out;
  }
  .indeterminate span {
    position: absolute;
    inset: 0 auto 0 0;
    width: 35%;
    animation: slide 1.3s ease-in-out infinite;
  }
  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(290%);
    }
  }
  .meta {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    margin: 8px 0 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--muted);
  }
  .pct {
    font-variant-numeric: tabular-nums;
    color: var(--ink);
  }
  @media (prefers-reduced-motion: reduce) {
    .bar span {
      transition: none;
    }
    .indeterminate span {
      animation: none;
      width: 100%;
      opacity: 0.5;
    }
  }
</style>
