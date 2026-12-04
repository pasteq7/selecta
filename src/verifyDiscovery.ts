import { verifyWorkflow } from './verifyWorkflow';
// Real Windows/WebView2 integration using this app's opt-in generated-data stub.
import { invoke } from '@tauri-apps/api/core';
import { emptyFilter, type Page, type Session, type QueuePage } from './lib/types';
import { chrome, verifyMinimal } from './verifyMinimal';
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
function button(selector: string, text: string) {
  const result = Array.from(document.querySelectorAll<HTMLButtonElement>(selector)).find(
    (b) => b.textContent?.trim() === text
  );
  require(result, 'Missing ' + text);
  return result;
}
function input(label: string, value: string) {
  const node = document.querySelector<HTMLInputElement>(`[aria-label="${label}"]`)!;
  require(node, label);
  node.value = value;
  node.dispatchEvent(new Event('input', { bubbles: true }));
}
function select(label: string, value: string) {
  const node = document.querySelector<HTMLSelectElement>(`[aria-label="${label}"]`)!;
  require(node, label);
  node.value = value;
  node.dispatchEvent(new Event('change', { bubbles: true }));
}
async function context(albums: number) {
  await delay(30);
  await until(
    () =>
      document
        .querySelector('.context-summary strong')
        // The template's line break stays in the text; only CSS collapses it on screen.
        ?.textContent?.replace(/\s+/g, ' ')
        .trim()
        .startsWith(`${albums} ${albums === 1 ? 'album' : 'albums'}`) === true,
    'Complete context ' + albums
  );
}
async function chooseScope(value: string) {
  const picker = document.querySelector<HTMLDetailsElement>('.scope-picker')!;
  picker.open = true;
  const search = document.querySelector<HTMLInputElement>('[aria-label="Search discovery scopes"]')!;
  search.value = '';
  search.dispatchEvent(new Event('input', { bubbles: true }));
  await delay(250);
  await until(
    () => !!Array.from(picker.querySelectorAll('button')).find((b) => b.getAttribute('data-scope') === value),
    'Scope choice ' + value
  );
  const choice = Array.from(picker.querySelectorAll<HTMLButtonElement>('button')).find(
    (b) => b.dataset.scope === value
  )!;
  choice.click();
}
async function genre(value: string, albums: number) {
  await chooseScope('genre:' + value);
  await context(albums);
}
async function phase(value: string) {
  await invoke('verification_phase', { phase: value });
}
export async function verifyDiscovery() {
  const checks: string[] = [];
  const layout = await verifyMinimal();
  await invoke('library_transport', { action: { kind: 'follow', enabled: false } });
  await invoke('library_transport', { action: { kind: 'shuffle', enabled: false } });
  await chrome('sidebar', true);
  await until(() => !!document.querySelector('.genre-play[aria-label="Play Ambient"]'), 'Genre play loaded');
  require(!document.querySelector('.pin-genres'), 'Pin genres removed');
  const all = document.querySelector<HTMLButtonElement>('.genre-play[aria-label="Play all genres"]')!;
  require(all, 'All genres has its own Play action');
  const allRequest = {
    requestId: 2,
    filter: emptyFilter(),
    view: 'tracks',
    sort: 'album',
    descending: false,
    offset: 0,
    limit: 50,
    revision: null,
  };
  const allExpected = await invoke<Page>('browse_library', { request: allRequest });
  require(allExpected.matchingTracks === 69, 'All genres includes both generated genres');
  for (const shuffled of [false, true]) {
    await invoke('library_transport', { action: { kind: 'shuffle', enabled: shuffled } });
    input('Search library', 'No matching music');
    await delay(200);
    all.focus();
    all.click();
    await until(async () => {
      const s = await invoke<Session>('library_player');
      return s.selectionCount === 69 && s.shuffled === shuffled && s.player.running;
    }, 'All genres starts full native library');
    await invoke('library_transport', { action: { kind: 'pause' } });
    await revealed();
    const queue = await invoke<QueuePage>('queue_page', { offset: 0 });
    require(queue.total === 69, 'All genres uses the complete queue');
    require((queue.rows.map((r) => r.id).join() === allExpected.tracks.map((t) => t.id).join()) ===
      !shuffled, 'All genres respects ordered/shuffled mode');
    require(!document.querySelector('.genre-name.selected') &&
      !document.querySelector('.rail-clear') &&
      document.querySelector('.album-grid'), 'All genres displays the full album collection');
  }
  await invoke('library_transport', { action: { kind: 'shuffle', enabled: false } });
  checks.push(
    'All genres Play includes all 69 tracks across both genres, ignores old search, preserves shuffle and expands/reveals the current album'
  );
  const play = document.querySelector<HTMLButtonElement>('.genre-play[aria-label="Play Ambient"]')!;
  require(getComputedStyle(play).opacity === '0', 'Play hidden until hover/focus');
  // Wait out the 120 ms fade, and any busy state the last All genres reveal left disabling the button.
  await until(() => !play.disabled, 'Genre play enabled');
  play.focus();
  await until(() => getComputedStyle(play).opacity === '1', 'Keyboard focus exposes genre play');
  const req = {
    requestId: 1,
    filter: { ...emptyFilter(), genre: 'Ambient' },
    view: 'tracks',
    sort: 'album',
    descending: false,
    offset: 0,
    limit: 50,
    revision: null,
  };
  const expected = await invoke<Page>('browse_library', { request: req });
  require(expected.matchingTracks === 67, 'Generated genre spans roots');
  input('Search library', 'No matching music');
  await delay(200);
  play.click();
  await delay(30);
  require(Array.from(document.querySelectorAll<HTMLButtonElement>('.genre-play'))
    .filter((node) => node !== play)
    .every((node) => getComputedStyle(node).opacity === '0'), 'Busy genre playback does not reveal other rows');
  await until(async () => {
    const s = await invoke<Session>('library_player');
    return s.selectionCount === 67 && s.player.running;
  }, 'Genre starts real native playback');
  await invoke('library_transport', { action: { kind: 'pause' } });
  async function revealed() {
    await until(async () => {
      const state = await invoke<Session>('library_player'),
        row = document.querySelector<HTMLElement>(`.album-track.playing[data-track-id="${state.current?.id}"]`),
        viewport = document.querySelector('.results')!.getBoundingClientRect(),
        bounds = row?.getBoundingClientRect();
      return !!bounds && bounds.top >= viewport.top && bounds.bottom <= viewport.bottom;
    }, 'Current album expanded and playing track scrolled into view');
  }
  await revealed();
  require(document.querySelector('.genre-name.selected')?.textContent === 'Ambient' &&
    !!document.querySelector('.album-grid'), 'Genre Play displays genre album collection');
  const ordered = await invoke<QueuePage>('queue_page', { offset: 0 });
  require(ordered.rows.map((r) => r.id).join() ===
    expected.tracks.map((t) => t.id).join(), 'Full genre starts in album order despite search');
  checks.push('Hover/focus play; complete genre in album order; unrelated search excluded');
  // With "Jump to the playing track" on, the follow reveal must not cancel the switch to the played genre.
  const otherGenre = Array.from(document.querySelectorAll<HTMLElement>('.genre-name[data-genre]'))
    .map((node) => node.dataset.genre!)
    .find((value) => value && value !== 'Ambient')!;
  require(otherGenre, 'A second generated genre is listed');
  await invoke('library_transport', { action: { kind: 'follow', enabled: true } });
  document.querySelector<HTMLButtonElement>(`.genre-play[aria-label="Play ${otherGenre}"]`)!.click();
  await until(async () => {
    const s = await invoke<Session>('library_player');
    return s.player.running && s.current?.genre === otherGenre;
  }, 'Other genre starts with follow on');
  await invoke('library_transport', { action: { kind: 'pause' } });
  await revealed();
  require(document.querySelector('.genre-name.selected')?.textContent?.trim() ===
    otherGenre, 'Genre Play with follow on switches to the played genre');
  await invoke('library_transport', { action: { kind: 'follow', enabled: false } });
  checks.push('Genre Play with follow on switches collection and reveals the playing track');
  await until(() => !!document.querySelector('.player-bar [aria-label="Shuffle"]:not(:disabled)'), 'Shuffle available');
  document.querySelector<HTMLButtonElement>('.player-bar [aria-label="Shuffle"]')!.click();
  await until(async () => (await invoke<Session>('library_player')).shuffled, 'Footer enables native shuffle');
  const before = (await invoke<Session>('library_player')).selectionId;
  play.click();
  await until(async () => {
    const s = await invoke<Session>('library_player');
    return s.selectionId !== before && s.player.running;
  }, 'Shuffled genre playback');
  await invoke('library_transport', { action: { kind: 'pause' } });
  const random = await invoke<QueuePage>('queue_page', { offset: 0 });
  require(random.total === 67 &&
    random.rows.every((r) => r.track?.genre === 'Ambient') &&
    random.rows.map((r) => r.id).join() !==
      ordered.rows.map((r) => r.id).join(), 'Genre randomizes the whole native queue');
  require((await invoke<Session>('library_player')).selectionIndex === 0, 'Shuffled genre begins at random queue head');
  await revealed();
  const other = await invoke<Page>('browse_library', { request: { ...req, offset: 50 } });
  const target = other.tracks.at(-1)!;
  await invoke('play_library', { request: req, shuffle: false, startId: target.id });
  await invoke('library_transport', { action: { kind: 'pause' } });
  await revealed();
  const state = await invoke<Session>('library_player');
  require(!state.follow && state.shuffled, 'Shuffle reveal works with ordinary follow disabled');
  await invoke('edit_queue', { revision: state.selectionId, action: { kind: 'jump', position: 0 } });
  await invoke('library_transport', { action: { kind: 'pause' } });
  await revealed();
  document.querySelector<HTMLButtonElement>('.player-bar [aria-label="Next track"]')!.click();
  await until(async () => (await invoke<Session>('library_player')).selectionIndex === 1, 'Next shuffled track');
  await invoke('library_transport', { action: { kind: 'pause' } });
  await revealed();
  checks.push(
    'Genre Play opens its collection/current album; other disabled icons stay hidden; deep shuffled tracks and Next expand/scroll with ordinary follow off'
  );
  checks.push('Footer shuffle reaches native mode; genre play randomizes full 67-track selection');
  input('Search library', '');
  await delay(200);
  button('.titlebar nav button', 'Discover').click();
  await until(() => !!document.querySelector('.discover-start'), 'Discover visible');
  // Discover opens on the Search lane; taste suggestions live under "From my library".
  document.querySelector<HTMLButtonElement>('.for-you[aria-checked="false"]')?.click();
  await until(
    () => !!document.querySelector('.for-you[aria-checked="true"]') && !!document.querySelector('.find-records'),
    'From my library lane'
  );
  require(document.querySelector<HTMLButtonElement>('.find-records')!.disabled, 'No generation before choosing genre');
  document.querySelector<HTMLDetailsElement>('.scope-picker')!.open = true;
  await until(
    () => !!document.querySelector('.scope-picker [data-scope="genre:Ambient"]'),
    'Opening scope picker loads choices without typing'
  );
  document.querySelector<HTMLDetailsElement>('.scope-picker')!.open = false;
  await genre('Ambient', 65);
  document.querySelector<HTMLDetailsElement>('.album-review')!.open = true;
  require(document.querySelectorAll('.context-table tbody tr').length === 50, 'Bounded review of complete corpus');
  button('.context-pagination button', 'Next 50').click();
  await until(
    () => document.querySelectorAll('.context-table tbody tr').length === 15,
    'Second context page includes remaining albums'
  );
  button('.context-pagination button', 'Previous 50').click();
  await until(() => document.querySelectorAll('.context-table tbody tr').length === 50, 'Previous context page');
  const noRequests = await invoke<{ networkRequests: number }>('verification_run');
  require(noRequests.networkRequests === 0, 'Browsing/review never calls provider');
  require(!document.querySelector('.review')!.textContent?.includes('private-filename'), 'Review excludes file names');
  checks.push('65 deduplicated genre albums across two roots; 50/15 review; no implicit provider request');
  await genre('Jazz', 2);
  await genre('Ambient', 65);
  const roots = await invoke<{ id: number; label: string }[]>('library_roots');
  await chooseScope('root:' + roots[0].id);
  await context(62);
  const folders = await invoke<{ id: number; label: string }[]>('discovery_action', {
    action: { kind: 'folders', rootId: null, offset: 0, prefix: 'Album 000' },
  });
  const leaf = folders.find((f) => f.label.endsWith('Album 000'));
  require(leaf, 'Logical subfolder label');
  const picker = document.querySelector<HTMLDetailsElement>('.scope-picker')!;
  picker.open = true;
  input('Search discovery scopes', 'Album 000');
  await delay(400);
  await until(() => !!picker.querySelector(`[data-scope="folder:${leaf.id}"]`), 'Search complete native folder index');
  picker.querySelector<HTMLButtonElement>(`[data-scope="folder:${leaf.id}"]`)!.click();
  await context(1);
  await genre('Ambient', 65);
  document.querySelector<HTMLDetailsElement>('.discovery-options')!.open = true;
  select('Discovery provider', 'gemini');
  await until(() => !!document.querySelector('.provider-setup'), 'Unconfigured provider setup');
  require(document.querySelector<HTMLButtonElement>('.find-records')!.disabled, 'Unconfigured generation disabled');
  button('.provider-setup button', 'Set up AI provider').click();
  await until(() => !!document.querySelector('[aria-label="Provider API key"]'), 'Provider settings deep link');
  document.querySelector<HTMLDialogElement>('.settings-dialog')?.close();
  await until(() => !!document.querySelector('[aria-label="Discovery provider"]'), 'Return to Discover');
  select('Discovery provider', 'openai');
  await context(65);
  checks.push('Latest scope wins; searchable unified picker; complete folder scopes; provider setup/deep link');
  await phase('stub-malformed');
  input('Discovery direction', 'Malformed response case');
  await context(65);
  button('.generate-row button', 'Find records').click();
  await until(() => !!document.querySelector('.feedback.error'), 'Malformed response visible');
  await phase('stub-auth');
  button('.error-actions button', 'Try again').click();
  await until(
    () => document.querySelector('.feedback.error')?.textContent?.includes('401') === true,
    'Authentication error visible'
  );
  await delay(2100);
  require(document.querySelector('.feedback.error')?.textContent?.includes('401'), 'Failure persists through polling');
  require(document
    .querySelector('.error-help')
    ?.textContent?.includes('saved key'), 'Authentication recovery guidance');
  document.querySelector<HTMLButtonElement>('[aria-label="Dismiss discovery error"]')!.click();
  await delay(1300);
  require(!document.querySelector('.feedback.error'), 'Dismissed old job does not reappear');
  checks.push(
    'Malformed/auth failures visible; actionable retry; persistent until dismissal; no old-error resurrection'
  );
  await phase('stub-slow');
  input('Discovery direction', 'Cancel case');
  await context(65);
  button('.generate-row button', 'Find records').click();
  await until(
    () => !!Array.from(document.querySelectorAll('.generate-row button')).find((b) => b.textContent === 'Cancel'),
    'Cancellation available'
  );
  button('.generate-row button', 'Cancel').click();
  await until(
    () => !document.querySelector<HTMLButtonElement>('.find-records')!.disabled,
    'Cancellation restores controls'
  );
  input('Discovery direction', 'Stale scope case');
  await context(65);
  button('.generate-row button', 'Find records').click();
  await delay(100);
  await genre('Jazz', 2);
  await delay(2400);
  require(document.querySelectorAll('.record').length === 0, 'Late cancelled results do not cross scope');
  await phase('stub-ok');
  await genre('Ambient', 65);
  button('.generate-row button', 'Find records').click();
  await until(() => document.querySelectorAll('.record').length === 2, 'Stub recommendations rendered');
  require(!document.querySelector('.feedback.error'), 'Success does not resurrect earlier failures');
  const evidence = await invoke<{ sentAlbumCounts: number[]; privateMetadataExcluded: boolean }>('verification_run');
  require(evidence.sentAlbumCounts.includes(65) &&
    evidence.privateMetadataExcluded, 'Actual provider receives entire private-safe album corpus');
  await until(
    () => !!document.querySelector<HTMLButtonElement>('.preview-record:not(:disabled)'),
    'Catalog preview appears automatically'
  );
  await until(
    () => !!document.querySelector<HTMLImageElement>('.discovery-art img')?.complete,
    'Native cached artwork appears progressively'
  );
  require(!Array.from(document.querySelectorAll('button')).some(
    (b) => b.textContent === 'Verify catalog / previews'
  ), 'No manual verification gate');
  const rows = Array.from(document.querySelectorAll<HTMLElement>('.record'));
  let playable = rows.find((r) => r.querySelector<HTMLButtonElement>('.preview-record')?.disabled === false)!;
  const noClip = rows.find((r) => r !== playable)!;
  await until(
    () => noClip.querySelector('.preview-record')?.textContent?.trim() === 'No clip',
    'Clip-less record retained honestly'
  );
  require(document.querySelectorAll('.record').length === 2, 'No preview-only filtering by default');
  const beforePreview = await invoke<Session>('library_player');
  playable.querySelector<HTMLButtonElement>('.preview-record')!.click();
  await until(async () => (await invoke<Session>('library_player')).preview, 'Actual UI starts native preview');
  await until(() => playable.querySelector('.preview-record')?.textContent?.trim() === 'Stop', 'Preview state visible');
  playable.querySelector<HTMLButtonElement>('.preview-record')!.click();
  await until(async () => !(await invoke<Session>('library_player')).preview, 'Stop returns to local music');
  const afterPreview = await invoke<Session>('library_player');
  require(afterPreview.selectionCount === beforePreview.selectionCount &&
    afterPreview.selectionIndex === beforePreview.selectionIndex &&
    afterPreview.player.paused &&
    Math.abs(afterPreview.player.position - beforePreview.player.position) <
      0.15, 'Original paused queue and position preserved');
  button('.result-toolbar button', 'Play previews').click();
  await until(() => !!document.querySelector('.listen-view'), 'Focused listening');
  await until(async () => (await invoke<Session>('library_player')).preview, 'Listen plays real clip');
  await until(() => !document.querySelector('.listen-view'), 'Actual clip EOF returns to finds');
  await until(
    async () => !(await invoke<Session>('library_player')).preview,
    'Listen completion restores local session'
  );
  playable = document.querySelector<HTMLElement>(`[data-record="${playable.dataset.record}"]`)!;
  playable.querySelector<HTMLButtonElement>('.save-record')!.click();
  await until(
    () => playable.querySelector('.save-record')?.getAttribute('aria-pressed') === 'true',
    'Wishlist saved in place'
  );
  await context(65);
  require(document.querySelectorAll('.record').length === 2, 'Save does not remove or reorder current finds');
  const more = playable.querySelector<HTMLDetailsElement>('.record-options')!;
  more.open = true;
  button('.record-details button', 'Release details').click();
  await until(
    () =>
      document.querySelector('.release-inspector .url')?.textContent?.startsWith('https://music.amazon.fr/albums/') ===
      true,
    'Matched Amazon Music release'
  );
  require(document
    .querySelector('.release-inspector')
    ?.textContent?.includes('matched artist and release'), 'Mapping provenance visible');
  document.querySelector<HTMLButtonElement>('.close-inspector')!.click();
  more.open = false;
  const allBefore = document.querySelectorAll('.record').length;
  button('.titlebar nav button', 'Wishlist').click();
  await until(() => document.querySelectorAll('.record').length === 1, 'Wishlist retains saved hydrated release');
  require(!!document.querySelector('.discovery-art img'), 'Wishlist artwork preserved');
  button('.titlebar nav button', 'Discover').click();
  await context(65);
  require(document.querySelectorAll('.record').length === allBefore, 'Returning preserves discovery batch');
  await delay(400);
  const prefs = await invoke<{ discoveryPreferences: { scopeChoice: string } }>('discovery_status');
  require(prefs.discoveryPreferences.scopeChoice === 'genre:Ambient', 'Last scope saved natively');
  // A playlist scope sends its tracks; Tracks asks for tracks only and lists them instead of a cover grid.
  const ambient = await invoke<Page>('browse_library', {
    request: {
      requestId: 995,
      filter: { genre: 'Ambient' },
      view: 'tracks',
      sort: 'album',
      descending: false,
      offset: 0,
      limit: 3,
      revision: null,
    },
  });
  await invoke('collection_action', {
    action: { kind: 'playlistAdd', playlist: null, name: 'Late night', ids: ambient.tracks.map((t) => t.id) },
  });
  await chooseScope(
    `playlist:${(await invoke<{ id: number; name: string }[]>('collection_action', { action: { kind: 'playlists' } })).find((p) => p.name === 'Late night')!.id}`
  );
  button('.want button', 'Tracks').click();
  await until(
    () =>
      document
        .querySelector('.context-summary strong')
        ?.textContent?.replace(/\s+/g, ' ')
        .trim()
        .startsWith('3 tracks from Late night') === true,
    'Playlist context lists its tracks'
  );
  button('.generate-row button', 'Find tracks').click();
  await until(() => document.querySelectorAll('.track-find').length === 5, 'Tracks-only finds listed');
  require(!document.querySelector('.records-grid') &&
    !document.querySelector('.record'), 'Track list replaces the grid');
  await until(
    () => !!document.querySelector<HTMLButtonElement>('.track-find .play:not(:disabled)'),
    'Track clip found in catalog'
  );
  await until(async () => {
    const p = await invoke<{ discoveryPreferences: { want: string } }>('discovery_status');
    return p.discoveryPreferences.want === 'tracks';
  }, 'Result kind saved natively');
  button('.want button', 'Any').click();
  await genre('Ambient', 65);
  checks.push('Playlist scope sends its tracks; Tracks returns only tracks, as a list, with catalog clips');
  document.querySelector<HTMLDetailsElement>('.discovery-options')!.open = false;
  document.querySelector<HTMLDetailsElement>('.album-review')!.open = false;
  checks.push(
    'Automatic progressive matching/artwork; genuine native preview/Stop/EOF; queue/position Return; no-clip release retained; Save in place; validated Amazon Music mapping; hydrated Wishlist; batch and scope persistence'
  );

  const compilation = await invoke<Page>('browse_library', {
    request: {
      requestId: 997,
      filter: {
        search: 'Owned Horizon 005',
        rootId: (await invoke<import('./lib/types').Root[]>('library_roots'))[0].id,
      },
      view: 'albums',
      sort: 'album',
      descending: false,
      offset: 0,
      limit: 50,
      revision: null,
    },
  });
  require(compilation.groups.length === 1 &&
    compilation.groups[0].count === 2 &&
    compilation.groups[0].artist === 'Various artists', 'Native compilation and multi-disc grouping');
  const discs = await invoke<Page>('browse_library', {
    request: {
      requestId: 996,
      filter: { group: { kind: 'album', key: compilation.groups[0].key } },
      view: 'tracks',
      sort: 'album',
      descending: false,
      offset: 0,
      limit: 50,
      revision: null,
    },
  });
  require(discs.tracks.length === 2 && discs.tracks[1].disc === 2, 'Native disc ordering and folder number inference');
  checks.push('Same album across artist tags/disc-suffixed title remains one release with ordered discs');
  const workflow = await verifyWorkflow();
  return { checks, layout, providerEvidence: evidence, workflow };
}
