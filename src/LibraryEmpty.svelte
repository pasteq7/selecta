<script lang="ts">
  import Busy from './Busy.svelte';
  import { countEverywhere, nearMisses, type NearMiss } from './lib/library/searchHelp';
  // What the collection area shows when there are no rows to list.
  let {
    loading,
    error,
    hasRoots,
    emptyPlaylist,
    filtered,
    running,
    busy,
    search = '',
    others = [],
    onretry,
    onaddroot,
    onclear,
    onscan,
    onsearch,
    oneverywhere,
    oncatalog,
  }: {
    loading: boolean;
    error: string;
    hasRoots: boolean;
    emptyPlaylist: boolean;
    filtered: boolean;
    running: boolean;
    busy: boolean;
    /** The typed words that found nothing. */
    search?: string;
    /** The other filters on with them, named. */
    others?: string[];
    onretry: () => void;
    onaddroot: () => void;
    onclear: () => void;
    onscan: () => void;
    /** Searches for other words instead. */
    onsearch?: (text: string) => void;
    /** Keeps the words, drops the other filters. */
    oneverywhere?: () => void;
    /** Looks the words up in Discover's online catalog. */
    oncatalog?: (text: string) => void;
  } = $props();

  const words = $derived(search.trim());
  let misses = $state<NearMiss[]>([]);
  let everywhere = $state<number | null>(null);
  let asked = 0;
  // What would find something: a word fewer, or the same words with nothing else on.
  $effect(() => {
    const text = words;
    const narrowed = others.length > 0;
    const shown = filtered && !loading && !error && !emptyPlaylist && !!text;
    const ticket = ++asked;
    misses = [];
    everywhere = null;
    if (!shown) return;
    void nearMisses(text)
      .then((found) => {
        if (ticket === asked) misses = found.slice(0, 3);
      })
      .catch(() => {});
    if (narrowed)
      void countEverywhere(text)
        .then((n) => {
          if (ticket === asked) everywhere = n;
        })
        .catch(() => {});
  });
  const tracks = (n: number) => `${n.toLocaleString()} ${n === 1 ? 'track' : 'tracks'}`;
</script>

{#if loading}<div class="empty">
    <Busy size="large" text="Opening your collection" />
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
    <button class="primary" disabled={busy || running} onclick={onaddroot}>Choose music folder</button>
  </div>
{:else if emptyPlaylist}<div class="empty">
    <span>♪</span>
    <h2>This playlist is empty.</h2>
    <p>Right-click tracks, albums or artists<br />and choose Add to playlist.</p>
  </div>
{:else if filtered && words}<div class="empty">
    <span>⌕</span>
    <h2>Nothing matches “{words}”.</h2>
    {#if others.length}<p class="others">
        Also filtering by {#each others as other, i}<b>{other}</b>{i < others.length - 2
            ? ', '
            : i === others.length - 2
              ? ' and '
              : '.'}{/each}
      </p>{:else}<p>Every word has to appear in a track's title, artist, album, genre, path, credits or notes.</p>{/if}
    <div class="ways">
      {#if others.length && oneverywhere}<button class="primary" disabled={everywhere === 0} onclick={oneverywhere}>
          Search everything{everywhere !== null ? ` · ${tracks(everywhere)}` : ''}
        </button>{/if}
      {#each misses as miss (miss.word)}<button class="secondary" onclick={() => onsearch?.(miss.rest)}>
          Without “{miss.word}” · {tracks(miss.count)}
        </button>{/each}
      {#if oncatalog}<button class="secondary" onclick={() => oncatalog(words)}>Search the online catalog</button>{/if}
      {#if others.length}<button class="secondary" onclick={onclear}>Clear search and filters</button>{/if}
    </div>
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
  .empty .others b {
    font-weight: 600;
    color: var(--ink);
  }
  .ways {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
    max-width: 520px;
  }
</style>
