import { tick } from 'svelte';
import { invoke } from '@tauri-apps/api/core';
import { message, type Playlist } from '../types';
import { lib, type MenuItem, type Source } from './store.svelte';
import {
  leavePlaylist,
  playlistPlaces,
  rememberPlaylist,
  resetFocus,
  savePlaylists,
  setView,
  type PlaylistPlace,
} from './navigation';
import { load } from './browse';
import { placedScroll } from '../collectionSpace';

export async function refreshPlaylists() {
  try {
    lib.playlists = await invoke<Playlist[]>('collection_action', { action: { kind: 'playlists' } });
  } catch (e) {
    lib.error = message(e);
  }
}

/** Opens a playlist where it was last left this session (scroll, sort), or at the top the first time. */
export function openPlaylist(id: number) {
  clearTimeout(lib.debounce);
  lib.followRequest++;
  const token = ++lib.genreNav;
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
          scroll: lib.screen === 'library' ? (document.querySelector('.results')?.scrollTop ?? 0) : lib.libraryScroll,
          expanded: lib.expanded,
        }
      : lib.beforePlaylist;
  resetFocus();
  lib.beforePlaylist = before;
  lib.lastPlaylistId = id;
  lib.playlistGrid = false;
  savePlaylists();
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
  const record = lib.playlists.find((p) => p.id === id);
  const place = playlistPlaces.get(id);
  lib.playlistId = id;
  lib.view = place?.view ?? 'tracks';
  lib.sort = place?.sort ?? 'playlist';
  lib.descending = place?.descending ?? false;
  // The collection scroller remounts when coming from another tab; it starts at this position.
  lib.libraryScroll = place?.scroll ?? 0;
  lib.screen = 'library';
  const show = (fresh: boolean) => {
    if (lib.playlistId !== id || token !== lib.genreNav) return;
    if (fresh || !place) void load(true, 'playlist');
    else void restorePlace(id, token, place);
  };
  // A smart playlist catches up with the library (and play counts) whenever it is opened.
  if (record?.smart)
    void invoke<{ changed: boolean }>('collection_action', { action: { kind: 'smartRefresh', id, reseed: false } })
      .then((r) => {
        show(r.changed);
        if (r.changed) void refreshPlaylists();
      })
      .catch(() => show(true));
  // A living mood mix gets fresh tracks when opened, at most once a day.
  else if (record?.mix)
    void invoke<{ refreshed: boolean }>('collection_action', { action: { kind: 'mixRefresh', id, maxAge: 86400 } })
      .then((r) => {
        show(r.refreshed);
        if (r.refreshed) void refreshPlaylists();
      })
      .catch(() => show(true));
  else show(false);
}

/** At launch: the playlist open when the app closed comes back where it was left. */
export async function resumePlaylist() {
  const id = lib.playlistId;
  const place = id === null ? undefined : playlistPlaces.get(id);
  if (id === null) return;
  if (!place) return load(true, 'initial view');
  lib.view = place.view;
  lib.sort = place.sort;
  lib.descending = place.descending;
  await restorePlace(id, lib.genreNav, place);
}

async function restorePlace(id: number, token: number, place: PlaylistPlace) {
  const count = lib.playlists.find((p) => p.id === id)?.count;
  // The playlist shrank past where it was left: start over at the top.
  if (count !== undefined && place.offset >= count) {
    lib.libraryScroll = 0;
    await load(true, 'playlist');
    return;
  }
  lib.offset = place.offset;
  await load(false, 'playlist');
  if (lib.playlistId !== id || token !== lib.genreNav) return;
  await tick();
  const scroll = placedScroll(place);
  const scroller = document.querySelector<HTMLElement>('.results');
  if (scroller) scroller.scrollTop = scroll;
  lib.libraryScroll = scroll;
}

/**
 * Playlists tab: returns to what it showed last, the grid or the open playlist, where it was left.
 * Clicking it again while a playlist is on screen goes to the grid; the playlist stays open behind it.
 */
export function showPlaylists() {
  if (!lib.playlistGrid && !(lib.screen === 'library' && lib.playlistId !== null)) {
    if (lib.playlistId !== null) {
      lib.screen = 'library';
      return;
    }
    if (lib.lastPlaylistId !== null && lib.playlists.some((p) => p.id === lib.lastPlaylistId)) {
      openPlaylist(lib.lastPlaylistId);
      return;
    }
  }
  allPlaylists();
}

/** The grid of all playlists, from the tab or a playlist's "All playlists" link. */
export function allPlaylists() {
  if (lib.screen === 'library') rememberPlaylist();
  lib.playlistGrid = true;
  savePlaylists();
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

export async function importPlaylist() {
  try {
    const r = await invoke<{
      playlist: number;
      name: string;
      added: number;
      unmatched: number;
      ambiguous: number;
      remote: number;
    } | null>('collection_action', { action: { kind: 'playlistImport' } });
    if (!r) return;
    await refreshPlaylists();
    openPlaylist(r.playlist);
    const n = (v: number, one: string, many: string) => `${v.toLocaleString()} ${v === 1 ? one : many}`;
    const skipped = [
      r.unmatched + r.remote && `${n(r.unmatched + r.remote, 'entry', 'entries')} not in your library`,
      r.ambiguous && `${n(r.ambiguous, 'entry', 'entries')} matching more than one file`,
    ].filter(Boolean);
    lib.notice = `Imported “${r.name}” with ${n(r.added, 'track', 'tracks')}${skipped.length ? `. Skipped ${skipped.join(' and ')}` : ''}.`;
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
      playlistPlaces.delete(id);
      if (lib.lastPlaylistId === id) lib.lastPlaylistId = null;
      savePlaylists();
      lib.notice = `Deleted “${dialog.playlist.name}”.`;
    }
  } catch (e) {
    lib.error = message(e);
  }
}
