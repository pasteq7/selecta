import type { Recipe } from './library/recipe';
import type { Look } from './playlistCover.svelte';

export type Root = { id: number; label: string; path: string; status: string; tracks: number; error: string | null };
export type View = 'albums' | 'artists' | 'tracks' | 'folders';
export type Sort =
  | 'album'
  | 'artist'
  | 'title'
  | 'year'
  | 'path'
  | 'added'
  | 'playlist'
  | 'plays'
  | 'lastPlayed'
  | 'quality'
  | 'bitrate'
  | 'format'
  | 'dr';
export type GroupFilter =
  { kind: 'album' | 'artist'; key: string } | { kind: 'folder'; id: number; recursive: boolean };
export type Filter = {
  search: string;
  rootId: number | null;
  genre: string | null;
  artist: string | null;
  composer?: string | null;
  conductor?: string | null;
  yearFrom: number | null;
  yearTo: number | null;
  favoritesOnly?: boolean;
  /** Only tracks without a like; smart playlists only. */
  unlikedOnly?: boolean;
  minRating: number;
  group: GroupFilter | null;
  missingArtwork?: boolean;
  playlistId?: number | null;
  /** 'lossless' | 'lossy' | 'hires' | a file extension such as 'flac'. */
  quality?: string | null;
  /** Any of these; only smart playlists pick several (years as [from, to], open at a null end). */
  genres?: string[];
  artists?: string[];
  years?: [number | null, number | null][];
  playlistIds?: number[];
  /** Exact numbers of stars; 0 is unrated. */
  ratings?: number[];
  /** None of these; smart playlists only. */
  withoutGenres?: string[];
  withoutArtists?: string[];
  withoutPlaylistIds?: number[];
  /** Whole words or phrases in the title, artist or album. */
  withoutWords?: string[];
};
export type Request = {
  requestId: number;
  filter: Filter;
  view: View;
  sort: Sort;
  descending: boolean;
  offset: number;
  limit: number;
  revision: number | null;
};
export type Track = {
  id: number;
  rootId: number;
  title: string;
  artist: string;
  album: string;
  albumArtist: string;
  genre: string;
  year: number | null;
  track: number;
  disc: number;
  duration: number;
  format: string;
  metadataStatus: string;
  artKey: string | null;
  relative: string;
  rootLabel: string;
  rootStatus: string;
  favorite: boolean;
  rating: number;
  albumKey: string;
  plays: number;
  skips: number;
  /** Unix seconds of the last counted play. */
  lastPlayed: number | null;
  /** File-header audio properties; 0 when unknown. */
  sampleRate: number;
  bitDepth: number;
  /** kbps */
  bitrate: number;
  channels: number;
  /** Classical tags from the file; '' / 0 when absent. */
  composer: string;
  conductor: string;
  /** Every performer value, joined with "; ". */
  performer: string;
  /** Worst rip-log verdict of the track's folder: 0 none, 1 AccurateRip, 2 unverified, 3 problems. */
  rip: number;
  /** Measured DR score and spectrum cutoff (Hz); null until analysed or when undecodable. */
  dr: number | null;
  cutoff: number | null;
  /** Signal-check flag bits: 1 lossy source, 2 upsampled, 4 padded bit depth. */
  suspect: number;
  work: string;
  movement: string;
  movementNumber: number;
  movementTotal: number;
};
export type Group = {
  key: string;
  label: string;
  detail: string;
  artist: string | null;
  count: number;
  year: number | null;
  artKey: string | null;
  addedAt?: number | null;
};
export type DiscBoundary = { disc: number; offset: number; count: number };
export type Page = {
  requestId: number;
  revision: number;
  tracks: Track[];
  discLayout?: DiscBoundary[];
  groups: Group[];
  total: number;
  matchingTracks: number;
  elapsedMs: number;
  plan: string[];
};
export type Job = {
  id: number;
  kind: string;
  state: string;
  phase: string;
  visited: number;
  parsed: number;
  unchanged: number;
  removed: number;
  skipped: number;
  elapsedMs: number;
  errors: string[];
};
export type Player = {
  running: boolean;
  pid: number | null;
  paused: boolean;
  position: number;
  duration: number;
  output: string;
  audioParams: unknown;
  sourceParams: unknown;
  codec: string;
  device: string;
  exclusiveRequested: boolean;
};
export type EqFilter = { kind: 'peak' | 'lowShelf' | 'highShelf'; frequency: number; gain: number; q: number };
export type EqSettings = {
  enabled: boolean;
  bands: number[];
  preamp: number;
  autoHeadroom: boolean;
  mode: 'graphic' | 'parametric';
  filters: EqFilter[];
};
export type EqView = {
  settings: EqSettings;
  presets: { name: string; settings: EqSettings }[];
  sampleRate: number;
  sourceActive: boolean;
  effectivePreamp: number;
  peakDb: number;
  response: [number, number][];
};
export type Session = {
  /** Rises with every snapshot in the order the player changed; an older one arriving late is ignored. */
  order: number;
  equalizerEnabled: boolean;
  /** Answer to a play only: the picked track joined the queue instead of replacing it. */
  queueKept: boolean;
  player: Player;
  current: Track | null;
  selectionCount: number;
  playableCount: number;
  selectionIndex: number;
  selectionId: number;
  shuffled: boolean;
  likedOnly: boolean;
  errors: string[];
  repeat: 'off' | 'one' | 'all';
  volume: number;
  muted: boolean;
  gain: 'off' | 'track' | 'album';
  /** ReplayGain preamp in dB (−15 to +15). */
  gainPreamp: number;
  /** Lower the ReplayGain so the peak never goes over full scale. */
  gainClip: boolean;
  resume: boolean;
  follow: boolean;
  gapless: boolean;
  fadeSecs: number;
  /** Fixed output sample rate in Hz; 0 keeps each track's own rate. */
  outputRate: number;
  audioBufferMs: number;
  /** Direct output: volume fixed at 100%, no EQ, ReplayGain, fades or forced rate. */
  direct: boolean;
  /** Headphone crossfeed (bs2b) for stereo sources. */
  crossfeed: 'off' | 'default' | 'cmoy' | 'jmeier';
  preview: boolean;
  previewEnded: boolean;
  previewLabel: string | null;
  device: string;
  exclusive: boolean;
};
export type Edits = {
  favorite: boolean;
  rating: number;
  tags: string[];
  notes: string;
  title: string | null;
  artist: string | null;
  album: string | null;
  albumArtist: string | null;
  genre: string | null;
  year: number | null;
  track: number | null;
  disc: number | null;
};
export type Details = {
  track: Track;
  edits: Edits;
  source: Record<string, unknown>;
  technical: Record<string, unknown>;
  location: string;
  ripLogs: RipLog[];
};
/** Summary of an EAC/XLD log beside the audio; checksums are noted, not verified. */
export type RipLog = {
  file: string;
  ripper: string;
  version: string;
  drive: string;
  secure: boolean | null;
  tracks: number;
  accurate: number;
  notFound: number;
  inaccurate: number;
  errors: number;
  reportedErrors: boolean;
  /** Per-track causes, e.g. "Track 2: AccurateRip mismatch"; absent in logs scanned by older versions. */
  problems?: string[];
  checksum: boolean;
  status: number;
};
/** Plain-language signal-check hints, one per flag bit set. */
export const suspectLabels = (flags: number, track?: { sampleRate: number; bitDepth: number }) =>
  [
    flags & 1 && 'Possible lossy source',
    flags & 2 && `Possibly upsampled${track?.sampleRate ? ` to ${track.sampleRate / 1000} kHz` : ''}`,
    flags & 4 && `Possibly padded${track?.bitDepth ? ` to ${track.bitDepth}-bit` : ''} from 16-bit`,
  ].filter((s): s is string => !!s);
