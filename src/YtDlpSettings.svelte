<script lang="ts">
  import { onMount } from 'svelte';
  import { changeYtDlp, readYtDlp, ytDlpElapsed, ytDlpProgress, ytdlp, type YtDlpChange } from './lib/ytdlp.svelte';

  // Settings > Extras: the yt-dlp that Discover's YouTube fallback uses. Install and uninstall ask first, in the
  // row; Rust runs winget (or yt-dlp's own updater) hidden and lib/ytdlp keeps the progress and the result.
  let confirm = $state<'' | 'install' | 'uninstall'>('');
  const status = $derived(ytdlp.status);

  function change(kind: YtDlpChange) {
    confirm = '';
    // The row shows the error.
    changeYtDlp(kind).catch(() => {});
  }
  onMount(() => {
    ytdlp.shown = true;
    void readYtDlp();
    return () => {
      ytdlp.shown = false;
      // A result that was on screen has been seen.
      if (!ytdlp.change) ytdlp.note = ytdlp.error = '';
    };
  });

  const line = $derived(
    !status
      ? 'Checking…'
      : status.installed
        ? `Installed · ${status.version ?? 'version unknown'}${status.winget ? ' · via winget' : ''}`
        : 'Not installed'
  );
</script>

<div class="ytdlp">
  <div class="row">
    <div>
      <strong>YouTube fallback (yt-dlp)</strong>
      <p>
        Plays a YouTube match in Discover when a record has no store clip. Once installed, switch it on in Discover's
        options. Update it if clips stop loading.
      </p>
      {#if !ytdlp.change && (status || !ytdlp.error)}<p class="state" class:ok={status?.installed}>
          <i></i>{line}
        </p>{/if}
    </div>
    {#if status && !ytdlp.change}<div class="buttons">
        {#if status.installed}
          {#if ytdlp.updateAvailable}<button onclick={() => change('update')}>Update</button>{/if}
          {#if status.winget}<button onclick={() => (confirm = 'uninstall')}>Uninstall</button>{/if}
        {:else if status.canInstall}<button onclick={() => (confirm = 'install')}>Install…</button>{/if}
      </div>{/if}
  </div>
  {#if ytdlp.change}<div class="progress">
      <p class="doing"><span role="status">{ytDlpProgress()}</span><span class="time">{ytDlpElapsed()}</span></p>
      <div class="bar" role="progressbar" aria-label={ytDlpProgress()}><span></span></div>
      {#if ytdlp.change !== 'uninstall'}<p>
          This can take several minutes: winget also gets FFmpeg and Deno, which yt-dlp needs. You can leave this page.
        </p>{/if}
    </div>{/if}
  {#if confirm && !ytdlp.change}
    <div class="confirm" role="group" aria-label={confirm === 'install' ? 'Install yt-dlp' : 'Uninstall yt-dlp'}>
      <p>
        {confirm === 'install'
          ? 'Installs yt-dlp for your account with winget, accepting its terms. With the FFmpeg and Deno it needs, that is a download of up to 275 MB.'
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
  {#if ytdlp.error}<p class="result bad" role="alert">{ytdlp.error}</p>{:else if ytdlp.note}<p
      class="result"
      role="status"
    >
      {ytdlp.note}
    </p>{/if}
</div>

<style>
  .row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    padding: 12px 0;
  }
  .row > div:first-child {
    min-width: 0;
    max-width: 480px;
  }
  .buttons {
    display: flex;
    flex: none;
    gap: 8px;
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
  .state {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 8px;
  }
  .state i {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--muted);
    flex: none;
  }
  .state.ok {
    color: var(--ink);
  }
  .state.ok i {
    background: #4fb477;
  }
  .progress {
    margin: 0 0 12px;
  }
  .doing {
    display: flex;
    justify-content: space-between;
    gap: 16px;
    margin-bottom: 6px;
    color: var(--ink);
  }
  .time {
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }
  /* winget doesn't say how far it is: the bar only shows that it is still at work. */
  .bar {
    height: 4px;
    margin-bottom: 8px;
    border-radius: 2px;
    background: var(--line);
    overflow: hidden;
  }
  .bar span {
    display: block;
    width: 30%;
    height: 100%;
    border-radius: 2px;
    background: var(--accent);
    animation: slide 1.4s ease-in-out infinite;
  }
  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(334%);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .bar span {
      width: 100%;
      opacity: 0.5;
      animation: none;
    }
  }
  .result {
    margin: 0 0 12px;
    white-space: pre-line;
    overflow-wrap: anywhere;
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
  button {
    padding: 8px 12px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--field);
    font-size: 12px;
  }
  button.primary {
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
