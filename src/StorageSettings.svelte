<script lang="ts">
  import { onMount } from 'svelte';
  import { slide } from 'svelte/transition';
  import { message } from './lib/types';
  import { showToast } from './lib/toast.svelte';
  import {
    formatBytes,
    storageAction,
    storageStatus,
    type StorageAction,
    type StoragePartId,
    type StorageStatus,
  } from './lib/storage';

  // Settings > Storage: how much the profile takes and what for, one limit for everything Selecta can
  // rebuild, and resets. Rust measures and does the work; a reset restarts Selecta, which finishes it.
  let status = $state<StorageStatus | null>(null);
  let error = $state('');
  let pending = $state(false);
  let copied = $state(false);
  /** The destructive action waiting for a second click. */
  let confirming = $state<'backups' | 'settings' | 'everything' | null>(null);
  let restarting = $state(false);

  onMount(() => {
    void storageStatus()
      .then((s) => (status = s))
      .catch((e) => (error = message(e)));
  });

  const PARTS: Record<StoragePartId, { label: string; about: string; color: string }> = {
    library: {
      label: 'Library',
      about: 'Your collection’s index, playlists, ratings and play history.',
      color: 'var(--accent)',
    },
    covers: {
      label: 'Cover art',
      about: 'Album covers found in your music or picked online, ready at grid sizes.',
      color: 'color-mix(in srgb, var(--accent) 60%, var(--panel))',
    },
    cache: {
      label: 'Cache',
      about: 'Preview clips, spectrum analysis and the window’s web cache. Rebuilt when needed.',
      color: 'color-mix(in srgb, var(--accent) 32%, var(--panel))',
    },
    backups: {
      label: 'Backups',
      about: 'Copies of your databases from before updates and resets.',
      color: 'color-mix(in srgb, var(--muted) 55%, var(--panel))',
    },
    other: {
      label: 'Other',
      about: 'Settings, fonts and the window’s own files.',
      color: 'color-mix(in srgb, var(--muted) 28%, var(--panel))',
    },
  };
  const LAYOUT = { installed: 'Installed', portable: 'Portable', custom: 'Custom folder' };
  /** Compacting is offered once it would give back at least this much. */
  const WORTH_COMPACTING = 1024 * 1024;

  async function run(action: StorageAction, done?: (before: StorageStatus, after: StorageStatus) => string) {
    if (pending || !status) return;
    pending = true;
    error = '';
    const before = status;
    try {
      status = await storageAction(action);
      const note = done?.(before, status);
      if (note) showToast(note, 'success');
      confirming = null;
    } catch (e) {
      error = message(e);
    } finally {
      pending = false;
    }
  }
  const freed = (before: StorageStatus, after: StorageStatus) => formatBytes(Math.max(0, before.total - after.total));

  async function copyPath() {
    if (!status) return;
    try {
      await navigator.clipboard.writeText(status.path);
      copied = true;
      setTimeout(() => (copied = false), 1600);
    } catch (e) {
      error = message(e);
    }
  }

  function reset(scope: 'settings' | 'everything') {
    restarting = true;
    // The window's saved state goes too; the next start also removes its files.
    try {
      localStorage.clear();
    } catch {
      // Not reachable: the next start clears it anyway.
    }
    void storageAction({ kind: 'reset', scope }).catch((e) => {
      restarting = false;
      error = message(e);
    });
  }

  const cache = $derived(status?.parts.find((p) => p.id === 'cache')?.bytes ?? 0);
  const describe = $derived(
    status ? status.parts.map((p) => `${PARTS[p.id].label} ${formatBytes(p.bytes)}`).join(', ') : ''
  );
</script>