/** Album DR: the rounded mean of its measured tracks, as DR meters report it. */
export const albumDr = (tracks: { dr: number | null }[]) => {
  const values = tracks.map((t) => t.dr).filter((d): d is number => d !== null);
  return values.length ? Math.round(values.reduce((a, b) => a + b, 0) / values.length) : null;
};
export const ripLabels = ['', 'AccurateRip verified', 'Not fully verified', 'Rip problems'] as const;
/** One line per rip log: "EAC · 10/12 accurate · 2 not in AccurateRip · secure · checksum present". */
export const ripLine = (l: RipLog) =>
  [
    l.ripper,
    l.tracks ? `${l.accurate}/${l.tracks} accurate` : 'no track results',
    l.notFound && `${l.notFound} not in AccurateRip`,
    l.inaccurate && `${l.inaccurate} differ from AccurateRip`,
    l.errors && `${l.errors} with read errors`,
    l.reportedErrors && !l.errors && 'errors reported',
    l.secure === true ? 'secure mode' : l.secure === false ? 'not secure mode' : '',
    l.checksum && 'checksum present (not checked)',
  ]
    .filter(Boolean)
    .join(' · ');
export type QueuePage = {
  revision: number;
  /** Tracks in the list shown: with Liked only on, just those playback can reach. */
  total: number;
  /** Place of the playing track in the list shown. */
  index: number;
  /** Queue position of the playing track when the page was read. */
  playing: number;
  offset: number;
  rows: {
    /** Place in the whole queue, as queue edits take it. */
    position: number;
    /** Place in the list shown. */
    number: number;
    /** Queue positions of the rows shown before and after this one. */
    above: number | null;
    below: number | null;
    id: number;
    track: Track | null;
  }[];
};
/** "Work · 2/4 Movement" from a track's classical tags; '' when it has none. */
export const workLine = (t: Pick<Track, 'work' | 'movement' | 'movementNumber' | 'movementTotal'>) => {
  const number = t.movementNumber ? `${t.movementNumber}${t.movementTotal ? `/${t.movementTotal}` : ''}` : '';
  const movement = [number, t.movement].filter(Boolean).join(' ');
  return [t.work, movement].filter(Boolean).join(' · ');
};
/** Short resolution label: "24/96", "DSD64", "44.1 kHz" (lossy), or '' when unknown. */
export const resolution = (t: Pick<Track, 'bitDepth' | 'sampleRate'>) => {
  if (!t.sampleRate) return '';
  if (t.bitDepth === 1) return `DSD${Math.round(t.sampleRate / 44100)}`;
  const khz = Number((t.sampleRate / 1000).toFixed(1));
  return t.bitDepth ? `${t.bitDepth}/${khz}` : `${khz} kHz`;
};
export const emptyFilter = (): Filter => ({
  search: '',
  rootId: null,
  genre: null,
  artist: null,
  yearFrom: null,
  yearTo: null,
  minRating: 0,
  group: null,
  playlistId: null,
  quality: null,
});
export const message = (e: unknown): string =>
  typeof e === 'object' && e !== null && 'message' in e ? String(e.message) : String(e);
