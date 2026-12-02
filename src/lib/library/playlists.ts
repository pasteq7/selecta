import { invoke } from '@tauri-apps/api/core';
import { message, type Playlist } from '../types';
import { lib, type MenuItem, type Source } from './store.svelte';
import { leavePlaylist, resetFocus, setView } from './navigation';
import { load } from './browse';

export async function refreshPlaylists() {
  try {
    lib.playlists = await invoke<Playlist[]>('collection_action', { action: { kind: 'playlists' } });
  } catch (e) {
    lib.error = message(e);
  }
}

export function openPlaylist(id: number) {
  clearTimeout(lib.debounce);
  lib.followRequest++;
  lib.genreNav++;
  lib.navigating = false;
  const before =
    lib.playlistId === null
      ? {
          view: lib.view,
          sort: lib.sort,
          descending: lib.descending,
          search: lib.search,
          genre: lib.genre,
          unknownGenre: lib.unknownGenre,
          artist: lib.artist,
          composer: lib.composer,
          conductor: lib.conductor,
          yearFrom: lib.yearFrom,
          yearTo: lib.yearTo,
          minRating: lib.minRating,
          rootId: lib.rootId,
          missingArtwork: lib.missingArtwork,
          quality: lib.quality,
          albumKey: lib.albumKey,
          albumLabel: lib.albumLabel,
          offset: lib.offset,
          scroll: document.querySelector('.results')?.scrollTop ?? 0,
        }
      : lib.beforePlaylist;
  resetFocus();
  lib.beforePlaylist = before;
  lib.lastPlaylistId = id;
  lib.search = '';
  lib.genre = '';
  lib.unknownGenre = false;
  lib.artist = '';
  lib.composer = '';
  lib.conductor = '';
  lib.yearFrom = '';
  lib.yearTo = '';
  lib.minRating = 0;
  lib.rootId = null;
  lib.missingArtwork = false;
  lib.quality = '';
  lib.playlistId = id;
  lib.view = 'tracks';
  lib.sort = 'playlist';
  lib.descending = false;
  lib.screen = 'library';
  const record = lib.playlists.find((p) => p.id === id);
  // A smart playlist catches up with the library (and play counts) whenever it is opened.
  if (record?.smart)
    void invoke<{ changed: boolean }>('collection_action', { action: { kind: 'smartRefresh', id, reseed: false } })
      .then((r) => (r.changed ? refreshPlaylists() : undefined))
      .catch(() => undefined)
      .finally(() => {
        if (lib.playlistId === id) void load(true, 'playlist');
      });
  // A living mood mix gets fresh tracks when opened, at most once a day.
  else if (record?.mix)
    void invoke<{ refreshed: boolean }>('collection_action', { action: { kind: 'mixRefresh', id, maxAge: 86400 } })
      .then((r) => (r.refreshed ? refreshPlaylists() : undefined))
      .catch(() => undefined)
      .finally(() => {
        if (lib.playlistId === id) void load(true, 'playlist');
      });
  else void load(true, 'playlist');
}

/** Playlists tab: the grid of all playlists. An open playlist stays open behind it. */
export function showPlaylists() {
  lib.screen = 'playlists';
  void refreshPlaylists();
}

/** Saves a living mood mix under a free name based on `base`. Returns the name, or null on error. */
export async function saveMix(base: string, request: Record<string, unknown>): Promise<string | null> {
  const taken = new Set(lib.playlists.map((p) => p.name.toLowerCase()));
  let name = base.slice(0, 72);
  for (let n = 2; taken.has(name.toLowerCase()); n++) name = `${base.slice(0, 72)} ${n}`;
  try {
    await invoke('collection_action', { action: { kind: 'mixSave', name, request } });
    await refreshPlaylists();
    lib.notice = `Saved “${name}”. It picks fresh tracks every day.`;
    return name;
  } catch (e) {
    lib.error = message(e);
    return null;
  }
}

export async function refreshMix(id: number) {
  try {
    await invoke('collection_action', { action: { kind: 'mixRefresh', id, maxAge: null } });
    await refreshPlaylists();
    if (lib.playlistId === id) await load(true, 'playlist');
    lib.notice = 'Fresh tracks picked for this mix.';
  } catch (e) {
    lib.error = message(e);
  }
}

export async function freezeMix(id: number) {
  try {
    await invoke('collection_action', { action: { kind: 'mixFreeze', id } });
    await refreshPlaylists();
    lib.notice = 'Kept these tracks. This playlist no longer refreshes.';
  } catch (e) {
    lib.error = message(e);
  }
}

/** Creates a smart playlist. True, or the error to show in the editor. */
export async function saveSmart(name: string, rules: Record<string, unknown>): Promise<true | string> {
  try {
    const r = await invoke<{ playlist: number }>('collection_action', { action: { kind: 'smartSave', name, rules } });
    await refreshPlaylists();
    openPlaylist(r.playlist);
    lib.notice = `Created smart playlist “${name}”. It keeps itself up to date.`;
    return true;
  } catch (e) {
    return message(e);
  }
}

/** Saves new rules (and a new name) for a smart playlist. True, or the error to show. */
export async function updateSmart(id: number, name: string, rules: Record<string, unknown>): Promise<true | string> {
  try {
    if (lib.playlists.find((p) => p.id === id)?.name !== name)
      await invoke('collection_action', { action: { kind: 'playlistRename', id, name } });
    await invoke('collection_action', { action: { kind: 'smartUpdate', id, rules } });
    await refreshPlaylists();
    if (lib.playlistId === id) await load(true, 'playlist');
    lib.notice = `Updated “${name}”.`;
    return true;
  } catch (e) {
    await refreshPlaylists();
    return message(e);
  }
}

