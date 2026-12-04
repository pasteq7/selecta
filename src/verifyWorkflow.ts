// Opt-in generated Windows/Tauri verification; no personal roots or paid service.
import { invoke } from '@tauri-apps/api/core';
import type { Session, Root, Page } from './lib/types';
import type { TransferStatus, TransferReview } from './lib/transfers';
const delay = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
function require(value: unknown, label: string): asserts value {
  if (!value) throw new Error(label);
}
async function until(check: () => boolean | Promise<boolean>, label: string) {
  for (let i = 0; i < 250; i++) {
    if (await check()) return;
    await delay(60);
  }
  throw new Error(label);
}
function click(selector: string, text: string) {
  const b = Array.from(document.querySelectorAll<HTMLButtonElement>(selector)).find(
    (b) => b.textContent?.trim() === text
  );
  require(b, 'Missing ' + text);
  b.closest('details')?.setAttribute('open', '');
  b.click();
}
const words = (node: Element | null | undefined) => node?.textContent?.replace(/\s+/g, ' ').trim() ?? '';
// The destination picker shows genre folders as chips ("Ambient · First collection" with several roots).
function chip(scope: string, text: string) {
  return Array.from(document.querySelectorAll<HTMLButtonElement>(`${scope} .destination-picker button`)).find(
    (b) => words(b) === text
  );
}
const chosen = (scope: string) =>
  words(document.querySelector(`${scope} .destination-picker .chips button[aria-pressed="true"]`));
function select(label: string, value: string) {
  const node = document.querySelector<HTMLSelectElement>(`[aria-label="${label}"]`);
  require(node, label);
  node.value = value;
  node.dispatchEvent(new Event('change', { bubbles: true }));
}
const status = () => invoke<TransferStatus>('transfer_status');
const act = <T = unknown>(kind: string, data: object = {}) =>
  invoke<T>('transfer_action', { action: { kind, ...data } });