/** What kind of native failure this is (`STALE`, `NOT_FOUND`, `BUSY`, `NETWORK`, `NATIVE`…); '' for anything else. */
export const errorCode = (e: unknown): string =>
  typeof e === 'object' && e !== null && 'code' in e ? String(e.code) : '';
/** A long running time in words: "48 min" or "2 h 05 min". */
export function longDuration(seconds: number): string {
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${Math.max(1, minutes)} min`;
  return `${Math.floor(minutes / 60)} h ${String(minutes % 60).padStart(2, '0')} min`;
}
export const duration = (seconds: number): string =>
  seconds > 0 && seconds < 1
    ? `${seconds.toFixed(1)}s`
    : `${Math.floor(seconds / 60)}:${Math.floor(seconds % 60)
        .toString()
        .padStart(2, '0')}`;

export type DiscoveryReference = (
  { kind: 'track'; id: number } | { kind: 'album' | 'artist'; key: string } | { kind: 'genre'; name: string }
) & { label: string };
export type SideKind = 'genre' | 'artist' | 'composer' | 'conductor' | 'album' | 'track';
export type SideItem = { key: string; label: string; detail: string; id?: number; album?: string };
export type Playlist = {
  id: number;
  name: string;
  count: number;
  mix?: boolean;
  smart?: boolean;
  /** Up to four distinct cover keys in playlist order. */
  covers?: string[];
  /** How its cover differs from the usual. */
  look?: Look | null;
  /** What a smart playlist or mood mix fills itself from. */
  recipe?: Recipe | null;
  /** Total length of the tracks still in the library. */
  seconds?: number;
};

/** A playlist file read for an import, matched to the library. */
export type ReviewedFile = {
  name: string;
  /** Tracks found in the library, and entries that were not. */
  found: number;
  missing: number;
  /** The first of the missing ones. */
  examples: { file: string | null; label: string | null; status: 'unmatched' | 'ambiguous' | 'remote' }[];
  /** What already has its name. */
  taken: 'playlist' | 'smart' | null;
  error?: string;
};
export type PlaylistReview = { id: number; files: ReviewedFile[] };
/** The Playlists page while it exports (`off`: what is left out) or reviews an import. */
export type PlaylistTask =
  | { kind: 'export'; off: number[] }
  | { kind: 'import'; id: number; files: (ReviewedFile & { on: boolean; replace: boolean })[] };
export type PlaylistOrder = 'name' | 'newest' | 'tracks';

export type ViewMode = 'full' | 'theater';
export type Screen = 'library' | 'playlists' | 'recent' | 'stats' | 'discovery' | 'phone';
export type DiscoveryTab = 'discover' | 'wishlist';