/** Refills a smart playlist now; a Random order is reshuffled. */
export async function refreshSmart(id: number) {
  try {
    await invoke('collection_action', { action: { kind: 'smartRefresh', id, reseed: true } });
    await refreshPlaylists();
    if (lib.playlistId === id) await load(true, 'playlist');
    lib.notice = 'Smart playlist refreshed.';
  } catch (e) {
    lib.error = message(e);
  }
}

export async function freezeSmart(id: number) {
  try {
    await invoke('collection_action', { action: { kind: 'smartFreeze', id } });
    await refreshPlaylists();
    lib.notice = 'Kept these tracks. This is now an ordinary playlist you can edit.';
  } catch (e) {
    lib.error = message(e);
  }
}

export function playlistMenu(source: Source): MenuItem[] {
  return [
    { label: 'New playlist…', run: () => (lib.playlistDialog = { mode: 'create', source }) },
    ...lib.playlists
      .filter((p) => !p.smart)
      .map((p) => ({ label: p.name, run: () => void addToPlaylist(p.id, source) })),
  ];
}

export async function addToPlaylist(playlist: number | null, source: Source, name?: string) {
  try {
    const result = await invoke<{ playlist: number; created: boolean; added: number; present: number }>(
      'collection_action',
      {
        action: {
          kind: 'playlistAdd',
          playlist,
          name: name ?? null,
          ids: source.ids ?? [],
          request: source.request ?? null,
        },
      }
    );
    await refreshPlaylists();
    const title = lib.playlists.find((p) => p.id === result.playlist)?.name ?? name ?? 'playlist';
    const plural = (n: number) => `${n.toLocaleString()} ${n === 1 ? 'track' : 'tracks'}`;
    lib.notice = result.created
      ? `Created “${title}” with ${plural(result.added)}.`
      : result.added
        ? `Added ${plural(result.added)} to “${title}”${result.present ? ` · ${result.present.toLocaleString()} already there` : ''}.`
        : `Already in “${title}”.`;
  } catch (e) {
    lib.error = message(e);
  }
}

export async function movePlaylistTrack(id: number, before: number | null) {
  if (lib.playlistId === null) return;
  try {
    await invoke('collection_action', { action: { kind: 'playlistMove', playlist: lib.playlistId, id, before } });
    await load(false, 'playlist order');
  } catch (e) {
    lib.error = message(e);
  }
}

export async function exportPlaylist(id: number, name: string) {
  try {
    const result = await invoke<{ count: number; name: string } | null>('collection_action', {
      action: { kind: 'playlistExport', id, name: name.replace(/[\/:*?"<>|]/g, '_') },
    });
    if (result) lib.notice = `Exported ${result.count.toLocaleString()} tracks to ${result.name}.`;
  } catch (e) {
    lib.error = message(e);
  }
}

export function moveItems(id: number): MenuItem[] {
  if (
    lib.playlistId === null ||
    lib.openPlaylistRecord?.smart ||
    lib.sort !== 'playlist' ||
    lib.descending ||
    lib.view !== 'tracks' ||
    !lib.page
  )
    return [];
  const rows = lib.page.tracks;
  const at = rows.findIndex((t) => t.id === id);
  if (at < 0) return [];
  const end = lib.offset + rows.length >= lib.page.total;
  const items: MenuItem[] = [];
  if (at > 0) items.push({ label: 'Move up', run: () => void movePlaylistTrack(id, rows[at - 1].id) });
  if (at < rows.length - 1)
    items.push({
      label: 'Move down',
      run: () => void movePlaylistTrack(id, rows[at + 2]?.id ?? (end ? null : rows[at + 1].id)),
    });
  return items;
}

export async function removeFromPlaylist(id: number) {
  if (lib.playlistId === null) return;
  try {
    await invoke('collection_action', { action: { kind: 'playlistRemove', playlist: lib.playlistId, id } });
    await refreshPlaylists();
    lib.notice = 'Removed from playlist.';
  } catch (e) {
    lib.error = message(e);
  }
}

export async function submitPlaylist(name: string) {
  const dialog = lib.playlistDialog;
  if (!dialog) return;
  lib.playlistDialog = null;
  try {
    if (dialog.mode === 'create') {
      if (dialog.source) await addToPlaylist(null, dialog.source, name);
      else {
        await invoke('collection_action', { action: { kind: 'playlistCreate', name } });
        await refreshPlaylists();
        lib.notice = `Created “${name}”.`;
      }
    } else if (dialog.mode === 'rename' && dialog.playlist) {
      await invoke('collection_action', { action: { kind: 'playlistRename', id: dialog.playlist.id, name } });
      await refreshPlaylists();
    } else if (dialog.mode === 'delete' && dialog.playlist) {
      const id = dialog.playlist.id;
      await invoke('collection_action', { action: { kind: 'playlistDelete', id } });
      await refreshPlaylists();
      if (lib.playlistId === id) {
        leavePlaylist();
        setView('albums');
      }
      lib.notice = `Deleted “${dialog.playlist.name}”.`;
    }
  } catch (e) {
    lib.error = message(e);
  }
}
