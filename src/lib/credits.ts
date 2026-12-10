// How a track's artist tag is shown: "Lead; Guest; Guest" becomes the lead with its guests in square brackets.
import { isArtistName, nameKey } from './follow.svelte';

const fold = (s: string) =>
  s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().split(/\s+/).filter(Boolean).join(' ');

/** The artists in a tag, without placeholders such as "Unknown artist". Names made only of symbols ("!!!") are kept. */
export function artistNames(tag: string) {
  return tag
    .split(';')
    .map((name) => name.trim())
    .filter((name) => name && (!nameKey(name) || isArtistName(name)));
}

/** Splits a track's artists into the album's own and everyone else. "Lead feat. X" counts as Lead and "feat. X". */
export function splitCredits(artist: string, albumArtist: string) {
  const leads = artistNames(albumArtist);
  const own: string[] = [];
  const guests: string[] = [];
  for (const name of artistNames(artist)) {
    if (leads.some((lead) => fold(lead) === fold(name))) {
      own.push(name);
      continue;
    }
    const lead = leads.find((l) => fold(name).startsWith(`${fold(l)} `));
    const rest = lead ? name.slice(lead.length).trim() : '';
    const guest = rest.replace(/^\((.*)\)$|^\[(.*)\]$/, '$1$2');
    if (lead && /^(feat\.?|ft\.?|featuring|with)\s/i.test(guest)) {
      own.push(name.slice(0, lead.length));
      guests.push(guest);
    } else guests.push(name);
  }
  return { own, guests };
}

/** One artist tag on one line, where there is no album artist to set guests apart from: "Lead, Guest". */
export function artistLine(tag: string) {
  return artistNames(tag).join(', ') || (nameKey(tag).startsWith('unknown') ? '' : tag.trim());
}

/** Whether an album groups several artists: its key's third part is the grouped artist. */
export function isCompilation(albumKey: string) {
  try {
    return JSON.parse(albumKey)[2] === 'various artists';
  } catch {
    return false;
  }
}

/** The whole credit on one line: "Lead [Guest, Guest]", or plain names when the album artist isn't among them. */
export function creditLine(artist: string, albumArtist: string) {
  const { own, guests } = splitCredits(artist, albumArtist);
  if (!own.length || !guests.length) return [...own, ...guests].join(', ');
  return `${own.join(', ')} [${guests.join(', ')}]`;
}