async function capture(name: string) {
  await invoke('verification_phase', { phase: 'workflow-capture-' + name });
  await delay(1500);
}
async function scope(name: string) {
  const picker = document.querySelector<HTMLDetailsElement>('.scope-picker')!;
  picker.open = true;
  const search = document.querySelector<HTMLInputElement>('[aria-label="Search discovery scopes"]')!;
  search.value = '';
  search.dispatchEvent(new Event('input', { bubbles: true }));
  await delay(50);
  await until(() => !!picker.querySelector(`[data-scope="genre:${name}"]`), 'Genre ' + name);
  picker.querySelector<HTMLButtonElement>(`[data-scope="genre:${name}"]`)!.click();
  await until(() => !picker.open, 'Scope picker closes');
  await until(
    () => document.querySelector('.context-summary strong')?.textContent?.includes('from ' + name) === true,
    'Scope context ' + name
  );
}
export async function verifyWorkflow() {
  const roots = await invoke<Root[]>('library_roots');
  const before = await invoke<Session>('library_player');
  const fixture = await act<TransferReview>('prepareFixtures');
  await act('dismiss', { id: fixture.id });
  document.querySelector<HTMLButtonElement>('.close-inspector')?.click();
  const card = Array.from(document.querySelectorAll<HTMLElement>('.record')).find(
    (r) => r.querySelector<HTMLButtonElement>('.preview-record')?.disabled === false
  )!;
  require(card, 'Playable workflow release');
  const recordId = card.dataset.record!;
  card.querySelector<HTMLButtonElement>('.inspect-cover')!.click();
  await until(() => document.querySelectorAll('.release-tracks button').length === 3, 'Same-release tracks appear');
  require(document.querySelector<HTMLButtonElement>('[aria-label="Preview Quiet End"]')
    ?.disabled, 'Unavailable same-release clip is disabled');
  require(!document.querySelector('[aria-label="Preview Wrong release"]') &&
    !document.querySelector('[aria-label="Preview Wrong edition"]'), 'Wrong catalog identity excluded');
  document.querySelector<HTMLButtonElement>('[aria-label="Preview First Light"]')!.click();
  await until(
    async () => (await invoke<Session>('library_player')).previewLabel?.includes('First Light') === true,
    'First clip plays natively'
  );
  document.querySelector<HTMLButtonElement>('[aria-label="Preview Second Light"]')!.click();
  await until(
    async () => (await invoke<Session>('library_player')).previewLabel?.includes('Second Light') === true,
    'Second clip switches without Return'
  );
  require(document.querySelectorAll('.record').length === 2, 'Grid remains available while exploring tracks');
  require(document.querySelector('.player-bar .track-info small')?.textContent === 'PREVIEW CLIP' &&
    !document.querySelector('.player-bar .like-current'), 'Preview footer does not misrepresent local metadata');
  await until(
    () => document.querySelector<HTMLSelectElement>('[aria-label="Release external program"]')?.options.length === 5,
    'Programs available in release'
  );
  const ambient = `Ambient · ${roots[0].label}`;
  await until(
    () =>
      document.querySelectorAll('.release-inspector .destination-picker .chips button').length >= 3 &&
      !!chip('.release-inspector', ambient),
    'Genre destinations offered'
  );
  chip('.release-inspector', ambient)!.click();
  await until(() => chosen('.release-inspector') === ambient, 'Release destination chosen');
  const programs = (await status()).programs;
  const success = programs.find((p) => p.label === 'M3 generated success')!;
  select('Release external program', String(success.id));
  const jobCount = (await status()).jobs.length;
  const check = await act<{ detail: string }>('checkCommand', { commandLine: success.commandLine });
  require(check.detail.includes('No process') &&
    (await status()).jobs.length === jobCount, 'Configuration check never executes a program');
  await until(
    () => !document.querySelector<HTMLButtonElement>('.send-program')!.disabled,
    'Exact release ready to send'
  );
  require(['Copy link', 'Open matched provider', 'YouTube search'].every((label) =>
    Array.from(document.querySelectorAll('.release-inspector button')).some((b) => b.textContent === label)
  ), 'Core release link actions retained');
  await capture('preview');
  const localReturn = document.querySelector<HTMLButtonElement>('.return-music')!;
  localReturn.click();
  await until(async () => !(await invoke<Session>('library_player')).preview, 'Footer Return works');
  const returned = await invoke<Session>('library_player');
  require(returned.selectionId === before.selectionId &&
    returned.selectionIndex === before.selectionIndex &&
    Math.abs(returned.player.position - before.player.position) <
      0.15, 'Same-release switching preserves canonical local session');
  document.querySelector<HTMLButtonElement>('.send-program')!.click();
  await until(
    async () => (await status()).jobs.some((j) => j.origin?.recordId === recordId),
    'Release queued with context'
  );
  const run = (await status()).jobs.find((j) => j.origin?.recordId === recordId)!;
  require(run.origin?.destination.rootId === roots[0].id &&
    run.origin.destination.destination === 'Ambient' &&
    run.origin.scopeLabel.includes('Ambient'), 'Run captures original genre and exact destination: ' +
    JSON.stringify(run.origin));
  await scope('Jazz');
  await until(async () => (await status()).review?.fromRun === run.id, 'Success automatically prepares review');
  await delay(900);
  require(!document.querySelector('.transfer-dock.expanded') &&
    document.querySelector('.titlebar nav button.selected')?.textContent ===
      'Discover', 'Background review never opens drawer or redirects discovery');
  require(document
    .querySelector('.activity-summary')
    ?.textContent?.includes('ready to import'), 'Persistent ready badge');
  document.querySelector<HTMLButtonElement>('.show-activity')!.click();
  await until(() => !!document.querySelector('[aria-label="Import review"]'), 'Open ready review');
  await until(() => chosen('.import-review') === ambient, 'Original root and genre folder survive discovery change');
  const options = Array.from(document.querySelectorAll<HTMLInputElement>('.import-review input[type="checkbox"]'));
  require(options.length === 2 &&
    options.every((i) => i.checked), 'Program output: genre tag and comment cleanup on by default, no source deletion');
  // Folders deeper than the genre chips, in another root, come from the folder search.
  const find = document.querySelector<HTMLInputElement>('.import-review [aria-label="Find a folder"]')!;
  find.value = 'Album 064';
  find.dispatchEvent(new Event('input', { bubbles: true }));
  const deeper = `Album 064 · ${roots[1].label}`;
  await until(() => !!chip('.import-review', deeper), 'Folder search reads the other root');
  chip('.import-review', deeper)!.click();
  await until(() => chosen('.import-review') === deeper, 'Other root folder chosen');
  await until(() => !!chip('.import-review', ambient), 'Genre chips return after a pick');
  chip('.import-review', ambient)!.click();
  await until(() => chosen('.import-review') === ambient, 'Genre destination reselected after root change');

  const genreOption = document.querySelector<HTMLInputElement>('.import-review input[type="checkbox"]')!;
  genreOption.closest('details')!.open = true;
  await delay(30);
  genreOption.click();
  require(!genreOption.checked, 'Tag option edited before Log');
  await until(
    () => words(document.querySelector('.import-review .options summary')).includes('changed'),
    'Tag edit applied before Log'
  );
  click('.review-tabs button', 'Log');
  await until(
    () => !!document.querySelector('.terminal-output')?.textContent?.includes('END'),
    'Finished log accessible from review'
  );
  click('.review-tabs button', 'Review');
  await until(
    () => document.querySelector<HTMLInputElement>('.import-review input[type="checkbox"]')?.checked === false,
    'Review draft survives Log'
  );
  document.querySelector<HTMLButtonElement>('[aria-label="Collapse activity"]')!.click();
  await delay(40);
  document.querySelector<HTMLButtonElement>('.show-activity')!.click();
  await until(
    () => document.querySelector<HTMLInputElement>('.import-review input[type="checkbox"]')?.checked === false,
    'Review draft survives collapse'
  );
  document.querySelector<HTMLInputElement>('.import-review input[type="checkbox"]')!.click();

  await capture('import');
  const slow = programs.find((p) => p.label === 'M3 generated slow')!;
  const queued = await act<number>('run', { programId: slow.id, url: 'https://example.invalid/queued', rootId: null });
  await delay(350);
  require((await status()).jobs.find((j) => j.id === queued)?.state === 'queued', 'Review barrier preserves FIFO');
  click('.import-review button', 'Import to Ambient');
  await until(
    async () =>
      (await status()).jobs.some(
        (j) => j.kind === 'import' && j.state === 'complete' && j.origin?.recordId === recordId
      ),
    'Explicit verified publication completes'
  );
  const imported = (await status()).jobs.find((j) => j.kind === 'import' && j.origin?.recordId === recordId)!;
  const library = await invoke<Page>('browse_library', {
    request: {
      requestId: 998,
      filter: { rootId: roots[0].id },
      view: 'tracks',
      sort: 'added',
      descending: true,
      offset: 0,
      limit: 50,
      revision: null,
    },
  });
  require(library.tracks.some((t) =>
    t.relative.startsWith('Ambient/')
  ), 'Imported music indexed in original genre folder');
  await until(
    async () => (await status()).jobs.find((j) => j.id === queued)?.state === 'running',
    'Queued run resumes after import'
  );
  await until(
    () => document.querySelector('.terminal .phase')?.textContent?.includes('Verified import complete') === true,
    'Import completion rendered'
  );
  await delay(80);
  await until(
    () => !document.querySelector<HTMLButtonElement>('.find-records')!.disabled,
    'Discovery context refreshed after import'
  );
  document.querySelector<HTMLButtonElement>('.find-records')!.click();
  await until(() => document.querySelectorAll('.record').length === 1, 'Fresh recommendations after background import');
  require(!document.querySelector('.feedback.error'), 'No stale-context error after import');

  await until(
    () =>
      !!Array.from(document.querySelectorAll('.job-list button')).find((b) =>
        b.textContent?.includes('M3 generated slow')
      ),
    'Queued job visible'
  );
  await until(
    () =>
      !!Array.from(document.querySelectorAll('.job-list button')).find(
        (b) => b.textContent?.includes('M3 generated slow') && b.textContent.includes('Running')
      ),
    'Running job rendered'
  );
  Array.from(document.querySelectorAll<HTMLButtonElement>('.job-list button'))
    .find((b) => b.textContent?.includes('M3 generated slow') && b.textContent.includes('Running'))!
    .click();
  await until(
    () => document.querySelector('.terminal-output')?.textContent?.includes('waiting') === true,
    'Native live terminal output'
  );
  await invoke('discovery_action', { action: { kind: 'shelve', ids: [recordId], state: 'available' } });
  await scope('Ambient');
  document.querySelector<HTMLButtonElement>('.find-records')!.click();
  await until(() => document.querySelectorAll('.record').length === 2, 'Discover again while program runs');
  await until(
    () => !!document.querySelector<HTMLButtonElement>('.record .preview-record:not(:disabled)'),
    'Concurrent preview available'
  );
  document.querySelector<HTMLButtonElement>('.record .preview-record:not(:disabled)')!.click();
  await until(async () => (await invoke<Session>('library_player')).preview, 'Preview while terminal runs');
  require((await status()).jobs.find((j) => j.id === queued)?.state ===
    'running', 'Discovery preview cannot stop external program');
  require(!document.querySelector('.alert'), 'No stale library error during background import/discovery');
  await capture('terminal');
  await until(() => !!document.querySelector('.return-music'), 'Concurrent preview footer');
  document.querySelector<HTMLButtonElement>('.return-music')!.click();
  await until(async () => !(await invoke<Session>('library_player')).preview, 'Return while terminal runs');
  document.querySelector<HTMLButtonElement>('[aria-label="Collapse activity"]')!.click();
  require(!!document.querySelector('.records-grid'), 'Collapse retains main discovery');
  await delay(200);
  require((await status()).jobs.find((j) => j.id === queued)?.state === 'running', 'Collapse does not stop program');
  document.querySelector<HTMLButtonElement>('.show-activity')!.click();
  await until(
    () => !!Array.from(document.querySelectorAll('.terminal button')).find((b) => words(b) === 'Stop process'),
    'Reopened terminal controls ready'
  );
  click('.terminal button', 'Stop process');
  await until(
    async () => (await status()).jobs.find((j) => j.id === queued)?.state === 'cancelled',
    'Stop ends process tree'
  );
  // A separate successful run proves the automatic terminal -> Review transition.
  click('.activity-strip nav button', 'Programs');
  await until(() => !!document.querySelector('[aria-label="External program"]'), 'Manual URL runner');
  select('External program', String(programs.find((p) => p.label === 'M3 generated success-next')!.id));
  const url = document.querySelector<HTMLInputElement>('[aria-label="Program URL"]')!;
  url.value = 'https://example.invalid/next';
  url.dispatchEvent(new Event('input', { bubbles: true }));
  await until(
    () => !!document.querySelector<HTMLButtonElement>('.manual-run .primary:not(:disabled)'),
    'URL run enabled'
  );
  click('.manual-run button', 'Queue run');
  await until(() => !!document.querySelector('.import-review'), 'Monitoring automatically transitions to review');
  click('.import-review button', 'Skip import');
  // Retained output and failures never silently import anything.
  for (const label of ['M3 generated fail', 'M3 generated no-output']) {
    click('.activity-strip nav button', 'Programs');
    await delay(80);
    select('External program', String(programs.find((p) => p.label === label)!.id));
    await until(
      () => !!document.querySelector<HTMLButtonElement>('.manual-run .primary:not(:disabled)'),
      'Next URL run enabled'
    );
    click('.manual-run button', 'Queue run');
    await until(
      async () => (await status()).jobs.some((j) => j.label === label && ['failed', 'complete'].includes(j.state)),
      label
    );
    require(!(await status()).review, 'Failed/no-output runs have no import review');
  }
  const separator = document.querySelector<HTMLElement>('[aria-label="Resize activity drawer"]')!;
  const height = Number(separator.getAttribute('aria-valuenow'));
  separator.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true }));
  await delay(40);
  require(Number(separator.getAttribute('aria-valuenow')) === height + 20, 'Drawer resizes by keyboard');
  document.querySelector<HTMLButtonElement>('[aria-label="Collapse activity"]')!.click();
  // Retain the discovered batch for final responsive captures.
  document.querySelector<HTMLButtonElement>('.record .inspect-cover')!.click();
  await until(() => !!document.querySelector('.release-inspector'), 'Inspector restored');
  return {
    sameReleaseClips: true,
    wrongEditionExcluded: true,
    previewReturnPreserved: true,
    destinationChoicesOffered: true,
    configurationCheckNoExecution: true,
    backgroundReviewNoNavigation: true,
    originalGenreDestinationRetained: true,
    explicitImportIndexed: true,
    discoveryContextRefreshed: true,
    backgroundLibraryRevisionRecovered: true,
    fifoReviewBarrier: true,
    liveTerminal: true,
    concurrentDiscoveryAndPreview: true,
    collapseKeepsRun: true,
    stopProcessTree: true,
    monitorTransitionsToReview: true,
    keepOutputContinues: true,
    failedAndEmptySkipReview: true,
    keyboardResize: true,
    reviewDraftRetained: true,
    rootSwitchUsesNewRoot: true,
    importJob: imported.id,
  };
}
