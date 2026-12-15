import { invoke } from '@tauri-apps/api/core';
import type { Playlist } from './types';

// How playlist covers look: a style for every playlist and one for every smart playlist (Settings > Appearance), and
// what a single playlist has instead of them (its Look, saved with it).

export type CoverStyle = 'stack' | 'sleeve' | 'grid' | 'strip' | 'single';
export type Look = {
  /** The user's own image; it wins over a style. */
  image: string | null;
  /** Null follows Settings. */
  style: CoverStyle | null;
  /** The album cover that comes first; null is the first track's. */
  lead: string | null;
};
export type CoverChoice = { key: string; album: string; artist: string };

export const COVER_STYLES: [CoverStyle, string, string][] = [
  ['stack', 'Stack', 'The main cover, with two more behind it'],
  ['sleeve', 'Colour sleeve', 'Its name and a shape, in its albums’ colours'],
  ['grid', 'Grid', 'Four covers, two by two'],
  ['strip', 'Colour strip', 'The main cover over the colours of the next three'],
  ['single', 'One cover', 'The main cover alone'],
];
export const usualLook = (): Look => ({ image: null, style: null, lead: null });
export const sameLook = (a: Look, b: Look) => a.image === b.image && a.style === b.style && a.lead === b.lead;

const keys = { plain: 'selecta.playlistCover', smart: 'selecta.smartPlaylistCover' };
function read(key: string, usual: CoverStyle): CoverStyle {
  try {
    return COVER_STYLES.find(([style]) => style === localStorage.getItem(key))?.[0] ?? usual;
  } catch {
    return usual;
  }
}
/** The style of playlists that have none of their own. */
export const coverDefaults = $state({ plain: read(keys.plain, 'stack'), smart: read(keys.smart, 'sleeve') });

export function setCoverDefault(kind: 'plain' | 'smart', style: CoverStyle) {
  coverDefaults[kind] = style;
  try {
    localStorage.setItem(keys[kind], style);
  } catch {
    /* preference only */
  }
}

export const isSmart = (p: Playlist | null | undefined) => !!(p?.smart || p?.mix);
export const defaultStyle = (smart: boolean) => coverDefaults[smart ? 'smart' : 'plain'];

/** The album covers in the order a look puts them: its main cover first. */
export const leadFirst = (covers: string[], lead: string | null | undefined) =>
  lead ? [lead, ...covers.filter((key) => key !== lead)].slice(0, 4) : covers;

/** What is drawn: the chosen style, or one cover when there are too few for it. `covers` are in any order. */
export function drawnStyle(look: Look | null | undefined, smart: boolean, covers: string[]): CoverStyle | 'image' {
  if (look?.image) return 'image';
  const style = look?.style ?? defaultStyle(smart);
  const needs = { stack: 2, strip: 2, grid: 4, sleeve: 0, single: 0 }[style];
  return leadFirst(covers, look?.lead).length < needs ? 'single' : style;
}

/** Asks for an image file; null when cancelled. */
export const chooseCoverImage = () => invoke<string | null>('collection_action', { action: { kind: 'coverImage' } });

/** The covers to choose a main one from: of a saved playlist, or of these tracks. */
export const coverChoices = (from: { playlist: number } | { ids: number[] }) =>
  invoke<CoverChoice[]>('collection_action', { action: { kind: 'coverChoices', playlist: null, ...from } });
