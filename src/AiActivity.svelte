<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { message } from './lib/types';
  import type { DiscoveryJob } from './lib/discovery';
  let { jobs, onclear }: { jobs: DiscoveryJob[]; onclear: () => void } = $props();
  let error = $state(''),
    pending = $state(false),
    inspected = $state<number | null>(null),
    inspection = $state<unknown>(null),
    offset = $state(0),
    open = $state<number | null>(null);
  const live = (j: DiscoveryJob) => ['running', 'retrying'].includes(j.state);
  const names: Record<string, string> = {
    connection: 'Connection check',
    catalog: 'Previews & covers',
    generate: 'Recommendations',
    generation: 'Recommendations',
    prepare: 'Library summary',
  };
  const label = (j: DiscoveryJob) => names[j.kind] ?? j.kind.charAt(0).toUpperCase() + j.kind.slice(1);
  const provider = (p: string) => (p === 'openai' ? 'OpenAI' : p === 'ollama' ? 'Ollama' : 'Gemini');
  const seconds = (ms: number) => (ms < 1000 ? `${Math.round(ms)} ms` : `${(ms / 1000).toFixed(1)} s`);
  const tokens = (j: DiscoveryJob) => j.usage.total ?? ((j.usage.input ?? 0) + (j.usage.output ?? 0) || null);
  async function action(kind: string, data: object = {}) {
    return invoke('discovery_action', { action: { kind, ...data } });
  }
  async function inspect(id: number, at = 0) {
    try {
      inspection = await action('inspect', { id, offset: at });
      inspected = id;
      offset = at;
    } catch (e) {
      error = message(e);
    }
  }
  async function clear() {
    pending = true;
    try {
      await action('clearFinished');
      inspected = null;
      inspection = null;
      open = null;
      onclear();
    } catch (e) {
      error = message(e);
    } finally {
      pending = false;
    }
  }
</script>

