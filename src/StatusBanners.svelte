<script lang="ts">
  import type { Job } from './lib/types';

  let {
    busy,
    quiet = false,
    job,
    running,
    oncancel,
  }: {
    busy: string;
    // Another cue already shows the busy state: keep the text for screen readers only.
    quiet?: boolean;
    job: Job | null;
    running: boolean;
    oncancel: () => void;
  } = $props();

  let dismissedId = $state<unknown>(null);
</script>

<div class="notice" class:has-notice={!!busy && !quiet} role="status" aria-live="polite">
  <span class:sr={quiet}>{busy}</span>
</div>
{#if running || (job?.id && job.errors.length && dismissedId !== job.id)}<section
    class="job"
    aria-label="Library activity"
    aria-live="polite"
  >
    <div>
      <span class="activity-dot" class:pulse={running}></span><strong>
        {running ? (job?.phase === 'scan' ? 'Scanning your music…' : job?.phase) : 'Scan finished with issues'}
      </strong>{#if !running}<button
          class="quiet close"
          aria-label="Dismiss"
          title="Dismiss"
          onclick={() => (dismissedId = job?.id)}
        >
          ✕
        </button>{/if}{#if running}<small>
          {job?.visited.toLocaleString()} files checked{job?.parsed
            ? ` · ${job.parsed.toLocaleString()} new or changed`
            : ''}{job?.removed ? ` · ${job.removed.toLocaleString()} removed` : ''}. You can keep listening.
        </small>{/if}
    </div>
    {#if running}<button class="quiet" onclick={oncancel}>Stop</button>
      <div class="bar" aria-hidden="true"></div>{/if}{#if job?.errors.length}<details>
        <summary>
          {job.errors.length} issue{job.errors.length === 1 ? '' : 's'}
        </summary>{#each job.errors as issue}<p>{issue}</p>{/each}
      </details>{/if}
  </section>{/if}

<style>
  .notice {
    min-height: 28px;
    padding-top: 8px;
    font-size: 11px;
    color: var(--muted);
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  .job {
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 7px;
    padding: 12px 14px;
    margin: 0 0 14px;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }
  .job > div {
    flex: 1;
  }
  .job strong {
    font-size: 12px;
    font-weight: 500;
  }
  .job .close {
    float: right;
    padding: 0 6px;
    line-height: 1.4;
  }
  .job small {
    display: block;
    font-size: 10px;
    margin: 6px 0 0 12px;
    color: var(--muted);
  }
  .job .bar {
    flex-basis: 100%;
    height: 2px;
    border-radius: 1px;
    background:
      linear-gradient(90deg, transparent, var(--accent), transparent) 0 0/40% 100% no-repeat,
      var(--line);
    animation: scanbar 1.4s ease-in-out infinite;
  }
  @keyframes scanbar {
    from {
      background-position: -40% 0;
    }
    to {
      background-position: 140% 0;
    }
  }
  .activity-dot.pulse {
    background: var(--accent);
  }
  @media (prefers-reduced-motion: reduce) {
    .job .bar {
      animation: none;
    }
  }
  .activity-dot {
    display: inline-block;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--muted);
    margin-right: 7px;
  }
  .job details {
    flex-basis: 100%;
    font-size: 11px;
    color: var(--muted);
  }
  .job p {
    font-size: 10px;
    overflow-wrap: anywhere;
  }
  summary {
    cursor: pointer;
  }
</style>
