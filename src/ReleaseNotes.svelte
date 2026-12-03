<script lang="ts">
  import { untrack } from 'svelte';
  import { blocks, bundledReleases, compareVersions, type Block, type Release } from './lib/changelog';

  // Release notes: the version on offer (notes from the update server) above a quiet timeline of every
  // release this build knows, from its bundled CHANGELOG. Each entry opens in place.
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

  const PAGE = 4;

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
  <header>
    <h3>Release notes</h3>
    {#if updatedFrom}<span class="since">New since {updatedFrom}</span>{/if}
  </header>
  <ol>
    {#each visible as release (release.version)}
      {@const open = opened.has(release.version)}
      {@const upcoming = release === offered}
      <li class:open class:upcoming>
        <button
          class="head"
          aria-expanded={open}
          aria-controls={`notes-${release.version}`}
          onclick={() => toggle(release.version)}
        >
          <span class="mark" aria-hidden="true"></span>
          <span class="version">{release.version}</span>
          {#if upcoming}<span class="tag accent">Available</span>
          {:else if release.version === current}<span class="tag">Installed</span>{/if}
          {#if isNew(release.version)}<span class="tag accent">New</span>{/if}
          <span class="meta">
            {when(release.date)}{#if release.changes}<span class="count">
                {release.changes}
                {release.changes === 1 ? 'change' : 'changes'}
              </span>{/if}
          </span>
          <svg class="chevron" viewBox="0 0 24 24" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>
        </button>
        {#if open}<div class="body" id={`notes-${release.version}`}>{@render body(release.blocks)}</div>{/if}
      </li>
    {/each}
  </ol>
  {#if releases.length > visible.length}<button class="more" onclick={() => (showAll = true)}>
      Show {releases.length - visible.length} older {releases.length - visible.length === 1 ? 'release' : 'releases'}
    </button>{:else if showAll && releases.length > PAGE}<button class="more" onclick={() => (showAll = false)}>
      Show fewer
    </button>{/if}
</section>

<style>
  .release-notes {
    padding: 22px 0 8px;
    border-top: 1px solid var(--line);
  }
  header {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    margin: 0 0 10px;
  }
  h3 {
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--muted);
    margin: 0;
  }
  .since {
    font-size: 11px;
    color: var(--accent);
  }
  ol {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    position: relative;
  }
  /* The thread joining the releases, behind their marks. */
  li::before {
    content: '';
    position: absolute;
    left: 15px;
    top: 0;
    bottom: 0;
    width: 1px;
    background: var(--line);
  }
  li:first-child::before {
    top: 20px;
  }
  li:last-child::before {
    bottom: calc(100% - 20px);
  }
  li:only-child::before {
    display: none;
  }
  .head {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 10px 8px 10px 10px;
    border: 0;
    border-radius: 8px;
    background: none;
    color: var(--ink);
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: background 0.2s;
  }
  .head:hover {
    background: color-mix(in srgb, var(--panel) 70%, transparent);
  }
  .head:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .mark {
    box-sizing: border-box;
    flex: none;
    width: 11px;
    height: 11px;
    border-radius: 50%;
    border: 2px solid var(--line);
    background: var(--canvas);
    transition:
      border-color 0.3s,
      background 0.3s;
  }
  .open .mark {
    border-color: var(--accent);
  }
  .upcoming .mark {
    border-color: var(--accent);
    background: var(--accent);
  }
  .version {
    font-size: 13px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  .tag {
    padding: 1px 7px;
    border: 1px solid var(--line);
    border-radius: 999px;
    font-size: 10px;
    letter-spacing: 0.03em;
    color: var(--muted);
  }
  .tag.accent {
    border-color: color-mix(in srgb, var(--accent) 50%, transparent);
    color: var(--accent);
  }
  .meta {
    display: flex;
    gap: 10px;
    margin-left: auto;
    font-size: 11px;
    color: var(--muted);
    white-space: nowrap;
  }
  .count::before {
    content: '·';
    margin-right: 10px;
  }
  .chevron {
    flex: none;
    width: 14px;
    height: 14px;
    fill: none;
    stroke: var(--muted);
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: transform 0.25s cubic-bezier(0.22, 1, 0.36, 1);
  }
  .open .chevron {
    transform: rotate(90deg);
  }
  .body {
    padding: 2px 12px 14px 31px;
    max-width: 620px;
    animation: reveal 0.3s cubic-bezier(0.22, 1, 0.36, 1);
  }
  @keyframes reveal {
    from {
      opacity: 0;
      transform: translateY(-3px);
    }
  }
  .body p,
  .body h4 {
    font-size: 12px;
    line-height: 1.65;
    margin: 0 0 5px;
    overflow-wrap: anywhere;
  }
  .body p {
    color: var(--muted);
  }
  .body p.item {
    position: relative;
    padding-left: 14px;
    color: var(--ink);
  }
  .body p.item::before {
    content: '';
    position: absolute;
    left: 1px;
    top: 0.72em;
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--accent) 70%, var(--muted));
  }
  .body h4 {
    margin-top: 12px;
    font-weight: 600;
    font-size: 11px;
    letter-spacing: 0.04em;
    text-transform: uppercase;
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
    margin: 6px 0 0 31px;
    padding: 4px 0;
    border: 0;
    background: none;
    color: var(--accent);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .more:hover {
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  .more:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
    border-radius: 4px;
  }
  @media (prefers-reduced-motion: reduce) {
    .body {
      animation: none;
    }
    .chevron,
    .mark,
    .head {
      transition: none;
    }
  }
</style>
