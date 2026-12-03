<script lang="ts">
  import { untrack } from 'svelte';
  import { blocks, bundledReleases, compareVersions, type Block, type Release } from './lib/changelog';

  // Release notes: one quiet line that opens into the version on offer (notes from the update server) above
  // every release this build knows, from its bundled CHANGELOG. Each entry opens in place.
  let {
    current,
    incoming = null,
    updatedFrom = null,
  }: {
    current: string;
    /** A newer version the update server offers. */
    incoming?: { version: string; date: string | null; notes: string | null } | null;
    /** Set on the first start after an update: releases since this one are marked new. */
    updatedFrom?: string | null;
  } = $props();

  const PAGE = 3;

  let expanded = $state(false);

  const offered = $derived.by<Release | null>(() => {
    if (!incoming || bundledReleases.some((r) => r.version === incoming.version)) return null;
    const parsed = blocks((incoming.notes ?? '').split(/\r?\n/));
    return {
      version: incoming.version,
      date: incoming.date,
      blocks: parsed,
      changes: parsed.filter((b) => b.kind === 'item').length,
    };
  });
  const releases = $derived(offered ? [offered, ...bundledReleases] : bundledReleases);

  // The offered version opens by itself (also when a check finds one while this is open), else the installed one.
  let opened = $state<Set<string>>(new Set());
  let autoOpened = '';
  $effect(() => {
    const key = offered?.version ?? current;
    if (key === autoOpened) return;
    autoOpened = key;
    opened = new Set([...untrack(() => opened), key]);
  });
  let showAll = $state(false);
  const visible = $derived.by(() => {
    if (showAll) return releases;
    const installed = releases.findIndex((r) => r.version === current);
    return releases.slice(0, Math.max(PAGE, installed + 1));
  });

  function toggle(version: string) {
    const next = new Set(opened);
    if (next.has(version)) next.delete(version);
    else next.add(version);
    opened = next;
  }
  const isNew = (version: string) =>
    !!updatedFrom && compareVersions(version, updatedFrom) > 0 && compareVersions(version, current) <= 0;
  const when = (date: string | null) => {
    if (!date) return '';
    const parsed = new Date(`${date}T00:00:00`);
    return Number.isNaN(parsed.getTime())
      ? date
      : parsed.toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
  };
</script>

{#snippet body(list: Block[])}
  {#if list.length === 0}<p class="empty">No notes for this release.</p>{/if}
  {#each list as block}
    {#if block.kind === 'heading'}<h4>{block.text}</h4>
    {:else}<p class:item={block.kind === 'item'}>
        {#each block.parts as part}{#if part.code}<code>{part.text}</code>{:else if part.strong}<strong>
              {part.text}
            </strong>{:else}{part.text}{/if}{/each}
      </p>{/if}
  {/each}
{/snippet}

<section class="release-notes" aria-label="Release notes">
  <button class="toggle" aria-expanded={expanded} aria-controls="release-list" onclick={() => (expanded = !expanded)}>
    <span>Release notes</span>
    {#if offered}<span class="hint accent">{offered.version} available</span>
    {:else if updatedFrom}<span class="hint accent">New since {updatedFrom}</span>{/if}
    <svg class="chevron" viewBox="0 0 24 24" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>
  </button>
  {#if expanded}<div class="list" id="release-list">
      <ol>
        {#each visible as release (release.version)}
          {@const open = opened.has(release.version)}
          {@const upcoming = release === offered}
          <li class:open>
            <button
              class="head"
              aria-expanded={open}
              aria-controls={`notes-${release.version}`}
              onclick={() => toggle(release.version)}
            >
              <span class="version">{release.version}</span>
              {#if upcoming}<span class="tag accent">available</span>
              {:else if release.version === current}<span class="tag">installed</span>{/if}
              {#if isNew(release.version)}<span class="tag accent">new</span>{/if}
              <span class="date">{when(release.date)}</span>
            </button>
            {#if open}<div class="body" id={`notes-${release.version}`}>{@render body(release.blocks)}</div>{/if}
          </li>
        {/each}
      </ol>
      {#if releases.length > visible.length}<button class="more" onclick={() => (showAll = true)}>
          {releases.length - visible.length} older
        </button>{:else if showAll && releases.length > PAGE}<button class="more" onclick={() => (showAll = false)}>
          Fewer
        </button>{/if}
    </div>{/if}
</section>

<style>
  .release-notes {
    font-size: 12px;
  }
  button {
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }
  button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
    border-radius: 4px;
  }
  .toggle {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 4px 0;
    color: var(--muted);
    transition: color 0.2s;
  }
  .toggle:hover {
    color: var(--ink);
  }
  .hint {
    font-size: 11px;
  }
  .accent {
    color: var(--accent);
  }
  .chevron {
    flex: none;
    width: 12px;
    height: 12px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: transform 0.25s cubic-bezier(0.22, 1, 0.36, 1);
  }
  .toggle[aria-expanded='true'] .chevron {
    transform: rotate(90deg);
  }
  .list {
    margin-top: 4px;
    padding-left: 10px;
    border-left: 1px solid var(--line);
    max-width: 620px;
    animation: reveal 0.25s cubic-bezier(0.22, 1, 0.36, 1);
  }
  @keyframes reveal {
    from {
      opacity: 0;
      transform: translateY(-3px);
    }
  }
  ol {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .head {
    display: flex;
    align-items: baseline;
    gap: 8px;
    width: 100%;
    padding: 3px 0;
    text-align: left;
    color: var(--muted);
    transition: color 0.2s;
  }
  .head:hover,
  .open .head {
    color: var(--ink);
  }
  .version {
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  .tag {
    font-size: 11px;
    color: var(--muted);
  }
  .tag.accent {
    color: var(--accent);
  }
  .date {
    margin-left: auto;
    font-size: 11px;
    color: var(--muted);
    white-space: nowrap;
  }
  .body {
    padding: 2px 0 8px;
  }
  .body p,
  .body h4 {
    font-size: 12px;
    line-height: 1.55;
    margin: 0 0 3px;
    overflow-wrap: anywhere;
  }
  .body p {
    color: var(--muted);
  }
  .body p.item {
    position: relative;
    padding-left: 12px;
    color: var(--ink);
  }
  .body p.item::before {
    content: '–';
    position: absolute;
    left: 0;
    color: var(--muted);
  }
  .body h4 {
    margin-top: 8px;
    font-weight: 500;
    font-size: 11px;
    color: var(--muted);
  }
  .body strong {
    font-weight: 600;
  }
  .body code {
    padding: 0 4px;
    border-radius: 4px;
    background: var(--field);
    font-family: var(--mono, ui-monospace, monospace);
    font-size: 0.95em;
  }
  .empty {
    font-style: italic;
  }
  .more {
    padding: 3px 0;
    font-size: 11px;
    color: var(--muted);
  }
  .more:hover {
    color: var(--ink);
  }
  @media (prefers-reduced-motion: reduce) {
    .list {
      animation: none;
    }
    .chevron,
    .toggle,
    .head {
      transition: none;
    }
  }
</style>
