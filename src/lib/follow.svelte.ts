// Followed artists, shared by the Library menus and Discover: one list, kept current after every change.
import { discoveryAction as act } from './discovery';
import type { FollowedArtist } from './discoveryView';
import { openDiscography } from './library/navigation';
import type { MenuItem } from './library/store.svelte';
import { showToast } from './toast.svelte';
import { message } from './types';

export const follows = $state<{ list: FollowedArtist[] }>({ list: [] });

/** Letters and digits only, accents and case ignored: library tags and catalog names rarely match exactly. */
export function nameKey(name: string) {
  return name
    .normalize('NFKD')
    .replace(/\p{M}/gu, '')
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]/gu, '');
}

const NOT_ARTISTS = new Set(['variousartists', 'various', 'va', 'unknownartist', 'unknown', '']);

/** False for "Various Artists", "Unknown artist" and empty names: not one artist to show or follow. */
export function isArtistName(name: string) {
  return !NOT_ARTISTS.has(nameKey(name));
}

/** The followed artist a library name stands for, if any. */
export function followedNamed(name: string) {
  const key = nameKey(name);
  return follows.list.find((a) => nameKey(a.name) === key);
}

export async function refreshFollows() {
  try {
    follows.list = await act<FollowedArtist[]>('following');
  } catch (e) {
    showToast(message(e), 'error');
  }
}

/** Follows the catalog artist with exactly this name; with none, opens Search on the name to pick one. */
export async function followNamed(name: string) {
  try {
    const r = await act<{ followed: number | null; artists: FollowedArtist[] }>('followByName', { name });
    follows.list = r.artists;
    if (r.followed === null) {
      openDiscography(name);
      showToast(`No catalog artist is named exactly “${name}”. Pick the right one, then press Follow.`, 'warning');
    } else showToast(`Following ${name}. Their new albums and EPs will show in Discover › Following.`, 'success');
    return r.followed;
  } catch (e) {
    showToast(message(e), 'error');
    return null;
  }
}

export async function unfollow(a: FollowedArtist) {
  try {
    follows.list = await act<FollowedArtist[]>('unfollow', { id: a.id });
    showToast(`Stopped following ${a.name}.`);
  } catch (e) {
    showToast(message(e), 'error');
  }
}

/** Follow / Unfollow for a library artist name; nothing for "Various Artists" and the like. */
export function followItems(name: string, withName = false): MenuItem[] {
  const clean = name.trim();
  if (NOT_ARTISTS.has(nameKey(clean))) return [];
  const known = followedNamed(clean);
  const who = withName ? ` ${clean}` : ' artist';
  return [
    known
      ? { label: `Unfollow${who}`, run: () => void unfollow(known) }
      : { label: `Follow${who}`, run: () => void followNamed(clean) },
    { label: 'Open discography', run: () => openDiscography(clean) },
  ];
}
