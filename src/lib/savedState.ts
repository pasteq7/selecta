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
