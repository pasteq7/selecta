<script lang="ts">
  // Developer-facing fixture generation, verification and query-trace tools.
  // Import fixtures and the playback regression check exist only in harness builds (cargo feature `harness`).
  const harness = import.meta.env.DEV || import.meta.env.VITE_SELECTA_HARNESS === '1';
  import type { Job, Trace } from './lib/types';

  let {
    running,
    busy,
    measuring,
    totalTracks,
    traces,
    plan,
    job,
    foundationReport,
    profile,
    ondemo,
    onfixtures,
    onverify,
    onmeasure,
    oncheck,
  }: {
    running: boolean;
    busy: boolean;
    measuring: boolean;
    totalTracks: number;
    traces: Trace[];
    plan: unknown;
    job: Job | null;
    foundationReport: unknown;
    profile: string;
    ondemo: () => void;
    onfixtures: () => void;
    onverify: () => void;
    onmeasure: () => void;
    oncheck: () => void;
  } = $props();
</script>

<div class="diagnostics">
  <section class="diagnostic-card">
    <span class="eyebrow">GENERATED MUSIC / ISOLATED PROFILE</span>
    <h2>Test with music made for this app.</h2>
    <p>
      The small fixture library contains two roots, Unicode tags, multi-disc albums and untagged files. The complete
      library check creates 50,000 short WAVs and checks scanning, queries, thumbnails and native selection playback.
      These tools refuse profiles containing personal music roots.
    </p>
    <div class="actions">
      <button class="secondary" disabled={running || busy} onclick={ondemo}>
        Generate small fixture library
      </button>{#if harness}<button class="secondary" disabled={running || busy} onclick={onfixtures}>
          Prepare import / program fixtures
        </button>{/if}<button class="primary" disabled={running || busy} onclick={onverify}>
        Run complete library verification
      </button>
    </div>
    <small class="muted">
      The 50,000-file check can take several minutes and briefly plays quiet test tones. Generated files are retained in
      this profile.
    </small>
  </section>
  <section class="diagnostic-card">
    <span class="eyebrow">MEASURED / NEVER ASSUMED</span>
    <h2>Queries and interaction traces</h2>
    <p>
      Search uses Unicode NFKC + lowercase normalization and literal substring matching. Queries with three or more
      characters use the trigram index; shorter queries use an explicit SQL fallback. All filters combine. Personal
      edits update search and collection groups without writing music files.
    </p>
    <div class="actions">
      <button class="secondary" disabled={running || busy || measuring || !totalTracks} onclick={onmeasure}>
        Measure 24 UI interactions
      </button>{#if harness}<button class="quiet" disabled={busy || running} onclick={oncheck}>
          Run playback regression check
        </button>{/if}
    </div>
    {#if traces.length}<p>
        {traces.length} recent interactions · last {traces.at(-1)?.elapsedMs.toFixed(1)} ms including debounce / render
      </p>{/if}
    <details>
      <summary>Recent interaction trace and query plan</summary>
      <pre>{JSON.stringify({ trace: traces, plan }, null, 2)}</pre>
    </details>
  </section>
  {#if job?.report}<section class="diagnostic-card">
      <span class="eyebrow">LIBRARY VERIFICATION RESULT</span>
      <h2>Verification passed.</h2>
      <details>
        <summary>Read the native report</summary>
        <pre>{JSON.stringify(job.report, null, 2)}</pre>
      </details>
    </section>{/if}
  {#if foundationReport}<section class="diagnostic-card">
      <h2>Playback regression result</h2>
      <pre>{JSON.stringify(foundationReport, null, 2)}</pre>
    </section>{/if}
  <section class="diagnostic-card">
    <span class="eyebrow">THIS APP'S DATA</span>
    <p class="profile">{profile || 'Connecting…'}</p>
    <p>These diagnostics use only this app's isolated generated profiles.</p>
  </section>
</div>

<style>
  .diagnostics {
    overflow: auto;
    min-height: 0;
  }
  .diagnostic-card {
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 21px;
    background: var(--panel);
    margin-bottom: 17px;
  }
  .diagnostic-card h2 {
    font-size: 20px;
    font-weight: 400;
    letter-spacing: -0.4px;
    margin: 9px 0;
  }
  .diagnostic-card p {
    font-size: 12px;
    line-height: 1.9;
    color: var(--muted);
    max-width: 820px;
  }
  .actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 12px;
    margin: 18px 0 13px;
  }
  .diagnostic-card > .muted {
    font-size: 10px;
    line-height: 1.8;
    display: block;
  }
  .diagnostic-card details {
    font-size: 11px;
    color: var(--muted);
    margin-top: 16px;
  }
  summary {
    cursor: pointer;
  }
  .profile {
    overflow-wrap: anywhere;
  }
  pre {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font:
      11px/1.7 Consolas,
      monospace;
    max-height: 450px;
    overflow: auto;
    color: var(--muted);
  }
</style>
