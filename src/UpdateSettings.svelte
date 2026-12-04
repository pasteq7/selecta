<script lang="ts">
  import { onMount } from 'svelte';
  import { message } from './lib/types';
  import { onUpdateStatus, updateAction, updatePrefs, updateStatus, type UpdateStatus } from './lib/updates';
  import ReleaseNotes from './ReleaseNotes.svelte';
  import UpdateProgress from './UpdateProgress.svelte';

  // Settings > Updates: one card with where this copy stands and the one thing to do next (a progress bar while
  // an update downloads), then the two automatic switches and release notes.
  // Rust owns checking, downloading and installing; this only shows the bounded status it sends.
  let status = $state<UpdateStatus | null>(null);
  let pending = $state(false);
  let restarting = $state(false);
  let error = $state('');

  onMount(() => {
    void updateStatus()
      .then((s) => (status = s))
      .catch((e) => (error = message(e)));
    return onUpdateStatus((s) => (status = s));
  });

  // `pending` only blocks repeat clicks; it never disables controls, since dimming every button
  // and switch for the few milliseconds a call takes made the whole panel flicker.
  async function run(task: () => Promise<UpdateStatus>) {
    if (pending) return;
    pending = true;
    error = '';
    try {
      status = await task();
    } catch (e) {
      error = message(e);
      restarting = false;
    } finally {
      pending = false;
    }
  }
  // Restarting only makes sense from a ready update; any other status means it didn't happen.
  $effect(() => {
    if (restarting && status && status.phase !== 'ready') restarting = false;
  });
  function restart() {
    restarting = true;
    void run(() => updateAction('restart'));
  }

  // Switches show their new state at once; each save sends both values, so the last one wins.
  let prefsSeq = 0;
  async function setPrefs(autoCheck: boolean, autoDownload: boolean) {
    if (!status) return;
    const mine = ++prefsSeq;
    status = { ...status, autoCheck, autoDownload };
    error = '';
    try {
      const next = await updatePrefs(autoCheck, autoDownload);
      if (mine === prefsSeq) status = next;
    } catch (e) {
      if (mine !== prefsSeq) return;
      error = message(e);
      status = await updateStatus().catch(() => status);
    }
  }

  const checked = (at: number | null) =>
    at ? new Date(at * 1000).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' }) : '';

  /** Downloading, preparing or restarting: the card shows a progress bar and no buttons. */
  const working = $derived(
    !!status && !status.unavailable && (restarting || status.phase === 'downloading' || status.phase === 'preparing')
  );
  /** The status icon: a check, a spinner, an arrow down (available), a restart arrow (ready) or an alert. */
  const icon = $derived.by(() => {
    if (!status || status.unavailable) return 'ok';
    if (restarting || status.phase === 'checking' || working) return 'spin';
    if (status.phase === 'failed') return 'error';
    if (status.phase === 'available') return 'download';
    if (status.phase === 'ready') return 'restart';
    return status.phase === 'upToDate' ? 'ok' : 'idle';
  });
  const title = $derived.by(() => {
    if (!status) return '';
    const v = status.version;
    if (status.unavailable) return `Selecta ${status.current}`;
    if (restarting) return `Restarting into Selecta ${v}…`;
    switch (status.phase) {
      case 'checking':
        return 'Checking for updates…';
      case 'upToDate':
        return 'Selecta is up to date';
      case 'available':
        return `Update available: Selecta ${v}`;
      case 'downloading':
        return `Downloading Selecta ${v}`;
      case 'preparing':
        return `Getting Selecta ${v} ready`;
      case 'ready':
        return 'Restart to finish updating';
      case 'failed':
        return 'Couldn’t update Selecta';
      default:
        return `Selecta ${status.current}`;
    }
  });
  const subtitle = $derived.by(() => {
    if (!status) return '';
    if (status.unavailable) return status.unavailable;
    if (restarting) return 'Selecta closes and opens again in a few seconds.';
    switch (status.phase) {
      case 'checking':
        return `Current version ${status.current}`;
      case 'upToDate':
        return `Version ${status.current}${status.checkedAt ? ` · Last checked ${checked(status.checkedAt)}` : ''}`;
      case 'available':
        return `You have ${status.current}.${status.skipped ? ' You skipped this version.' : ''}`;
      case 'downloading':
      case 'preparing':
        return 'You can keep listening. Playback isn’t interrupted.';
      case 'ready':
        return `Selecta ${status.version} is downloaded. It installs when you restart, or the next time you quit.`;
      case 'failed':
        return status.error ?? 'Something went wrong.';
      default:
        return status.autoCheck
          ? `Version ${status.current} · Checks for updates shortly after it starts`
          : `Version ${status.current} · Not checked yet`;
    }
  });
  const incoming = $derived(
    status?.version && !status.unavailable ? { version: status.version, date: status.date, notes: status.notes } : null
  );
