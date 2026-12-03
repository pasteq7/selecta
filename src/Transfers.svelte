<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { onPush, TRANSFERS_CHANGED } from './lib/push';
  import { invoke } from '@tauri-apps/api/core';
  import { duration, message, type Root } from './lib/types';
  import {
    jobTitle,
    jobState,
    rootCaption,
    type TransferJob as Job,
    type TransferStatus as Status,
    type TransferTab,
    type ImportDraft,
  } from './lib/transfers';
  import AiActivity from './AiActivity.svelte';
  import ProgramSettings from './ProgramSettings.svelte';
  import ImportReview from './ImportReview.svelte';
  let {
    open = $bindable(false),
    tab = $bindable('activity'),
    roots,
    selectedRoot,
    requestedRun = null,
    aiJobs,
    onaiclear,
    oncomplete,
    onstatus,
    onlibrary,
  }: {
    aiJobs: import('./lib/discovery').DiscoveryJob[];
    onaiclear: () => void;
    open?: boolean;
    tab?: TransferTab;
    roots: Root[];
    selectedRoot: number | null;
    requestedRun?: number | null;
    oncomplete: () => void;
    onstatus: (count: number) => void;
    onlibrary: (root: number | null) => void;
  } = $props();
  let draft = $state<ImportDraft>({ id: 0, root: '', destination: '', genre: false, clean: false, remove: false });
  let status = $state<Status | null>(null),
    error = $state(''),
    pending = $state(false),
    selected = $state<number | null>(null),
    log = $state(''),
    logTab = $state(false),
    removeJob = $state<Job | null>(null);
  let programId = $state(''),
    url = $state(''),
    runRoot = $state(''),
    height = $state(Math.max(160, Math.min(600, Number(localStorage.getItem('selecta.activityHeight')) || 300))),
    following = $state(true);
  let terminal = $state<HTMLElement>();
  let statusEpoch = 0;
  let active = true,
    polling = false,
    seenReview = 0,
    seenRevision = -1,
    lastRequested: number | null = null;
  const completed = new Set<number>();
  const jobs = $derived(status?.jobs ?? []),
    current = $derived(jobs.find((j) => j.id === selected)),
    review = $derived(status?.review),
    reviewJob = $derived(jobs.find((j) => j.id === review?.fromRun));
  const running = $derived(jobs.filter((j) => ['running', 'importing', 'removing'].includes(j.state)).length),
    queued = $derived(jobs.filter((j) => j.state === 'queued').length),
    ready = $derived(jobs.filter((j) => j.state === 'awaitingReview').length);
  const aiRunning = $derived(aiJobs.filter((j) => ['running', 'retrying'].includes(j.state)).length);
  const finished = $derived(
    jobs.some((j) => !['queued', 'running', 'awaitingReview', 'importing', 'removing'].includes(j.state))
  );
  const summary = $derived(
    ready
      ? `${ready} ready to import`
      : review
        ? 'Import review ready'
        : running
          ? `${running} running`
          : aiRunning
            ? `${aiRunning} discovery running`
            : queued
              ? `${queued} queued`
              : jobs.length
                ? 'Recent'
                : 'Idle'
  );
  async function action<T = unknown>(kind: string, data: object = {}): Promise<T> {
    return invoke('transfer_action', { action: { kind, ...data } });
  }
  // Rust pings `transfers-changed` on every job, review, program or log change; a ping during a
  // refresh runs one more afterwards so the last change is never missed.
  let refreshAgain = false;
  async function refresh() {
    if (!active) return;
    if (polling) {
      refreshAgain = true;
      return;
    }
    polling = true;
    refreshAgain = false;
    const epoch = statusEpoch;
    try {
      const next = await invoke<Status>('transfer_status');
      if (!active || epoch !== statusEpoch) return;
      status = next;
      if (selected === null || !next.jobs.some((j) => j.id === selected))
        selected =
          next.jobs.find((j) => ['running', 'awaitingReview', 'queued'].includes(j.state))?.id ??
          next.jobs[0]?.id ??
          null;
      if (next.review && next.review.id !== seenReview) {
        seenReview = next.review.id;
        const target = next.jobs.find((j) => j.id === next.review?.fromRun)?.origin?.destination;
        draft = {
          id: next.review.id,
          root: String(target?.rootId ?? selectedRoot ?? (roots.length === 1 ? roots[0].id : '')),
          destination: target?.destination ?? '',
          genre: false,
          clean: false,
          remove: false,
        };
        if (open && tab === 'activity' && selected === next.review.fromRun) {
          tab = 'imports';
          logTab = false;
        }
      }
      if (!next.review) seenReview = 0;
      if (next.revision !== seenRevision) {
        let changed = false;
        for (const j of next.jobs) {
          if (j.kind === 'import' && ['complete', 'removed'].includes(j.state)) {
            const key = j.id * 2 + (j.state === 'removed' ? 1 : 0);
            if (!completed.has(key)) {
              completed.add(key);
              changed = true;
            }
          }
        }
        if (changed) oncomplete();
        seenRevision = next.revision;
        onstatus(
          next.jobs.filter((j) => ['queued', 'running', 'awaitingReview', 'importing', 'removing'].includes(j.state))
            .length
        );
      }
      if (open && ((tab === 'activity' && selected !== null) || (tab === 'imports' && logTab && review?.fromRun))) {
        const id = tab === 'imports' ? review!.fromRun! : selected!;
        const text = await action<string>('log', { id });
        if (active && (id === selected || id === review?.fromRun)) {
          log = text;
          await tick();
          if (following && terminal) terminal.scrollTop = terminal.scrollHeight;
        }
      }
    } catch (e) {
      if (active) error = message(e);
    } finally {
      polling = false;
      if (refreshAgain && active) void refresh();
    }
  }
  async function perform(kind: string, data: object = {}) {
    if (pending) return null;
    pending = true;
    statusEpoch++;
    error = '';
    try {
      const result = await action(kind, data);
      statusEpoch++;
      if ((kind === 'run' || kind === 'import') && typeof result === 'number') {
        selected = result;
        tab = 'activity';
        log = '';
      }
      if (kind === 'handoff') {
        tab = 'imports';
        logTab = false;
      }
      await refresh();
      return result;
    } catch (e) {
      error = message(e);
      throw e;
    } finally {
      pending = false;
    }
  }
  async function run(kind: string, data: object = {}) {
    try {
      return await perform(kind, data);
    } catch {
      return null;
    }
  }
  async function selectJob(j: Job) {
    selected = j.id;
    log = '';
    following = true;
    tab = 'activity';
    if (j.state === 'awaitingReview' && review?.fromRun === j.id) {
      tab = 'imports';
      logTab = false;
    }
    await refresh();
  }
  function monitorDock(node: HTMLElement) {
    const update = () =>
      document.documentElement.style.setProperty(
        '--activity-height',
        `${node.getBoundingClientRect().height / (Number(getComputedStyle(document.body).zoom) || 1)}px`
      );
    const observer = new ResizeObserver(update);
    observer.observe(node);
    update();
    return {
      destroy() {
        observer.disconnect();
        document.documentElement.style.setProperty('--activity-height', '0px');
      },
    };
  }
  function resize(node: HTMLElement) {
    let start = 0,
      initial = 0;
    const down = (e: PointerEvent) => {
      if (e.button !== 0) return;
      start = e.clientY;
      initial = node.parentElement?.querySelector<HTMLElement>('.drawer-content')?.clientHeight ?? height;
      node.setPointerCapture(e.pointerId);
      e.preventDefault();
    };
    const move = (e: PointerEvent) => {
      if (node.hasPointerCapture(e.pointerId))
        height = Math.max(
          160,
          Math.min(600, initial + (start - e.clientY) / (Number(getComputedStyle(document.body).zoom) || 1))
        );
    };
    const end = () => localStorage.setItem('selecta.activityHeight', String(height));
    node.addEventListener('pointerdown', down);
    node.addEventListener('pointermove', move);
    node.addEventListener('pointerup', end);
    return {
      destroy() {
        node.removeEventListener('pointerdown', down);
        node.removeEventListener('pointermove', move);
        node.removeEventListener('pointerup', end);
      },
    };
  }
  function resizeKey(e: KeyboardEvent) {
    if (!['ArrowUp', 'ArrowDown', 'Home', 'End'].includes(e.key)) return;
    e.preventDefault();
    height =
      e.key === 'Home'
        ? 160
        : e.key === 'End'
          ? 600
          : Math.max(160, Math.min(600, height + (e.key === 'ArrowUp' ? 20 : -20)));
    localStorage.setItem('selecta.activityHeight', String(height));
  }
  async function collapse() {
    open = false;
    await tick();
    (
      document.querySelector<HTMLButtonElement>('.activity-toggle') ??
      document.querySelector<HTMLButtonElement>('[aria-label="Open activity"]')
    )?.focus();
  }
  function openRemoval(node: HTMLDialogElement) {
    node.showModal();
  }
  $effect(() => {
    if (requestedRun !== null && requestedRun !== lastRequested) {
      lastRequested = requestedRun;
      statusEpoch++;
      selected = requestedRun;
      log = '';
      void refresh();
    }
  });
  // Opening the drawer or switching what it shows reads the log for it once; pings keep it current.
  $effect(() => {
    void [open, tab, logTab, selected];
    untrack(() => void refresh());
  });
  onMount(() => {
    active = true;
    void refresh();
    const unpush = onPush(TRANSFERS_CHANGED, () => void refresh());
    return () => {
      active = false;
      unpush();
    };
  });
