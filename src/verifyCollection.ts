import { verifyLiked } from './verifyLiked';
import { invoke } from '@tauri-apps/api/core';
import { chrome } from './verifyMinimal';
import type { Session, Page, Details } from './lib/types';
const delay = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
function require(value: unknown, label: string): asserts value {
  if (!value) throw new Error(label);
}
async function until(check: () => boolean, label: string, timeout = 15000) {
  const end = performance.now() + timeout;
  while (!check()) {
    if (performance.now() > end) throw new Error(label);
    await delay(60);
  }
}
function click(selector: string, label: string) {
  const target = Array.from(document.querySelectorAll<HTMLButtonElement>(selector)).find(
    (button) => button.textContent?.trim() === label
  );
  require(target, 'Missing ' + label);
  const details = target.closest('details');
  if (details) details.open = true;
  target.click();
}
export async function verifyCollection() {
  await chrome('sidebar', true);
  click('nav[aria-label="genres"] button', 'Ambient');
  await delay(200);
  await until(() => document.querySelector('.collection')?.getAttribute('aria-busy') === 'false', 'Genre results');
  require(!document.querySelector<HTMLElement>('.genre-rail')?.hidden, 'Selecting genre keeps Browse open');
  click('.genre-rail .genre-name', 'All genres');
  await delay(250);
  document.querySelector<HTMLButtonElement>('.album-cover')!.click();
  await until(() => !!document.querySelector('.album-track'), 'Expanded tracks');
  await until(
    () => /^#[a-f0-9]{6}$/.test(document.querySelector('.album-band')?.getAttribute('data-palette') ?? ''),
    'Native artwork palette'
  );
  const summary = document.querySelector('.album-summary')!;
  require(summary.querySelector('.expanded-art'), 'Expanded artwork');
  const heading = document.querySelector('.album-heading')!;
  require(heading.querySelector('h2') &&
    heading.querySelector('p') &&
    heading.getBoundingClientRect().bottom <=
      document.querySelector('.track-rows')!.getBoundingClientRect().top, 'Album title and artist above tracklist');
  require(!document.querySelector(
    '.album-actions,[aria-label="Previous album"],[aria-label="Next album"],.album-track [aria-label^="Enqueue"],.album-track [aria-label^="Details for"]'
  ), 'Minimal expanded album controls');
  const track = document.querySelector<HTMLElement>('.album-track')!;
  const id = Number(track.dataset.trackId);
  const before = await invoke<Details>('track_details', { id });
  const heart = track.querySelector<HTMLButtonElement>('.track-like')!;
  heart.click();
  await until(() => heart.getAttribute('aria-pressed') === String(!before.track.favorite), 'Inline like updated');
  require((await invoke<Details>('track_details', { id })).track.favorite !==
    before.track.favorite, 'Like persists natively');
  track
    .querySelector<HTMLButtonElement>('.track-name')!
    .dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 400, clientY: 300 }));
  await until(() => !!document.querySelector('[role="menu"]'), 'Custom context menu');
  click('.context-menu button', 'View / edit metadata');
  await until(() => !!document.querySelector('dialog[open]'), 'Context metadata dialog');
  document.querySelector<HTMLButtonElement>('[aria-label="Close track details"]')!.click();
  heart.click();
  await until(
    () => heart.getAttribute('aria-pressed') === String(before.track.favorite),
    'Restore initial like through UI'
  );
  await invoke('collection_action', { action: { kind: 'reveal', id } }); // Only this generated indexed file is revealed.
  document.querySelector<HTMLButtonElement>('[aria-label="Close album tracks"]')!.click();
  await until(() => !document.querySelector('.album-band'), 'Close album');
  const session = await invoke<Session>('library_player');
  await invoke('library_transport', { action: { kind: 'pause' } });
  await delay(600);
  const play = document.querySelector<HTMLButtonElement>('.player-bar .play')!;
  const icon = play.innerHTML;
  let disabledChanges = 0;
  const observer = new MutationObserver(
    (records) => (disabledChanges += records.filter((record) => record.attributeName === 'disabled').length)
  );
  observer.observe(play, { attributes: true, attributeFilter: ['disabled'] });
  const volume = document.querySelector<HTMLInputElement>('[aria-label="Volume"]')!;
  for (let i = 0; i < 10; i++)
    volume.dispatchEvent(new WheelEvent('wheel', { deltaY: -100, bubbles: true, cancelable: true }));
  await delay(700);
  observer.disconnect();
  require(disabledChanges === 0 && play.innerHTML === icon, 'Volume wheel does not flicker transport state or icon');
  await invoke('library_transport', { action: { kind: 'volume', value: session.volume } });
  const scroller = document.querySelector<HTMLElement>('.results')!;
  let maxRows = 0;
  for (let i = 0; i < 10; i++) {
    scroller.scrollTop = scroller.scrollHeight;
    scroller.dispatchEvent(new Event('scroll'));
    await delay(350);
    const rows = document.querySelectorAll('.album-cover').length;
    maxRows = Math.max(maxRows, rows);
    require(rows <= 150, 'Bounded lazy album window');
    if (Number(scroller.dataset.loadedOffset) > 100) break;
  }
  require(Number(scroller.dataset.loadedOffset) > 0, 'Lazy loading advances beyond initial window');
  for (let i = 0; i < 12 && Number(scroller.dataset.loadedOffset) > 0; i++) {
    scroller.scrollTop = 0;
    scroller.dispatchEvent(new Event('scroll'));
    await delay(350);
  }
  require(Number(scroller.dataset.loadedOffset) === 0, 'Earlier items load when scrolling back');
  require(!document.querySelector('.pagination'), 'No disruptive collection pagination');
  const afterScroll = await invoke<Session>('library_player');
  require(afterScroll.selectionId === session.selectionId, 'Lazy browsing preserves playback selection');
  document.querySelector<HTMLButtonElement>('.titlebar [aria-label="Settings"]')!.click();
  await delay(100);
  require(document.querySelectorAll('.settings-nav button').length === 5, 'Five clear settings sections');
  click('.settings-nav button', 'Library');
  await until(() => !!document.querySelector('.library-settings'), 'Library settings');
  click('.library-settings button', 'Choose playlist');
  await until(() => !!document.querySelector('.playlist-review'), 'Native playlist review');
  require(document.querySelector('.match-summary')?.textContent?.includes('2 matched'), 'Full-library match review');
  click('.playlist-review button', 'Add matched likes');
  await until(() => !document.querySelector('.playlist-review'), 'Playlist import applied');
  const liked = await invoke<Page>('browse_library', {
    request: {
      requestId: 778,
      filter: { search: 'Owned Horizon 319', favoritesOnly: true },
      view: 'tracks',
      sort: 'album',
      descending: false,
      offset: 0,
      limit: 50,
      revision: null,
    },
  });
  require(liked.total === 1, 'Imported track outside the visible library window is liked');
  click('.settings-nav button', 'AI providers');
  require(!document.querySelector<HTMLInputElement>('[aria-label="Provider API key"]')
    ?.value, 'Saved credentials remain absent');
  document.querySelector<HTMLDialogElement>('.settings-dialog')?.close();
  if (document.querySelector('[aria-label="Open activity"]')?.getAttribute('aria-expanded') !== 'true')
    document.querySelector<HTMLButtonElement>('[aria-label="Open activity"]')!.click();
  await until(() => !!document.querySelector('.activity-strip nav'), 'Activity opens');
  click('.activity-strip nav button', 'Programs');
  await until(() => !!document.querySelector('[aria-label="External program"]'), 'Program page');
  const edit = Array.from(document.querySelectorAll<HTMLButtonElement>('.program button')).find(
    (button) =>
      button.closest('.program')?.textContent?.includes('Fixture fail') && button.textContent === 'Edit program'
  )!;
  edit.click();
  await delay(50);
  const command = document.querySelector<HTMLInputElement>('[aria-label="Program command line"]')!;
  require(command?.value.includes('{url}'), 'Saved full command line');
  command.value += ' --ui-checked';
  command.dispatchEvent(new Event('input', { bubbles: true }));
  await delay(50);
  const form = document.querySelector<HTMLFormElement>('.program-editor')!;
  form.requestSubmit();
  await until(
    () => !document.querySelector('[aria-label="Program command line"]'),
    'Full command line saved through UI'
  );
  const program = document.querySelector<HTMLSelectElement>('[aria-label="External program"]')!;
  const url = document.querySelector<HTMLInputElement>('[aria-label="Program URL"]')!;
  url.value = 'https://example.invalid/a?one=1&literal=$value';
  url.dispatchEvent(new Event('input', { bubbles: true }));
  async function run(label: string) {
    if (document.querySelector('[aria-label="Open activity"]')?.getAttribute('aria-expanded') === 'false')
      document.querySelector<HTMLButtonElement>('[aria-label="Open activity"]')!.click();
    click('.activity-strip nav button', 'Programs');
    await delay(150);
    const program = document.querySelector<HTMLSelectElement>('[aria-label="External program"]')!;
    const option = Array.from(program.options).find((option) => option.textContent === label)!;
    require(option, 'Fixture program ' + label);
    program.value = option.value;
    program.dispatchEvent(new Event('change', { bubbles: true }));
    await delay(50);
    click('.transfers button', 'Queue run');
  }
  await run('Fixture fail');
  await until(
    () => document.querySelector('.terminal-output')?.textContent?.includes('Generated helper') === true,
    'Streamed terminal output'
  );
  await until(
    () => document.querySelector('.terminal')?.textContent?.includes('Exit 7') === true,
    'Terminal nonzero exit'
  );
  require(!document
    .querySelector('.terminal-output')
    ?.textContent?.includes('\u001b'), 'Terminal strips escape sequences');
  await run('Fixture slow');
  await until(
    () => document.querySelector('.terminal-output')?.textContent?.includes('waiting') === true,
    'Live terminal progress'
  );
  click('.terminal button', 'Stop process');
  await until(
    () => document.querySelector('.terminal header')?.textContent?.includes('Stopped') === true,
    'Terminal Stop kills native process'
  );
  click('.terminal button', 'Close terminal');
  click('.titlebar nav button', 'Library');
  await delay(200);
  const likedPlayback = await verifyLiked();
  return {
    likedPlayback,
    genreStaysOpen: true,
    dominantArtworkBackground: true,
    titleAboveTracklist: true,
    minimalExpandedControls: true,
    nativeTrackLikes: true,
    contextMetadata: true,
    explorerRevealedGeneratedTrack: true,
    volumeIconStable: true,
    lazyWindowMaxRows: maxRows,
    reverseLazyLoading: true,
    queuePreserved: true,
    settingsSections: 5,
    playlistReviewAndApply: true,
    terminalStdoutStderr: true,
    terminalExit7: true,
    terminalStop: true,
  };
}
