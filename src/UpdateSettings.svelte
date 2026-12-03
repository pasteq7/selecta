<script lang="ts">
  import { onMount } from 'svelte';
  import { message } from './lib/types';
  import { onUpdateStatus, updateAction, updatePrefs, updateStatus, type UpdateStatus } from './lib/updates';
  import ReleaseNotes from './ReleaseNotes.svelte';
  import UpdateProgress from './UpdateProgress.svelte';

  // Settings > Updates: where this copy stands, the path an update takes, release notes and the two automatic
  // switches. Rust owns checking, downloading and installing; this only shows the bounded status it sends.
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

  /** An update this copy is fetching or about to install itself. */
  const journey = $derived(
    !!status &&
      !status.unavailable &&
      status.mode !== 'notify' &&
      (restarting ||
        status.phase === 'downloading' ||
        status.phase === 'preparing' ||
        status.phase === 'ready' ||
        (status.phase === 'available' && !status.skipped))
  );
  const tone = $derived.by(() => {
    if (!status || status.unavailable) return 'quiet';
    if (status.phase === 'failed') return 'bad';
    if (restarting || ['checking', 'downloading', 'preparing'].includes(status.phase)) return 'busy';
    if (status.phase === 'available' || status.phase === 'ready') return 'news';
    return 'calm';
  });
  const title = $derived.by(() => {
    if (!status) return '';
    const v = status.version;
    if (status.unavailable) return `Selecta ${status.current}`;
    if (restarting) return `Restarting into Selecta ${v}`;
    switch (status.phase) {
      case 'checking':
        return 'Looking for updates…';
      case 'upToDate':
        return 'You’re up to date';
      case 'available':
        return `Selecta ${v} is available`;
      case 'downloading':
        return `Downloading Selecta ${v}`;
      case 'preparing':
        return `Preparing Selecta ${v}`;
      case 'ready':
        return `Selecta ${v} is ready`;
      case 'failed':
        return 'The update didn’t finish';
      default:
        return `Selecta ${status.current}`;
    }
  });
  const subtitle = $derived.by(() => {
    if (!status) return '';
    if (status.unavailable) return status.unavailable;
    switch (status.phase) {
      case 'upToDate':
        return `Selecta ${status.current} · checked ${checked(status.checkedAt)}`;
      case 'checking':
        return `Selecta ${status.current}`;
      case 'available':
        return `You have ${status.current}${status.skipped ? ' · you skipped this version' : ''}`;
      case 'downloading':
      case 'preparing':
      case 'ready':
        return `You have ${status.current}`;
      case 'failed':
        return status.error ?? 'Something went wrong.';
      default:
        return status.autoCheck ? 'Selecta checks shortly after it starts.' : 'Not checked yet.';
    }
  });
  const incoming = $derived(
    status?.version && !status.unavailable ? { version: status.version, date: status.date, notes: status.notes } : null
  );
</script>

