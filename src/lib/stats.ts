// Shapes returned by the `stats` collection action.
export type TopTrack = {
  id: number;
  title: string;
  artist: string;
  albumArtist: string;
  album: string;
  plays: number;
  heardMs: number;
  artKey: string | null;
  albumKey: string | null;
};

/** What a Stats row needs to play a track (albumKey null = no longer in the library). */
export type PlayableTrack = { id: number; title: string; albumKey: string | null };

/** A library track that came back after a long break, or has gone quiet since. */
export type RediscoverTrack = {
  id: number;
  title: string;
  artist: string;
  albumArtist: string;
  album: string;
  artKey: string | null;
  albumKey: string;
  plays: number;
  lastPlayed: number;
  /** Longest break before a return (back again), or days since the last play (gone quiet). */
  awayDays: number;
};

export type Summary = {
  heardMs: number;
  plays: number;
  skips: number;
  tracks: number;
  artists: number;
  albums: number;
  newArtists: number;
  streak: number;
  bestStreak: number;
  libraryTracks: number;
  playedTracks: number;
  since: number | null;
  paused: boolean;
  topTracks: TopTrack[];
  topArtists: { name: string; plays: number; heardMs: number; artKey: string | null; tracks: number }[];
  topAlbums: {
    label: string;
    artist: string;
    plays: number;
    heardMs: number;
    artKey: string | null;
    albumKey: string | null;
  }[];
  topGenres: { name: string; plays: number; heardMs: number }[];
  hours: [number, number, number][];
  daily: { day: number; plays: number; heardMs: number }[];
  monthly: { month: string; plays: number; heardMs: number }[];
  formats: { format: string; tracks: number; bytes: number; seconds: number }[];
  /** What Selecta added per local day (local midnight, Unix seconds; null = before added times
   * were kept), oldest first; tracks still in the library only. */
  growth: { day: number | null; tracks: number; albums: number; bytes: number; seconds: number }[];
  /** Played in the range after `quietDays` or more away; longest break first. */
  backAgain: RediscoverTrack[];
  /** Played often or liked, and not for `quietDays`; ignores the range. */
  goneQuiet: RediscoverTrack[];
  quietDays: number;
  /** Liked tracks still in the library. */
  likedTracks: number;
  /** Of those, liked within the range (likes from before like times were kept never are). */
  likedInRange: number;
  /** Standing likes per local day they were made (null = before like times were kept), oldest first. */
  likes: { day: number | null; tracks: number }[];
  /** Played `oftenPlays` times or more and not liked, most played first; ignores the range.
   * `awayDays` is days since the last play. */
  notLiked: RediscoverTrack[];
  oftenPlays: number;
};

export type Range = 'week' | 'month' | 'year' | 'all';
