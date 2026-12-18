import { emptyFilter, type Filter } from '../types';

// What the playlist maker edits: one draft holding every filter. Rust keeps two kinds of living playlist, and the
// draft turns into the one it needs: a mood mix (`library/mixes.rs`) as soon as a mood is chosen, else a smart
// playlist (`library/smart.rs`).

export type Standing = 'top' | 'deep';
export type Order =
  'album' | 'artist' | 'title' | 'year' | 'added' | 'plays' | 'lastPlayed' | 'leastRecent' | 'popular' | 'random';
export type Mood = {
  name: string;
  hint: string;
  energy: number;
  tone: number | null;
  shape: 'steady' | 'rise' | 'fall';
  /** Built around this track instead of the energy and tone above. */
  track?: number;
};
/** Years from and to, both included; a null end is open. */
export type Span = [number | null, number | null];
export type Draft = {
  mood: Mood | null;
  /** Of several genres, artists, spans of years or playlists, a track has to match one. */
  genres: string[];
  artists: string[];
  years: Span[];
  words: string;
  playlistIds: number[];
  /** Left out: a track matches none of them. Never also in the lists above. */
  noGenres: string[];
  noArtists: string[];
  noPlaylistIds: number[];
  /** Words or phrases; unlike `words`, any one of them is enough and only whole words count. */
  noWords: string[];
  liked: boolean;
  /** Not liked; never set together with `liked`. */
  unliked: boolean;
  /** The numbers of stars that match, lowest first; 0 is unrated. None is any. */
  ratings: number[];
  never: boolean;
  /** Days; 0 is off. */
  lately: number;
  recent: number;
  added: number;
  /** Fewest plays; 0 is off. */
  often: number;
  /** Most plays; null is off. */
  rarely: number | null;
  popularity: Standing | null;
  quality: string;
  minutes: number | null;
  tracks: number | null;
  /** '' is the usual order: by album, or the flow of a mood. */
  order: Order | '';
  /** Filters the maker does not show but keeps: a composer, a conductor, a music folder. */
  more: Partial<Filter>;
  /** Mood settings the maker does not show but keeps. */
  habits: { skipSkipped: boolean; avoidDays: number; favorLiked: boolean };
};

type Rules = {
  filter: Filter;
  minPlays: number;
  maxPlays: number | null;
  playedDays: number;
  unplayedDays: number;
  addedDays: number;
  popularity: Standing | null;
  order: Order;
  limit: number | null;
  minutes: number | null;
};
type MixRequest = {
  filter: Filter;
  energy: number;
  tone: number | null;
  minutes: number;
  tracks: number | null;
  shape: Mood['shape'];
  avoidDays: number;
  skipSkipped: boolean;
  favorLiked: boolean;
  seed: number;
  seedTrack: number | null;
  rules: Rules | null;
  ordered: boolean;
};
/** A draft in the form Rust saves it. */
export type Recipe = { kind: 'smart'; rules: Rules } | { kind: 'mix'; request: MixRequest };