</script>

{#if open || running || queued || ready || review || aiRunning}<section
    class="transfer-dock"
    class:expanded={open}
    aria-label="Program and import activity"
    use:monitorDock
  >
    {#if open}<div
        class="drawer-resizer"
        role="slider"
        aria-label="Resize activity drawer"
        aria-orientation="vertical"
        aria-valuemin={160}
        aria-valuemax={600}
        aria-valuenow={height}
        tabindex="0"
        use:resize
        onkeydown={resizeKey}
      ></div>{/if}
    <header class="activity-strip">
      <button
        class="activity-toggle"
        aria-expanded={open}
        aria-controls="activity-drawer"
        onclick={() => (open = !open)}
      >
        <span aria-hidden="true">›_</span> Activity <span class="activity-summary" role="status">{summary}</span>
      </button>{#if open}<nav aria-label="Activity views">
          {#each [['activity', 'Runs'], ['imports', 'Import'], ['programs', 'Programs'], ['ai', 'Discovery']] as [key, label]}<button
              class:selected={tab === key}
              onclick={() => {
                tab = key as TransferTab;
                void refresh();
              }}
            >
              {label}{key === 'imports' && ready ? ` (${ready})` : ''}
            </button>{/each}
        </nav>
        <button aria-label="Collapse activity" onclick={collapse}>⌄</button>{:else}<button
          class="show-activity"
          onclick={() => {
            open = true;
            tab = ready || review ? 'imports' : aiRunning && !running && !queued ? 'ai' : 'activity';
          }}
        >
          Show activity ▴
        </button>{/if}
    </header>
    {#if open}<div id="activity-drawer" class="transfers drawer-content" style={`--drawer-height:${height}px`}>
        {#if error || status?.reviewError}<p class="error feedback" role="alert">
            {error || status?.reviewError}<button aria-label="Dismiss activity error" onclick={() => (error = '')}>
              ×
            </button>
          </p>{/if}
        {#if tab === 'ai'}<AiActivity jobs={aiJobs} onclear={onaiclear} />{:else if tab === 'programs'}<div
            class="program-content"
          >
            <ProgramSettings {roots} onchanged={() => void refresh()} />
            <details class="manual-run">
              <summary>Run a pasted URL</summary>
              <div class="manual-fields">
                <label>
                  External program<select aria-label="External program" bind:value={programId}>
                    <option value="">Choose program</option>{#each status?.programs ?? [] as p}<option
                        value={String(p.id)}
                      >
                        {p.label}
                      </option>{/each}
                  </select>
                </label><label>
                  URL<input aria-label="Program URL" bind:value={url} placeholder="https://…" />
                </label><label>
                  Working music root<select aria-label="Working music root" bind:value={runRoot}>
                    <option value="">Use program setting</option>{#each roots as r}<option value={String(r.id)}>
                        {rootCaption(r)}
                      </option>{/each}
                  </select>
                </label><button
                  class="primary"
                  disabled={pending || !programId || !url}
                  onclick={() =>
                    run('run', { programId: Number(programId), url, rootId: runRoot ? Number(runRoot) : null })}
                >
                  Queue run
                </button>
              </div>
            </details>
          </div>
        {:else}<div class="activity-layout">
            <nav class="job-list" aria-label="Program and import jobs">
              <button class="clear-finished" disabled={pending || !finished} onclick={() => run('clearFinished')}>
                Clear completed activities
              </button>{#each jobs as j (j.id)}<button
                  class:active={selected === j.id || (tab === 'imports' && review?.fromRun === j.id)}
                  onclick={() => selectJob(j)}
                >
                  <strong>{jobTitle(j)}</strong><span>
                    {j.kind === 'program' ? j.label : 'Import'} · {jobState(j)}
                  </span>{#if j.state === 'queued' && status?.chain}<small>Waiting for import review</small>{/if}
                </button>{/each}{#if !jobs.length}<p>No runs yet.</p>{/if}
            </nav>
            <div class="job-detail">
              {#if tab === 'imports'}{#if review}{#if review.fromRun}<div class="review-tabs">
                      <button class:selected={!logTab} onclick={() => (logTab = false)}>Review</button><button
                        class:selected={logTab}
                        onclick={() => {
                          logTab = true;
                          void refresh();
                        }}
                      >
                        Log
                      </button>
                    </div>{/if}{#if logTab && review.fromRun}<pre class="terminal-output">{log ||
                        'No captured output.'}</pre>{:else}{#key review.id}<ImportReview
                        bind:draft
                        {review}
                        job={reviewJob}
                        {roots}
                        {selectedRoot}
                        onaction={perform}
                      />{/key}{/if}{:else}<h2>Add music</h2>
                  <p>Pick a folder or ZIPs, then choose a genre folder. Originals stay untouched.</p>
                  <div class="buttons">
                    <button
                      class="primary"
                      disabled={pending}
                      onclick={() => run('chooseSources', { sourceKind: 'folder' })}
                    >
                      Add folder
                    </button><button disabled={pending} onclick={() => run('chooseSources', { sourceKind: 'zip' })}>
                      Add ZIPs
                    </button>
                  </div>
                  {#each jobs.filter((j) => j.state === 'awaitingReview') as j}<button
                      class="primary"
                      disabled={pending}
                      onclick={() => run('handoff', { id: j.id })}
                    >
                      Review {jobTitle(j)}
                    </button>{/each}{/if}
              {:else if current}<section class="terminal" aria-label="Program terminal">
                  <header>
                    <div>
                      <h2>{jobTitle(current)}</h2>
                      <small>
                        {current.label} · {jobState(current)}{current.state === 'running' && current.startedAt
                          ? ` · ${duration((Date.now() - current.startedAt) / 1000)}`
                          : ''}{current.exitCode !== null ? ` · Exit ${current.exitCode}` : ''}
                      </small>
                    </div>
                    <div class="buttons">
                      {#if ['running', 'queued'].includes(current.state)}<button
                          disabled={pending}
                          onclick={() => run('cancel', { id: current!.id })}
                        >
                          {current.kind === 'program' ? 'Stop process' : 'Cancel import'}
                        </button>{/if}{#if current.kind === 'program' && current.retryable}<button
                          class="primary"
                          disabled={pending}
                          title="Run the same command again in the same folder; output from both attempts is collected"
                          onclick={() => run('retry', { id: current!.id })}
                        >
                          Retry
                        </button>{/if}<button onclick={collapse}>Close terminal</button>
                    </div>
                  </header>
                  <p class="phase" role="status">{current.phase}</p>
                  {#if current.origin}<small>
                      {current.kind === 'import' ? 'Discovery destination' : 'Import destination'}: {current.origin
                        .destination.label} · From {current.origin.scopeLabel}
                    </small>{/if}{#if current.total}<progress
                      max={Math.max(current.total, current.progress)}
                      value={current.progress}
                    ></progress><small>{current.progress} / {current.total} files</small>{/if}{#if current.error}<p
                      class="error"
                      role="alert"
                    >
                      {current.error}
                    </p>{/if}{#each current.warnings as warning}<p>{warning}</p>{/each}
                  {#if current.kind === 'program'}<pre
                      class="terminal-output"
                      bind:this={terminal}
                      onscroll={() => {
                        if (terminal)
                          following = terminal.scrollHeight - terminal.scrollTop - terminal.clientHeight < 40;
                      }}>{log ||
                        (['running', 'queued'].includes(current.state)
                          ? 'Waiting for program output…'
                          : 'No captured output.')}</pre>
                    {#if !following}<button
                        onclick={() => {
                          following = true;
                          if (terminal) terminal.scrollTop = terminal.scrollHeight;
                        }}
                      >
                        Jump to latest
                      </button>{/if}{/if}
                  <div class="buttons">
                    {#if current.state === 'awaitingReview'}<button
                        class="primary"
                        disabled={pending}
                        onclick={() => {
                          if (review?.fromRun === current!.id) tab = 'imports';
                          else void run('handoff', { id: current!.id });
                        }}
                      >
                        Review import
                      </button><button disabled={pending} onclick={() => run('skipHandoff', { id: current!.id })}>
                        Keep output and continue
                      </button>{/if}{#if current.kind === 'import' && current.state === 'complete'}<button
                        class="primary"
                        onclick={() => onlibrary(current!.rootId)}
                      >
                        Show in library
                      </button><button disabled={pending} onclick={() => (removeJob = current)}>
                        Remove imported content…
                      </button>{/if}{#if current.kind === 'import' && ['failed', 'interrupted', 'cancelled'].includes(current.state) && !current.published.length}<button
                        disabled={pending || !!review}
                        onclick={async () => {
                          await run('retry', { id: current!.id });
                          tab = 'imports';
                        }}
                      >
                        Review source again
                      </button>{/if}{#if !['queued', 'running', 'awaitingReview', 'importing', 'removing'].includes(current.state)}<button
                        disabled={pending}
                        onclick={() => run('remove', { id: current!.id })}
                      >
                        Remove finished entry
                      </button>{/if}
                  </div>
                  {#if current.stage || current.published.length}<details class="recovery">
                      <summary>Output and recovery locations</summary>{#if current.stage}<p>
                          {current.stage}
                        </p>{/if}{#if current.publicationStage}<p>
                          {current.publicationStage}
                        </p>{/if}{#each current.published as path}<p>{path}</p>{/each}{#each current.planned as path}<p>
                          {path}
                        </p>{/each}
                    </details>{/if}
                </section>
              {:else}<h2>Your tools, alongside your music</h2>
                <p>Send a release from Discover to monitor its program here.</p>
                <button onclick={() => (tab = 'programs')}>Configure external programs</button>{/if}
            </div>
          </div>{/if}
      </div>{/if}
  </section>{/if}
{#if removeJob}<dialog class="remove-confirm" use:openRemoval onclose={() => (removeJob = null)}>
    <h2>Remove imported content?</h2>
    <p>Files move to recovery storage beside the music root.</p>
    {#each removeJob.published as path}<p>{path}</p>{/each}
    <div class="buttons">
      <button
        onclick={async () => {
          const id = removeJob!.id;
          removeJob = null;
          await run('removeImported', { id });
        }}
      >
        Remove from collection
      </button><button onclick={() => (removeJob = null)}>Cancel</button>
    </div>
  </dialog>{/if}

<style>
  .transfer-dock {
    flex: none;
    min-width: 0;
    background: var(--field);
    border-top: 1px solid var(--line);
    position: relative;
    color: var(--ink);
  }
  button {
    font-size: 11px;
    background: transparent;
    border: 1px solid var(--line);
    padding: 7px 10px;
  }
  button.primary {
    background: var(--accent);
    color: var(--on-accent);
  }
  .activity-strip {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 40px;
    padding: 3px 16px;
  }
  .activity-toggle {
    display: flex;
    align-items: center;
    gap: 12px;
    border: 0;
    font-size: 12px;
    text-align: left;
  }
  .activity-toggle > span:first-child {
    font:
      16px Consolas,
      monospace;
    color: var(--accent);
  }
  .activity-summary {
    font-size: 11px;
    color: var(--muted);
  }
  .show-activity {
    margin-left: auto;
    border: 0;
  }
  .activity-strip nav {
    display: flex;
    gap: 5px;
    margin-left: auto;
  }
  .activity-strip nav button {
    border-color: transparent;
  }
  .selected {
    color: var(--accent);
    background: var(--panel) !important;
  }
  .drawer-content {
    height: min(var(--drawer-height), calc(42vh / var(--font-scale, 1)));
    max-height: calc(100vh / var(--font-scale, 1) - 230px);
    min-height: 100px;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    padding: 0 !important;
    border-top: 1px solid var(--line);
  }
  .activity-layout {
    display: grid;
    grid-template-columns: 210px minmax(0, 1fr);
    flex: 1;
    min-height: 0;
    min-width: 0;
    grid-template-rows: minmax(0, 1fr);
    overflow: hidden;
  }
  .job-list {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 12px;
    border-right: 1px solid var(--line);
    min-width: 0;
    min-height: 0;
    overflow: auto;
  }
  .job-list button {
    text-align: left;
    display: grid;
    gap: 7px;
    border-color: transparent;
    overflow-wrap: anywhere;
  }
  .job-list button.active {
    background: var(--panel);
    border-color: var(--accent);
  }
  .job-list strong {
    font-size: 12px;
    font-weight: 500;
  }
  .job-list span,
  .job-list small {
    color: var(--muted);
    font-size: 10px;
  }
  .job-detail {
    padding: 16px 20px;
    min-width: 0;
    min-height: 0;
    overflow: auto;
  }
  h2 {
    font-size: 17px;
    font-weight: 500;
    margin: 0 0 7px;
  }
  small,
  p {
    font-size: 11px;
    color: var(--muted);
    line-height: 1.65;
    overflow-wrap: anywhere;
  }
  header:not(.activity-strip) {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 15px;
  }
  .buttons {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    margin: 10px 0;
  }
  .phase {
    margin: 10px 0 3px;
  }
  .terminal-output {
    min-height: 65px;
    max-height: 200px;
    overflow: auto;
    padding: 14px;
    margin: 12px 0 8px;
    background: var(--canvas);
    border: 1px solid var(--line);
    border-radius: 5px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font:
      11px/1.7 Consolas,
      monospace;
    user-select: text;
  }
  .review-tabs {
    display: flex;
    gap: 5px;
    margin-bottom: 12px;
  }
  .feedback {
    padding: 8px 16px;
    margin: 0;
  }
  .feedback button {
    float: right;
  }
  .error {
    color: var(--error);
  }
  .recovery {
    font-size: 11px;
    margin-top: 10px;
  }
  .program-content {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 20px;
    max-width: 1100px;
  }
  .manual-run {
    margin-top: 22px;
    font-size: 12px;
  }
  .manual-fields {
    display: flex;
    gap: 12px;
    align-items: end;
    flex-wrap: wrap;
    margin-top: 16px;
  }
  .manual-fields label {
    display: grid;
    gap: 7px;
    font-size: 11px;
    min-width: 0;
  }
  .manual-fields input,
  .manual-fields select {
    font-size: 12px;
    max-width: 100%;
  }
  .drawer-resizer {
    position: absolute;
    top: -4px;
    left: 0;
    right: 0;
    height: 7px;
    z-index: 1;
    cursor: ns-resize;
    touch-action: none;
  }
  .drawer-resizer:hover,
  .drawer-resizer:focus-visible {
    background: var(--accent);
  }
  .remove-confirm {
    width: min(650px, 90vw);
    max-height: 80vh;
    background: var(--panel);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 24px;
  }
  .remove-confirm::backdrop {
    background: #0008;
  }
  progress {
    width: 100%;
    margin-top: 12px;
  }
  @media (max-width: 760px) {
    .activity-layout {
      grid-template-columns: 145px minmax(0, 1fr);
    }
    .job-list {
      padding: 8px;
    }
    .job-detail {
      padding: 12px;
    }
    .activity-strip {
      padding-inline: 6px;
      gap: 4px;
    }
    .activity-strip nav {
      gap: 0;
    }
    .activity-toggle {
      gap: 7px;
    }
    .activity-summary {
      max-width: 95px;
      overflow: hidden;
      white-space: nowrap;
      text-overflow: ellipsis;
    }
    .activity-strip button {
      padding-inline: 7px;
    }
  }
  @media (max-width: 480px) {
    .activity-layout {
      grid-template-columns: 1fr;
      grid-template-rows: 70px minmax(0, 1fr);
    }
    .job-list {
      flex-direction: row;
      max-height: 86px;
      border-right: 0;
      border-bottom: 1px solid var(--line);
      overflow: auto;
    }
    .job-list button {
      min-width: 130px;
      max-width: 180px;
      flex: none;
    }
    .job-detail {
      overflow: auto;
    }
    .activity-summary {
      display: none;
    }
    .activity-strip nav {
      margin-left: 0;
    }
    .activity-strip nav button {
      padding-inline: 6px;
    }
    .drawer-content {
      max-height: calc(100vh / var(--font-scale, 1) - 285px);
    }
    header:not(.activity-strip) {
      flex-wrap: wrap;
      gap: 6px;
    }
  }
</style>
