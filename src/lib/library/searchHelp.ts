import { invoke } from '@tauri-apps/api/core';
import { emptyFilter, type Filter, type Page } from '../types';
import { lib } from './store.svelte';
import { request, changed, load } from './browse';
import { resetFocus } from './navigation';

/** A way out of a search that found nothing, with how many tracks it would find. */
export type NearMiss = { word: string; rest: string; count: number };

/** The filters narrowing a search besides its words, as the reader knows them. */
export function otherFilters(): string[] {
  const years =
    lib.yearFrom && lib.yearTo
      ? lib.yearFrom === lib.yearTo
        ? lib.yearFrom
        : `${lib.yearFrom}–${lib.yearTo}`
      : lib.yearFrom
        ? `from ${lib.yearFrom}`
        : lib.yearTo
          ? `to ${lib.yearTo}`
          : '';
  const quality: Record<string, string> = { lossless: 'Lossless', lossy: 'Lossy', hires: 'Hi-res' };
  return [
    lib.playlistId !== null && `Playlist: ${lib.openPlaylistRecord?.name ?? 'open playlist'}`,
    lib.unknownGenre ? 'Unknown genre' : lib.genre && `Genre: ${lib.genre}`,
    lib.artist && `Artist: ${lib.artist}`,
    lib.composer && `Composer: ${lib.composer}`,
    lib.conductor && `Conductor: ${lib.conductor}`,
    lib.albumKey && `Album: ${lib.albumLabel || 'one album'}`,
    years && `Years: ${years}`,
    lib.minRating > 0 && `${'★'.repeat(lib.minRating)} and up`,
    lib.rootId !== null && `Folder: ${lib.selectedRoot?.label ?? 'one music folder'}`,
    lib.missingArtwork && 'Missing artwork',
    lib.quality && (quality[lib.quality] ?? lib.quality.toUpperCase()),
  ].filter((x): x is string => !!x);
}

async function count(filter: Filter): Promise<number> {
  const req = request(null, 0, null);
  const page = await invoke<Page>('browse_library', {
    request: { ...req, requestId: 0, filter, view: 'tracks', limit: 1, revision: null },
  });
  return page.matchingTracks ?? page.total;
}

/** How many tracks the words find with no other filter on. */
export function countEverywhere(search: string): Promise<number> {
  return count({ ...emptyFilter(), search });
}

/** For each typed word, what the search would find without it (only those that find something). */
export async function nearMisses(search: string): Promise<NearMiss[]> {
  const words = search.trim().split(/\s+/).filter(Boolean);
  if (words.length < 2) return [];
  const filter = request(null, 0, null).filter;
  const misses = await Promise.all(
    words.slice(0, 6).map(async (word, i) => {
      const rest = words.filter((_, j) => j !== i).join(' ');
      return { word, rest, count: await count({ ...filter, search: rest }) };
    })
  );
  return misses.filter((m) => m.count > 0).sort((a, b) => b.count - a.count);
}

/** Keeps the typed words and drops every other filter, the open playlist and album included. */
export function searchEverywhere() {
  clearTimeout(lib.debounce);
  lib.followRequest++;
  resetFocus();
  lib.missingArtwork = false;
  lib.quality = '';
  lib.rootId = null;
  lib.unknownGenre = false;
  lib.genre = '';
  lib.artist = '';
  lib.composer = '';
  lib.conductor = '';
  lib.yearFrom = '';
  lib.yearTo = '';
  lib.minRating = 0;
  lib.screen = 'library';
  void load(true, 'search everywhere');
}

/** Replaces the typed words, as if typed. */
export function setSearch(text: string) {
  lib.search = text;
  lib.screen = 'library';
  changed('search');
}

/** Clears the typed words, keeping every other filter. */
export function clearSearch() {
  if (!lib.search) return;
  setSearch('');
}