<section class="ai-activity" aria-label="Discovery activity">
  <header>
    <h2>Discovery</h2>
    {#if jobs.some((j) => !live(j))}<button class="quiet" disabled={pending} onclick={clear}>
        Clear finished
      </button>{/if}
  </header>
  {#if error}<p class="alert" role="alert">{error}</p>{/if}
  {#each jobs as j (j.id)}
    <article class:expanded={open === j.id}>
      <button class="row" aria-expanded={open === j.id} onclick={() => (open = open === j.id ? null : j.id)}>
        <i class="dot {j.state}" class:pulse={live(j)} aria-hidden="true"></i>
        <span class="main">
          <b>{label(j)}</b><small>
            {j.kind === 'catalog'
              ? 'Deezer, Apple, Bandcamp, MusicBrainz'
              : `${provider(j.provider)} · ${j.model || 'default model'}`}
          </small>
        </span>
        <span class="meta">
          {#if live(j)}Working…{:else if j.state === 'success'}{seconds(j.elapsedMs)}{:else}{j.state === 'failed'
              ? 'Failed'
              : j.state === 'cancelled'
                ? 'Cancelled'
                : j.state}{/if}{#if j.cached}
            · cached{/if}
        </span>
      </button>
      {#if j.error && open !== j.id}<p class="alert line">{j.error}</p>{/if}
      {#if open === j.id}
        <div class="body">
          {#if j.detail}<p>{j.detail}</p>{/if}
          {#if j.error}<p class="alert">{j.error}</p>{/if}
          <dl>
            <div>
              <dt>Time</dt>
              <dd>{seconds(j.elapsedMs)}</dd>
            </div>
            <div>
              <dt>Attempts</dt>
              <dd>{j.attempts}</dd>
            </div>
            <div>
              <dt>Tokens</dt>
              <dd>{tokens(j) ?? '—'}</dd>
            </div>
            <div>
              <dt>In</dt>
              <dd>{j.usage.input ?? '—'}</dd>
            </div>
            <div>
              <dt>Out</dt>
              <dd>{j.usage.output ?? '—'}</dd>
            </div>
          </dl>
          <details>
            <summary>Validation counts</summary>
            <pre>{JSON.stringify(j.counts, null, 2)}</pre>
          </details>
          <div class="buttons">
            {#if live(j)}<button onclick={() => action('cancel', { id: j.id }).catch((e) => (error = message(e)))}>
                Cancel
              </button>{/if}<button class="quiet" onclick={() => inspect(j.id)}>View prompt &amp; response</button>
          </div>
        </div>
      {/if}
    </article>
  {/each}
  {#if !jobs.length}<p class="empty">
      Nothing yet. Recommendations, connection checks and preview lookups appear here.
    </p>{/if}
  {#if inspected !== null}<article class="inspection">
      <h3>Prompt &amp; response</h3>
      {#if inspection && typeof inspection === 'object'}{#each Object.entries(inspection as Record<string, unknown>) as [k, v]}<h4>
            {k}
          </h4>
          <pre>{typeof v === 'string' ? v : JSON.stringify(v, null, 2)}</pre>{/each}{:else}<pre>{String(
            inspection
          )}</pre>{/if}
      <div class="buttons">
        <button class="quiet" disabled={!offset} onclick={() => inspect(inspected!, Math.max(0, offset - 8192))}>
          Previous
        </button><button class="quiet" onclick={() => inspect(inspected!, offset + 8192)}>Next</button><button
          class="quiet"
          onclick={() => {
            inspected = null;
            inspection = null;
          }}
        >
          Close
        </button>
      </div>
    </article>{/if}
</section>

<style>
  .ai-activity {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 14px 20px;
    max-width: 860px;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 6px;
  }
  h2 {
    font-size: 14px;
    font-weight: 500;
    margin: 0;
  }
  h3 {
    font-size: 12px;
    font-weight: 500;
    margin: 0 0 8px;
  }
  article {
    border-bottom: 1px solid var(--line);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    border: 0;
    background: transparent;
    padding: 10px 2px;
    text-align: left;
    color: inherit;
    cursor: pointer;
  }
  .row:hover .main b {
    color: var(--ink);
  }
  .main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
    gap: 2px;
  }
  .main b {
    font-size: 13px;
    font-weight: 450;
  }
  small,
  .meta {
    font-size: 11px;
    color: var(--muted);
  }
  .meta {
    white-space: nowrap;
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--muted);
    flex: none;
  }
  .dot.success {
    background: #4fb477;
  }
  .dot.failed {
    background: var(--error);
  }
  .dot.running,
  .dot.retrying {
    background: var(--accent);
  }
  .pulse {
    animation: pulse 1.2s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      opacity: 0.3;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .pulse {
      animation: none;
    }
  }
  .body {
    padding: 0 2px 14px 19px;
  }
  p {
    font-size: 11px;
    color: var(--muted);
    line-height: 1.65;
    overflow-wrap: anywhere;
    margin: 0 0 8px;
  }
  .line {
    padding-left: 19px;
    margin: -4px 0 10px;
  }
  .empty {
    padding: 18px 0;
  }
  dl {
    display: flex;
    gap: 20px;
    flex-wrap: wrap;
    margin: 6px 0 10px;
  }
  dl div {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  dt {
    font-size: 10px;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }
  dd {
    margin: 0;
    font-size: 12px;
  }
  summary {
    font-size: 11px;
    color: var(--muted);
    cursor: pointer;
  }
  pre {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font:
      11px/1.6 Consolas,
      monospace;
    color: var(--muted);
  }
  button {
    font-size: 11px;
    border: 1px solid var(--line);
    background: transparent;
    padding: 6px 10px;
    color: inherit;
  }
  .row {
    border: 0;
    padding: 10px 2px;
  }
  .quiet {
    border-color: transparent;
    color: var(--muted);
  }
  .quiet:hover:not(:disabled) {
    color: var(--ink);
  }
  .buttons {
    display: flex;
    gap: 8px;
    margin-top: 10px;
  }
  .alert {
    color: var(--error);
  }
  .inspection {
    padding: 14px 0;
  }
  h4 {
    font-size: 10px;
    font-weight: 500;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.06em;
    margin: 12px 0 4px;
  }
</style>