export const moods: Mood[] = [
  { name: 'Calm', hint: 'Soft and slow', energy: 0.12, tone: null, shape: 'steady' },
  { name: 'Focus', hint: 'Steady and unobtrusive', energy: 0.35, tone: 0.45, shape: 'steady' },
  { name: 'Upbeat', hint: 'Bright and lively', energy: 0.65, tone: 0.7, shape: 'steady' },
  { name: 'Energetic', hint: 'Loud and fast', energy: 0.88, tone: null, shape: 'steady' },
  { name: 'Warm-up', hint: 'Starts easy, builds up', energy: 0.6, tone: null, shape: 'rise' },
  { name: 'Wind down', hint: 'Starts lively, settles', energy: 0.3, tone: 0.3, shape: 'fall' },
  { name: 'Melancholy', hint: 'Slow and dark', energy: 0.2, tone: 0.15, shape: 'steady' },
];
export const likeTrack = (track: number): Mood => ({
  name: 'Like this track',
  hint: 'Same energy, tone and tempo',
  energy: 0.5,
  tone: null,
  shape: 'steady',
  track,
});
export const periods: [number, string][] = [
  [7, 'week'],
  [30, 'month'],
  [90, '3 months'],
  [180, '6 months'],
  [365, 'year'],
  [730, '2 years'],
];
export const orders: [Order, string][] = [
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
export const standings: [Standing, string, string][] = [
  ['top', 'Top tracks', 'Standouts of each album'],
  ['deep', 'Deep cuts', 'Least popular of each album'],
];
export const qualities: [string, string, string][] = [
  ['lossless', 'Lossless', 'FLAC, ALAC, WAV…'],
  ['hires', 'Hi-res', 'Above CD quality'],
  ['lossy', 'Lossy', 'MP3, AAC, Opus…'],
];
/** A mood plays this long unless a length is chosen. */
export const MOOD_MINUTES = 60;

export const emptyDraft = (): Draft => ({
  mood: null,
  genres: [],
  artists: [],
  years: [],
  words: '',
  playlistIds: [],
  noGenres: [],
  noArtists: [],
  noPlaylistIds: [],
  noWords: [],
  liked: false,
  unliked: false,
  ratings: [],
  never: false,
  lately: 0,
  recent: 0,
  added: 0,
  often: 0,
  rarely: null,
  popularity: null,
  quality: '',
  minutes: null,
  tracks: null,
  order: '',
  more: {},
  habits: { skipSkipped: true, avoidDays: 0, favorLiked: false },
});

export type Idea = { name: string; hint: string; set: Partial<Draft> };
export const ideas: Idea[] = [
  { name: 'Recently added', hint: 'New in the last month', set: { added: 30, order: 'added' } },
  {
    name: 'Forgotten favourites',
    hint: 'Liked, quiet for 3 months',
    set: { liked: true, lately: 90, order: 'leastRecent' },
  },
  { name: 'On repeat', hint: 'Your 100 most played', set: { often: 1, tracks: 100, order: 'plays' } },
  { name: 'Never played', hint: 'Still waiting for you', set: { never: true, order: 'random' } },
  {
    name: 'Hits I missed',
    hint: 'Top tracks you never played',
    set: { never: true, popularity: 'top', order: 'popular' },
  },
  {
    name: 'Deep cuts I love',
    hint: 'Liked, but least popular',
    set: { liked: true, popularity: 'deep', order: 'random' },
  },
  { name: 'Easy evening', hint: 'Two calm hours', set: { mood: moods[0], minutes: 120 } },
];
const same = (a: Draft, b: Draft) => JSON.stringify(a) === JSON.stringify(b);
export const fromIdea = (idea: Idea): Draft => ({ ...emptyDraft(), ...idea.set });
export const ideaOf = (d: Draft) => ideas.find((i) => same(d, fromIdea(i)));

const period = (days: number) => periods.find(([d]) => d === days)?.[1] ?? `${days} days`;
export const sameSpan = (a: Span, b: Span) => a[0] === b[0] && a[1] === b[1];
const years = ([a, b]: Span) =>
  a !== null && b !== null
    ? a % 10 === 0 && b === a + 9
      ? `${a}s`
      : a === b
        ? String(a)
        : `${a}–${b}`
    : a !== null
      ? `Since ${a}`
      : b !== null
        ? `Until ${b}`
        : '';
/** The stars from this number up. */
export const starsFrom = (least: number) => [1, 2, 3, 4, 5].filter((n) => n >= least);
/** The fewest stars when the choice is that number or more, else null. */
export const leastStars = (ratings: number[]) =>
  ratings[0] > 0 && ratings.length === 6 - ratings[0] ? ratings[0] : null;
/** "3+ stars", "1 or 2 stars", "4 stars or none". */
function starsText(ratings: number[]): string {
  const least = leastStars(ratings);
  if (least !== null && least < 5) return least === 1 ? '1+ star' : `${least}+ stars`;
  const given = ratings.filter((n) => n > 0);
  if (!given.length) return 'No stars';
  const numbers = given.length > 1 ? `${given.slice(0, -1).join(', ')} or ${given.at(-1)}` : String(given[0]);
  const text = `${numbers} ${numbers === '1' ? 'star' : 'stars'}`;
  return ratings[0] === 0 ? `${text}, or none` : text;
}
const plays = (n: number) => `${n} ${n === 1 ? 'play' : 'plays'}`;
const hours = (minutes: number) =>
  minutes % 60 ? `${minutes} min` : `${minutes / 60} ${minutes === 60 ? 'hour' : 'hours'}`;

export type Key =
  | 'mood'
  | 'genre'
  | 'artist'
  | 'years'
  | 'words'
  | 'playlist'
  | 'favourites'
  | 'plays'
  | 'added'
  | 'popularity'
  | 'quality'
  | 'length'
  | 'order';
/** Every filter, in the order the window lists them. */
export const filters: [Key, string][] = [
  ['mood', 'Mood'],
  ['genre', 'Genre'],
  ['artist', 'Artist'],
  ['years', 'Years'],
  ['words', 'Words'],
  ['playlist', 'Playlist'],
  ['favourites', 'Favourites'],
  ['plays', 'Plays'],
  ['added', 'Added'],
  ['popularity', 'Popularity'],
  ['quality', 'Quality'],
  ['length', 'Length'],
  ['order', 'Order'],
];

/** "By album", "Most played first". */
function orderText(order: Order): string {
  const label = orders.find(([o]) => o === order)?.[1] ?? '';
  if (order === 'random') return label;
  return ['album', 'artist', 'title'].includes(order) ? `By ${label.toLowerCase()}` : `${label} first`;
}

/** One thing that is set, in words, with how to unset it. `shape` is about the result, not about which tracks. */
export type Chip = {
  id: string;
  key: Key | null;
  text: string;
  clear: Partial<Draft>;
  shape?: boolean;
  /** One of several choices that can each match: how the automatic name lists it. */
  among?: string;
  /** It leaves tracks out. */
  out?: boolean;
};
/** `names` puts words to the ids in a draft: the track a mood is built around, the source playlists. */
export function chips(d: Draft, names: { track: string; playlist: (id: number) => string }): Chip[] {
  const out: (Chip | false)[] = [
    !!d.mood && {
      id: 'mood',
      key: 'mood',
      text: d.mood.track !== undefined && names.track ? `Like “${names.track}”` : d.mood.name,
      clear: { mood: null },
    },
    ...d.genres.map((g): Chip => ({
      id: `genre:${g}`,
      key: 'genre',
      text: g,
      among: g,
      clear: { genres: d.genres.filter((x) => x !== g) },
    })),
    ...d.artists.map((a): Chip => ({
      id: `artist:${a}`,
      key: 'artist',
      text: a,
      among: a,
      clear: { artists: d.artists.filter((x) => x !== a) },
    })),
    ...d.years.map((y): Chip => ({
      id: `years:${y}`,
      key: 'years',
      text: years(y),
      among: years(y),
      clear: { years: d.years.filter((x) => !sameSpan(x, y)) },
    })),
    !!d.words.trim() && { id: 'words', key: 'words', text: `“${d.words.trim()}”`, clear: { words: '' } },
    ...d.playlistIds.map((id): Chip => {
      const name = names.playlist(id) || 'a deleted playlist';
      return {
        id: `playlist:${id}`,
        key: 'playlist',
        text: `From ${name}`,
        among: name,
        clear: { playlistIds: d.playlistIds.filter((x) => x !== id) },
      };
    }),
    ...d.noGenres.map((g): Chip => ({
      id: `no-genre:${g}`,
      key: 'genre',
      text: `Without ${g}`,
      among: g,
      out: true,
      clear: { noGenres: d.noGenres.filter((x) => x !== g) },
    })),
    ...d.noArtists.map((a): Chip => ({
      id: `no-artist:${a}`,
      key: 'artist',
      text: `Without ${a}`,
      among: a,
      out: true,
      clear: { noArtists: d.noArtists.filter((x) => x !== a) },
    })),
    ...d.noWords.map((w): Chip => ({
      id: `no-words:${w}`,
      key: 'words',
      text: `Without “${w}”`,
      among: `“${w}”`,
      out: true,
      clear: { noWords: d.noWords.filter((x) => x !== w) },
    })),
    ...d.noPlaylistIds.map((id): Chip => {
      const name = names.playlist(id) || 'a deleted playlist';
      return {
        id: `no-playlist:${id}`,
        key: 'playlist',
        text: `Not in ${name}`,
        among: name,
        out: true,
        clear: { noPlaylistIds: d.noPlaylistIds.filter((x) => x !== id) },
      };
    }),
    !!d.more.composer && {
      id: 'composer',
      key: null,
      text: d.more.composer,
      clear: { more: { ...d.more, composer: null } },
    },
    !!d.more.conductor && {
      id: 'conductor',
      key: null,
      text: d.more.conductor,
      clear: { more: { ...d.more, conductor: null } },
    },
    d.liked && { id: 'liked', key: 'favourites', text: 'Liked', clear: { liked: false } },
    d.unliked && { id: 'unliked', key: 'favourites', text: 'Not liked', clear: { unliked: false } },
    d.ratings.length > 0 && {
      id: 'rating',
      key: 'favourites',
      text: starsText(d.ratings),
      clear: { ratings: [] },
    },
    d.never && { id: 'never', key: 'plays', text: 'Never played', clear: { never: false } },
    d.lately > 0 && {
      id: 'lately',
      key: 'plays',
      text: `Not played in ${/^\d/.test(period(d.lately)) ? '' : 'a '}${period(d.lately)}`,
      clear: { lately: 0 },
    },
    d.recent > 0 && {
      id: 'recent',
      key: 'plays',
      text: `Played in the last ${period(d.recent)}`,
      clear: { recent: 0 },
    },
    d.often > 0 && { id: 'often', key: 'plays', text: `${d.often}+ plays`, clear: { often: 0 } },
    d.rarely !== null && {
      id: 'rarely',
      key: 'plays',
      text: `At most ${plays(d.rarely)}`,
      clear: { rarely: null },
    },
    d.added > 0 && { id: 'added', key: 'added', text: `Added in the last ${period(d.added)}`, clear: { added: 0 } },
    !!d.popularity && {
      id: 'popularity',
      key: 'popularity',
      text: standings.find(([s]) => s === d.popularity)?.[1] ?? '',
      clear: { popularity: null },
    },
    !!d.quality && {
      id: 'quality',
      key: 'quality',
      text: qualities.find(([q]) => q === d.quality)?.[1] ?? d.quality.toUpperCase(),
      clear: { quality: '' },
    },
    (d.minutes !== null || d.tracks !== null) && {
      id: 'length',
      key: 'length',
      text: d.tracks !== null ? `${d.tracks.toLocaleString()} tracks` : hours(d.minutes ?? 0),
      clear: { minutes: null, tracks: null },
      shape: true,
    },
    !!d.order && {
      id: 'order',
      key: 'order',
      text: orderText(d.order),
      clear: { order: '' },
      shape: true,
    },
  ];
  return out.filter((c): c is Chip => !!c);
}

/** The name a playlist gets when none is typed. */
export function autoName(d: Draft, set: Chip[]): string {
  const idea = ideaOf(d);
  if (idea) return idea.name;
  const what: string[] = [];
  const said = new Set<string>();
  for (const chip of set.filter((c) => !c.shape)) {
    if (!chip.key || chip.among === undefined) {
      what.push(chip.text);
      continue;
    }
    // Several choices of one filter are said once, the first two by name.
    const group = `${chip.key}${chip.out ? ' out' : ''}`;
    if (said.has(group)) continue;
    said.add(group);
    const all = set.filter((c) => c.key === chip.key && !c.out === !chip.out).map((c) => c.among);
    const few = all.slice(0, 2).join(', ') + (all.length > 2 ? ` +${all.length - 2}` : '');
    if (chip.key === 'playlist') what.push(`${chip.out ? 'Not in' : 'From'} ${few}`);
    else what.push(chip.out ? `Without ${few}` : few);
  }
  return what.length === 1 && d.mood && d.mood.track === undefined
    ? `${what[0]} mix`
    : what.join(' · ') || 'Everything';
}

export function toRecipe(d: Draft, seed: number): Recipe {
  // One choice is saved as it always was; several as a list.
  const [from, to] = d.years.length === 1 ? d.years[0] : [null, null];
  const least = leastStars(d.ratings);
  const one = <T>(all: T[]) => (all.length === 1 ? all[0] : null);
  const filter: Filter = {
    ...emptyFilter(),
    ...d.more,
    search: d.words.trim(),
    genre: one(d.genres),
    artist: one(d.artists),
    yearFrom: from,
    yearTo: to,
    favoritesOnly: d.liked,
    minRating: least ?? 0,
    playlistId: one(d.playlistIds),
    quality: d.quality || null,
    ...(d.genres.length > 1 && { genres: d.genres }),
    ...(d.artists.length > 1 && { artists: d.artists }),
    ...(d.years.length > 1 && { years: d.years }),
    ...(d.playlistIds.length > 1 && { playlistIds: d.playlistIds }),
    ...(d.noGenres.length > 0 && { withoutGenres: d.noGenres }),
    ...(d.noArtists.length > 0 && { withoutArtists: d.noArtists }),
    ...(d.noPlaylistIds.length > 0 && { withoutPlaylistIds: d.noPlaylistIds }),
    ...(d.noWords.length > 0 && { withoutWords: d.noWords }),
    ...(d.unliked && { unlikedOnly: true }),
    ...(d.ratings.length > 0 && least === null && { ratings: d.ratings }),
  };
  const rules: Rules = {
    filter,
    minPlays: d.often,
    maxPlays: d.never ? 0 : d.rarely,
    playedDays: d.recent,
    unplayedDays: d.lately,
    addedDays: d.added,
    popularity: d.popularity,
    order: d.order || 'album',
    limit: d.tracks,
    minutes: d.minutes,
  };
  if (!d.mood) return { kind: 'smart', rules };
  const listens = d.never || d.often || d.rarely !== null || d.recent || d.lately || d.added || d.popularity;
  return {
    kind: 'mix',
    request: {
      filter,
      energy: d.mood.energy,
      tone: d.mood.tone,
      shape: d.mood.shape,
      minutes: d.minutes ?? MOOD_MINUTES,
      tracks: d.tracks,
      ...d.habits,
      seed,
      seedTrack: d.mood.track ?? null,
      // The filter above already applies, and the mix has its own length.
      rules: listens || d.order ? { ...rules, filter: emptyFilter(), limit: null, minutes: null } : null,
      ordered: !!d.order,
    },
  };
}

/** A saved recipe back as a draft, so editing starts from what the playlist is. */
export function fromRecipe(recipe: Recipe): Draft {
  const d = emptyDraft();
  const mix = recipe.kind === 'mix' ? recipe.request : null;
  const rules = recipe.kind === 'smart' ? recipe.rules : mix?.rules;
  const f = recipe.kind === 'smart' ? recipe.rules.filter : recipe.request.filter;
  const { search, genre, artist, yearFrom, yearTo, favoritesOnly, minRating, playlistId, quality, ...others } = f;
  const { genres, artists, years: spans, playlistIds, unlikedOnly, ratings, ...rest } = others;
  const { withoutGenres, withoutArtists, withoutPlaylistIds, withoutWords, ...more } = rest;
  d.words = search ?? '';
  d.genres = genres ?? (genre ? [genre] : []);
  d.artists = artists ?? (artist ? [artist] : []);
  d.years = spans ?? (yearFrom || yearTo ? [[yearFrom ?? null, yearTo ?? null]] : []);
  d.liked = !!favoritesOnly;
  d.unliked = !!unlikedOnly;
  d.ratings = ratings ?? (minRating ? starsFrom(minRating) : []);
  d.playlistIds = playlistIds ?? (playlistId ? [playlistId] : []);
  d.noGenres = withoutGenres ?? [];
  d.noArtists = withoutArtists ?? [];
  d.noPlaylistIds = withoutPlaylistIds ?? [];
  d.noWords = withoutWords ?? [];
  d.quality = quality ?? '';
  d.more = Object.fromEntries(Object.entries(more).filter(([, v]) => v !== null && v !== undefined && v !== false));
  if (rules) {
    d.never = rules.maxPlays === 0;
    d.rarely = rules.maxPlays || null;
    d.often = rules.minPlays ?? 0;
    d.recent = rules.playedDays ?? 0;
    d.lately = rules.unplayedDays ?? 0;
    d.added = rules.addedDays ?? 0;
    d.popularity = rules.popularity ?? null;
  }
  if (mix) {
    const { energy, tone, shape } = mix;
    // Numbers come back from 32-bit floats.
    const near = (a: number | null, b: number | null) => (a === null || b === null ? a === b : Math.abs(a - b) < 0.001);
    d.mood =
      typeof mix.seedTrack === 'number'
        ? likeTrack(mix.seedTrack)
        : (moods.find(
            (m) => near(m.energy, energy) && near(m.tone, tone ?? null) && m.shape === (shape ?? 'steady')
          ) ?? {
            name: 'Custom mood',
            hint: 'As saved',
            energy,
            tone: tone ?? null,
            shape: shape ?? 'steady',
          });
    d.tracks = mix.tracks ?? null;
    // The usual length is as good as none chosen.
    d.minutes = d.tracks === null && mix.minutes !== MOOD_MINUTES ? mix.minutes : null;
    d.order = mix.ordered && rules ? rules.order : '';
    d.habits = {
      skipSkipped: !!mix.skipSkipped,
      avoidDays: mix.avoidDays ?? 0,
      favorLiked: !!mix.favorLiked,
    };
  } else if (recipe.kind === 'smart') {
    d.tracks = recipe.rules.limit ?? null;
    d.minutes = recipe.rules.minutes ?? null;
    d.order = recipe.rules.order === 'album' ? '' : recipe.rules.order;
  }
  return d;
}
