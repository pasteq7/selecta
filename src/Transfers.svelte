<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { onPush, TRANSFERS_CHANGED } from './lib/push';
  import { invoke } from '@tauri-apps/api/core';
  import { duration, message, type Root } from './lib/types';
  import {
    jobTitle,
    linkSite,
    jobState,
    rootCaption,
    fileSize,
    lastLogLine,
    rememberedOptions,
    jobTone,
    type FolderWatch,
    type FreshPlan,
    type TransferJob as Job,
    type TransferStatus as Status,
    type TransferTab,
    type ImportDraft,
  } from './lib/transfers';
  import AiActivity from './AiActivity.svelte';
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
    onprograms,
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
    onprograms: () => void;
  } = $props();
  let draft = $state<ImportDraft>({
    id: 0,
    root: '',
    destination: '',
    genre: '',
    replaceGenre: true,
    clean: true,
    remove: false,
  });
  let status = $state<Status | null>(null),
    error = $state(''),
    pending = $state(false),
    selected = $state<number | null>(null),
    log = $state(''),
    stripLine = $state<{ id: number; text: string } | null>(null),
    logTab = $state(false),
    removeJob = $state<Job | null>(null),
    fresh = $state<{ id: number; plan: FreshPlan } | null>(null);
  let programId = $state(''),
    url = $state(''),
    runRoot = $state(''),
    height = $state(Math.max(160, Math.min(600, Number(localStorage.getItem('selecta.activityHeight')) || 300))),
    following = $state(true),
    manual = $state(false),
    runView = $state<'overview' | 'terminal'>(
      localStorage.getItem('selecta.runView') === 'terminal' ? 'terminal' : 'overview'
    ),
    watches = $state<Record<number, FolderWatch>>({}),
    now = $state(Date.now());
  let terminal = $state<HTMLElement>();
  let statusEpoch = 0;
  let active = true,
    polling = false,
    seenReview = 0,
    seenRevision = -1,
    lastRequested: number | null = null;
  const completed = new Set<number>();
  const trackOrder = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });
  const jobs = $derived(status?.jobs ?? []),
    current = $derived(jobs.find((j) => j.id === selected)),
    review = $derived(status?.review),
    reviewJob = $derived(jobs.find((j) => j.id === review?.fromRun));
  const running = $derived(jobs.filter((j) => ['running', 'importing', 'removing'].includes(j.state)).length),
    queued = $derived(jobs.filter((j) => j.state === 'queued').length),
    ready = $derived(jobs.filter((j) => j.state === 'awaitingReview').length);
  const watch = $derived(current ? watches[current.id] : undefined),
    // Track order (01, 02 … 10) reads better than arrival order once a release is half done.
    music = $derived(
      [...(watch?.files ?? [])]
        .filter((f) => f.status !== 'other')
        .sort((a, b) => trackOrder.compare(a.folder, b.folder) || trackOrder.compare(a.name, b.name))
    ),
    writing = $derived(music.filter((f) => f.status !== 'complete').length),
    // A release sent from Discover knows its track count, so "3 of 12" counts toward the whole album.
    expected = $derived(current?.kind === 'program' ? (current.expectedTracks ?? 0) : 0),
    trackTotal = $derived(Math.max(expected, music.length)),
    missing = $derived(
      current && !['queued', 'running'].includes(current.state) && music.length ? expected - music.length : 0
    ),
    lastLine = $derived(lastLogLine(log)),
    // While a program runs, its latest log line says most; otherwise the run's own phase.
    statusText = $derived(
      current?.state === 'running' && current.kind === 'program' && lastLine ? lastLine : (current?.phase ?? '')
    ),
    share = $derived(
      current?.kind === 'program'
        ? trackTotal
          ? (watch?.complete ?? 0) / trackTotal
          : 0
        : current?.total
          ? Math.min(current.progress, current.total) / current.total
          : 0
    ),
    elapsed = $derived(
      current?.state === 'running' && current.startedAt ? duration(Math.max(0, now - current.startedAt) / 1000) : ''
    );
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
  // Collapsed, the strip shows the running program's latest log line where it would say "1 running".
  const liveLine = $derived(
    !open && !ready && !review && jobs.some((j) => j.id === stripLine?.id && j.state === 'running')
      ? (stripLine?.text ?? '')
      : ''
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
          ...rememberedOptions(next.review.fromRun !== null),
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
      if (open && tab === 'activity' && runView === 'overview') await watchRun();
      if (!open) {
        const live = next.jobs.find((j) => j.kind === 'program' && j.state === 'running');
        const text = live ? lastLogLine(await action<string>('log', { id: live.id })) : '';
        if (active) stripLine = live ? { id: live.id, text } : null;
      }
    } catch (e) {
      if (active) error = message(e);
    } finally {
      polling = false;
      if (refreshAgain && active) void refresh();
    }
  }
  // The overview lists what the selected run has written to its working folder so far. A finished
  // run whose folder no longer holds anything new keeps the last list it showed.
  let watching = false;
  async function watchRun() {
    const job = current;
    if (!job || job.kind !== 'program' || watching) return;
    watching = true;
    try {
      const next = await action<FolderWatch>('watch', { id: job.id });
      const previous = watches[job.id];
      if (!active) return;
      watches[job.id] = next.files.length || !previous ? next : { ...previous, live: next.live };
    } catch {
      // The monitor is a courtesy view; the run itself reports real errors.
    } finally {
      watching = false;
    }
  }
  function setRunView(view: 'overview' | 'terminal') {
    runView = view;
    localStorage.setItem('selecta.runView', view);
    following = true;
    void refresh();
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
        manual = false;
        url = '';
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
    manual = false;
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
  // A quiet program sends no pings, so while one runs in view the overview polls its folder and the clock ticks.
  $effect(() => {
    if (!open || tab !== 'activity' || current?.state !== 'running') return;
    const program = current.kind === 'program';
    const timer = setInterval(() => {
      now = Date.now();
      if (program && runView === 'overview') void watchRun();
    }, 1500);
    return () => clearInterval(timer);
  });
  // Opening the drawer or switching what it shows reads the log for it once; pings keep it current.
  $effect(() => {
    void [open, tab, logTab, selected, runView];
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
        <span aria-hidden="true">›_</span> Activity
        {#if liveLine}<span class="activity-summary" title={liveLine}>{liveLine}</span>{:else}<span
            class="activity-summary"
            role="status"
          >
            {summary}
          </span>{/if}
      </button>{#if open}<nav aria-label="Activity views">
          {#each [['activity', 'Runs'], ['imports', 'Import'], ['ai', 'Discovery']] as [key, label]}<button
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
        {#if tab === 'ai'}<AiActivity jobs={aiJobs} onclear={onaiclear} />{:else}<div class="activity-layout">
            <nav class="job-list" aria-label="Program and import jobs">
              <div class="list-tools">
                {#if tab === 'activity'}<button
                    class="quiet-button"
                    class:on={manual}
                    aria-expanded={manual}
                    onclick={() => (manual = !manual)}
                  >
                    + Run a URL
                  </button>{/if}<button
                  class="quiet-button"
                  disabled={pending || !finished}
                  title="Clear completed activities"
                  onclick={() => run('clearFinished')}
                >
                  Clear finished
                </button>
              </div>
              {#each jobs as j (j.id)}<button
                  class="job"
                  class:active={!manual && (selected === j.id || (tab === 'imports' && review?.fromRun === j.id))}
                  onclick={() => selectJob(j)}
                >
                  <span class="dot {jobTone(j)}" aria-hidden="true"></span><span class="job-text">
                    <strong>{jobTitle(j)}</strong><span>
                      {j.kind === 'program' ? j.label : 'Import'}{['running', 'complete'].includes(j.state)
                        ? ''
                        : ` · ${jobState(j)}`}
                    </span>{#if j.state === 'queued' && status?.chain}<small>Waiting for import review</small>{/if}
                  </span>
                </button>{/each}{#if !jobs.length}<p class="quiet">No runs yet.</p>{/if}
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
                  <p>Pick a folder or ZIPs, then choose where they go. Originals stay untouched.</p>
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
              {:else if manual}<section class="manual-run" aria-label="Run a pasted URL">
                  <h2>Run a URL</h2>
                  {#if status?.programs.length}<div class="manual-fields">
                      <label>
                        Program<select aria-label="External program" bind:value={programId}>
                          <option value="">Choose program</option>{#each status.programs as p}<option
                              value={String(p.id)}
                            >
                              {p.label}
                            </option>{/each}
                        </select>
                      </label><label class="grow">
                        URL<input aria-label="Program URL" bind:value={url} placeholder="https://…" />
                      </label><label>
                        Working music root<select aria-label="Working music root" bind:value={runRoot}>
                          <option value="">Use program setting</option>{#each roots as r}<option value={String(r.id)}>
                              {rootCaption(r)}
                            </option>{/each}
                        </select>
                      </label>
                    </div>
                    <div class="buttons">
                      <button
                        class="primary"
                        disabled={pending || !programId || !url}
                        onclick={() =>
                          run('run', { programId: Number(programId), url, rootId: runRoot ? Number(runRoot) : null })}
                      >
                        Queue run
                      </button><button class="link" onclick={onprograms}>Program settings</button>
                    </div>{:else}<div class="buttons">
                      <button class="primary" onclick={onprograms}>Set up an external program</button>
                    </div>{/if}
                </section>
              {:else if current}<section class="run" aria-label="Run">
                  <header class="run-head">
                    <span class="dot large {jobTone(current)}" aria-hidden="true"></span>
                    <div class="run-title">
                      <h2>{jobTitle(current)}</h2>
                      {#if current.kind === 'program' && (current.artist || current.url)}<p class="byline">
                          {#if current.artist}<span class="artist">{current.artist}</span>{/if}{#if current.url}<button
                              class="site"
                              title={current.url}
                              aria-label={`Open ${current.url} in the browser`}
                              disabled={pending}
                              onclick={() => run('openLink', { id: current!.id })}
                            >
                              {linkSite(current.url)} ↗
                            </button>{/if}
                        </p>{/if}
                      <small>
                        {[
                          current.kind === 'program' ? current.label : 'Import',
                          elapsed || jobState(current),
                          current.exitCode ? `Exit ${current.exitCode}` : '',
                        ]
                          .filter(Boolean)
                          .join(' · ')}
                      </small>
                    </div>
                    {#if current.kind === 'program'}<div class="segmented" role="group" aria-label="Run view">
                        <button aria-pressed={runView === 'overview'} onclick={() => setRunView('overview')}>
                          Overview
                        </button><button aria-pressed={runView === 'terminal'} onclick={() => setRunView('terminal')}>
                          Terminal
                        </button>
                      </div>{/if}
                    {#if ['running', 'queued'].includes(current.state)}<button
                        disabled={pending}
                        onclick={() => run('cancel', { id: current!.id })}
                      >
                        {current.kind === 'program' ? 'Stop' : 'Cancel'}
                      </button>{:else if current.kind === 'program' && current.retryable}<button
                        class:primary={['failed', 'cancelled'].includes(current.state)}
                        disabled={pending}
                        title="Run again in the same folder with the program's current settings, keeping what earlier attempts downloaded: files from every attempt import together as one album"
                        onclick={() => run('retry', { id: current!.id })}
                      >
                        Retry
                      </button><button
                        disabled={pending}
                        title="Delete what earlier attempts left in the working folder, then run again from scratch with the program's current settings"
                        onclick={async () => {
                          const id = current!.id;
                          const plan = (await run('freshPlan', { id })) as FreshPlan | null;
                          if (plan) fresh = { id, plan };
                        }}
                      >
                        Start fresh…
                      </button>{/if}
                  </header>
                  {#if current.kind === 'program' && runView === 'terminal'}<div class="terminal-pane">
                      <pre
                        class="terminal-output fill"
                        aria-label="Program terminal"
                        bind:this={terminal}
                        onscroll={() => {
                          if (terminal)
                            following = terminal.scrollHeight - terminal.scrollTop - terminal.clientHeight < 40;
                        }}>{log ||
                          (['running', 'queued'].includes(current.state)
                            ? 'Waiting for program output…'
                            : 'No captured output.')}</pre>
                      {#if !following}<button
                          class="jump"
                          onclick={() => {
                            following = true;
                            if (terminal) terminal.scrollTop = terminal.scrollHeight;
                          }}
                        >
                          Jump to latest ↓
                        </button>{/if}
                    </div>{:else}<div class="zen">
                      {#if current.kind === 'program' || current.total}<div class="progress-row" role="status">
                          <span class="count">
                            {#if current.kind === 'program'}{#if music.length}<strong>{watch?.complete ?? 0}</strong> of {trackTotal}
                                ready{#if missing > 0}<span class="missing">
                                    · {missing} missing
                                  </span>{/if}{:else if current.state === 'running'}Waiting for {expected
                                  ? `${expected} tracks`
                                  : 'tracks'}{:else}No new tracks{/if}{:else}<strong>
                                {current.progress}
                              </strong>
                              of {current.total} files{/if}
                          </span>
                          {#if !current.error}<span class="whisper" title={statusText}>{statusText}</span>{/if}
                        </div>
                        <div class="line" aria-hidden="true">
                          <i class:live={current.state === 'running'} style={`width:${share * 100}%`}></i>
                        </div>{:else if !current.error}<p class="whisper">{current.phase}</p>{/if}
                      {#if current.error}<p class="error" role="alert">{current.error}</p>{/if}
                      {#each current.warnings as warning}<p class="quiet">{warning}</p>{/each}
                      {#if current.kind === 'program' && music.length}<ul
                          class="files"
                          aria-label="New music files in the working folder"
                        >
                          {#each music as f (`${f.folder}/${f.name}`)}<li
                              class={f.status}
                              title={f.folder ? `${f.folder}/${f.name}` : f.name}
                            >
                              <span class="mark" aria-label={f.status === 'complete' ? 'Complete' : 'In progress'}>
                                {f.status === 'complete' ? '✓' : ''}
                              </span><span class="file-name">
                                {f.status === 'partial' ? f.name.replace(/\.[^.]+$/, '') : f.name}
                              </span><span class="file-size">
                                {fileSize(f.bytes)}
                              </span>
                            </li>{/each}
                        </ul>{/if}
                    </div>{/if}
                  {#if current.state === 'awaitingReview' || (current.kind === 'import' && current.state === 'complete') || (current.kind === 'import' && ['failed', 'interrupted', 'cancelled'].includes(current.state) && !current.published.length) || !['queued', 'running', 'awaitingReview', 'importing', 'removing'].includes(current.state)}<div
                      class="buttons run-actions"
                    >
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
                          class="link"
                          disabled={pending}
                          onclick={() => run('remove', { id: current!.id })}
                        >
                          Remove entry
                        </button>{/if}
                    </div>{/if}
                  {#if watch?.folder}<details class="recovery">
                      <summary>Details</summary>
                      <p>Working folder: {watch.folder}</p>
                    </details>{/if}
                </section>
              {:else}<div class="zen empty-state">
                  <p>No runs yet</p>
                  <div class="buttons">
                    <button class="primary" onclick={() => (manual = true)}>Run a URL</button><button
                      class="link"
                      onclick={onprograms}
                    >
                      Program settings
                    </button>
                  </div>
                </div>{/if}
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
{#if fresh}<dialog class="remove-confirm" use:openRemoval onclose={() => (fresh = null)}>
    <h2>Start this run fresh?</h2>
    {#if fresh.plan.files || fresh.plan.folders}<p>
        Deletes what earlier attempts left in <strong>{fresh.plan.folder}</strong>: {fresh.plan.files}
        {fresh.plan.files === 1 ? 'file' : 'files'} ({fileSize(fresh.plan.bytes)}){#if fresh.plan.folders}
          and {fresh.plan.folders} {fresh.plan.folders === 1 ? 'folder' : 'folders'}{/if}. Anything that was there
        before the run, or has changed since this check, is kept.
      </p>
      <ul class="fresh-paths" aria-label="What will be deleted">
        {#each fresh.plan.paths as path (path)}<li>{path}</li>{/each}
        {#if fresh.plan.more}<li class="quiet">…and {fresh.plan.more} more</li>{/if}
      </ul>{:else}<p>Earlier attempts left nothing in <strong>{fresh.plan.folder}</strong>.</p>{/if}
    <p>The program then runs again from scratch with its current settings.</p>
    <div class="buttons">
      <button
        class="primary"
        onclick={async () => {
          const id = fresh!.id;
          fresh = null;
          await run('startFresh', { id });
        }}
      >
        {fresh.plan.files || fresh.plan.folders ? 'Delete and run again' : 'Run again'}
      </button><button onclick={() => (fresh = null)}>Cancel</button>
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
    border-color: var(--accent);
  }
  button.link {
    border-color: transparent;
    color: var(--muted);
  }
  button.link:hover:not(:disabled) {
    color: var(--ink);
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
    min-width: 0;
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
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .show-activity {
    flex: none;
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
    grid-template-columns: 220px minmax(0, 1fr);
    flex: 1;
    min-height: 0;
    min-width: 0;
    grid-template-rows: minmax(0, 1fr);
    overflow: hidden;
  }
  /* Run list */
  .job-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 10px 8px 12px;
    border-right: 1px solid var(--line);
    min-width: 0;
    min-height: 0;
    overflow: auto;
  }
  .list-tools {
    display: flex;
    justify-content: space-between;
    gap: 4px;
    margin-bottom: 6px;
  }
  .quiet-button {
    border-color: transparent;
    color: var(--muted);
    padding: 5px 8px;
  }
  .quiet-button:hover:not(:disabled),
  .quiet-button.on {
    color: var(--accent);
  }
  .quiet-button:disabled {
    opacity: 0.45;
  }
  .job {
    text-align: left;
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: start;
    gap: 10px;
    padding: 8px 10px;
    border-color: transparent;
    border-radius: 6px;
    overflow-wrap: anywhere;
  }
  .job:hover {
    background: color-mix(in srgb, var(--panel) 60%, transparent);
  }
  .job.active {
    background: var(--panel);
  }
  .job-text {
    display: grid;
    gap: 3px;
    min-width: 0;
  }
  .job strong {
    font-size: 12px;
    font-weight: 500;
  }
  .job span span,
  .job small {
    color: var(--muted);
    font-size: 10px;
  }
  .dot {
    width: 7px;
    height: 7px;
    margin-top: 5px;
    border-radius: 50%;
    background: var(--muted);
    opacity: 0.5;
    flex: none;
  }
  .dot.large {
    width: 8px;
    height: 8px;
    margin-top: 7px;
  }
  .dot.live,
  .dot.ready,
  .dot.done {
    background: var(--accent);
    opacity: 1;
  }
  .dot.done {
    opacity: 0.55;
  }
  .dot.queued {
    background: transparent;
    box-shadow: inset 0 0 0 1.5px var(--muted);
  }
  .dot.failed {
    background: var(--error);
    opacity: 1;
  }
  .dot.live {
    animation: breathe 2.4s ease-in-out infinite;
  }
  @keyframes breathe {
    0%,
    100% {
      box-shadow: 0 0 0 0 color-mix(in srgb, var(--accent) 45%, transparent);
    }
    50% {
      box-shadow: 0 0 0 5px color-mix(in srgb, var(--accent) 0%, transparent);
    }
  }
  /* Detail */
  .job-detail {
    padding: 18px 24px;
    min-width: 0;
    min-height: 0;
    overflow: auto;
    display: flex;
    flex-direction: column;
  }
  .run {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    width: 100%;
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
  /* Stays put while the file list scrolls, so the view toggle and Stop are always at hand. */
  .run-head {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    flex-wrap: wrap;
    position: sticky;
    top: -18px;
    z-index: 1;
    margin-top: -18px;
    padding: 18px 0 8px;
    background: var(--field);
  }
  .run-title {
    flex: 1;
    min-width: 160px;
  }
  .run-title h2 {
    font-size: 15px;
    margin-bottom: 1px;
  }
  /* Artist and link: one quiet line between the album and the run's own details. */
  .byline {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
    margin: 0 0 2px;
    font-size: 12px;
    color: var(--muted);
  }
  .byline .artist {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .byline .site {
    flex: none;
    padding: 0;
    border: 0;
    background: none;
    font: inherit;
    color: var(--muted);
    cursor: pointer;
  }
  .byline .artist + .site::before {
    content: '·';
    margin-right: 8px;
    color: var(--muted);
  }
  .byline .site:hover,
  .byline .site:focus-visible {
    color: var(--accent);
    text-decoration: underline;
  }
  .segmented {
    display: inline-flex;
    padding: 2px;
    border: 1px solid var(--line);
    border-radius: 7px;
    background: var(--canvas);
  }
  .segmented button {
    border: 0;
    border-radius: 5px;
    padding: 4px 10px;
    color: var(--muted);
  }
  .segmented button[aria-pressed='true'] {
    background: var(--panel);
    color: var(--ink);
    box-shadow: 0 1px 2px #0002;
  }
  .buttons {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    margin: 10px 0;
  }
  .run-actions,
  .run .recovery {
    margin-left: 20px;
  }
  .run-actions {
    margin-top: 14px;
  }
  /* Overview: one number, one line of progress, one line of status, then the files. */
  .zen {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: 18px;
    padding-left: 20px;
    min-width: 0;
  }
  .zen p {
    margin: 0;
  }
  .progress-row {
    display: flex;
    align-items: baseline;
    gap: 16px;
    min-width: 0;
  }
  .count {
    flex: none;
    font-size: 12px;
    color: var(--muted);
  }
  .count strong {
    font-size: 13px;
    font-weight: 600;
    color: var(--ink);
    font-variant-numeric: tabular-nums;
  }
  /* Quiet but legible: a nudge to Retry, not an error. */
  .count .missing {
    color: var(--ink);
  }
  .progress-row .whisper {
    flex: 1;
    min-width: 0;
    text-align: right;
  }
  .line {
    height: 2px;
    border-radius: 1px;
    background: color-mix(in srgb, var(--line) 70%, transparent);
    overflow: hidden;
  }
  .line i {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 0.6s ease;
  }
  .line i.live {
    min-width: 6%;
    animation: glow 2.4s ease-in-out infinite;
  }
  @keyframes glow {
    50% {
      opacity: 0.45;
    }
  }
  .whisper {
    font:
      10.5px/1.6 Consolas,
      monospace;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .quiet {
    color: var(--muted);
  }
  /* Wide drawers flow the tracks into columns (top to bottom, so track order still reads naturally). */
  .files {
    list-style: none;
    margin: 8px 0 0;
    padding: 0;
    columns: 420px;
    column-gap: 48px;
  }
  .files li {
    break-inside: avoid;
    display: grid;
    grid-template-columns: 14px minmax(0, 1fr) auto;
    align-items: center;
    gap: 12px;
    padding: 5px 0;
    font-size: 12px;
  }
  .mark {
    color: var(--accent);
    font-size: 11px;
    line-height: 1;
    text-align: center;
  }
  .files li:not(.complete) .mark::before {
    content: '';
    display: inline-block;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    border: 1.5px solid color-mix(in srgb, var(--muted) 50%, transparent);
    border-top-color: var(--accent);
    animation: spin 1.1s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .file-name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .files li:not(.complete) .file-name {
    color: var(--muted);
  }
  .file-size {
    font-size: 10px;
    color: var(--muted);
    opacity: 0.7;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .empty-state {
    margin: auto;
    max-width: 420px;
    text-align: center;
    align-items: center;
  }
  .empty-state .buttons {
    justify-content: center;
  }
  /* Terminal */
  .terminal-pane {
    position: relative;
    flex: 1;
    min-height: 120px;
    display: flex;
    margin-top: 12px;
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
  .terminal-output.fill {
    flex: 1;
    margin: 0;
    max-height: none;
  }
  .jump {
    position: absolute;
    right: 14px;
    bottom: 12px;
    background: var(--panel);
    border-radius: 999px;
    padding: 5px 12px;
    box-shadow: 0 2px 8px #0003;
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
    color: var(--muted);
  }
  /* Run a URL */
  .manual-run {
    max-width: 760px;
  }
  .manual-fields {
    display: flex;
    gap: 12px;
    align-items: end;
    flex-wrap: wrap;
    margin-top: 14px;
  }
  .manual-fields label {
    display: grid;
    gap: 7px;
    font-size: 11px;
    min-width: 0;
  }
  .manual-fields label.grow {
    flex: 1;
    min-width: 200px;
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
  .fresh-paths {
    max-height: 30vh;
    overflow: auto;
    margin: 0 0 12px;
    padding: 8px 12px;
    list-style: none;
    font:
      12px/1.6 Consolas,
      monospace;
    background: var(--field);
    border: 1px solid var(--line);
    border-radius: 6px;
  }
  .fresh-paths li {
    overflow-wrap: anywhere;
  }
  .remove-confirm::backdrop {
    background: #0008;
  }
  @media (prefers-reduced-motion: reduce) {
    .dot.live,
    .line i.live,
    .files li:not(.complete) .mark::before {
      animation: none;
    }
  }
  @media (max-width: 760px) {
    .activity-layout {
      grid-template-columns: 150px minmax(0, 1fr);
    }
    .job-list {
      padding: 8px 4px;
    }
    .list-tools {
      flex-direction: column;
      align-items: flex-start;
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
      grid-template-rows: auto minmax(0, 1fr);
    }
    .job-list {
      flex-direction: row;
      max-height: 86px;
      border-right: 0;
      border-bottom: 1px solid var(--line);
      overflow: auto;
    }
    .list-tools {
      flex-direction: column;
      margin: 0;
    }
    .job {
      min-width: 130px;
      max-width: 180px;
      flex: none;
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
  }
</style>
