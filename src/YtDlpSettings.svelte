<script lang="ts">
  import { onMount } from 'svelte';
  import { discoveryAction as act } from './lib/discovery';
  import { message } from './lib/types';
  import './settings-form.css';

  // Settings > External programs: the yt-dlp that Discover's YouTube fallback uses. Install and uninstall ask
  // first, in the card; Rust runs winget (or yt-dlp's own updater) hidden and reports where it stands.
  type Status = {
    installed: boolean;
    version: string | null;
    winget: boolean;
    path: string | null;
    canInstall: boolean;
  };

  let status = $state<Status | null>(null),
    busy = $state<'' | 'install' | 'update' | 'uninstall'>(''),
    confirm = $state<'' | 'install' | 'uninstall'>(''),
    updateAvailable = $state(false),
    note = $state(''),
    error = $state('');
  let updateCheck = 0;

  async function checkForUpdate() {
    const request = ++updateCheck;
    updateAvailable = false;
    if (!status?.installed) return;
    const available = await act<boolean>('ytDlpUpdateAvailable').catch(() => false);
    if (request === updateCheck) updateAvailable = available;
  }

  onMount(() => {
    act<Status>('ytDlpStatus')
      .then((s) => {
        status = s;
        void checkForUpdate();
      })
      .catch((e) => (error = message(e)));
  });

  async function change(kind: 'install' | 'update' | 'uninstall') {
    ++updateCheck;
    updateAvailable = false;
    confirm = '';
    busy = kind;
    note = '';
    error = '';
    try {
      if (kind === 'update') {
        const r = await act<{ status: Status; updated: boolean }>('updateYtDlp');
        status = r.status;
        note = r.updated ? `Updated to ${r.status.version}.` : 'yt-dlp is already up to date.';
      } else {
        status = await act<Status>(kind === 'install' ? 'installYtDlp' : 'uninstallYtDlp');
        note = kind === 'install' ? 'yt-dlp is installed.' : 'yt-dlp is uninstalled.';
      }
    } catch (e) {
      error = message(e);
      status = await act<Status>('ytDlpStatus').catch(() => status);
    } finally {
      busy = '';
      void checkForUpdate();
    }
  }

  const line = $derived(
    busy === 'install'
      ? 'Installing yt-dlp…'
      : busy === 'update'
        ? 'Updating yt-dlp…'
        : busy === 'uninstall'
          ? 'Uninstalling yt-dlp…'
          : !status
            ? 'Checking…'
            : status.installed
              ? `Installed · ${status.version ?? 'version unknown'}${status.winget ? ' · via winget' : ''}`
              : 'Not installed'
  );
</script>

<section class="settings-card ytdlp" aria-label="yt-dlp">
  <h2>yt-dlp</h2>
  <p>
    Discover’s YouTube fallback uses yt-dlp to play a YouTube match when a record has no store clip. YouTube changes
    often, so update it if clips stop loading.
  </p>
  <div class="controls">
    <span class="check-result" class:ok={status?.installed && !busy} role="status"><i></i>{line}</span>
    {#if status && !busy}
      {#if status.installed}
        {#if updateAvailable}<button onclick={() => change('update')}>Update</button>{/if}
        {#if status.winget}<button onclick={() => (confirm = 'uninstall')}>Uninstall</button>{/if}
      {:else if status.canInstall}<button onclick={() => (confirm = 'install')}>Install</button>{/if}
    {/if}
  </div>
  {#if confirm}
    <div class="confirm" role="group" aria-label={confirm === 'install' ? 'Install yt-dlp' : 'Uninstall yt-dlp'}>
      <p>
        {confirm === 'install'
          ? 'Installs yt-dlp (about 25 MB) for your account with winget, accepting its terms.'
          : 'Removes yt-dlp with winget. The YouTube fallback stops until you install it again.'}
      </p>
      <button onclick={() => (confirm = '')}>Cancel</button><button
        class="primary"
        onclick={() => change(confirm || 'install')}
      >
        {confirm === 'install' ? 'Install' : 'Uninstall'}
      </button>
    </div>
  {/if}
  {#if status && !status.installed && !status.canInstall}<p>
      winget isn’t available here. Install yt-dlp yourself: <code>
        winget install --id yt-dlp.yt-dlp --exact --source winget
      </code>
    </p>{/if}
  {#if status?.installed && !status.winget && status.path}<p>
      This copy wasn’t installed with winget, so Selecta can update it but leaves removing it to you. It’s at
      <code>{status.path}</code>
    </p>{/if}
  {#if error}<p class="bad" role="alert">{error}</p>{:else if note}<p>{note}</p>{/if}
</section>

<style>
  /* Sits under External programs, which has no card padding of its own: line up with it. */
  .ytdlp {
    margin: 28px 0 0;
    padding: 22px 0 0;
    border-top: 1px solid var(--line);
  }
  .confirm {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    margin: 0 0 14px;
  }
  .confirm p {
    flex: 1 1 280px;
    margin: 0;
  }
  .ytdlp button.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }
  .bad {
    color: var(--error);
  }
  code {
    font-size: 11px;
    overflow-wrap: anywhere;
  }
</style>
