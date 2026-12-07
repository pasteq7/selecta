// Types and pure helpers for the Discover / Wishlist screen (Discovery.svelte and its parts).
import type { DiscoveryRecord } from './discovery';

export type Preferences = {
  scopeChoice: string;
  distance: string;
  direction: string;
  count: number;
  country: string;
  youtube: boolean;
  /** 'albums' or 'tracks' ('' from older saves means albums). */
  want: string;
  likedOnly?: boolean;
};

/** Where a find's preview lookup stands while one runs: looked up now, waiting, or waiting for other stores. */
export type LookupState = 'now' | 'queued' | 'deeper';

export type Review = {
  id: number;
  label: string;
  albums: number;
  trimmed: number;
  /** Playlist tracks sent as seeds, and those left out of an even spread. */
  tracks: number;
  tracksTrimmed: number;
  feedback: number;
  owned: number;
  bytes: number;
  hash: string;
  instructions: string;
};

export type ContextPage = {
  albums: { key: string; artist: string; title: string; year: number | null; edition: string; genre: string }[];
  feedback: {
    state: string;
    artist: string;
    title: string;
    kind: string;
    year: number | null;
    edition: string | null;
  }[];
  tracks: { key: number; artist: string; title: string; album: string; year: number | null; liked?: boolean }[];
  trackCount: number;
  albumCount: number;
  feedbackCount: number;
  scope: string;
  distance: string;
  direction: string;
  count: number;
};

export type ReleaseType = 'album' | 'ep' | 'single';

/** What a catalog search returns: matching artists, the releases on screen and which are already owned. */
export type Found = {
  artists: { id: number; name: string; fans: number }[];
  records: DiscoveryRecord[];
  owned: string[];
  counts: { album: number; ep: number; single: number };
  kind: string;
};

/** Where suggestions come from: the online catalog, a free-text "describe it" AI request, or the user's taste. */
export type DiscoverMode = 'catalog' | 'following' | 'ask' | 'taste';

/** An artist the listener follows; `checked` is null until their releases are first recorded. */
export type FollowedArtist = { id: number; name: string; added: number; checked: number | null; singles: boolean };

/** A library artist worth following: how much of them is owned, played and liked. */
export type FollowSuggestion = { name: string; albums: number; plays: number; likes: number };

/** The Following feed: followed artists and their new releases (`fresh`: arrived since the last visit). */
export type FollowingFeed = {
  artists: FollowedArtist[];
  records: DiscoveryRecord[];
  fresh: string[];
  /** Release dates (YYYY-MM-DD) of records not out yet, by record id. */
  upcoming: Record<string, string>;
  autoWish: boolean;
};

/** Which empty-state card (if any) the discover tab shows. */
export type EmptyKind = 'scope' | 'press' | 'ask' | 'search' | null;

export const EXAMPLES = [
  'Night drive through a neon city',
  'Rainy Sunday morning with coffee',
  'Summer road trip, windows down',
  'The final battle in an epic film',
];

export const REGIONS: [string, string][] = [
  ['US', 'United States'],
  ['FR', 'France'],
  ['GB', 'United Kingdom'],
  ['DE', 'Germany'],
  ['IT', 'Italy'],
  ['ES', 'Spain'],
  ['JP', 'Japan'],
  ['KR', 'South Korea'],
  ['CA', 'Canada'],
  ['AU', 'Australia'],
  ['BR', 'Brazil'],
  ['MX', 'Mexico'],
  ['IN', 'India'],
];

export const compact = (n: number) => new Intl.NumberFormat(undefined, { notation: 'compact' }).format(n);

/** A short, actionable hint for a discovery failure message. */
export function errorHelp(error: string) {
  return /401|403|API key|credential|model|Settings/i.test(error)
    ? 'Check your provider, saved key and model in AI providers.'
    : /429|rate|quota/i.test(error)
      ? 'The provider is limiting requests. Wait before retrying.'
      : /timeout|timed out|transport|TLS|connect/i.test(error)
        ? 'Check your connection. For Ollama or LM Studio, make sure the local server is running.'
        : /changed|expired|review again/i.test(error)
          ? 'Refresh the album list before finding records again.'
          : /no liked tracks/i.test(error)
            ? 'Like a few tracks in this genre, or turn off Liked only.'
            : /no indexed albums|contains no/i.test(error)
              ? 'Choose another scope, or add and scan music in Library settings.'
              : /limit|exceeds|exceeded/i.test(error)
                ? 'Choose a smaller music folder. The album list is never silently shortened.'
                : 'You can retry. Your music and Wishlist are preserved.';
}
