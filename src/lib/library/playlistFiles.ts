import { invoke } from '@tauri-apps/api/core';
import { message, type PlaylistReview } from '../types';
import { setViewMode } from './navigation';
import { allPlaylists, openPlaylist, refreshPlaylists } from './playlists';
import { lib } from './store.svelte';

// Playlists as M3U/M3U8 files: importing and exporting one or many.

const plural = (n: number, one: string) => `${n.toLocaleString()} ${one}${n === 1 ? '' : 's'}`;

/** Saves one playlist where the user picks. False when cancelled or refused. */
export async function exportPlaylist(id: number, name: string): Promise<boolean> {
  try {
    const result = await invoke<{ count: number; name: string } | null>('collection_action', {
      action: { kind: 'playlistExport', id, name: name.replace(/[\\/:*?"<>|]/g, '_') },
    });
    if (result) lib.notice = `Exported ${plural(result.count, 'track')} to ${result.name}.`;
    return !!result;
  } catch (e) {
    lib.error = message(e);
    return false;
  }
}

/** Saves one file per playlist in a folder the user picks. False when cancelled or refused. */
export async function exportPlaylists(ids: number[]): Promise<boolean> {
  try {
    const result = await invoke<{ count: number; folder: string } | null>('collection_action', {
      action: { kind: 'playlistsExport', ids },
    });
    if (result) lib.notice = `Exported ${plural(result.count, 'playlist')} to ${result.folder}.`;
    return !!result;
  } catch (e) {
    lib.error = message(e);
    return false;
  }
}

/** Asks for playlist files and imports them. */
export async function chooseImport() {
  try {
    const review = await invoke<PlaylistReview | null>('collection_action', { action: { kind: 'playlistsChoose' } });
    if (review) await startImport(review);
  } catch (e) {
    lib.error = message(e);
  }
}

/** Playlist files were dropped on the window. */
export function droppedPlaylists(review: PlaylistReview | { error: string }) {
  if ('error' in review) lib.error = review.error;
  else void startImport(review);
}

/** Imports at once when there is nothing to decide; otherwise the Playlists page shows what was found. */
async function startImport(review: PlaylistReview) {
  const { files } = review;
  const only = files.length === 1 ? files[0] : null;
  if (only && !only.found) {
    lib.error = only.error ?? `None of the tracks of “${only.name}” were found in your library.`;
    return;
  }
  if (files.every((f) => f.found && !f.missing && !f.taken)) {
    await applyImport(
      review.id,
      files.map((_, file) => ({ file, replace: false }))
    );
    return;
  }
  if (lib.viewMode === 'theater') setViewMode('full');
  allPlaylists();
  lib.playlistTask = {
    kind: 'import',
    id: review.id,
    files: files.map((f) => ({ ...f, on: f.found > 0, replace: false })),
  };
}

/** Creates the picked playlists. One opens; several are shown on the page. */
export async function applyImport(id: number, picks: { file: number; replace: boolean }[]) {
  try {
    const { playlists, tracks } = await invoke<{ playlists: { id: number; name: string }[]; tracks: number }>(
      'collection_action',
      { action: { kind: 'playlistsImport', id, picks } }
    );
    await refreshPlaylists();
    if (playlists.length === 1) openPlaylist(playlists[0].id);
    else allPlaylists();
    lib.playlistTask = null;
    lib.notice =
      playlists.length === 1
        ? `Imported “${playlists[0].name}” with ${plural(tracks, 'track')}.`
        : `Imported ${playlists.length.toLocaleString()} playlists with ${plural(tracks, 'track')}.`;
  } catch (e) {
    lib.error = message(e);
  }
}
