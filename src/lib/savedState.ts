// Collection state remembered between launches (localStorage `selecta.collection`), validated on read.
import type { Sort, View } from './types';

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
export type PlaylistPlace = { view: View; sort: Sort; descending: boolean; offset: number; scroll: number };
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
  });
}
