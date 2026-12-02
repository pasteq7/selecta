// Runs inside our hidden, opt-in Tauri window. No desktop input or Computer Use.
import { invoke } from '@tauri-apps/api/core';
import { verifyCollection } from './verifyCollection';
import { verifyDiscovery } from './verifyDiscovery';
import { verifyEqualizer } from './verifyEqualizer';
import { verifyArtwork } from './verifyArtwork';
import { verifyArtworkRepair } from './verifyArtworkRepair';
import { verifyMinimal, chrome, collectionView } from './verifyMinimal';
import { emptyFilter, type Job, type Page, type Session } from './lib/types';
const delay = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
function require(value: unknown, label: string): asserts value {
  if (!value) throw new Error(label);
}
async function until(check: () => boolean, label: string, timeout = 20000) {
  const end = performance.now() + timeout;
  while (!check()) {
    if (performance.now() > end) throw new Error('Timeout: ' + label);
    await delay(40);
  }
}
function click(selector: string, text: string) {
  const node = Array.from(document.querySelectorAll<HTMLButtonElement>(selector)).find((n) =>
    n.textContent?.trim().endsWith(text)
  );
  require(node, 'Missing control: ' + text);
  require(!node.disabled, 'Disabled control: ' + text);
  const menu = node.closest('details');
  if (menu) menu.open = true;
  node.click();
}
async function libraryReady() {
  await delay(0);
  await until(() => !!document.querySelector('.collection[aria-busy="false"]'), 'library results');
}
export async function verify() {
  const info = await invoke<{ mode: string | null; startupElapsedMs: number | null }>('verification_info');
  if (!info.mode) return;
  const began = performance.now();
  const report: Record<string, unknown> = {
    passed: false,
    mode: info.mode,
    qualification:
      'Hidden Windows Tauri/WebView2; actual IPC and Svelte DOM. No desktop input, screen capture, foreground paint or hardware audio attestation.',
  };
  try {
    await libraryReady();
    report.initialCollectionReadyMs = (info.startupElapsedMs ?? 0) + (performance.now() - began);
    await invoke('verification_phase', { phase: 'native-' + info.mode });
    const native = await invoke<Record<string, unknown>>('verification_run');
    report.native = native;
    if (info.mode === 'scale') {
      let done = false;
      while (!done) {
        const job = await invoke<Job>('library_job');
        if (job.state === 'failed' || job.state === 'cancelled') throw new Error(JSON.stringify(job.errors));
        done = job.state === 'complete';
        await invoke('verification_phase', { phase: job.phase });
        if (!done) await delay(1000);
      }
      report.scale100k = await invoke('verification_scale_extra');
    } else require(native.passed === true, 'Native journey/restore failed');
    if (info.mode.startsWith('hotkeys')) {
      report.qualification =
        'Built Windows/Tauri with fixed registered OS input while unfocused/minimized, generated WAVs and isolated profile. No personal data, physical listening or foreground-paint attestation.';
      const settings = document.querySelector<HTMLButtonElement>('.titlebar [aria-label="Settings"]');
      require(settings, 'Settings icon');
      settings.click();
      await until(() => !!document.querySelector('.settings-nav'), 'Settings navigation');
      click('.settings-nav button', 'Playback');
      await until(() => !!document.querySelector('[aria-label="Enable global hotkeys"]'), 'Global hotkey controls');
      await invoke('verification_phase', { phase: 'hotkeys-capture-ready' });
      await delay(info.mode === 'hotkeys-restore' ? 5000 : 45000);
      report.passed = true;
      report.elapsedMs = performance.now() - began;
      await invoke('verification_finish', { report });
      return;
    }
    if (info.mode.startsWith('artwork')) {
      report.artwork = info.mode.startsWith('artwork-repair')
        ? await verifyArtworkRepair(native)
        : await verifyArtwork();
      await invoke('verification_phase', { phase: 'artwork-capture-ready' });
      await delay(30000);
      report.passed = true;
      report.elapsedMs = performance.now() - began;
      await invoke('verification_finish', { report });
      return;
    }
    if (info.mode.startsWith('equalizer')) {
      report.equalizer = await verifyEqualizer(info.mode === 'equalizer-restore');
      await invoke('verification_phase', { phase: 'equalizer-capture-ready' });
      await delay(info.mode === 'equalizer-restore' ? 5000 : 45000);
      report.passed = true;
      report.elapsedMs = performance.now() - began;
      await invoke('verification_finish', { report });
      return;
    }
    if (info.mode === 'discovery') {
      report.discovery = await verifyDiscovery();
      await invoke('verification_phase', { phase: 'settled-process-measurement' });
      await delay(60000);
      report.passed = true;
      report.elapsedMs = performance.now() - began;
      await invoke('verification_finish', { report });
      return;
    }
    if (info.mode === 'ui' || info.mode === 'collection') {
      await invoke('library_transport', { action: { kind: 'follow', enabled: false } });
      await delay(600);
    }
    if (info.mode === 'collection') {
      collectionView('Albums');
      await libraryReady();
      await until(() => !!document.querySelector('.album-cover'), 'Generated collection loaded');
    }
    await invoke('verification_phase', { phase: 'svelte-dom' });
    report.minimal = await verifyMinimal();
    click('.titlebar button', 'Library');
    await libraryReady();
    collectionView('Albums');
    await libraryReady();
    require(document.querySelectorAll('.album-cover').length <= 150, 'Bounded album DOM');
    if (info.mode === 'ui' || info.mode === 'collection')
      require(document.querySelector('.album-caption small')?.textContent ===
        'Owned Ensemble', 'Album caption contains only the native artist');
    const covers = Array.from(document.querySelectorAll<HTMLButtonElement>('.album-cover'));
    require(covers.length > 1, 'Generated album covers');
    const before = await invoke<{ selectionId: number; selectionIndex: number }>('library_player');
    covers[0].click();
    await until(() => !!document.querySelector('.album-track'), 'inline native track rows');
    require(document.querySelectorAll('.album-band').length === 1, 'Single inline band');
    require(document.querySelectorAll('.album-track').length <= 150 &&
      !document.querySelector('.show-more,.track-pages'), 'Complete automatic album list with bounded rows');
    const band = document.querySelector<HTMLElement>('.album-band')!;
    await until(
      () => band.getBoundingClientRect().top >= covers[0].getBoundingClientRect().bottom - 0.5,
      'Band below selected row after layout animation'
    );
    const after = await invoke<{ selectionId: number; selectionIndex: number }>('library_player');
    require(before.selectionId === after.selectionId &&
      before.selectionIndex === after.selectionIndex, 'Inspection preserves native queue');
    document
      .querySelector<HTMLButtonElement>('.album-track .track-name')!
      .dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 400, clientY: 300 }));
    await until(() => !!document.querySelector('.context-menu'), 'track context actions');
    click('.context-menu button', 'View / edit metadata');
    await until(() => !!document.querySelector('dialog[open]'), 'native track details');
    const escape = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true });
    document.querySelector('dialog[open]')!.dispatchEvent(escape);
    require(!escape.defaultPrevented &&
      !!document.querySelector('.album-band'), 'Album Escape does not intercept a modal');
    click('dialog button', '×');
    await delay(50);
    const secondLabel = covers[1].querySelector('strong')?.textContent?.replace(/[⌃⌄]/g, '').trim();
    covers[1].click();
    await until(
      () =>
        document.querySelector('.album-band h2')?.textContent === secondLabel &&
        !!document.querySelector('.album-track'),
      'switch album'
    );
    require(document.querySelectorAll('.album-band').length === 1, 'Replacement remains single band');
    click('.album-band button', '×');
    await until(() => !document.querySelector('.album-band'), 'Animated band close');
    require(document.activeElement === covers[1], 'Album focus restored');
    const coverSize = document.querySelector<HTMLInputElement>('input[aria-label="Cover size"]');
    require(coverSize, 'Cover density');
    document.querySelector<HTMLDetailsElement>('.view-panel')!.open = true;
    coverSize.value = '150';
    coverSize.dispatchEvent(new Event('input', { bubbles: true }));
    await delay(100);
    const genreFind = document.querySelector<HTMLInputElement>('input[aria-label="Find genres"]');
    require(genreFind, 'Genre find');
    genreFind.value = 'a';
    genreFind.dispatchEvent(new Event('input', { bubbles: true }));
    await delay(150);
    require(document.querySelectorAll('nav[aria-label="genres"] .genre-row').length <= 50, 'Bounded genre navigation');
    genreFind.value = '';
    genreFind.dispatchEvent(new Event('input', { bubbles: true }));
    await delay(150);
    if (info.mode === 'ui' || info.mode === 'collection') {
      document.querySelector<HTMLButtonElement>('.album-cover')!.click();
      await until(() => !!document.querySelector('.album-track .track-name'), 'playable inline tracks');
      document.querySelector<HTMLButtonElement>('.album-track .track-name')!.click();
      let played = await invoke<{
        selectionCount: number;
        current: { id: number } | null;
        player: { running: boolean };
        errors: string[];
      }>('library_player');
      for (let attempt = 0; attempt < 60 && !played.player.running; attempt++) {
        await delay(150);
        played = await invoke('library_player');
      }
      require(played.selectionCount > 0 &&
        played.current &&
        played.player.running, 'Explicit inline track starts native playback: ' + JSON.stringify(played));
      await invoke('library_transport', { action: { kind: 'pause' } });
    }

    const artwork = document.querySelector<HTMLSelectElement>('select[aria-label="Artwork display"]');
    require(artwork, 'Artwork display options');
    const oldMode = artwork.value;
    for (const mode of ['artwork', 'overlay', 'below']) {
      artwork.value = mode;
      artwork.dispatchEvent(new Event('change', { bubbles: true }));
      await delay(320);
      require(document.querySelector('.album-grid')?.getAttribute('data-artwork-mode') === mode, 'Artwork mode ' +
        mode);
      require(localStorage.getItem('selecta.artworkMode') === mode, 'Saved artwork mode ' + mode);
      const caption = document.querySelector<HTMLElement>('.album-caption')!;
      require(getComputedStyle(caption).display === (mode === 'artwork' ? 'none' : 'block'), 'Caption visibility ' +
        mode);
      if (mode === 'overlay') {
        const gradient = getComputedStyle(caption, '::before');
        require(gradient.backdropFilter.includes('blur') &&
          gradient.backgroundImage.includes('linear-gradient'), 'Blurred gradient over artwork');
      }
    }
    artwork.value = oldMode;
    artwork.dispatchEvent(new Event('change', { bubbles: true }));
    const volume = document.querySelector<HTMLInputElement>('input[aria-label="Volume"]');
    require(volume, 'Volume slider');
    const oldVolume = (await invoke<{ volume: number }>('library_player')).volume;
    async function assertVolume(value: number) {
      for (let i = 0; i < 60; i++) {
        const state = await invoke<{ volume: number }>('library_player');
        if (state.volume === value && Number(volume!.value) === value) return;
        await delay(40);
      }
      throw new Error('Volume did not settle at ' + value);
    }
    volume.value = '40';
    volume.dispatchEvent(new Event('input', { bubbles: true }));
    await assertVolume(40);
    const wheel = new WheelEvent('wheel', { deltaY: -100, bubbles: true, cancelable: true });
    volume.dispatchEvent(wheel);
    require(wheel.defaultPrevented, 'Volume wheel prevents page scroll');
    for (let i = 0; i < 9; i++)
      volume.dispatchEvent(new WheelEvent('wheel', { deltaY: -100, bubbles: true, cancelable: true }));
    await assertVolume(60);
    for (let i = 0; i < 30; i++)
      volume.dispatchEvent(new WheelEvent('wheel', { deltaY: -100, bubbles: true, cancelable: true }));
    await assertVolume(100);
    for (let i = 0; i < 60; i++)
      volume.dispatchEvent(new WheelEvent('wheel', { deltaY: 100, bubbles: true, cancelable: true }));
    await assertVolume(0);
    volume.value = String(oldVolume);
    volume.dispatchEvent(new Event('input', { bubbles: true }));
    await assertVolume(oldVolume);
    report.polish = {
      artworkModes: ['artwork', 'below', 'overlay'],
      savedArtworkMode: true,
      blurGradient: true,
      wheelAccumulation: true,
      volumeBounds: [0, 100],
      animatedClose: true,
      scrollbarTheme: getComputedStyle(document.querySelector('.results')!).scrollbarColor,
    };

    if (info.mode === 'ui' || info.mode === 'collection') {
      const original = await invoke<Session>('library_player');
      await invoke('library_transport', { action: { kind: 'shuffle', enabled: false } });
      const req = {
        requestId: 987654,
        filter: emptyFilter(),
        view: 'tracks',
        sort: 'album',
        descending: false,
        offset: 0,
        limit: 50,
        revision: null,
      };
      const first = await invoke<Page>('browse_library', { request: req });
      require(first.tracks.length > 40, 'Generated tracks for deep follow');
      const scroller = document.querySelector<HTMLElement>('.results')!;
      const scrollCalls: string[] = [];
      const nativeScroll = scroller.scrollTo.bind(scroller);
      scroller.scrollTo = ((options: ScrollToOptions) => {
        scrollCalls.push(options.behavior ?? 'auto');
        nativeScroll(options);
      }) as typeof scroller.scrollTo;
      await invoke('library_transport', { action: { kind: 'follow', enabled: true } });
      const density = document.querySelector<HTMLInputElement>('input[aria-label="Cover size"]')!;
      density.value = '190';
      density.dispatchEvent(new Event('input', { bubbles: true }));
      async function followed(id: number) {
        await until(
          () => !!document.querySelector(`.album-track.playing[data-track-id="${id}"]`),
          'Follow current track ' + id
        );
        await invoke('library_transport', { action: { kind: 'pause' } });
        let geometry: Record<string, unknown> = {};
        try {
          await until(
            () => {
              const row = document.querySelector<HTMLElement>(`.album-track.playing[data-track-id="${id}"]`);
              if (!row) return false;
              const viewport = scroller.getBoundingClientRect();
              const bounds = row.getBoundingClientRect();
              geometry = {
                id,
                top: bounds.top,
                bottom: bounds.bottom,
                viewportTop: viewport.top,
                viewportBottom: viewport.bottom,
                scroll: scroller.scrollTop,
                scrollHeight: scroller.scrollHeight,
                clientHeight: scroller.clientHeight,
                scrollCalls,
              };
              return bounds.top >= viewport.top - 2 && bounds.bottom <= viewport.bottom + 2;
            },
            'Playing row visible in collection',
            5000
          );
        } catch {
          throw new Error('Playing row visible in collection ' + JSON.stringify(geometry));
        }
        require(document.querySelectorAll('.album-band').length === 1, 'Single band during automatic follow');
      }

      const target = first.tracks[40];
      await invoke('play_library', { request: req, shuffle: false, startId: target.id });
      await followed(target.id);
      await invoke('library_transport', { action: { kind: 'pause' } });
      require(scroller.scrollTop > 0, 'Deep album automatically scrolled');
      await invoke('library_transport', { action: { kind: 'next' } });
      await followed(first.tracks[41].id);
      const liveBand = document.querySelector('.album-band');
      document.querySelector<HTMLButtonElement>('.player-bar .art')!.click();
      await followed(first.tracks[41].id);
      require(document.querySelector('.album-band') === liveBand, 'Reveal retains open band');
      const second = await invoke<Page>('browse_library', { request: { ...req, offset: 50 } });
      require(second.tracks.length > 0, 'Generated second page');
      await invoke('play_library', { request: req, shuffle: false, startId: second.tracks.at(-1)!.id });
      await followed(second.tracks.at(-1)!.id);
      await invoke('library_transport', { action: { kind: 'pause' } });
      require(scrollCalls.includes('instant') &&
        !scrollCalls.includes('smooth'), 'Automatic reveal uses settled geometry without competing smooth scrolls');
      scroller.scrollTo = nativeScroll;
      await invoke('library_transport', { action: { kind: 'follow', enabled: false } });
      await delay(600);
      document.querySelector<HTMLButtonElement>('.album-cover:not(.expanded)')!.click();
      await delay(600);
      const inspected = document.querySelector('.album-band h2')?.textContent;
      require(inspected, 'Album inspected with follow disabled');
      await invoke('play_library', { request: req, shuffle: false, startId: target.id });
      await delay(800);
      await invoke('library_transport', { action: { kind: 'pause' } });
      require(document.querySelector('.album-band h2')?.textContent ===
        inspected, 'Disabled follow preserves free browsing');
      await invoke('library_transport', { action: { kind: 'follow', enabled: original.follow } });
      await invoke('library_transport', { action: { kind: 'shuffle', enabled: original.shuffled } });
      density.value = '150';
      density.dispatchEvent(new Event('input', { bubbles: true }));
      report.polishFollow = {
        deepAlbumVisible: true,
        crossPageVisible: true,
        nextTrackFollow: true,
        disabledFollowPreservesBrowsing: true,
        revealRetainsBand: true,
        scrollCalls,
      };
    }
    report.hybrid = {
      inlineBand: true,
      playbackIndependent: true,
      focusReturn: true,
      density: true,
      boundedGenres: true,
      explicitNativePlayback: info.mode === 'ui' || info.mode === 'collection',
      titlebarSearch: !!document.querySelector('.titlebar input[aria-label="Search library"]'),
    };
    const traces: { view: string; ms: number; rows: number }[] = [];
    for (const view of ['Tracks', 'Albums', 'Artists', 'Folders', 'Tracks', 'Albums', 'Tracks', 'Folders']) {
      const start = performance.now();
      collectionView(view);
      await libraryReady();
      const rows = document.querySelectorAll('.group-row,.track-table tbody tr').length;
      require(rows <= 150, 'Bounded browse rows');
      traces.push({ view, ms: performance.now() - start, rows });
    }
    collectionView('Tracks');
    await libraryReady();
    const search = document.querySelector<HTMLInputElement>('input[aria-label="Search library"]');
    require(search, 'Search input');
    const searches = [];
    for (const term of ['First', 'Owned', '', info.mode === 'scale' ? 'gnal 003' : 'Light', '']) {
      const start = performance.now();
      search.value = term;
      search.dispatchEvent(new Event('input', { bubbles: true }));
      await delay(130);
      await libraryReady();
      searches.push({ term, ms: performance.now() - start });
    }
    report.uiBrowse = traces;
    report.uiSearchWithDebounce = searches;
    if (info.mode !== 'scale' && info.mode !== 'ui' && info.mode !== 'collection') {
      click('nav[aria-label="Discovery tools"] button', 'Discover');
      await delay(150);
      const genreInput = document.querySelector<HTMLInputElement>('[aria-label="Discovery genre"]')!;
      genreInput.value = 'Ambient';
      genreInput.dispatchEvent(new Event('input', { bubbles: true }));
      await until(() => !!document.querySelector('.review'), 'reviewed context');
      require(!document
        .querySelector('.review')
        ?.textContent?.includes('private-filename'), 'Private filenames excluded from rendered review');
      report.uiContextReview = true;
    }
    document.querySelector<HTMLButtonElement>('.titlebar button[aria-label="Settings"]')!.click();
    await delay(80);
    click('.settings-nav button', 'Appearance');
    await until(() => !!document.querySelector('select[aria-label="Text size"]'), 'settings');
    const theme = document.querySelector<HTMLSelectElement>('select[aria-label="Theme"]');
    require(theme, 'Theme control');
    for (const value of ['dark', 'light']) {
      theme.value = value;
      theme.dispatchEvent(new Event('change', { bubbles: true }));
      await delay(80);
      require(document.documentElement.dataset.theme === value, 'Reactive theme ' + value);
    }
    report.themesApplied = ['dark', 'light'];
    const key = document.querySelector<HTMLInputElement>('input[aria-label="Provider API key"]');
    require(!key?.value, 'Saved secret must never reach renderer');
    const scale = document.querySelector<HTMLSelectElement>('select[aria-label="Text size"]');
    require(scale, 'Scale control');
    scale.value = '120';
    scale.dispatchEvent(new Event('change', { bubbles: true }));
    await delay(100);
    await delay(150);
    const settings = await invoke<{ appearance: { scale: number }; providers: { credentialPresent: boolean }[] }>(
      'discovery_status'
    );
    require(settings.appearance.scale === 120, 'Font scale persistence');
    require(settings.providers.filter((p) => p.credentialPresent).length === 2 ||
      info.mode === 'scale' ||
      info.mode === 'ui' ||
      info.mode === 'collection', 'Provider presence flags');
    report.rendererSecretsAbsent = true;
    report.scale120Saved = true;
    report.horizontalOverflow = document.documentElement.scrollWidth > document.documentElement.clientWidth + 2;
    require(report.horizontalOverflow === false, 'App horizontal overflow');
    document.querySelector<HTMLDialogElement>('.settings-dialog')?.close();
    click('nav[aria-label="Discovery tools"] button', 'Wishlist');
    await delay(200);
    require(document.querySelector('[aria-label="wishlist"]'), 'Wishlist navigation');
    document.querySelector<HTMLButtonElement>('.titlebar button[aria-label="Open activity"]')!.click();
    await delay(50);
    click('.activity-strip nav button', 'Discovery');
    await delay(100);
    require(document.querySelector('[aria-label="Discovery activity"]'), 'Activity navigation');
    document.querySelector<HTMLButtonElement>('[aria-label="Collapse activity"]')!.click();
    click('.titlebar button', 'Library');
    await libraryReady();
    collectionView('Albums');
    await libraryReady();
    if (info.mode === 'collection') report.collection = await verifyCollection();
    await chrome('sidebar', false);
    report.savedMinimalChrome = {
      sidebar: localStorage.getItem('selecta.sidebarVisible'),
      padding: localStorage.getItem('selecta.collectionPadding'),
    };
    await invoke('verification_phase', { phase: 'settled-process-measurement' });
    await delay(info.mode === 'collection' ? 45000 : 18000);
    report.passed = true;
    report.elapsedMs = performance.now() - began;
  } catch (e) {
    report.error = e instanceof Error ? e.message : JSON.stringify(e);
    report.failureActivity = document.querySelector<HTMLElement>('.transfer-dock')?.innerText.slice(0, 14000);
    report.failureTransferControls = Array.from(
      document.querySelectorAll<HTMLInputElement | HTMLSelectElement>('.transfer-dock input,.transfer-dock select')
    ).map((n) => ({
      label: n.getAttribute('aria-label'),
      value: n.value,
      checked: n instanceof HTMLInputElement ? n.checked : undefined,
    }));
    report.elapsedMs = performance.now() - began;
    if (info.mode.startsWith('equalizer')) {
      report.equalizerUi = document.querySelector<HTMLElement>('.equalizer')?.innerText;
      report.equalizerState = await invoke('equalizer_action', { action: { kind: 'status' } });
    }
    if (info.mode === 'discovery') {
      report.failureUi = document.querySelector<HTMLElement>('.discovery')?.innerText.slice(0, 16000);
      report.playback = await invoke('library_player');
    }
  }
  await invoke('verification_finish', { report });
}
