<script lang="ts">
  import { onMount } from 'svelte';
  import { message } from './lib/types';
  import { onUpdateStatus, updateAction, updatePrefs, updateStatus, type UpdateStatus } from './lib/updates';

  // Settings > Updates: status, the two automatic switches and the actions. Rust owns checking,
  // downloading and installing; this only shows the bounded status it sends.
  let status = $state<UpdateStatus | null>(null);
  let pending = $state(false);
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
    } finally {
      pending = false;
    }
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
  const percent = (s: UpdateStatus) => (s.total ? Math.min(100, Math.floor((s.downloaded * 100) / s.total)) : null);
  const busy = $derived(status?.phase === 'checking' || status?.phase === 'downloading');
</script>

<section class="update-settings" aria-label="Update settings">
  <h2>Updates</h2>
  {#if status}
    <div class="row">
      <div>
        <strong>Selecta {status.current}</strong>
        <p role="status">
          {#if status.unavailable}{status.unavailable}
          {:else if status.phase === 'checking'}Checking for updates…
          {:else if status.phase === 'upToDate'}Up to date. Checked {checked(status.checkedAt)}.
          {:else if status.phase === 'available' && status.skipped}Selecta {status.version} is available (skipped).
          {:else if status.phase === 'available'}Selecta {status.version} is available.
          {:else if status.phase === 'downloading'}Downloading Selecta {status.version}{percent(status) !== null
              ? ` (${percent(status)}%)`
              : ''}…
          {:else if status.phase === 'ready'}Selecta {status.version} is ready. It installs when you quit Selecta.
          {:else if status.phase === 'failed'}<span class="bad">Update failed: {status.error}</span>
          {:else}Not checked yet.{/if}
        </p>
      </div>
      {#if !status.unavailable}<div class="buttons">
          {#if status.phase === 'available'}
            {#if !status.skipped}<button disabled={busy} onclick={() => run(() => updateAction('skip'))}>
                Skip this version
              </button>{/if}
            {#if status.mode === 'notify'}
              {#if status.canOpenReleases}<button
                  class="primary"
                  disabled={busy}
                  onclick={() => run(() => updateAction('openReleases'))}
                >
                  Open releases page
                </button>{/if}
            {:else}
              <button class="primary" disabled={busy} onclick={() => run(() => updateAction('download'))}>
                Download
              </button>
            {/if}
          {:else if status.phase === 'ready'}
            <button class="primary" disabled={busy} onclick={() => run(() => updateAction('restart'))}>
              Restart now
            </button>
          {:else}
            <button disabled={busy} onclick={() => run(() => updateAction('check'))}>Check now</button>
          {/if}
        </div>{/if}
    </div>
    {#if status.mode === 'notify' && status.phase === 'available'}<p class="portable">
        Selecta can't write to this portable copy's folder, so it can't update itself. To update, quit Selecta, then
        extract the new zip into this folder and replace the files. Your profile folder is kept.
      </p>{/if}
    {#if status.notes && status.phase !== 'upToDate'}<div class="notes">
        <h3>What's new{status.date ? ` · ${status.date}` : ''}</h3>
        <p>{status.notes}</p>
      </div>{/if}
    <div class="group">
      <label class="row check">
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
      {#if status.mode !== 'notify'}<label class="row check">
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
        Checking asks the Selecta releases page on GitHub for the latest version. Nothing else is sent. Before a new
        version first opens your library, Selecta backs up its databases to the profile's backups folder.
      </p>
    </div>
  {/if}
  {#if error}<p class="bad" role="alert">{error}</p>{/if}
</section>

<style>
  h2 {
    font-size: 22px;
    font-weight: 500;
    margin: 0 0 20px;
  }
  h3 {
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--muted);
    margin: 0 0 6px;
  }
  strong {
    font-weight: 500;
    font-size: 13px;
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
  .row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    padding: 12px 0;
  }
  .row > div {
    min-width: 0;
    max-width: 480px;
  }
  .row > input,
  .buttons {
    flex: none;
  }
  .buttons {
    display: flex;
    gap: 8px;
  }
  .check {
    cursor: pointer;
  }
  .notes {
    padding: 4px 0 16px;
  }
  .portable {
    margin: 0 0 12px;
    max-width: 560px;
  }
  .notes p {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    max-height: 220px;
    overflow: auto;
  }
  .group {
    padding: 8px 0 0;
    border-top: 1px solid var(--line);
  }
  .privacy {
    padding: 8px 0 0;
    max-width: 560px;
  }
  button {
    padding: 8px 12px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--field);
    color: var(--ink);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  button.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
