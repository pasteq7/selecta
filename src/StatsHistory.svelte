<script lang="ts">
  import Icon from './Icon.svelte';
  import { dismissible } from './lib/dismissible';
  import { periodLabel, type RecapPeriod } from './Recap.svelte';

  // The ⋯ menu in the Stats header: open a recap, pause or clear the listening history.
  let {
    since,
    paused,
    recaps,
    onrecap,
    onpause,
    onclear,
  }: {
    since: number | null;
    paused: boolean;
    recaps: RecapPeriod[];
    onrecap: (period: RecapPeriod) => void;
    onpause: (paused: boolean) => void;
    onclear: () => void;
  } = $props();
  let menu = $state<HTMLDetailsElement>(),
    confirmClear = $state(false);
  const sinceLabel = $derived(
    since
      ? new Date(since * 1000).toLocaleDateString(undefined, { day: 'numeric', month: 'long', year: 'numeric' })
      : ''
  );
</script>

<details
  class="history"
  bind:this={menu}
  use:dismissible
  ontoggle={() => {
    if (!menu?.open) confirmClear = false;
  }}
>
  <summary aria-label="History options" title="History"><Icon name="more" size={18} /></summary>
  <div class="menu">
    <p class="since">
      {sinceLabel ? `Listening since ${sinceLabel}` : 'No listening history yet'}
    </p>
    {#if recaps.length}<label class="line">
        Recap
        <select
          value=""
          onchange={(e) => {
            const [kind, key] = e.currentTarget.value.split(':');
            e.currentTarget.value = '';
            if (!key) return;
            if (menu) menu.open = false;
            onrecap({ kind: kind as RecapPeriod['kind'], key });
          }}
        >
          <option value="" disabled>Open…</option>
          {#each recaps as r (r.kind + r.key)}<option value={`${r.kind}:${r.key}`}>
              {r.kind === 'year' ? `${r.key} (year)` : periodLabel(r)}
            </option>{/each}
        </select>
      </label>{/if}
    <label class="line" title="While paused, nothing you play is recorded">
      Pause history
      <input type="checkbox" role="switch" checked={paused} onchange={(e) => onpause(e.currentTarget.checked)} />
    </label>
    <hr />
    {#if confirmClear}
      <p class="warn">Delete every play and skip? This can't be undone.</p>
      <div class="actions">
        <button class="secondary" onclick={() => (confirmClear = false)}>Cancel</button>
        <button
          class="danger"
          onclick={() => {
            confirmClear = false;
            if (menu) menu.open = false;
            onclear();
          }}
        >
          Delete all history
        </button>
      </div>
    {:else}<button class="clear" disabled={!since} onclick={() => (confirmClear = true)}>Clear history…</button>{/if}
    <p class="note">A play counts after 30 seconds, or half of a short track. Skips are logged too.</p>
  </div>
</details>

<style>
  .history {
    position: relative;
  }
  summary {
    list-style: none;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 8px;
    color: var(--muted);
    cursor: pointer;
  }
  summary::-webkit-details-marker {
    display: none;
  }
  summary:hover,
  .history[open] > summary {
    color: var(--ink);
    background: var(--panel);
  }
  .menu {
    position: absolute;
    right: 0;
    top: calc(100% + 6px);
    z-index: 11;
    width: 280px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--panel);
    box-shadow: 0 18px 40px #0004;
    font-size: 13px;
  }
  .since,
  .note,
  .warn {
    margin: 4px 8px;
    font-size: 12px;
    line-height: 1.45;
    color: var(--muted);
  }
  .warn {
    color: var(--ink);
  }
  .line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 32px;
    padding: 2px 8px;
    border-radius: 6px;
  }
  .line select {
    max-width: 150px;
    padding: 4px 6px;
    font-size: 12px;
  }
  hr {
    width: 100%;
    margin: 4px 0;
    border: 0;
    border-top: 1px solid var(--line);
  }
  .clear {
    padding: 8px;
    text-align: left;
    background: transparent;
    color: var(--error);
    font-size: 13px;
  }
  .clear:hover:enabled {
    background: color-mix(in srgb, var(--error) 12%, transparent);
    filter: none;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 0 8px 4px;
  }
  .actions button {
    padding: 6px 10px;
    font-size: 12px;
  }
  .danger {
    background: var(--error);
    color: var(--on-accent);
  }
</style>