</script>

<section class="update-settings" aria-label="Update settings">
  <h2>Updates</h2>
  {#if status}
    <div class="card" class:news={icon === 'download' || icon === 'restart'} class:failed={icon === 'error'}>
      <div class="head">
        <span class="glyph glyph-{icon}" aria-hidden="true">
          <svg viewBox="0 0 24 24">
            {#if icon === 'ok'}<path d="m7.5 12.5 3 3 6-6.5" />
            {:else if icon === 'idle'}<path d="M12 7.5V12l3 2" /><circle cx="12" cy="12" r="7.5" />
            {:else if icon === 'error'}<circle cx="12" cy="12" r="7.5" /><path d="M12 8.5v4M12 15.7h.01" />
            {:else if icon === 'spin'}<path d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3" class="spin" />
            {:else if icon === 'restart'}<path d="M18.5 12a6.5 6.5 0 1 1-1.9-4.6L18.5 9.3M18.5 4.8v4.5H14" />
            {:else}<path d="M12 5.5v10m-4.5-4.5L12 15.5l4.5-4.5M7 18.5h10" />{/if}
          </svg>
        </span>
        <div class="words">
          <p class="title" role="status">{title}</p>
          <p class="sub" class:bad={icon === 'error'}>{subtitle}</p>
          {#if status.updatedFrom && (status.phase === 'upToDate' || status.phase === 'idle')}<p class="welcome">
              Updated from {status.updatedFrom}. See what’s new in the release notes below.
            </p>{/if}
        </div>
        {#if !status.unavailable && !working}<div class="buttons">
            {#if status.phase === 'available'}
              {#if !status.skipped}<button class="link" onclick={() => run(() => updateAction('skip'))}>
                  Skip this version
                </button>{/if}
              {#if status.mode === 'notify'}
                {#if status.canOpenReleases}<button
                    class="primary"
                    onclick={() => run(() => updateAction('openReleases'))}
                  >
                    Open releases page
                  </button>{/if}
              {:else}<button class="primary" onclick={() => run(() => updateAction('download'))}>
                  Download update
                </button>{/if}
            {:else if status.phase === 'ready'}<button class="primary" onclick={restart}>Restart now</button>
            {:else if status.phase === 'failed'}<button onclick={() => run(() => updateAction('check'))}>
                Try again
              </button>
            {:else}<button disabled={status.phase === 'checking'} onclick={() => run(() => updateAction('check'))}>
                {status.phase === 'checking' ? 'Checking…' : 'Check for updates'}
              </button>{/if}
          </div>{/if}
      </div>
      {#if working}<UpdateProgress {status} {restarting} />{/if}
      {#if status.mode === 'notify' && status.phase === 'available'}<p class="portable">
          Selecta can’t write to this portable copy’s folder, so it can’t update itself. To update, quit Selecta, then
          extract the new zip into this folder and replace the files. Your profile folder is kept.
        </p>{/if}
      {#if error}<p class="bad alert" role="alert">{error}</p>{/if}
    </div>

    <div class="group">
      <h3>Automatic updates</h3>
      <label class="row">
        <div>
          <strong>Check for updates automatically</strong>
          <p>Shortly after Selecta starts, then once a day.</p>
        </div>
        <input
          aria-label="Check for updates automatically"
          type="checkbox"
          role="switch"
          checked={status.autoCheck}
          onchange={(e) => void setPrefs(e.currentTarget.checked, status?.autoDownload ?? true)}
        />
      </label>
      {#if status.mode !== 'notify'}<label class="row" class:off={!status.autoCheck}>
          <div>
            <strong>Download updates automatically</strong>
            <p>Downloads in the background without interrupting playback. The update installs when you quit Selecta.</p>
          </div>
          <input
            aria-label="Download updates automatically"
            type="checkbox"
            role="switch"
            disabled={!status.autoCheck}
            checked={status.autoDownload}
            onchange={(e) => void setPrefs(status?.autoCheck ?? true, e.currentTarget.checked)}
          />
        </label>{/if}
      <p class="privacy">
        Checking asks the Selecta releases page on GitHub for the latest version. Nothing else is sent. While an update
        downloads, Selecta backs up its databases to the profile’s backups folder, so a new version can always be rolled
        back.
      </p>
    </div>

    <ReleaseNotes current={status.current} {incoming} updatedFrom={status.updatedFrom} />
  {:else if error}<p class="bad" role="alert">{error}</p>{/if}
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
  }
  .card {
    max-width: 720px;
    padding: 18px 20px;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--panel);
    transition: border-color 0.3s;
  }
  .card.news {
    border-color: color-mix(in srgb, var(--accent) 50%, var(--line));
  }
  .card.failed {
    border-color: color-mix(in srgb, var(--error) 45%, var(--line));
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 14px 16px;
  }
  .glyph {
    flex: none;
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--accent) 14%, transparent);
    transition: background 0.3s;
  }
  .glyph svg {
    width: 20px;
    height: 20px;
    fill: none;
    stroke: var(--accent);
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: stroke 0.3s;
  }
  .glyph-ok {
    background: color-mix(in srgb, #4fb477 16%, transparent);
  }
  .glyph-ok svg {
    stroke: #4fb477;
  }
  .glyph-idle {
    background: color-mix(in srgb, var(--muted) 14%, transparent);
  }
  .glyph-idle svg {
    stroke: var(--muted);
  }
  .glyph-download,
  .glyph-restart {
    background: var(--accent);
  }
  .glyph-download svg,
  .glyph-restart svg {
    stroke: var(--on-accent);
  }
  .glyph-error {
    background: color-mix(in srgb, var(--error) 16%, transparent);
  }
  .glyph-error svg {
    stroke: var(--error);
  }
  .spin {
    transform-origin: 12px 12px;
    animation: turn 1s linear infinite;
  }
  @keyframes turn {
    to {
      transform: rotate(360deg);
    }
  }
  .words {
    flex: 1 1 260px;
    min-width: 0;
  }
  .title {
    margin: 0;
    font-size: 15px;
    font-weight: 500;
    letter-spacing: -0.01em;
    color: var(--ink);
  }
  .sub {
    overflow-wrap: anywhere;
  }
  .welcome {
    color: var(--accent);
  }
  .buttons {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    margin-left: auto;
  }
  .portable {
    margin: 14px 0 0 56px;
    max-width: 560px;
  }
  .alert {
    margin: 12px 0 0 56px;
  }
  .group {
    max-width: 720px;
    margin-top: 26px;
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
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    padding: 12px 0;
    border-bottom: 1px solid var(--line);
    cursor: pointer;
  }
  .row.off {
    cursor: default;
  }
  .row.off > div {
    opacity: 0.55;
  }
  .row > div {
    min-width: 0;
    max-width: 480px;
  }
  .row > input {
    flex: none;
  }
  strong {
    font-weight: 500;
    font-size: 13px;
  }
  .privacy {
    padding: 10px 0 0;
    max-width: 560px;
  }
  .update-settings > :global(.release-notes) {
    margin-top: 18px;
  }
  button {
    padding: 8px 16px;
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
  button.link {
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
    .spin {
      animation: none;
    }
    .card,
    .glyph,
    .glyph svg,
    button {
      transition: none;
    }
  }
</style>
