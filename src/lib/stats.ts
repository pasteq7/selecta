// Shapes returned by the `stats` collection action.
export type TopTrack = {
  id: number;
  title: string;
  artist: string;
  album: string;
  plays: number;
  heardMs: number;
  artKey: string | null;
  albumKey: string | null;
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
  /** What joined the library per local month (YYYY-MM, oldest first); tracks still present only. */
  growth: { month: string; tracks: number; albums: number; bytes: number; seconds: number }[];
};

export type Range = 'week' | 'month' | 'year' | 'all';
