// Collection state remembered between launches (localStorage `selecta.collection`), validated on read.
import type { PlaylistOrder, Sort, View } from './types';

function readSaved(): Record<string, unknown> {
  try {
    const value = JSON.parse(localStorage.getItem('selecta.collection') || '{}');
    return value && typeof value === 'object' ? value : {};
  } catch {
    return {};
  }
}

const saved = readSaved();

export const savedText = (key: string) => (typeof saved[key] === 'string' ? (saved[key] as string) : '');
export const savedView: View =
  (['albums', 'artists', 'tracks', 'folders'] as const).find((v) => v === saved.view) ?? 'albums';
export const savedSort: Sort =
  (
    [
      'album',
      'artist',
      'title',
      'year',
      'path',
      'added',
      'playlist',
      'plays',
      'lastPlayed',
      'quality',
      'bitrate',
      'format',
      'dr',
    ] as const
  ).find((s) => s === saved.sort) ?? 'album';
export const savedPlaylist = typeof saved.playlistId === 'number' ? saved.playlistId : null;
export const savedDescending = saved.descending === true;
export const savedUnknownGenre = saved.unknownGenre === true;

// Playlists tab state remembered between launches (localStorage `selecta.playlists`): what the tab shows,
// the grid's scroll position and where each playlist was left.
// `relative`: saved before the scroll area spanned the whole collection, so `scroll` counts from the window at `offset`.
export type PlaylistPlace = {
  view: View;
  sort: Sort;
  descending: boolean;
  offset: number;
  scroll: number;
  relative?: boolean;
};
const views: readonly View[] = ['albums', 'artists', 'tracks', 'folders'];
const sorts: readonly Sort[] = [
  'album',
  'artist',
  'title',
  'year',
  'path',
  'added',
  'playlist',
  'plays',
  'lastPlayed',
  'quality',
  'bitrate',
  'format',
  'dr',
];
const count = (value: unknown) => (typeof value === 'number' && Number.isFinite(value) && value >= 0 ? value : 0);

function readPlaylists() {
  try {
    const value = JSON.parse(localStorage.getItem('selecta.playlists') || '{}');
    return value && typeof value === 'object' ? (value as Record<string, unknown>) : {};
  } catch {
    return {};
  }
}
const playlistsSaved = readPlaylists();

export const savedPlaylistGrid =
  typeof playlistsSaved.grid === 'boolean' ? playlistsSaved.grid : savedPlaylist === null;
export const savedLastPlaylist =
  'last' in playlistsSaved ? (typeof playlistsSaved.last === 'number' ? playlistsSaved.last : null) : savedPlaylist;
export const savedPlaylistsScroll = count(playlistsSaved.gridScroll);
export const savedPlaylistOrder: PlaylistOrder =
  (['name', 'newest', 'tracks'] as const).find((o) => o === playlistsSaved.order) ?? 'name';
export const savedPlaylistPlaces = new Map<number, PlaylistPlace>();
for (const entry of Array.isArray(playlistsSaved.places) ? playlistsSaved.places : []) {
  if (!Array.isArray(entry) || typeof entry[0] !== 'number' || !entry[1] || typeof entry[1] !== 'object') continue;
  const place = entry[1] as Record<string, unknown>;
  const view = views.find((v) => v === place.view);
  const sort = sorts.find((s) => s === place.sort);
  if (!view || !sort) continue;
  savedPlaylistPlaces.set(entry[0], {
    view,
    sort,
    descending: place.descending === true,
    offset: count(place.offset),
    scroll: count(place.scroll),
    relative: place.spans !== true,
  });
}

// Where the library was browsed (localStorage `selecta.library`): its filters, view, scroll and open album.
// Kept apart from an open playlist, so the Library tab returns there also after a restart. Search is not kept.
export type LibraryPlace = {
  view: View;
  sort: Sort;
  descending: boolean;
  search: string;
  genre: string;
  unknownGenre: boolean;
  artist: string;
  composer: string;
  conductor: string;
  yearFrom: string;
  yearTo: string;
  minRating: number;
  rootId: number | null;
  missingArtwork: boolean;
  quality: string;
  albumKey: string;
  albumLabel: string;
  offset: number;
  scroll: number;
  expanded: string | null;
  relative?: boolean;
};

function readLibrary(): LibraryPlace | null {
  try {
    const value = JSON.parse(localStorage.getItem('selecta.library') || 'null');
    if (!value || typeof value !== 'object') return null;
    const text = (key: string) => (typeof value[key] === 'string' ? (value[key] as string) : '');
    const view = views.find((v) => v === value.view);
    const sort = sorts.find((s) => s === value.sort && s !== 'playlist');
    if (!view || !sort) return null;
    return {
      view,
      sort,
      descending: value.descending === true,
      search: '',
      genre: text('genre'),
      unknownGenre: value.unknownGenre === true,
      artist: text('artist'),
      composer: text('composer'),
      conductor: text('conductor'),
      yearFrom: text('yearFrom'),
      yearTo: text('yearTo'),
      minRating: Math.min(5, count(value.minRating)),
      rootId: typeof value.rootId === 'number' ? value.rootId : null,
      missingArtwork: value.missingArtwork === true,
      quality: text('quality'),
      albumKey: text('albumKey'),
      albumLabel: text('albumLabel'),
      offset: Math.floor(count(value.offset)),
      scroll: count(value.scroll),
      expanded: typeof value.expanded === 'string' ? value.expanded : null,
      relative: value.spans !== true,
    };
  } catch {
    return null;
  }
}
export const savedLibrary = readLibrary();
