// Real native collection checks, invoked only by the isolated generated fixture harness.
import { invoke } from '@tauri-apps/api/core';
import { albumRowTop } from './lib/collectionScroll';
import { chrome } from './verifyMinimal';
import { emptyFilter, type Page, type Request, type Session } from './lib/types';
const delay = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
function require(value: unknown, label: string): asserts value {
  if (!value) throw new Error(label);
}
async function until(check: () => boolean | Promise<boolean>, label: string) {
  for (let i = 0; i < 200; i++) {
    if (await check()) return;
    await delay(60);
  }
  throw new Error(label);
}
export async function verifyLiked() {
  await invoke('library_transport', { action: { kind: 'follow', enabled: false } });
  await invoke('library_transport', { action: { kind: 'shuffle', enabled: false } });
  await delay(600);
  await chrome('sidebar', true);
  const search = document.querySelector<HTMLInputElement>('[aria-label="Search library"]')!;
  const find = async (value: string) => {
    search.value = value;
    search.dispatchEvent(new Event('input', { bubbles: true }));
    await delay(180);
    await until(
      () => document.querySelector('.collection')?.getAttribute('aria-busy') === 'false',
      'Filtered collection ready'
    );
  };
  await find('Owned Horizon 000');
  document.querySelector<HTMLButtonElement>('.album-cover')!.click();
  await until(
    () => document.querySelectorAll('.album-track').length === 150,
    'Long album loads automatic 150-row window'
  );
  require(!document.querySelector('.show-more,.track-pages'), 'No manual track disclosure or paging');
  const req: Request = {
    requestId: 900,
    filter: {
      ...emptyFilter(),
      search: 'Owned Horizon 000',
      group: { kind: 'album', key: document.querySelector<HTMLElement>('.album-cover.expanded')!.dataset.key! },
    },
    view: 'tracks',
    sort: 'album',
    descending: false,
    offset: 150,
    limit: 50,
    revision: null,
  };
  const tail = await invoke<Page>('browse_library', { request: req });
  const last = tail.tracks.at(-1)!;
  require(tail.discLayout?.length === 4 &&
    tail.discLayout.every((d) => d.count === 45), 'Four-disc native layout metadata');
  require(last.track === 180, 'Generated long album has 180 tracks');
  const rows = document.querySelector<HTMLElement>('.track-rows')!,
    scroller = document.querySelector<HTMLElement>('.results')!;
  const scrollTo = (index: number) => {
    const scale = scroller.getBoundingClientRect().height / scroller.clientHeight;
    scroller.scrollTop +=
      (rows.getBoundingClientRect().top - scroller.getBoundingClientRect().top) / scale +
      albumRowTop(index, tail.discLayout ?? []);
    scroller.dispatchEvent(new Event('scroll'));
  };
  await delay(700);
  require(document
    .querySelector('.album-heading small')
    ?.textContent?.includes('4 discs'), 'Album header reports four discs');
  require(rows.clientHeight === 180 * 35 + 24 + 3 * 44, 'Full virtual height includes all disc headings and gaps');
  const second = rows.querySelector<HTMLElement>('.disc-heading[data-disc="2"]')!;
  require(second && getComputedStyle(second).paddingTop === '20px', 'Space separates disc tracklists');
  scrollTo(168);
  await until(
    () => !!document.querySelector(`.album-track[data-track-id="${last.id}"]`),
    'Scrolling automatically loads album tail beyond 150'
  );
  require(document.querySelectorAll('.album-track').length <= 150, 'Album DOM remains bounded');
  await delay(400);
  const position = scroller.scrollTop;
  await delay(450);
  require(Math.abs(scroller.scrollTop - position) < 2, 'Automatic rows preserve scroll');
  scrollTo(0);
  await until(
    () =>
      document.querySelectorAll('.album-track').length === 150 &&
      document.querySelector('.track-rows>div')?.getAttribute('style')?.includes('0px') === true,
    'Scroll back automatically loads first track'
  );
  document.querySelector<HTMLButtonElement>('[aria-label="Close album tracks"]')!.click();
  await delay(300);
  // Use explicit known generated IDs and restore their prior personal state afterwards.
  const first = (await invoke<Page>('browse_library', { request: { ...req, offset: 0 } })).tracks;
  const jazz = (
    await invoke<Page>('browse_library', {
      request: { ...req, filter: { ...emptyFilter(), genre: 'Jazz' }, offset: 0 },
    })
  ).tracks;
  const ambient = first.slice(0, 12),
    marked = [...ambient, jazz[0]];
  for (const track of marked)
    await invoke('collection_action', { action: { kind: 'like', id: track.id, liked: true } });
  await find('');
  const original = await invoke<{ total: number; genres: string[] }>('collection_action', {
    action: { kind: 'genreLikes', genres: ['Ambient', 'Jazz', ''] },
  });
  require(original.total >= 13 &&
    original.genres.includes('Ambient') &&
    original.genres.includes('Jazz') &&
    !original.genres.includes(''), 'Native liked availability distinguishes missing/unknown genres');
  let rejected = false;
  try {
    await invoke('collection_action', { action: { kind: 'genreLikes', genres: Array(51).fill('Ambient') } });
  } catch {
    rejected = true;
  }
  require(rejected, 'Native genre availability rejects unbounded requests');
  // Liked only is a playback mode: it never filters browsing and never replaces the queue.
  const liked = document.querySelector<HTMLButtonElement>('.player-bar .liked-only')!;
  const visible = (await invoke<Page>('browse_library', { request: { ...req, filter: emptyFilter(), offset: 0 } }))
    .total;
  const play = document.querySelector<HTMLButtonElement>('.genre-play[aria-label="Play Ambient"]')!;
  await until(() => !play.disabled, 'Genre ready');
  play.click();
  await until(async () => {
    const s = await invoke<Session>('library_player');
    return s.player.running && s.current?.genre === 'Ambient';
  }, 'Ambient plays');
  const ambientQueue = await invoke<Session>('library_player');
  liked.click();
  await until(() => liked.getAttribute('aria-pressed') === 'true', 'Liked only on');
  const on = await invoke<Session>('library_player');
  require(on.likedOnly &&
    on.selectionId === ambientQueue.selectionId &&
    on.selectionCount === ambientQueue.selectionCount, 'Turning on keeps the queue and current track');
  for (let i = 0; i < 4; i++) {
    const s = await invoke<Session>('library_transport', { action: { kind: 'next' } });
    require(s.current?.favorite &&
      s.current.genre === 'Ambient', 'Next skips unliked tracks in the current collection');
  }
  require((await invoke<Page>('browse_library', { request: { ...req, filter: emptyFilter(), offset: 0 } })).total ===
    visible, 'Liked only does not filter browsing');
  await chrome('sidebar', false);
  require(liked.isConnected &&
    liked.getAttribute('aria-pressed') === 'true', 'Player-bar toggle stays available with the sidebar hidden');
  await chrome('sidebar', true);
  // A collection with no liked tracks is refused and the current queue keeps playing.
  const fragments = (
    await invoke<Page>('browse_library', {
      request: { ...req, filter: { ...emptyFilter(), genre: 'Jazz' }, offset: 0 },
    })
  ).tracks;
  for (const track of [...fragments, jazz[0]])
    await invoke('collection_action', { action: { kind: 'like', id: track.id, liked: false } });
  const beforeEmpty = await invoke<Session>('library_player');
  let refused = false;
  try {
    await invoke('play_library', {
      request: { ...req, filter: { ...emptyFilter(), genre: 'Jazz' }, offset: 0 },
      shuffle: false,
      startId: null,
    });
  } catch {
    refused = true;
  }
  require(refused &&
    (await invoke<Session>('library_player')).selectionId ===
      beforeEmpty.selectionId, 'Collection without likes cannot fall back to unliked playback');
  for (const track of fragments)
    await invoke('collection_action', { action: { kind: 'like', id: track.id, liked: track.favorite } });
  liked.click();
  await until(() => liked.getAttribute('aria-pressed') === 'false', 'Liked only off');
  require((await invoke<Session>('library_player')).selectionId ===
    beforeEmpty.selectionId, 'Turning off keeps the queue');
  await invoke('library_transport', { action: { kind: 'pause' } });
  for (const track of marked)
    await invoke('collection_action', { action: { kind: 'like', id: track.id, liked: track.favorite } });
  await find('');
  return {
    full180TrackAlbum: true,
    fourDiscGapsAndVirtualGeometry: true,
    automaticForwardAndReverse: true,
    albumRowsBound: 150,
    noManualDisclosure: true,
    scrollStable: true,
    likedOnlyKeepsQueue: true,
    nextSkipsUnliked: true,
    browseUnfiltered: true,
    emptyCollectionSafe: true,
    hiddenScopeIndicator: true,
    boundedNativeAvailability: true,
  };
}