<section class="update-settings" aria-label="Update settings">
  <h2>Updates</h2>
  {#if status}
    <div class="hero tone-{tone}">
      <span class="glyph" aria-hidden="true">
        <svg viewBox="0 0 24 24">
          {#if tone === 'calm' || tone === 'quiet'}<path d="m7 12.5 3.2 3.2L17 9" />
          {:else if tone === 'bad'}<path d="M12 7.5v5.5M12 16.5h.01" />
          {:else if tone === 'busy'}<path d="M20 12a8 8 0 1 1-2.3-5.7" class="spin" />
          {:else if status.phase === 'ready'}<path d="M19 12a7 7 0 1 1-2-4.9L19 9M19 4.5V9h-4.5" />
          {:else}<path d="M12 6v10m-4.5-4.5L12 16l4.5-4.5M7 19h10" />{/if}
        </svg>
      </span>
      <div class="words">
        <p class="title" role="status">{title}</p>
        <p class="sub" class:bad={status.phase === 'failed' && !status.unavailable}>{subtitle}</p>
        {#if status.updatedFrom && !journey && status.phase !== 'available'}<p class="welcome">
            Updated from {status.updatedFrom}. Here’s what changed.
          </p>{/if}
      </div>
      {#if !status.unavailable}<div class="buttons">
          {#if restarting || status.phase === 'downloading' || status.phase === 'preparing'}<!-- Working; nothing to press. -->
          {:else if status.phase === 'available'}
            {#if !status.skipped}<button class="ghost" onclick={() => run(() => updateAction('skip'))}>
                Skip this version
              </button>{/if}
            {#if status.mode === 'notify'}
              {#if status.canOpenReleases}<button
                  class="primary"
                  onclick={() => run(() => updateAction('openReleases'))}
                >
                  Open releases page
                </button>{/if}
            {:else}<button class="primary" onclick={() => run(() => updateAction('download'))}>Download</button>{/if}
          {:else if status.phase === 'ready'}<button class="primary" onclick={restart}>Restart now</button>
          {:else if status.phase === 'failed'}<button onclick={() => run(() => updateAction('check'))}>
              Try again
            </button>
          {:else}<button
              class="ghost"
              disabled={status.phase === 'checking'}
              onclick={() => run(() => updateAction('check'))}
            >
              Check now
            </button>{/if}
        </div>{/if}
    </div>
    {#if journey}<UpdateProgress {status} {restarting} />{/if}
    {#if status.mode === 'notify' && status.phase === 'available'}<p class="portable">
        Selecta can’t write to this portable copy’s folder, so it can’t update itself. To update, quit Selecta, then
        extract the new zip into this folder and replace the files. Your profile folder is kept.
      </p>{/if}
    {#if error}<p class="bad alert" role="alert">{error}</p>{/if}

    <ReleaseNotes current={status.current} {incoming} updatedFrom={status.updatedFrom} />

    <div class="group">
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
      {#if status.mode !== 'notify'}<label class="row">
          <div>
            <strong>Download updates automatically</strong>
            <p>
              Downloads and prepares in the background without interrupting playback. The update installs when you quit
              Selecta.
            </p>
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
  {:else if error}<p class="bad" role="alert">{error}</p>{/if}
</section>

<style>
  h2 {
    font-size: 22px;
    font-weight: 500;
    margin: 0 0 24px;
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
  .hero {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  .glyph {
    flex: none;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: 50%;
    border: 1px solid var(--line);
    background: var(--field);
    transition:
      border-color 0.4s,
      background 0.4s;
  }
  .glyph svg {
    width: 20px;
    height: 20px;
    fill: none;
    stroke: var(--muted);
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: stroke 0.4s;
  }
  .tone-calm .glyph svg,
  .tone-busy .glyph svg,
  .tone-news .glyph svg {
    stroke: var(--accent);
  }
  .tone-news .glyph {
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
    background: color-mix(in srgb, var(--accent) 12%, var(--field));
  }
  .tone-bad .glyph {
    border-color: color-mix(in srgb, var(--error) 50%, transparent);
  }
  .tone-bad .glyph svg {
    stroke: var(--error);
  }
  .spin {
    transform-origin: 12px 12px;
    animation: turn 1.4s linear infinite;
  }
  @keyframes turn {
    to {
      transform: rotate(360deg);
    }
  }
  .words {
    flex: 1;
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
    gap: 8px;
  }
  .portable {
    margin: 16px 0 0 60px;
    max-width: 560px;
  }
  .alert {
    margin: 12px 0 0 60px;
  }
  .update-settings > :global(.release-notes) {
    margin-top: 26px;
  }
  .group {
    margin-top: 14px;
    padding: 8px 0 0;
    border-top: 1px solid var(--line);
  }
  .row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    padding: 12px 0;
    cursor: pointer;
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
    padding: 8px 0 0;
    max-width: 560px;
  }
  button {
    padding: 8px 14px;
    border: 1px solid var(--line);
    border-radius: 999px;
    background: var(--field);
    color: var(--ink);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
    transition:
      background 0.2s,
      border-color 0.2s,
      opacity 0.2s;
  }
  button.ghost {
    background: none;
  }
  button:hover:not(:disabled) {
    border-color: color-mix(in srgb, var(--ink) 30%, var(--line));
  }
  button.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }
  button.primary:hover {
    background: color-mix(in srgb, var(--accent) 88%, var(--ink));
  }
  button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  @media (prefers-reduced-motion: reduce) {
    .spin {
      animation: none;
    }
    .glyph,
    .glyph svg,
    button {
      transition: none;
    }
  }
</style>
