<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import SmartPopularity from './SmartPopularity.svelte';
  import { lib } from './lib/library/store.svelte';
  import {
    emptyDraft,
    fromIdea,
    ideaOf,
    ideas,
    leastStars,
    likeTrack,
    MOOD_MINUTES,
    moods,
    orders,
    periods,
    qualities,
    sameSpan,
    standings,
    starsFrom,
    type Draft,
    type Key,
    type Span,
  } from './lib/library/recipe';
  // The choices under one word of the playlist maker's menu. Picking a set choice again unsets it. Genres, artists,
  // years and playlists take several: a track has to match one of them.
  let {
    open,
    draft,
    playing,
    editing,
    onset,
    onscored,
    ondone,
  }: {
    open: Key | 'ideas';
    draft: Draft;
    /** The track playing when the window opened. */
    playing: number | null;
    /** The playlist being edited: it cannot be its own source. */
    editing: number | null;
    onset: (patch: Partial<Draft>) => void;
    onscored: () => void;
    ondone: () => void;
  } = $props();

  /** `off` unsets just this choice; without it, picking it again clears the whole filter. */
  type Option = { label: string; hint?: string; on: boolean; set: Partial<Draft>; off?: Partial<Draft> };

  // Genres and artists come from the library, 50 at a time, as you type.
  const FACETS = 50;
  let find = $state(untrack(() => (open === 'words' ? draft.words : '')));
  let found = $state<string[]>([]);
  let more = $state(false);
  let answered = $state(false);
  let offset = 0;
  let asked = 0;
  async function search() {
    if (open !== 'genre' && open !== 'artist') return;
    const ticket = ++asked;
    try {
      const values = await invoke<string[]>('library_facets', {
        request: { kind: open, prefix: find.trim(), offset },
      });
      if (ticket !== asked) return;
      found = [...(offset ? found : []), ...values];
      more = values.length === FACETS;
      answered = true;
    } catch {
      if (ticket === asked) more = false;
    }
  }
  function typed(value: string) {
    find = value;
    if (open === 'words') return onset({ words: value });
    offset = 0;
    void search();
  }
  onMount(() => void search());

  const alike = (a: string) => (b: string) => a.toLowerCase() === b.toLowerCase();
  /** The names found, after the chosen ones that are not among them. */
  const named = (chosen: string[], set: (names: string[]) => Partial<Draft>): Option[] =>
    [...(find.trim() ? [] : chosen.filter((c) => !found.some(alike(c)))), ...found]
      .filter((n) => n.trim())
      .map((n) => ({
        label: n,
        on: chosen.some(alike(n)),
        set: set([...chosen, n]),
        off: set(chosen.filter((c) => !alike(n)(c))),
      }));
  const ordered = (spans: Span[]) => [...spans].sort((a, b) => (a[0] ?? 0) - (b[0] ?? 0));

  const trackMood = $derived(draft.mood?.track ?? playing);
  const choices = $derived.by((): { options: Option[]; off: Partial<Draft> } => {
    const d = draft;
    switch (open) {
      case 'mood':
        return {
          off: { mood: null },
          options: [
            ...(trackMood === null
              ? []
              : [
                  {
                    label: trackMood === playing ? 'Like now playing' : 'Like the track you picked',
                    hint: 'Starts from this track',
                    on: d.mood?.track === trackMood,
                    set: { mood: likeTrack(trackMood) },
                  },
                ]),
            ...moods.map((m) => ({ label: m.name, hint: m.hint, on: d.mood?.name === m.name, set: { mood: m } })),
          ],
        };
      case 'genre':
        return {
          off: { genres: [] },
          options: named(d.genres, (genres) => ({ genres })),
        };
      case 'artist':
        return {
          off: { artists: [] },
          options: named(d.artists, (artists) => ({ artists })),
        };
      case 'years': {
        const now = Math.floor(new Date().getFullYear() / 10) * 10;
        return {
          off: { years: [] },
          options: Array.from({ length: 8 }, (_, i): Span => [now - i * 10, now - i * 10 + 9]).map((span) => ({
            label: `${span[0]}s`,
            on: d.years.some((y) => sameSpan(y, span)),
            set: { years: ordered([...d.years, span]) },
            off: { years: d.years.filter((y) => !sameSpan(y, span)) },
          })),
        };
      }
      case 'playlist':
        return {
          off: { playlistIds: [] },
          options: lib.playlists
            .filter((p) => p.id !== editing)
            .map((p) => ({
              label: p.name,
              hint: `${p.count.toLocaleString()} ${p.count === 1 ? 'track' : 'tracks'}`,
              on: d.playlistIds.includes(p.id),
              set: { playlistIds: [...d.playlistIds, p.id] },
              off: { playlistIds: d.playlistIds.filter((id) => id !== p.id) },
            })),
        };
      case 'added':
        return {
          off: { added: 0 },
          options: periods.map(([days, text]) => ({
            label: `Last ${text}`,
            on: d.added === days,
            set: { added: days },
          })),
        };
      case 'popularity':
        return {
          off: { popularity: null },
          options: standings.map(([value, label, hint]) => ({
            label,
            hint,
            on: d.popularity === value,
            set: { popularity: value },
          })),
        };
      case 'quality':
        return {
          off: { quality: '' },
          options: qualities.map(([value, label, hint]) => ({
            label,
            hint,
            on: d.quality === value,
            set: { quality: value },
          })),
        };
      case 'length':
        return {
          off: { minutes: null, tracks: null },
          options: [
            ...[30, 60, 120].map((m) => ({
              label: m === 30 ? '30 min' : m === 60 ? '1 hour' : '2 hours',
              hint: d.mood && m === MOOD_MINUTES ? 'Usual for a mood' : '',
              on: d.minutes === m,
              set: { minutes: m, tracks: null },
            })),
            ...[50, 100].map((n) => ({
              label: `${n} tracks`,
              on: d.tracks === n,
              set: { tracks: n, minutes: null },
            })),
          ],
        };
      case 'order':
        return {
          off: { order: '' },
          options: [
            ...(d.mood ? [{ label: 'Mood’s flow', on: d.order === '', set: { order: '' as const } }] : []),
            ...orders.map(([value, label]) => {
              // Without a mood, by album is how a playlist comes anyway.
              const usual = value === 'album' && !d.mood;
              return {
                label,
                on: d.order === value || (usual && d.order === ''),
                set: { order: usual ? ('' as const) : value },
              };
            }),
          ],
        };
      default:
        return { off: {}, options: [] };
    }
  });

  type PlayRule = {
    label: string;
    hint: string;
    on: boolean;
    toggle: () => void;
    /** What can be tuned once it is on: "Not in the last [3 months]". */
    tune?: { before: string; after: string; now: number; values: [number, string][]; set: (v: number) => void };
  };
  const counts = [1, 2, 3, 5, 10, 20].map((n): [number, string] => [n, String(n)]);
  /** The choices, with a saved value that is not one of them. */
  const withNow = (values: [number, string][], now: number, unit: string): [number, string][] =>
    values.some(([v]) => v === now) ? values : [...values, [now, `${now}${unit}`]];
  const plays = $derived<PlayRule[]>([
    {
      label: 'Never',
      hint: 'Still waiting for you',
      on: draft.never,
      toggle: () =>
        onset(draft.never ? { never: false } : { never: true, recent: 0, often: 0, rarely: null, lately: 0 }),
    },
    {
      label: 'Not lately',
      hint: 'Quiet for a while',
      on: draft.lately > 0,
      toggle: () => onset({ never: false, lately: draft.lately ? 0 : 90 }),
      tune: {
        before: 'Not in the last',
        after: '',
        now: draft.lately,
        values: withNow(periods, draft.lately, ' days'),
        set: (lately) => onset({ lately }),
      },
    },
    {
      label: 'Recently',
      hint: 'Fresh in your ears',
      on: draft.recent > 0,
      toggle: () => onset({ never: false, recent: draft.recent ? 0 : 30 }),
      tune: {
        before: 'In the last',
        after: '',
        now: draft.recent,
        values: withNow(periods, draft.recent, ' days'),
        set: (recent) => onset({ recent }),
      },
    },
    {
      label: 'Often',
      hint: 'The ones you return to',
      on: draft.often > 0,
      toggle: () => onset({ never: false, often: draft.often ? 0 : 5 }),
      tune: {
        before: 'At least',
        after: 'times',
        now: draft.often,
        values: withNow(counts, draft.often, ''),
        set: (often) => onset({ often }),
      },
    },
    {
      label: 'Rarely',
      hint: 'Hardly touched',
      on: draft.rarely !== null,
      toggle: () => onset({ never: false, rarely: draft.rarely === null ? 2 : null }),
      tune: {
        before: 'At most',
        after: 'times',
        now: draft.rarely ?? 0,
        values: withNow(counts, draft.rarely ?? 0, ''),
        set: (rarely) => onset({ rarely }),
      },
    },
  ]);

  // Stars: any numbers together, 0 being unrated. All six are as good as none chosen.
  const least = $derived(leastStars(draft.ratings));
  function star(n: number) {
    const next = draft.ratings.includes(n) ? draft.ratings.filter((r) => r !== n) : [...draft.ratings, n].sort();
    onset({ ratings: next.length === 6 ? [] : next });
  }

  // The typed years are one span beside the decades. They count once they have four digits.
  const decade = ([a, b]: Span) => a !== null && a % 10 === 0 && b === a + 9;
  let own = untrack(() => draft.years.find((y) => !decade(y)) ?? null);
  let from = $state(untrack(() => String(own?.[0] ?? '')));
  let to = $state(untrack(() => String(own?.[1] ?? '')));
  const digits = (v: string, n: number) => v.replace(/\D/g, '').slice(0, n);
  const year = (v: string) => (v.length === 4 ? Number(v) : null);
  const backwards = $derived((year(from) ?? 0) > (year(to) ?? 9999));
  function range() {
    if (backwards) return;
    const others = draft.years.filter((y) => !own || !sameSpan(y, own));
    const span: Span = [year(from), year(to)];
    const set = (span[0] !== null || span[1] !== null) && !others.some((y) => sameSpan(y, span));
    own = set ? span : null;
    onset({ years: ordered(own ? [...others, own] : others) });
  }
  const choose = (o: Option) => onset(o.on ? (o.off ?? choices.off) : o.set);
  const several = $derived(
    (open === 'genre' && draft.genres.length > 1) ||
      (open === 'artist' && draft.artists.length > 1) ||
      (open === 'years' && draft.years.length > 1) ||
      (open === 'playlist' && draft.playlistIds.length > 1)
  );
  const tracks = $derived(draft.tracks !== null && ![50, 100].includes(draft.tracks) ? String(draft.tracks) : '');
  /** Enter takes the first genre or artist that starts like what was typed, and is ready for the next. */
  async function entered(e: KeyboardEvent) {
    if (e.key !== 'Enter') return;
    e.preventDefault();
    if ((open === 'genre' || open === 'artist') && find.trim()) {
      offset = 0;
      await search();
      const first = choices.options[0];
      if (!first) return;
      if (!first.on) choose(first);
      return typed('');
    }
    ondone();
  }
  const labels: Partial<Record<Key | 'ideas', string>> = {
    genre: 'Find a genre',
    artist: 'Find an artist',
    words: 'In the title, artist or album',
  };
  const wide = $derived(['genre', 'years', 'order'].includes(open));
