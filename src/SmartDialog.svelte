<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { slide } from 'svelte/transition';
  import { invoke } from '@tauri-apps/api/core';
  import Icon from './Icon.svelte';
  import SmartPopularity from './SmartPopularity.svelte';
  import StarRating from './StarRating.svelte';
  import { emptyFilter, message, type Playlist } from './lib/types';
  import { lib } from './lib/library/store.svelte';
  import { saveSmart, updateSmart } from './lib/library/playlists';
  // Smart playlist editor. You add only the rules you need, each one written as a short
  // sentence ("Include tracks that … are liked"). The playlist fills itself from the library
  // and stays current; music files are never touched.
  let { playlist = null, onclose }: { playlist?: Playlist | null; onclose: () => void } = $props();

  type Kind =
    | 'liked'
    | 'genre'
    | 'artist'
    | 'words'
    | 'year'
    | 'rating'
    | 'quality'
    | 'popularity'
    | 'never'
    | 'often'
    | 'rarely'
    | 'recent'
    | 'lately'
    | 'added';
  type Order =
    'album' | 'artist' | 'title' | 'year' | 'added' | 'plays' | 'lastPlayed' | 'leastRecent' | 'popular' | 'random';

  const kinds: { kind: Kind; chip: string; group: 'Music' | 'Listening' }[] = [
    { kind: 'liked', chip: 'Liked', group: 'Music' },
    { kind: 'genre', chip: 'Genre', group: 'Music' },
    { kind: 'artist', chip: 'Artist', group: 'Music' },
    { kind: 'words', chip: 'Words', group: 'Music' },
    { kind: 'year', chip: 'Years', group: 'Music' },
    { kind: 'rating', chip: 'Rating', group: 'Music' },
    { kind: 'quality', chip: 'Quality', group: 'Music' },
    { kind: 'popularity', chip: 'Popularity', group: 'Music' },
    { kind: 'added', chip: 'Added recently', group: 'Listening' },
    { kind: 'recent', chip: 'Played recently', group: 'Listening' },
    { kind: 'lately', chip: 'Not played lately', group: 'Listening' },
    { kind: 'often', chip: 'Played often', group: 'Listening' },
    { kind: 'rarely', chip: 'Played rarely', group: 'Listening' },
    { kind: 'never', chip: 'Never played', group: 'Listening' },
  ];
  // Rules that cannot be combined with each other.
  const clashes: Partial<Record<Kind, Kind[]>> = {
    never: ['often', 'rarely', 'recent'],
    often: ['never'],
    rarely: ['never'],
    recent: ['never'],
  };
  const orders: [Order, string][] = [
    ['album', 'Album'],
    ['artist', 'Artist'],
    ['title', 'Title'],
    ['year', 'Newest year'],
    ['added', 'Recently added'],
    ['plays', 'Most played'],
    ['lastPlayed', 'Recently played'],
    ['leastRecent', 'Longest unplayed'],
    ['popular', 'Most popular'],
    ['random', 'Shuffled'],
  ];
  const periods: [number, string][] = [
    [7, 'week'],
    [30, 'month'],
    [90, '3 months'],
    [180, '6 months'],
    [365, 'year'],
    [730, '2 years'],
  ];
  const qualities: [string, string][] = [
    ['lossless', 'Lossless'],
    ['hires', 'Hi-res'],
    ['lossy', 'Lossy'],
  ];
  // Where a track stands on its own album, by Deezer's scores (library/popularity.rs).
  const standings: [string, string][] = [
    ['top', 'top tracks'],
    ['deep', 'deep cuts'],
  ];

  let name = $state(''),
    active = $state<Kind[]>([]),
    genre = $state(''),
    artist = $state(''),
    words = $state(''),
    yearFrom = $state(''),
    yearTo = $state(''),
    rating = $state(4),
    quality = $state('lossless'),
    standing = $state('top'),
    rescored = $state(0),
    often = $state(5),
    rarely = $state(2),
    recent = $state(30),
    lately = $state(90),
    added = $state(30),
    order = $state<Order>('album'),
    limit = $state(''),
    adding = $state(false),
    count = $state<number | null>(null),
    seconds = $state(0),
    capped = $state(false),
    counting = $state(false),
    error = $state(''),
    saving = $state(false),
    loaded = $state(false);
  let titleInput = $state<HTMLInputElement>();
  let ruleList = $state<HTMLElement>();
  const quick = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : 160;

  const has = (k: Kind) => active.includes(k);
  const available = $derived(kinds.filter((k) => !has(k.kind) && !active.some((a) => clashes[a]?.includes(k.kind))));
  const ruleOrder = (k: Kind) => kinds.findIndex((x) => x.kind === k);

  async function addRule(kind: Kind) {
    active = [...active, kind].sort((a, b) => ruleOrder(a) - ruleOrder(b));
    adding = false;
    await tick();
    ruleList
      ?.querySelector<HTMLElement>(`[data-rule="${kind}"] :is(input, select, button.star[tabindex="0"])`)
      ?.focus();
  }
  function removeRule(kind: Kind) {
    active = active.filter((k) => k !== kind);
  }

  type Starter = { name: string; hint: string; rules: Kind[]; set?: () => void; order: Order; limit?: number };
  const starters: Starter[] = [
    {
      name: 'Recently added',
      hint: 'New in the last month',
      rules: ['added'],
      set: () => (added = 30),
      order: 'added',
    },
    {
      name: 'Forgotten favourites',
      hint: 'Liked, quiet for 3 months',
      rules: ['liked', 'lately'],
      set: () => (lately = 90),
      order: 'leastRecent',
    },
    {
      name: 'On repeat',
      hint: 'Your 100 most played',
      rules: ['often'],
      set: () => (often = 1),
      order: 'plays',
      limit: 100,
    },
    { name: 'Never played', hint: 'Still waiting for you', rules: ['never'], order: 'random' },
    {
      name: 'Hits I missed',
      hint: 'Top tracks you never played',
      rules: ['popularity', 'never'],
      set: () => (standing = 'top'),
      order: 'popular',
    },
    {
      name: 'Deep cuts I love',
      hint: 'Liked, but least popular on their album',
      rules: ['liked', 'popularity'],
      set: () => (standing = 'deep'),
      order: 'random',
    },
  ];
  function start(s: Starter) {
    active = [...s.rules];
    s.set?.();
    order = s.order;
    limit = s.limit ? String(s.limit) : '';
    if (!name.trim()) name = s.name;
  }

  // Blank = no value; anything but a whole number = NaN.
  const whole = (v: string): number | null => {
    const t = v.trim();
    if (!t) return null;
    const n = Number(t);
    return Number.isInteger(n) && n >= 0 ? n : NaN;
  };
  const badNumber = $derived(
    (has('year') && [yearFrom, yearTo].some((v) => Number.isNaN(whole(v)))) ||
      Number.isNaN(whole(limit)) ||
      (has('often') && !(often >= 1)) ||
      (has('rarely') && !(rarely >= 0))
  );
  const rules = $derived({
    filter: {
      ...emptyFilter(),
      search: has('words') ? words.trim() : '',
      genre: has('genre') && genre ? genre : null,
      artist: has('artist') && artist.trim() ? artist.trim() : null,
      yearFrom: has('year') ? whole(yearFrom) : null,
      yearTo: has('year') ? whole(yearTo) : null,
      favoritesOnly: has('liked'),
      minRating: has('rating') ? rating : 0,
      quality: has('quality') ? quality : null,
    },
    minPlays: has('often') ? Math.floor(often) : 0,
    maxPlays: has('never') ? 0 : has('rarely') ? Math.floor(rarely) : null,
    playedDays: has('recent') ? recent : 0,
    unplayedDays: has('lately') ? lately : 0,
    addedDays: has('added') ? added : 0,
    popularity: has('popularity') ? standing : null,
    order,
    limit: whole(limit),
  });

  let timer: ReturnType<typeof setTimeout> | undefined;
  let asked = 0;
  $effect(() => {
    const r = JSON.stringify(rules);
    // Albums scored meanwhile can change what matches.
    void rescored;
    if (!loaded) return;
    clearTimeout(timer);
    if (badNumber) {
      error = 'Use whole numbers here, or leave the field empty.';
      return;
    }
    const ticket = ++asked;
    counting = true;
    timer = setTimeout(async () => {
      try {
        const res = await invoke<{ count: number; seconds: number; capped: boolean }>('collection_action', {
          action: { kind: 'smartPreview', rules: JSON.parse(r) },
        });
        if (ticket !== asked) return;
        count = res.count;
        seconds = res.seconds;
        capped = res.capped;
        error = '';
      } catch (e) {
        if (ticket === asked) error = message(e);
      } finally {
        if (ticket === asked) counting = false;
      }
    }, 220);
    return () => clearTimeout(timer);
  });

  const length = (s: number) => {
    const m = Math.round(s / 60);
    if (m < 60) return `${m} min`;
    const h = Math.floor(m / 60);
    return m % 60 ? `${h} h ${m % 60} min` : `${h} h`;
  };
  const summary = $derived(
    count === null
      ? ' '
      : count === 0
        ? 'No tracks match yet'
        : `${count.toLocaleString()}${capped ? '+' : ''} ${count === 1 ? 'track' : 'tracks'} · ${length(seconds)}`
  );

  onMount(async () => {
    if (playlist) {
      name = playlist.name;
      try {
        const r = await invoke<{
          filter: Record<string, unknown>;
          minPlays: number;
          maxPlays: number | null;
          playedDays: number;
          unplayedDays: number;
          addedDays: number;
          popularity?: string | null;
          order: Order;
          limit: number | null;
        }>('collection_action', { action: { kind: 'smartRules', id: playlist.id } });
        const f = r.filter;
        const on: Kind[] = [];
        const text = (v: unknown) => (v === null || v === undefined ? '' : String(v));
        if (f.favoritesOnly) on.push('liked');
        if (f.genre) (on.push('genre'), (genre = String(f.genre)));
        if (f.artist) (on.push('artist'), (artist = String(f.artist)));
        if (f.search) (on.push('words'), (words = String(f.search)));
        if (f.yearFrom || f.yearTo) (on.push('year'), (yearFrom = text(f.yearFrom)), (yearTo = text(f.yearTo)));
        if (Number(f.minRating) > 0) (on.push('rating'), (rating = Number(f.minRating)));
        if (f.quality) (on.push('quality'), (quality = String(f.quality)));
        if (r.popularity) (on.push('popularity'), (standing = r.popularity));
        if (r.addedDays) (on.push('added'), (added = r.addedDays));
        if (r.playedDays) (on.push('recent'), (recent = r.playedDays));
        if (r.unplayedDays) (on.push('lately'), (lately = r.unplayedDays));
        if (r.minPlays) (on.push('often'), (often = r.minPlays));
        if (r.maxPlays === 0) on.push('never');
        else if (r.maxPlays !== null) (on.push('rarely'), (rarely = r.maxPlays));
        active = on;
        order = r.order;
        limit = r.limit === null ? '' : String(r.limit);
      } catch (e) {
        error = message(e);
      }
    }
    loaded = true;
    if (!playlist) titleInput?.focus();
  });

  // A blank name becomes "Smart playlist" (numbered when taken).
  function finalName() {
    const typed = name.trim();
    if (typed) return typed;
    const taken = new Set(lib.playlists.map((p) => p.name.toLowerCase()));
    let n = 'Smart playlist';
    for (let i = 2; taken.has(n.toLowerCase()); i++) n = `Smart playlist ${i}`;
    return n;
  }
  const genres = $derived(genre && !lib.genres.includes(genre) ? [genre, ...lib.genres] : lib.genres);
  const periodChoices = (current: number) =>
    periods.some(([d]) => d === current) ? periods : [...periods, [current, `${current} days`] as [number, string]];
  const invalid = $derived(badNumber || saving || !loaded);

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (invalid) return;
    saving = true;
    const title = finalName();
    const ok = playlist ? await updateSmart(playlist.id, title, rules) : await saveSmart(title, rules);
    saving = false;
    if (ok === true) onclose();
    else error = ok;
  }
