<script lang="ts">
  import { fade } from 'svelte/transition';
  import Icon from './Icon.svelte';
  import { onlineLyrics, readOnlineLyrics, setOnlineLyrics } from './lib/lyrics.svelte';
  // A quiet status line about lyrics. With no `note` it says "No lyrics" and, when online lookup is off and could
  // help this track, offers "Find online…". With `onask` the caller explains and confirms (Theater's card);
  // without it a short explanation opens here (track details). With a `note` (e.g. "Not synced") it just says
  // that; the details sit in the tooltip.
  let {
    searching = false,
    note = '',
    tip = '',
    searchable = true,
    onask,
    onretry = () => {},
  }: {
    searching?: boolean;
    note?: string;
    tip?: string;
    searchable?: boolean;
    onask?: () => void;
    onretry?: () => void;
  } = $props();
  let pending = $state(false);
  let asking = $state(false);
  $effect(() => {
    if (!note) readOnlineLyrics();
  });
  const offer = $derived(!note && searchable && onlineLyrics.on === false);
  async function turnOn() {
    pending = true;
    try {
      await setOnlineLyrics(true);
      asking = false;
      onretry();
    } catch {
      /* the line stays as it was */
    } finally {
      pending = false;
    }
  }
</script>

<div class="lyrics-empty">
  <p role="status" title={tip || undefined}>
    <Icon name="lyrics" size={15} />
    {#if note}<span>{note}</span>{:else if searching || pending}<span>Looking for lyrics…</span>{:else}<span>
        No lyrics
      </span>{#if offer && !asking}<span class="sep" aria-hidden="true">·</span><button
          class="link"
          onclick={() => (onask ? onask() : (asking = true))}
        >
          Find online…
        </button>{/if}{/if}
  </p>
  {#if asking && offer && !pending}<div
      class="ask"
      role="group"
      aria-label="Find lyrics online"
      in:fade={{ duration: 200 }}
    >
      <p>
        Turns on <b>Find lyrics online</b> for all songs. Selecta asks LRCLIB (lrclib.net) using each song’s artist, title,
        album and length. You can turn it off in Settings › Extras.
      </p>
      <div class="actions">
        <button class="on" onclick={turnOn}>Turn on</button><button class="link" onclick={() => (asking = false)}>
          Not now
        </button>
      </div>
    </div>{/if}
</div>

<style>
  .lyrics-empty {
    display: inline-flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    max-width: min(380px, 100%);
    color: var(--muted);
    font-size: 12px;
    font-weight: 400;
    letter-spacing: 0.02em;
  }
  .lyrics-empty > p {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    margin: 0;
  }
  .sep {
    opacity: 0.5;
  }
  .link {
    padding: 0;
    border: 0;
    border-radius: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-decoration: underline;
    text-decoration-color: color-mix(in srgb, currentColor 40%, transparent);
    text-underline-offset: 3px;
    cursor: pointer;
  }
  .link:hover {
    color: var(--ink);
    text-decoration-color: currentColor;
  }
  .ask {
    display: grid;
    justify-items: center;
    gap: 10px;
    text-align: center;
  }
  .ask p {
    margin: 0;
    line-height: 1.55;
    text-wrap: pretty;
  }
  .ask b {
    font-weight: 600;
    color: var(--ink);
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .on {
    padding: 5px 14px;
    border: 1px solid color-mix(in srgb, var(--ink) 30%, transparent);
    border-radius: 999px;
    background: color-mix(in srgb, var(--ink) 8%, transparent);
    color: var(--ink);
    font: inherit;
    cursor: pointer;
  }
  .on:hover {
    background: color-mix(in srgb, var(--ink) 16%, transparent);
  }
</style>