</script>

{#snippet option(label: string, hint: string, on: boolean, run: () => void)}<button
    type="button"
    class="option"
    class:on
    aria-pressed={on}
    onclick={run}
  >
    <span class="label" title={label}>{label}</span>{#if hint}<small>{hint}</small>{/if}
  </button>{/snippet}

{#if labels[open]}<input
    class="find"
    class:alone={open === 'words'}
    value={find}
    placeholder={labels[open]}
    aria-label={labels[open]}
    autocomplete="off"
    spellcheck="false"
    maxlength="200"
    data-first
    oninput={(e) => typed(e.currentTarget.value)}
    onkeydown={entered}
  />{/if}

{#if open === 'ideas'}
  {#each ideas as idea (idea.name)}
    {@const on = ideaOf(draft) === idea}
    {@render option(idea.name, idea.hint, on, () => onset(on ? emptyDraft() : fromIdea(idea)))}
  {/each}
{:else if open === 'favourites'}
  {@render option('Liked', 'Tracks with a heart', draft.liked, () => onset({ liked: !draft.liked, unliked: false }))}
  {@render option('Not liked', 'Tracks without one', draft.unliked, () =>
    onset({ unliked: !draft.unliked, liked: false })
  )}
  {#if lib.starRatings}
    <div class="tune stars" role="group" aria-label="Stars, at least">
      <span>At least</span>
      {#each [1, 2, 3, 4] as n (n)}<button
          type="button"
          class:on={least === n}
          aria-pressed={least === n}
          aria-label={`At least ${n} ${n === 1 ? 'star' : 'stars'}`}
          onclick={() => onset({ ratings: least === n ? [] : starsFrom(n) })}
        >
          {n}★
        </button>{/each}
    </div>
    <div class="tune stars" role="group" aria-label="Stars, any of">
      <span>Any of</span>
      {#each [1, 2, 3, 4, 5, 0] as n (n)}{@const on = draft.ratings.includes(n)}<button
          type="button"
          class:on
          aria-pressed={on}
          aria-label={n ? `${n} ${n === 1 ? 'star' : 'stars'}` : 'Not rated'}
          onclick={() => star(n)}
        >
          {n ? `${n}★` : 'None'}
        </button>{/each}
    </div>
  {/if}
{:else if open === 'plays'}
  {#each plays as p (p.label)}
    {@render option(p.label, p.hint, p.on, p.toggle)}
    {#if p.on && p.tune}
      {@const tune = p.tune}
      <div class="tune" role="group" aria-label={p.label}>
        <span>{tune.before}</span>
        {#each tune.values as [value, text] (value)}<button
            type="button"
            class:on={value === tune.now}
            aria-pressed={value === tune.now}
            onclick={() => tune.set(value)}
          >
            {text}
          </button>{/each}
        {#if tune.after}<span>{tune.after}</span>{/if}
      </div>
    {/if}
  {/each}
{:else if open !== 'words'}
  <div class="options" class:wide>
    {#each choices.options as o (o.label)}{@render option(o.label, o.hint ?? '', o.on, () => choose(o))}{/each}
  </div>
  {#if !choices.options.length && (open === 'playlist' || answered)}<p class="none">
      {open === 'playlist' ? 'No playlists yet.' : find.trim() ? `No ${open} starts like that.` : `No ${open}s yet.`}
    </p>{/if}
  {#if more}<button
      type="button"
      class="more"
      onclick={() => {
        offset += FACETS;
        void search();
      }}
    >
      Show more
    </button>{/if}
{/if}

{#if several}<p class="none">Tracks match any of these.</p>{/if}

{#if open === 'years'}
  <div class="typed">
    <span>Or from</span>
    <input
      inputmode="numeric"
      placeholder="year"
      aria-label="From year"
      value={from}
      oninput={(e) => {
        from = e.currentTarget.value = digits(e.currentTarget.value, 4);
        range();
      }}
      onkeydown={entered}
    />
    <span>to</span>
    <input
      inputmode="numeric"
      placeholder="year"
      aria-label="To year"
      value={to}
      oninput={(e) => {
        to = e.currentTarget.value = digits(e.currentTarget.value, 4);
        range();
      }}
      onkeydown={entered}
    />
  </div>
  {#if backwards}<p class="none">The first year comes after the last.</p>{/if}
{:else if open === 'length'}
  <div class="typed">
    <span>Or exactly</span>
    <input
      inputmode="numeric"
      placeholder="number"
      aria-label="Number of tracks"
      value={tracks}
      oninput={(e) => {
        const most = draft.mood ? 1000 : 10_000;
        const n = Math.min(Number(digits(e.currentTarget.value, 5)), most);
        e.currentTarget.value = n ? String(n) : '';
        onset({ tracks: n || null, minutes: null });
      }}
      onkeydown={entered}
    />
    <span>tracks</span>
  </div>
{:else if open === 'popularity' || (open === 'order' && draft.order === 'popular')}
  <div class="scores"><SmartPopularity {onscored} /></div>
{/if}

<style>
  .find {
    width: 100%;
    height: 40px;
    margin-bottom: 6px;
    padding: 0 12px;
    border-radius: 8px;
    font-size: 14px;
  }
  .find.alone {
    margin: 0;
  }
  input:focus-visible {
    outline: none !important;
    border-color: var(--accent);
  }
  .options.wide {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0 4px;
  }
  .option {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 42px;
    margin-bottom: 2px;
    padding: 8px 12px;
    border-radius: 8px;
    background: transparent;
    font-size: 14px;
    text-align: left;
  }
  .option:hover,
  .tune button:hover,
  .more:hover {
    background: color-mix(in srgb, var(--ink) 7%, transparent);
    filter: none;
  }
  .option.on {
    background: color-mix(in srgb, var(--accent) 20%, var(--field));
  }
  button:focus-visible {
    outline-offset: -2px;
  }
  .label {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  small {
    flex: none;
    font-size: 13px;
    color: var(--muted);
  }
  .tune,
  .typed {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    padding: 6px 12px 10px;
    font-size: 13px;
    color: var(--muted);
  }
  .tune button {
    min-width: 30px;
    padding: 5px 9px;
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
    font-size: 13px;
  }
  .tune button.on {
    background: var(--accent);
    color: var(--on-accent);
  }
  /* One line each, with the numbers under each other. */
  .stars {
    flex-wrap: nowrap;
    gap: 2px;
    padding-bottom: 4px;
  }
  .stars span {
    flex: none;
    width: 56px;
  }
  .stars button {
    flex: none;
    padding-inline: 7px;
  }
  .typed {
    gap: 8px;
    padding: 12px 12px 4px;
    font-size: 14px;
  }
  .typed input {
    width: 82px;
    height: 38px;
    padding: 0 12px;
    border-radius: 8px;
    font-size: 14px;
  }
  .none {
    margin: 0;
    padding: 8px 12px;
    font-size: 13px;
    color: var(--muted);
  }
  .more {
    width: 100%;
    margin-top: 4px;
    background: transparent;
    color: var(--muted);
    font-size: 13px;
  }
  .scores {
    padding: 0 12px;
  }
  .scores :global(.note) {
    padding: 8px 0;
  }
</style>