</script>

{#snippet period(value: number, set: (v: number) => void, label: string)}
  <select aria-label={label} {value} onchange={(e) => set(Number(e.currentTarget.value))}>
    {#each periodChoices(value) as [d, l] (d)}<option value={d}>{l}</option>{/each}
  </select>
{/snippet}
{#snippet segments(choices: [string, string][], value: string, set: (v: string) => void, label: string)}
  <span class="segments" role="radiogroup" aria-label={label}>
    {#each choices as [v, l] (v)}<button
        type="button"
        role="radio"
        aria-checked={value === v}
        class:on={value === v}
        onclick={() => set(v)}
      >
        {l}
      </button>{/each}
  </span>
{/snippet}

<svelte:window
  onkeydown={(e) => {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    if (adding) adding = false;
    else onclose();
  }}
/>
<div
  class="scrim"
  role="presentation"
  onpointerdown={(e) => {
    if (e.target === e.currentTarget) onclose();
  }}
>
  <div
    class="sheet"
    role="dialog"
    aria-modal="true"
    aria-label={playlist ? 'Edit smart playlist' : 'New smart playlist'}
  >
    <form onsubmit={submit}>
      <header>
        <span class="kicker">
          <Icon name="sliders" size={13} />{playlist ? 'Smart playlist' : 'New smart playlist'}
        </span>
        <input
          class="title"
          bind:this={titleInput}
          bind:value={name}
          maxlength="80"
          placeholder="Name it, or leave it for later"
          aria-label="Playlist name"
          autocomplete="off"
        />
        <p class="summary" class:dim={counting} aria-live="polite">{summary}</p>
      </header>

      <div class="body">
        {#if !playlist && !active.length}<section class="starters" transition:slide={{ duration: quick }}>
            {#each starters as s (s.name)}<button type="button" class="starter" onclick={() => start(s)}>
                <strong>{s.name}</strong><small>{s.hint}</small>
              </button>{/each}
          </section>{/if}

        <section class="rules" bind:this={ruleList} aria-label="Rules">
          <p class="lead">
            {active.length ? 'Include tracks that' : 'Includes every track in your library.'}
          </p>
          {#each active as kind (kind)}<div class="rule" data-rule={kind} transition:slide={{ duration: quick }}>
              <div class="sentence">
                {#if kind === 'liked'}<span>are liked</span><Icon name="heart" size={13} />
                {:else if kind === 'genre'}<span>are in</span><select bind:value={genre} aria-label="Genre">
                    <option value="">any genre</option>
                    {#each genres as g (g)}<option value={g}>{g}</option>{/each}
                  </select>
                {:else if kind === 'artist'}<span>are by</span><input
                    bind:value={artist}
                    maxlength="512"
                    placeholder="an artist"
                    list="smart-artists"
                    aria-label="Artist"
                    autocomplete="off"
                  />
                {:else if kind === 'words'}<span>mention</span><input
                    bind:value={words}
                    maxlength="256"
                    placeholder="words in the title, artist or album"
                    aria-label="Words"
                    autocomplete="off"
                  />
                {:else if kind === 'year'}<span>came out</span><input
                    class="short"
                    bind:value={yearFrom}
                    inputmode="numeric"
                    placeholder="from"
                    aria-label="From year"
                  /><span>–</span><input
                    class="short"
                    bind:value={yearTo}
                    inputmode="numeric"
                    placeholder="to"
                    aria-label="To year"
                  />
                {:else if kind === 'rating'}<span>are rated at least</span><StarRating
                    value={rating}
                    label="Lowest rating"
                    clearable={false}
                    onchange={(n) => (rating = n)}
                  />
                {:else if kind === 'quality'}<span>are</span>{@render segments(
                    qualities,
                    quality,
                    (v) => (quality = v),
                    'Quality'
                  )}
                {:else if kind === 'popularity'}<span>are</span>{@render segments(
                    standings,
                    standing,
                    (v) => (standing = v),
                    'Popularity'
                  )}<span>of their album</span>
                {:else if kind === 'added'}<span>were added in the last</span>{@render period(
                    added,
                    (v) => (added = v),
                    'Added within'
                  )}
                {:else if kind === 'recent'}<span>were played in the last</span>{@render period(
                    recent,
                    (v) => (recent = v),
                    'Played within'
                  )}
                {:else if kind === 'lately'}<span>haven't been played in the last</span>{@render period(
                    lately,
                    (v) => (lately = v),
                    'Not played for'
                  )}
                {:else if kind === 'often'}<span>were played at least</span><input
                    class="short"
                    type="number"
                    min="1"
                    bind:value={often}
                    aria-label="Fewest plays"
                  /><span>times</span>
                {:else if kind === 'rarely'}<span>were played at most</span><input
                    class="short"
                    type="number"
                    min="0"
                    bind:value={rarely}
                    aria-label="Most plays"
                  /><span>times</span>
                {:else if kind === 'never'}<span>have never been played</span>{/if}
              </div>
              <button
                type="button"
                class="remove"
                aria-label={`Remove rule: ${kinds.find((k) => k.kind === kind)?.chip}`}
                title="Remove"
                onclick={() => removeRule(kind)}
              >
                <Icon name="close" size={12} />
              </button>
            </div>{/each}
          <datalist id="smart-artists">
            {#each lib.artists.slice(0, 500) as a (a)}<option value={a}></option>{/each}
          </datalist>

          {#if adding}<div class="palette" transition:slide={{ duration: quick }}>
              {#each ['Music', 'Listening'] as group (group)}
                {@const chips = available.filter((k) => k.group === group)}
                {#if chips.length}<div class="group">
                    <span>{group}</span>
                    <div class="chips">
                      {#each chips as k (k.kind)}<button
                          type="button"
                          class="chip"
                          onclick={() => void addRule(k.kind)}
                        >
                          {k.chip}
                        </button>{/each}
                    </div>
                  </div>{/if}
              {/each}
            </div>
          {:else if available.length}<button type="button" class="add" onclick={() => (adding = true)}>
              <Icon name="plus" size={13} />{active.length ? 'Add another rule' : 'Add a rule'}
            </button>{/if}
        </section>

        <section class="shape" aria-label="Order and size">
          <label>
            <span>Order</span><select bind:value={order}>
              {#each orders as [v, l] (v)}<option value={v}>{l}</option>{/each}
            </select>
          </label>
          <label>
            <span>Up to</span><input
              class="short"
              bind:value={limit}
              inputmode="numeric"
              placeholder="all"
              aria-label="Most tracks"
            /><span>tracks</span>
          </label>
        </section>
        {#if has('popularity') || order === 'popular'}<SmartPopularity onscored={() => rescored++} />{/if}
      </div>

      <footer>
        <p class="error" role="alert">{error}</p>
        <button type="button" class="quiet" onclick={onclose}>Cancel</button><button
          type="submit"
          class="primary"
          disabled={invalid}
        >
          {playlist ? 'Save' : 'Create'}
        </button>
      </footer>
    </form>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 70;
    display: grid;
    place-items: center;
    padding: 16px;
    background: color-mix(in srgb, var(--canvas) 55%, #0008);
    backdrop-filter: blur(6px);
  }
  .sheet {
    width: min(540px, 100%);
    max-height: min(720px, calc(100vh - 32px));
    display: flex;
    background: var(--panel);
    border: 1px solid color-mix(in srgb, var(--line) 70%, transparent);
    border-radius: 16px;
    box-shadow: 0 24px 70px #0007;
    overflow: hidden;
    animation: rise 0.18s ease-out;
  }
  form {
    display: flex;
    flex-direction: column;
    width: 100%;
    min-height: 0;
  }

  header {
    padding: 22px 26px 14px;
  }
  .kicker {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.3px;
    color: var(--accent);
  }
  .title {
    display: block;
    width: 100%;
    margin: 6px 0 0;
    padding: 2px 0 6px;
    font-size: 22px;
    font-weight: 600;
    letter-spacing: -0.4px;
    background: transparent;
    border: 0;
    border-bottom: 1px solid transparent;
    border-radius: 0;
    transition: border-color 0.15s;
  }
  .title:hover {
    border-bottom-color: var(--line);
  }
  .title:focus-visible {
    outline: none;
    border-bottom-color: var(--accent);
  }
  .summary {
    min-height: 1.4em;
    margin: 4px 0 0;
    font-size: 12px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    transition: opacity 0.2s;
  }
  .summary.dim {
    opacity: 0.55;
  }

  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 4px 26px 8px;
    display: grid;
    gap: 18px;
    align-content: start;
  }

  .starters {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .starter {
    display: grid;
    gap: 2px;
    padding: 12px 14px;
    text-align: left;
    border-radius: 12px;
    background: var(--field);
    border: 1px solid transparent;
    transition:
      border-color 0.15s,
      transform 0.15s;
  }
  .starter:hover:enabled {
    filter: none;
    border-color: color-mix(in srgb, var(--accent) 45%, transparent);
    transform: translateY(-1px);
  }
  .starter strong {
    font-size: 13px;
    font-weight: 600;
  }
  .starter small {
    font-size: 11px;
    color: var(--muted);
  }

  .rules {
    display: grid;
    gap: 6px;
  }
  .lead {
    margin: 0 0 2px;
    font-size: 12px;
    color: var(--muted);
  }
  .rule {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 6px 6px 14px;
    border-radius: 10px;
    background: var(--field);
  }
  .sentence {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
    font-size: 13px;
  }
  .sentence > span {
    white-space: nowrap;
  }
  .sentence :global(svg) {
    color: var(--accent);
  }
  .sentence input,
  .sentence select {
    flex: 1 1 140px;
    min-width: 0;
    max-width: 260px;
    padding: 5px 8px;
    font-size: 13px;
    background: var(--panel);
    border-color: transparent;
    border-radius: 7px;
  }
  .sentence select {
    flex: 0 1 auto;
  }
  .sentence input.short,
  .shape input.short {
    flex: 0 0 64px;
    width: 64px;
    text-align: center;
  }
  .segments {
    display: inline-flex;
    padding: 2px;
    border-radius: 8px;
    background: var(--panel);
  }
  .segments button {
    padding: 4px 10px;
    font-size: 12px;
    background: none;
    color: var(--muted);
  }
  .segments button.on {
    background: var(--accent);
    color: var(--on-accent);
  }
  .remove {
    flex: none;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border-radius: 999px;
    background: none;
    color: var(--muted);
    opacity: 0.6;
    transition: opacity 0.15s;
  }
  .rule:hover .remove,
  .remove:focus-visible {
    opacity: 1;
  }
  .remove:hover:enabled {
    background: var(--panel);
    color: var(--ink);
  }

  .add {
    justify-self: start;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-top: 2px;
    padding: 7px 12px 7px 10px;
    font-size: 12px;
    border-radius: 999px;
    background: none;
    border: 1px dashed var(--line);
    color: var(--muted);
  }
  .add:hover:enabled {
    filter: none;
    color: var(--ink);
    border-color: var(--accent);
  }
  .palette {
    display: grid;
    gap: 10px;
    padding: 12px 14px;
    border-radius: 12px;
    border: 1px solid var(--line);
  }
  .group {
    display: grid;
    gap: 6px;
  }
  .group > span {
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.6px;
    text-transform: uppercase;
    color: var(--muted);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chip {
    padding: 5px 11px;
    font-size: 12px;
    border-radius: 999px;
    background: var(--field);
  }
  .chip:hover:enabled {
    filter: none;
    background: color-mix(in srgb, var(--accent) 18%, var(--field));
  }

  .shape {
    display: flex;
    flex-wrap: wrap;
    gap: 10px 20px;
    padding-top: 14px;
    border-top: 1px solid color-mix(in srgb, var(--line) 60%, transparent);
  }
  .shape label {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--muted);
  }
  .shape select,
  .shape input {
    padding: 5px 8px;
    font-size: 12px;
    color: var(--ink);
    background: var(--field);
    border-color: transparent;
    border-radius: 7px;
  }

  footer {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 14px 26px 20px;
  }
  .error {
    flex: 1;
    min-width: 0;
    margin: 0;
    font-size: 11px;
    color: var(--error, #d9665e);
  }
  footer button {
    font-size: 12px;
    padding: 8px 16px;
    border-radius: 999px;
  }

  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(8px) scale(0.99);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .sheet {
      animation: none;
    }
    .starter,
    .title,
    .summary {
      transition: none;
    }
  }
  @media (max-width: 520px) {
    .scrim {
      padding: 0;
      place-items: end stretch;
    }
    .sheet {
      width: 100%;
      max-height: calc(100vh - 24px);
      border-radius: 16px 16px 0 0;
    }
    header,
    .body,
    footer {
      padding-left: 18px;
      padding-right: 18px;
    }
    .starters {
      grid-template-columns: 1fr;
    }
    .sentence input,
    .sentence select {
      max-width: none;
    }
  }
</style>