<section class="storage-settings" aria-label="Storage settings">
  <h2>Storage</h2>
  {#if status}
    <div class="overview">
      <p class="figure">
        <span class="total">{formatBytes(status.total)}</span>
        <span class="caption">
          used by Selecta{status.free !== null ? ` · ${formatBytes(status.free)} free on this drive` : ''}
        </span>
      </p>
      <div class="bar" role="img" aria-label={describe}>
        {#each status.parts.filter((p) => p.bytes > 0) as part (part.id)}<span
            style:flex-grow={part.bytes}
            style:background={PARTS[part.id].color}
          ></span>{/each}
      </div>
      <div class="where">
        <span class="path" title={status.path}>{status.path}</span>
        <span class="badge">{LAYOUT[status.layout]}</span>
        <span class="spacer"></span>
        <button class="link" onclick={() => run({ kind: 'open' })}>Open folder</button>
        <button class="link" onclick={copyPath}>{copied ? 'Copied' : 'Copy path'}</button>
      </div>
    </div>
    {#if error}<p class="bad" role="alert">{error}</p>{/if}

    <div class="group">
      <h3>What takes space</h3>
      {#each status.parts as part (part.id)}
        <div class="row">
          <span class="dot" style:background={PARTS[part.id].color} aria-hidden="true"></span>
          <div class="words">
            <strong>{PARTS[part.id].label}</strong>
            <p>
              {PARTS[part.id].about}
              {#if part.id === 'library' && status.reclaimable >= WORTH_COMPACTING}Compacting frees {formatBytes(
                  status.reclaimable
                )}.{/if}
              {#if part.id === 'cache' && status.webCachePending}The web cache clears the next time Selecta starts.{/if}
            </p>
          </div>
          <span class="size">{formatBytes(part.bytes)}</span>
          <div class="act">
            {#if part.id === 'library' && status.reclaimable >= WORTH_COMPACTING}<button
                onclick={() => run({ kind: 'compact' }, (b, a) => `Library compacted. Freed ${freed(b, a)}.`)}
              >
                Compact
              </button>
            {:else if part.id === 'cache' && part.bytes > 0}<button
                onclick={() => run({ kind: 'clearCache' }, (b, a) => `Cache cleared. Freed ${freed(b, a)}.`)}
              >
                Clear
              </button>
            {:else if part.id === 'backups' && part.bytes > 0}
              {#if confirming === 'backups'}<button class="link" onclick={() => (confirming = null)}>
                  Cancel
                </button><button
                  class="danger"
                  onclick={() => run({ kind: 'removeBackups' }, (b, a) => `Backups removed. Freed ${freed(b, a)}.`)}
                >
                  Remove
                </button>
              {:else}<button onclick={() => (confirming = 'backups')}>Remove…</button>{/if}
            {/if}
          </div>
        </div>
      {/each}
    </div>

    <div class="group">
      <h3>Cache limit</h3>
      <div class="row limit">
        <div class="words">
          <p>
            Selecta keeps its cache under this size. The least recently used goes first, and comes back when it’s needed
            again.
          </p>
        </div>
        <div class="segmented" role="radiogroup" aria-label="Cache limit">
          {#each status.limits as bytes (bytes)}<button
              role="radio"
              aria-checked={status.cacheLimit === bytes}
              class:on={status.cacheLimit === bytes}
              onclick={() => status?.cacheLimit !== bytes && run({ kind: 'limit', bytes })}
            >
              {formatBytes(bytes)}
            </button>{/each}
        </div>
      </div>
      {#if cache > status.cacheLimit}<p class="note">
          The cache is above the limit now. It shrinks as Selecta works, and the web cache the next time it starts.
        </p>{/if}
    </div>

    <div class="group">
      <h3>Reset</h3>
      <div class="row">
        <div class="words">
          <strong>Reset settings</strong>
          <p>Settings, sign-ins and saved views go back to defaults. Your library, playlists and play history stay.</p>
        </div>
        <div class="act">
          {#if confirming !== 'settings'}<button onclick={() => (confirming = 'settings')}>Reset settings…</button>{/if}
        </div>
      </div>
      {#if confirming === 'settings'}<div class="confirm" transition:slide={{ duration: 180 }}>
          <p>
            Selecta restarts to finish. You’ll sign in to AI providers and ListenBrainz again. A copy of your settings
            is kept in Backups.
          </p>
          <div class="buttons">
            <button class="link" disabled={restarting} onclick={() => (confirming = null)}>Cancel</button>
            <button class="primary" disabled={restarting} onclick={() => reset('settings')}>
              {restarting ? 'Restarting…' : 'Reset and restart'}
            </button>
          </div>
        </div>{/if}
      <div class="row">
        <div class="words">
          <strong>Reset everything</strong>
          <p>Selecta starts over as if newly installed. Your music files aren’t touched.</p>
        </div>
        <div class="act">
          {#if confirming !== 'everything'}<button class="danger-quiet" onclick={() => (confirming = 'everything')}>
              Reset everything…
            </button>{/if}
        </div>
      </div>
      {#if confirming === 'everything'}<div class="confirm serious" transition:slide={{ duration: 180 }}>
          <p>
            Your library, playlists, play history, ratings, covers and settings are removed, and Selecta restarts. A
            copy of the databases is kept in Backups.
          </p>
          <div class="buttons">
            <button class="link" disabled={restarting} onclick={() => (confirming = null)}>Cancel</button>
            <button class="danger" disabled={restarting} onclick={() => reset('everything')}>
              {restarting ? 'Restarting…' : 'Reset everything and restart'}
            </button>
          </div>
        </div>{/if}
    </div>
  {:else if error}<p class="bad" role="alert">{error}</p>
  {:else}<p class="measuring">Measuring…</p>{/if}
</section>

<style>
  h2 {
    font-size: 22px;
    font-weight: 500;
    margin: 0 0 20px;
  }
  p {
    font-size: 12px;
    line-height: 1.6;
    color: var(--muted);
    margin: 3px 0 0;
  }
  .bad {
    color: var(--error);
    margin-top: 12px;
  }
  .measuring {
    margin: 0;
  }
  .overview {
    max-width: 720px;
  }
  .figure {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 4px 10px;
    margin: 0;
  }
  .total {
    font-size: 30px;
    font-weight: 400;
    letter-spacing: -0.03em;
    color: var(--ink);
    font-variant-numeric: tabular-nums;
  }
  .caption {
    font-size: 12px;
  }
  .bar {
    display: flex;
    gap: 2px;
    height: 6px;
    margin: 14px 0 12px;
    border-radius: 99px;
    overflow: hidden;
    background: var(--field);
  }
  .bar span {
    flex-basis: 0;
    min-width: 3px;
    transition: flex-grow 0.5s ease;
  }
  .where {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .path {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 11px;
    color: var(--muted);
    font-family: ui-monospace, 'Cascadia Mono', Consolas, monospace;
  }
  .badge {
    flex: none;
    padding: 1px 7px;
    border-radius: 99px;
    font-size: 10px;
    color: var(--muted);
    border: 1px solid var(--line);
  }
  .spacer {
    flex: 1;
  }
  .group {
    max-width: 720px;
    margin-top: 30px;
  }
  h3 {
    margin: 0 0 2px;
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 0;
    border-bottom: 1px solid var(--line);
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .words {
    flex: 1;
    min-width: 0;
    max-width: 480px;
  }
  strong {
    font-weight: 500;
    font-size: 13px;
  }
  .size {
    flex: none;
    margin-left: auto;
    font-size: 13px;
    color: var(--ink);
    font-variant-numeric: tabular-nums;
  }
  .act {
    flex: none;
    display: flex;
    justify-content: flex-end;
    gap: 6px;
    min-width: 150px;
  }
  /* Rows without a size keep their button at the right edge too. */
  .words + .act {
    margin-left: auto;
  }
  .limit {
    flex-wrap: wrap;
  }
  .segmented {
    flex: none;
    display: inline-flex;
    margin-left: auto;
    padding: 2px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--field);
  }
  .segmented button {
    border: 0;
    border-radius: 6px;
    padding: 5px 11px;
    font-weight: 400;
    background: transparent;
    color: var(--muted);
  }
  .segmented button:hover:not(.on) {
    color: var(--ink);
  }
  .segmented button.on {
    background: var(--panel);
    color: var(--ink);
    box-shadow: 0 1px 3px #0002;
  }
  .note {
    padding-top: 10px;
    max-width: 560px;
  }
  .confirm {
    padding: 14px 16px;
    margin: 10px 0 4px;
    border-radius: 10px;
    background: var(--panel);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px 16px;
  }
  .confirm.serious {
    background: color-mix(in srgb, var(--error) 8%, var(--panel));
  }
  .confirm p {
    flex: 1 1 300px;
    margin: 0;
    color: var(--ink);
  }
  .buttons {
    display: flex;
    gap: 6px;
    margin-left: auto;
  }
  button {
    padding: 7px 14px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--field);
    color: var(--ink);
    font: inherit;
    font-size: 12px;
    font-weight: 500;
    white-space: nowrap;
    cursor: pointer;
    transition:
      background 0.2s,
      border-color 0.2s,
      color 0.2s,
      opacity 0.2s;
  }
  button:hover:not(:disabled) {
    border-color: color-mix(in srgb, var(--ink) 30%, var(--line));
  }
  button.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }
  button.primary:hover:not(:disabled) {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 88%, var(--ink));
  }
  button.danger {
    background: var(--error);
    border-color: var(--error);
    color: #fff;
  }
  button.danger:hover:not(:disabled) {
    border-color: var(--error);
    background: color-mix(in srgb, var(--error) 88%, var(--ink));
  }
  button.danger-quiet {
    color: var(--error);
  }
  button.danger-quiet:hover:not(:disabled) {
    border-color: color-mix(in srgb, var(--error) 50%, var(--line));
  }
  button.link {
    padding: 5px 8px;
    border-color: transparent;
    background: none;
    color: var(--muted);
    font-weight: 400;
  }
  button.link:hover:not(:disabled) {
    border-color: transparent;
    color: var(--ink);
  }
  button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  button:disabled {
    opacity: 0.55;
    cursor: default;
  }
  @media (prefers-reduced-motion: reduce) {
    .bar span,
    button {
      transition: none;
    }
  }
</style>
