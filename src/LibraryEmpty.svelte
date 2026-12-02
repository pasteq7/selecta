<script lang="ts">
  // What the collection area shows when there are no rows to list.
  let {
    loading,
    error,
    hasRoots,
    emptyPlaylist,
    filtered,
    running,
    busy,
    onretry,
    onaddroot,
    ondiagnostics,
    onclear,
    onscan,
  }: {
    loading: boolean;
    error: string;
    hasRoots: boolean;
    emptyPlaylist: boolean;
    filtered: boolean;
    running: boolean;
    busy: boolean;
    onretry: () => void;
    onaddroot: () => void;
    ondiagnostics: () => void;
    onclear: () => void;
    onscan: () => void;
  } = $props();
</script>

{#if loading}<div class="empty" role="status">
    <span>◌</span>
    <h2>Opening your collection…</h2>
  </div>
{:else if error}<div class="empty">
    <span>!</span>
    <h2>The library view is unavailable.</h2>
    <button class="secondary" onclick={onretry}>Retry query</button>
  </div>
{:else if !hasRoots}<div class="empty">
    <span>▤</span>
    <h2>Give your music a place.</h2>
    <p>Choose one or more music folders. Selecta reads their metadata<br />and leaves every audio file unchanged.</p>
    <button class="primary" disabled={busy || running} onclick={onaddroot}>Choose music folder</button><button
      class="quiet"
      onclick={ondiagnostics}
    >
      Use generated fixtures in an isolated profile
    </button>
  </div>
{:else if emptyPlaylist}<div class="empty">
    <span>♪</span>
    <h2>This playlist is empty.</h2>
    <p>Right-click tracks, albums or artists<br />and choose Add to playlist.</p>
  </div>
{:else if filtered}<div class="empty">
    <span>⌕</span>
    <h2>No matching tracks.</h2>
    <p>Try a different search or clear the combined filters.</p>
    <button class="secondary" onclick={onclear}>Clear filters</button>
  </div>
{:else}<div class="empty">
    <span>▤</span>
    <h2>{running ? 'Your scan is in progress.' : 'No indexed music yet.'}</h2>
    <p>
      {running
        ? 'Progress is shown above. Existing library entries remain available.'
        : 'Rescan your selected roots, or check their availability.'}
    </p>
    <button class="secondary" disabled={running} onclick={onscan}>Scan roots</button>
  </div>{/if}

<style>
  .empty {
    min-height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-direction: column;
    text-align: center;
    padding: 25px;
    color: var(--ink);
  }
  .empty > span {
    font-size: 37px;
    color: var(--muted);
  }
  .empty h2 {
    font-size: 21px;
    letter-spacing: -0.3px;
    font-weight: 400;
    margin: 16px 0 4px;
  }
  .empty p {
    font-size: 12px;
    color: var(--muted);
    line-height: 1.9;
    margin-bottom: 18px;
  }
  .empty .quiet {
    margin-top: 10px;
  }
</style>
