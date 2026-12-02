<script lang="ts">
  import type { DiscoveryRecord } from './lib/discovery';

  // "Finding previews & covers" progress while catalog lookups run, then a short summary.
  let { records, busy }: { records: DiscoveryRecord[]; busy: boolean } = $props();
  const checked = $derived(records.filter((r) => r.catalog.checkedAt && r.catalog.status !== 'error').length);
  const failed = $derived(records.filter((r) => r.catalog.status === 'error').length);
  const covers = $derived(records.filter((r) => r.catalog.artwork).length);
  const previews = $derived(records.filter((r) => r.catalog.preview || r.catalog.previewProvider === 'YouTube').length);
</script>

<div class="catalog-progress" class:done={!busy} role="status" aria-live="polite">
  <span>
    {#if busy}Finding previews &amp; covers · {checked} / {records.length}{:else}{covers} covers · {previews} previews{#if failed}
        · {failed} failed{/if}{/if}
  </span>{#if busy}<i>
      <b style={`width:${Math.round((100 * checked) / records.length)}%`}></b>
    </i><em>You can browse while this finishes.</em>{/if}
</div>

<style>
  .catalog-progress {
    display: flex;
    align-items: center;
    gap: 12px;
    font-size: 12px;
    color: var(--muted);
    padding: 6px 2px;
    animation: appear 0.25s ease-out;
  }
  .catalog-progress i {
    flex: 0 1 180px;
    height: 3px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--muted) 25%, transparent);
    overflow: hidden;
  }
  .catalog-progress b {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 0.4s ease;
  }
  .catalog-progress em {
    font-style: normal;
    opacity: 0.7;
  }
  .catalog-progress.done {
    color: var(--ink);
  }
  @keyframes appear {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }
</style>
