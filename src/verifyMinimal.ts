// Focused integration checks in the generated-data Windows/Tauri harness.
import { invoke } from '@tauri-apps/api/core';
import type { Session } from './lib/types';
const delay = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
function require(value: unknown, label: string): asserts value {
  if (!value) throw new Error(label);
}
async function until(check: () => boolean, label: string) {
  for (let i = 0; i < 100; i++) {
    if (check()) return;
    await delay(40);
  }
  throw new Error(label);
}
export async function chrome(kind: 'sidebar', visible: boolean) {
  const input = document.querySelector<HTMLInputElement>('.view-panel input[aria-label="Show sidebar"]')!;
  input.checked = visible;
  input.dispatchEvent(new Event('change', { bubbles: true }));
  await delay(100);
}
export function collectionView(value: string) {
  Array.from(document.querySelectorAll<HTMLButtonElement>('[role="radiogroup"][aria-label="Collection view"] button'))
    .find((button) => button.textContent?.trim().toLowerCase() === value.toLowerCase())
    ?.click();
}
function centered() {
  const player = document.querySelector<HTMLElement>('.player-bar')!.getBoundingClientRect();
  const transport = document.querySelector<HTMLElement>('.player-bar .transport')!.getBoundingClientRect();
  require(Math.abs((player.left + player.right - transport.left - transport.right) / 2) <
    2, 'Transport is centered on full window');
}
export async function verifyMinimal() {
  require(!document.querySelector(
    '.collection-head,.sidebar-chips,.filter-chips,.pin-genres,[aria-label="Show library toolbar"]'
  ), 'Toolbar and sidebar tags removed');
  const menu = document.querySelector<HTMLDetailsElement>('.title-tools .view-panel')!;
  require(menu.querySelector('[role="radiogroup"][aria-label="Collection view"]') &&
    menu.querySelector('[aria-label="Sort library"]') &&
    menu.querySelector(
      '[aria-label="Artwork display"]'
    ), 'Collection view and view settings behind one title-bar icon');
  const tools = document.querySelector('.title-tools')!;
  require(!document.querySelector('.app-menu,.layout-menu') &&
    ['Open activity', 'Settings'].every(
      (label) => !!tools.querySelector(`[aria-label="${label}"] svg`)
    ), 'Grouped titlebar icons, no Layout menu');
  const before = await invoke<Session>('library_player');
  for (const visible of [true, false, true]) {
    await chrome('sidebar', visible);
    centered();
    require(document.querySelector<HTMLElement>('.genre-rail')!.hidden !== visible, 'Sidebar visibility');
    require((await invoke<Session>('library_player')).selectionId ===
      before.selectionId, 'Sidebar toggle preserves queue');
  }
  const cover = document.querySelector<HTMLButtonElement>('.album-cover')!;
  cover.click();
  await until(() => !!document.querySelector('.album-track'), 'Inspect album');
  const band = document.querySelector('.album-band');
  await chrome('sidebar', false);
  await chrome('sidebar', true);
  require(document.querySelector('.album-band') === band, 'Sidebar toggle retains album inspection');
  require(!document.querySelector('.album-caption strong span') &&
    getComputedStyle(document.querySelector('.album-cover.expanded')!, '::after').content ===
      'none', 'Album expand icons removed');
  const padding = document.querySelector<HTMLInputElement>('[aria-label="Collection padding"]')!;
  for (const value of ['0', '18', '0']) {
    padding.value = value;
    padding.dispatchEvent(new Event('input', { bubbles: true }));
    await delay(120);
    const style = getComputedStyle(document.querySelector('.album-grid')!);
    require(style.paddingTop === value + 'px' &&
      style.columnGap === value + 'px' &&
      style.rowGap === value + 'px', 'Padding including zero controls grid edges/gaps');
    require(localStorage.getItem('selecta.collectionPadding') === value, 'Padding saved including zero');
  }
  document.querySelector<HTMLButtonElement>('[aria-label="Close album tracks"]')!.click();
  await until(() => !document.querySelector('.album-band'), 'Close inspection');
  menu.open = true;
  document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
  require(!menu.open, 'Escape closes View options');
  menu.open = true;
  document.querySelector('.collection-search')!.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
  require(!menu.open, 'Outside pointer closes View options');
  const queue = document.querySelector<HTMLButtonElement>('.player-bar .output .queue-toggle:not(.expand-toggle)')!;
  require(queue &&
    !queue.textContent?.trim() &&
    !document.querySelector('.titlebar .queue-toggle,.compact-queue'), 'Queue is icon only beside volume');
  queue.click();
  await until(() => !!document.querySelector('.queue-row,.queue-panel p'), 'Queue loads beside volume');
  const queueState = await invoke<Session>('library_player');
  require(queueState.selectionId === before.selectionId, 'Opening Queue preserves selection');
  require(document.querySelector('.queue-panel [aria-label="Toggle shuffle"]') &&
    document.querySelector('.queue-panel [aria-label="Repeat mode"]'), 'Playback modes moved into Queue');
  document.querySelector<HTMLButtonElement>('.queue-panel [aria-label="Toggle shuffle"]')!.click();
  for (let i = 0; i < 50; i++) {
    if ((await invoke<Session>('library_player')).shuffled !== queueState.shuffled) break;
    await delay(40);
  }
  require((await invoke<Session>('library_player')).shuffled !==
    queueState.shuffled, 'Queue shuffle reaches native session');
  await invoke('library_transport', { action: { kind: 'shuffle', enabled: queueState.shuffled } });
  const repeat = document.querySelector<HTMLButtonElement>('.queue-panel [aria-label="Repeat mode"]')!;
  await until(() => !repeat.disabled, 'Repeat enabled after shuffle');
  repeat.click();
  for (let i = 0; i < 50; i++) {
    if ((await invoke<Session>('library_player')).repeat !== queueState.repeat) break;
    await delay(40);
  }
  require((await invoke<Session>('library_player')).repeat !==
    queueState.repeat, 'Queue repeat reaches native session');
  await until(
    () =>
      document
        .querySelector('.player-bar .queue-toggle:not(.expand-toggle)')
        ?.getAttribute('aria-label')
        ?.includes('repeat') === true,
    'Queue icon announces repeat mode'
  );
  await invoke('library_transport', { action: { kind: 'repeat', mode: queueState.repeat } });
  document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
  await delay(80);
  require(!document.querySelector('.queue-panel'), 'Escape closes Queue');
  require(document.activeElement === queue, 'Queue restores trigger focus');
  document.querySelector<HTMLButtonElement>('.titlebar [aria-label="Settings"]')!.click();
  await delay(100);
  const playback = Array.from(document.querySelectorAll<HTMLButtonElement>('.settings-nav button')).find(
    (button) => button.textContent === 'Playback'
  )!;
  playback.click();
  await until(() => !!document.querySelector('.playback-settings input'), 'Playback settings mounted in Settings');
  const resume = Array.from(document.querySelectorAll<HTMLInputElement>('.playback-settings input')).find((input) =>
    input.parentElement?.textContent?.includes('Restore queue')
  )!;
  require(resume, 'Resume setting');
  resume.click();
  for (let i = 0; i < 50; i++) {
    if ((await invoke<Session>('library_player')).resume !== queueState.resume) break;
    await delay(40);
  }
  require((await invoke<Session>('library_player')).resume !==
    queueState.resume, 'Settings resume reaches native session');
  await invoke('library_transport', { action: { kind: 'resume', enabled: queueState.resume } });
  require(document.querySelector('.playback-settings [aria-label="ReplayGain"]') &&
    document.querySelector('.playback-settings [aria-label="Output device"]'), 'Sound settings relocated');
  Array.from(document.querySelectorAll<HTMLButtonElement>('.settings-nav button'))
    .find((button) => button.textContent === 'Appearance')!
    .click();
  await until(() => !!document.querySelector('[aria-label="Text size"]'), 'Text size menu');
  const size = document.querySelector<HTMLSelectElement>('[aria-label="Text size"]')!;
  require(size.tagName === 'SELECT' &&
    !document.querySelector('input[aria-label="Font scale"]'), 'Text scaling uses a dropdown');
  const saved = await invoke<{ appearance: { scale: number } }>('discovery_status');
  for (const value of [120, saved.appearance.scale]) {
    size.value = String(value);
    size.dispatchEvent(new Event('change', { bubbles: true }));
    await delay(80);
    require(document.documentElement.style.getPropertyValue('--font-scale') ===
      String(Math.round(value * 1.2) / 100), 'Text size preview');
    await delay(150);
    require((await invoke<{ appearance: { scale: number } }>('discovery_status')).appearance.scale ===
      value, 'Text size saved natively');
  }
  document.querySelector<HTMLDialogElement>('.settings-dialog')?.close();
  document.querySelector<HTMLButtonElement>('[aria-label="Open activity"]')!.click();
  await until(() => !!document.querySelector('.activity-strip nav'), 'Activity drawer opens');
  for (const heading of ['Import', 'Programs', 'Runs', 'Discovery']) {
    Array.from(document.querySelectorAll<HTMLButtonElement>('.activity-strip nav button'))
      .find((button) => button.textContent?.trim() === heading)!
      .click();
    await until(
      () =>
        document.querySelector('.transfer-dock.expanded .activity-strip nav button.selected')?.textContent?.trim() ===
        heading,
      'Activity tab ' + heading
    );
  }
  document.querySelector<HTMLButtonElement>('[aria-label="Collapse activity"]')!.click();
  const library = Array.from(document.querySelectorAll<HTMLButtonElement>('.titlebar nav button')).find(
    (button) => button.textContent === 'Library'
  )!;
  library.click();
  await delay(100);
  await chrome('sidebar', true);
  centered();
  document.querySelector<HTMLButtonElement>('[aria-label="Close album tracks"]')?.click();
  await until(() => !document.querySelector('.album-band'), 'Reset inspected album after menu checks');
  return {
    toolbarRemoved: true,
    sidebarChipsRemoved: true,
    collectionInViewIcon: true,
    zeroPadding: true,
    textSizeDropdownPreviewAndPersistence: true,
    menuDismissal: true,
    inspectionRetained: true,
    queueNativeShuffle: true,
    queueNativeRepeat: true,
    playbackSettingsNativeResume: true,
    groupedTitlebarIcons: true,
    activityTabs: ['Import', 'Programs', 'Runs', 'Discovery'],
  };
}
