<script lang="ts">
  import type { DiscoveryJob, DiscoveryRecord } from './lib/discovery';

  // Preview lookup, told calmly: one dot per find (found, none, being looked up now, waiting), a line saying
  // which phase it is in and where it is looking, and a quiet reason when a phase is slow. Then a summary.
  let {
    records,
    busy,
    job,
    playable,
  }: {
    records: DiscoveryRecord[];
    busy: boolean;
    /** The running catalog job, for the record being looked up now and the slower search queue. */
    job: DiscoveryJob | null;
    playable: (r: DiscoveryRecord) => boolean;
  } = $props();

  type Dot = 'found' | 'none' | 'failed' | 'now' | 'deeper' | 'waiting';
  const deeper = $derived(new Set(job?.deeper ?? []));
  const dot = (r: DiscoveryRecord): Dot => {
    if (busy && r.id === job?.current) return 'now';
    if (busy && deeper.has(r.id)) return 'deeper';
    if (busy && !r.catalog.checkedAt) return 'waiting';
    if (r.catalog.status === 'error') return busy ? 'waiting' : 'failed';
    return playable(r) ? 'found' : 'none';
  };
  const dots = $derived(records.map((r) => [r, dot(r)] as const));
  const count = (kind: Dot) => dots.filter(([, d]) => d === kind).length;
  const settled = $derived(count('found') + count('none') + count('failed'));
  const current = $derived(records.find((r) => r.id === job?.current));
  const searchingFurther = $derived(busy && !!current && deeper.has(current.id));
  const where = $derived.by(() => {
    const source = job?.source ?? '';
    if (!source) return '';
    if (source.startsWith('Deezer, same artist')) return 'a clip by the same artist';
    return source;
  });
  const hint = $derived(
    searchingFurther
      ? 'Rarer releases aren’t on Deezer or Apple Music, so other stores are tried one at a time.'
      : where.startsWith('Apple Music')
        ? 'Finds that aren’t on Deezer are asked of Apple Music, which answers slowly: a few seconds each.'
        : ''
  );
  // The lookup hops between Deezer and Apple Music find by find, so a live hint would blink on and off
  // and push the results below up and down. Once shown, it stays until the lookup ends.
  let shownHint = $state('');
  $effect(() => {
    if (!busy) shownHint = '';
    else if (hint) shownHint = hint;
  });
  const covers = $derived(records.filter((r) => r.catalog.artwork).length);
  const LABEL: Record<Dot, string> = {
    found: 'preview found',
    none: 'no preview',
    failed: 'lookup failed',
    now: 'looking now',
    deeper: 'waiting to search other stores',
    waiting: 'waiting',
  };
</script>

<div class="catalog-progress" class:done={!busy} role="status" aria-live="polite">
  <span class="dots" aria-hidden="true">
    {#each dots as [r, d] (r.id)}<i class={d} title={`${r.candidate.title} — ${LABEL[d]}`}></i>{/each}
  </span>
  <span class="text">
    {#if !busy}<span class="lead">{count('found')} {count('found') === 1 ? 'preview' : 'previews'}</span><span
        class="soft"
      >
        · {covers}
        {covers === 1 ? 'cover' : 'covers'}{#if count('none')}
          · {count('none')} without preview{/if}{#if count('failed')}
          · {count('failed')} failed{/if}
      </span>{:else if searchingFurther}<span class="lead">Searching further</span><span class="soft">
        · {deeper.size} left
      </span>{:else}<span class="lead">Finding previews</span><span class="soft">
        · {Math.min(records.length, settled + deeper.size)} of {records.length}
      </span>{/if}{#if busy && current}<span class="now">
        {current.candidate.title}{#if where}<span class="soft"> — {where}</span>{/if}
      </span>{/if}
  </span>
  {#if busy && shownHint}<small class="hint" title={shownHint}>{shownHint}</small>{/if}
</div>

<style>
  .catalog-progress {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
    column-gap: 14px;
    row-gap: 2px;
    font-size: 12px;
    color: var(--muted);
    padding: 8px 2px;
    animation: appear 0.4s ease-out;
  }
  .dots {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    max-width: 180px;
  }
  .dots i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--muted) 22%, transparent);
    transition:
      background 0.6s ease,
      box-shadow 0.6s ease,
      opacity 0.6s ease;
  }
  .dots .found {
    background: var(--accent);
  }
  .dots .none {
    background: transparent;
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--muted) 60%, transparent);
  }
  .dots .failed {
    background: transparent;
    box-shadow: inset 0 0 0 1px var(--error);
  }
  .dots .deeper {
    background: transparent;
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--muted) 35%, transparent);
  }
  .dots .now {
    background: var(--ink);
    animation: breathe 1.8s ease-in-out infinite;
  }
  /* One line whatever the current find is called, so its height never changes mid-lookup. */
  .text {
    display: flex;
    align-items: baseline;
    gap: 0 12px;
    min-width: 0;
    white-space: nowrap;
  }
  .lead,
  .text > .soft {
    flex: none;
  }
  .lead {
    color: var(--ink);
  }
  .soft {
    color: var(--muted);
  }
  .now {
    flex: 1 1 0;
    min-width: 0;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: color-mix(in srgb, var(--ink) 70%, transparent);
    animation: appear 0.4s ease-out;
  }
  .hint {
    grid-column: 2;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 11px;
    color: color-mix(in srgb, var(--muted) 80%, transparent);
    animation: appear 0.6s ease-out;
  }
  .done .dots i {
    opacity: 0.85;
  }
  @keyframes breathe {
    50% {
      opacity: 0.25;
    }
  }
  @keyframes appear {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .catalog-progress,
    .now,
    .hint,
    .dots .now {
      animation: none;
    }
  }
</style>
