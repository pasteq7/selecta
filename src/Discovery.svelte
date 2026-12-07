<script lang="ts">
  import { onMount, untrack, type Snippet } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { message, type Root, type Session, type DiscoveryReference } from './lib/types';
  import AlbumContext from './AlbumContext.svelte';
  import CatalogProgress from './CatalogProgress.svelte';
  import DiscoveryEmpty from './DiscoveryEmpty.svelte';
  import DiscoverySearch from './DiscoverySearch.svelte';
  import DiscoveryTuning from './DiscoveryTuning.svelte';
  import ErrorBanner from './ErrorBanner.svelte';
  import FollowingPanel from './FollowingPanel.svelte';
  import ListenBar from './ListenBar.svelte';
  import ProviderGate from './ProviderGate.svelte';
  import ProviderSettings from './ProviderSettings.svelte';
  import PromptSettings from './PromptSettings.svelte';
  import RecordCard from './RecordCard.svelte';
  import ReleaseInspector from './ReleaseInspector.svelte';
  import ResultToolbar from './ResultToolbar.svelte';
  import SettingsDialog from './SettingsDialog.svelte';
  import ShelfNotice from './ShelfNotice.svelte';
  import TrackFinds from './TrackFinds.svelte';
  import WishlistFilters from './WishlistFilters.svelte';
  import WishlistPager from './WishlistPager.svelte';
  import { fly, fade } from 'svelte/transition';
  import { flip } from 'svelte/animate';
  import {
    defaultUrl,
    discoveryAction as act,
    isLocal,
    providerName,
    type Provider,
    type ProviderConfig,
  } from './lib/discovery';
  import {
    errorHelp as helpFor,
    type ContextPage,
    type DiscoverMode,
    type EmptyKind,
    type FollowedArtist,
    type FollowingFeed,
    type FollowSuggestion,
    type Found,
    type LookupState,
    type Preferences,
    type ReleaseType,
    type Review,
  } from './lib/discoveryView';
  import { applyAppearance, loadCustomFont, loadSavedAppearance, type SavedAppearance } from './lib/appearance.svelte';
  import { previewNav } from './lib/previewNav.svelte';
  import './discovery-shared.css';
  let {
    reference = $bindable(null),
    artist = $bindable(null),
    followNew = $bindable(0),
    shown = true,
    tab = $bindable(),
    settingsOpen = $bindable(false),
    settingsSection = $bindable('library'),
    roots,
    onplay,
    playbackSettings,
    librarySettings,
    onrun,
    onactivity,
    onjobs,
    libraryVersion = 0,
  }: {
    reference?: DiscoveryReference | null;
    /** A library artist whose catalog discography to open; cleared once taken. */
    artist?: string | null;
    /** New releases from followed artists not seen yet (the Discover tab's badge). */
    followNew?: number;
    /** Whether the Discover screen is on screen (it stays mounted behind other screens). */
    shown?: boolean;
    tab: 'discover' | 'wishlist';
    settingsOpen?: boolean;
    settingsSection?: string;
    roots: Root[];
    onplay: () => void;
    playbackSettings: Snippet;
    librarySettings: Snippet;
    onrun: (id: number) => void;
    onactivity: () => void;
    onjobs: (jobs: import('./lib/discovery').DiscoveryJob[]) => void;
    libraryVersion?: number;
  } = $props();
  type RecordRow = import('./lib/discovery').DiscoveryRecord;
  type Job = import('./lib/discovery').DiscoveryJob;
  let configs = $state<ProviderConfig[]>([]),
    jobs = $state<Job[]>([]),
    provider = $state<Provider>('gemini'),
    model = $state(''),
    ollamaUrl = $state('http://127.0.0.1:11434'),
    key = $state(''),
    error = $state(''),
    notice = $state('');
  let scopeChoice = $state(''),
    scopeLabel = $state(''),
    country = $state('US'),
    folderId = $state<number | null>(null),
    genre = $state(''),
    genres = $state<string[]>([]),
    direction = $state(''),
    distance = $state('adjacent'),
    count = $state(8),
    want = $state('albums'),
    likedOnly = $state(false),
    scopeMode = $state<'genre' | 'folder' | 'playlist'>('genre'),
    playlistId = $state<number | null>(null),
    folderChoice = $state('');
  let review = $state<Review | null>(null),
    context = $state<ContextPage | null>(null),
    contextOffset = $state(0),
    records = $state<RecordRow[]>([]),
    generation = $state<number | null>(null),
    withPreviews = $state(false),
    shelfState = $state('wish'),
    group = $state('genre'),
    shelfOffset = $state(0),
    shelfTotal = $state(0),
    selected = $state<string[]>([]),
    undo = $state(''),
    listening = $state(false);
  let youtube = $state(false),
    youtubeReady = $state(false),
    pendingId = $state<string | null>(null);
  // "Describe a memory": the text box, the text of the run on screen, and whether results came from it.
  let aiMode = $state<'taste' | 'memory'>('taste'),
    memory = $state(''),
    memoryText = '',
    memoryRun = $state(false);
  const motion = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : 1;
  function checkingNow(r: RecordRow) {
    return catalogBusy && (!r.catalog.checkedAt || r.catalog.status === 'error');
  }
  /** Only the find being looked up now spins; the rest wait quietly, so a slow store reads as one slow find. */
  function lookupState(r: RecordRow): LookupState | null {
    if (!checkingNow(r)) return null;
    return catalogJob?.current === r.id ? 'now' : catalogJob?.deeper?.includes(r.id) ? 'deeper' : 'queued';
  }
  function retryMode(r: RecordRow) {
    return !playable(r) && !checkingNow(r) && r.catalog.status === 'error';
  }
  function playable(r: RecordRow) {
    return !!r.catalog.preview || r.catalog.previewProvider === 'YouTube' || (youtube && youtubeReady);
  }
  function source(r: RecordRow) {
    if (!r.catalog.preview && r.catalog.previewProvider !== 'YouTube')
      return youtube && youtubeReady ? 'YouTube on play' : '';
    const from = r.catalog.previewProvider ?? r.catalog.provider ?? '';
    return r.catalog.previewMatch === 'artist'
      ? `${from} · artist sample`
      : r.catalog.previewMatch === 'search'
        ? `${from} · best guess`
        : from;
  }
  let inspectorOrigin: HTMLElement | null = null;
  function inspectRelease(id: string, event?: MouseEvent) {
    inspectorOrigin =
      event?.currentTarget instanceof HTMLElement
        ? event.currentTarget
        : document.activeElement instanceof HTMLElement
          ? document.activeElement
          : null;
    inspectId = id;
  }
  function closeInspector() {
    inspectId = null;
    inspectorOrigin?.focus();
  }
  let inspectId = $state<string | null>(null),
    previewTrackKey = $state<string | null>(null);
  let focusId = $state<string | null>(null),
    previewId = $state<string | null>(null),
    previewBusy = $state(false),
    preparing = $state(false),
    starting = $state(false),
    contextLoading = $state(false),
    configReady = $state(false),
    errorSource = $state(''),
    configDirty = $state(false);
  let contextEpoch = 0,
    shelfEpoch = 0,
    previewEpoch = 0,
    // The epoch Stop last took: a clip that finished loading after it is ended, not shown.
    stopEpoch = -1,
    pendingTrackKey: string | null = null,
    // The clip the player last started, even if a newer click had already taken over.
    played: { id: string; trackKey: string | null } | null = null,
    active = true,
    polling = false,
    lastTab = '',
    lastGeneration = '',
    lastFailure = 0;
  let prepareTimer: ReturnType<typeof setTimeout> | undefined,
    preferenceTimer: ReturnType<typeof setTimeout> | undefined;
  let cancellation: Promise<unknown> = Promise.resolve(),
    prepareWork: Promise<unknown> = Promise.resolve(),
    preferenceWork: Promise<unknown> = Promise.resolve();
  let discoveryRecords = $state<RecordRow[]>([]);
  let query = $state(''),
    searchMode = $state(false),
    searchBusy = $state(false),
    hits = $state<Found['artists']>([]),
    pick = $state<number | 'albums' | null>(null),
    albumMatches = $state<RecordRow[]>([]),
    ownedIds = $state<string[]>([]),
    counts = $state({ album: 0, ep: 0, single: 0 }),
    kind = $state(''),
    followed = $state<number[]>([]),
    followedSingles = $state<number[]>([]),
    feedUpcoming = $state<Record<string, string>>({}),
    autoWish = $state(false),
    suggestions = $state<FollowSuggestion[] | null>(null),
    feedArtists = $state<FollowedArtist[]>([]),
    feedFresh = $state<string[]>([]),
    feedLoaded = $state(false),
    feedChecking = $state(false),
    lastAutoFeed = 0,
    lastFollowPoll = 0,
    searchEpoch = 0;
  const pickLabel = $derived(
    typeof pick === 'number'
      ? (hits.find((h) => h.id === pick)?.name ?? 'Artist')
      : pick === 'albums'
        ? `Albums matching "${query}"`
        : 'No match'
  );
  const typeTotal = $derived(
    kind === 'all' ? counts.album + counts.ep + counts.single : kind ? (counts[kind as ReleaseType] ?? 0) : 0
  );
  const aiRecords = $derived(searchMode ? discoveryRecords : records);
  function isOwned(r: RecordRow) {
    return r.state === 'owned' || ownedIds.includes(r.id);
  }
  function leaveSearch() {
    if (!searchMode) return;
    searchEpoch++;
    searchMode = false;
    searchBusy = false;
    query = '';
    hits = [];
    albumMatches = [];
    pick = null;
    ownedIds = [];
    counts = { album: 0, ep: 0, single: 0 };
    kind = '';
    inspectId = null;
    focusId = null;
    if (listening || previewId || previewBusy) void stopListen();
    records = discoveryRecords;
  }
  type Lane = 'ai' | 'search' | 'following';
  let lane = $state<Lane>('search');
  function setLane(next: Lane) {
    if (next === lane) return;
    const from = lane;
    lane = next;
    inspectId = null;
    focusId = null;
    if (next === 'ai') {
      leaveSearch();
      query = '';
      records = discoveryRecords;
    } else {
      // Search results and the Following feed share the grid; neither carries over to the other.
      if (from !== 'ai') leaveSearch();
      records = [];
      if (next === 'following') void loadFeed();
    }
  }
  /** Loads the Following feed; `check` first asks the catalog about artists not checked in the last minutes. */
  async function loadFeed(check = false) {
    const token = ++searchEpoch;
    if (check) feedChecking = true;
    else searchBusy = true;
    error = '';
    try {
      const f = await act<FollowingFeed>('followingFeed', { check });
      if (token !== searchEpoch || lane !== 'following') return;
      searchMode = true;
      feedArtists = f.artists;
      setFollowedList(f.artists);
      feedUpcoming = f.upcoming;
      autoWish = f.autoWish;
      if (!f.artists.length && suggestions === null) void loadSuggestions();
      feedFresh = check ? [...new Set([...feedFresh, ...f.fresh])] : f.fresh;
      followNew = 0;
      showFound({ artists: [], records: f.records, owned: [], counts: { album: 0, ep: 0, single: 0 }, kind: '' });
    } catch (e) {
      if (token === searchEpoch) failure(e);
    } finally {
      if (token === searchEpoch) {
        searchBusy = false;
        feedChecking = false;
        feedLoaded = true;
      }
    }
  }
  /** A followed artist's chip opens their discography in Search. */
  function openFollowed(a: FollowedArtist) {
    setLane('search');
    searchMode = true;
    query = a.name;
    hits = [{ id: a.id, name: a.name, fans: 0 }];
    albumMatches = [];
    void openArtist(a.id);
  }
  function clearSearch() {
    if (searchMode) leaveSearch();
    else query = '';
  }
  function showFound(f: Found) {
    ownedIds = [...new Set([...ownedIds, ...f.owned])];
    records = f.records;
    inspectId = null;
    focusId = null;
    const ids = f.records.slice(0, 16).map((r) => r.id);
    if (ids.length) void act('hydrate', { ids, retry: false }).catch((e) => failure(e));
  }
  async function openArtist(id: number, token = ++searchEpoch, type?: string) {
    const hit = hits.find((h) => h.id === id);
    if (!hit) return;
    searchBusy = true;
    pick = id;
    try {
      const f = await act<Found>('artistAlbums', { id, name: hit.name, releaseType: type ?? null });
      if (token !== searchEpoch) return;
      counts = f.counts;
      kind = f.kind;
      showFound(f);
    } catch (e) {
      if (token === searchEpoch) failure(e);
    } finally {
      if (token === searchEpoch) searchBusy = false;
    }
  }
  function openAlbums() {
    searchEpoch++;
    searchBusy = false;
    pick = 'albums';
    counts = { album: 0, ep: 0, single: 0 };
    kind = '';
    showFound({ artists: [], records: albumMatches, owned: [], counts, kind });
  }
  function setFollowedList(list: FollowedArtist[]) {
    followed = list.map((a) => a.id);
    followedSingles = list.filter((a) => a.singles).map((a) => a.id);
    if (lane === 'following') feedArtists = list;
  }
  async function loadFollowing() {
    try {
      setFollowedList(await act<FollowedArtist[]>('following'));
    } catch (e) {
      failure(e);
    }
  }
  async function setFollow(id: number, name: string, follow: boolean) {
    try {
      const list = await act<FollowedArtist[]>(follow ? 'follow' : 'unfollow', follow ? { id, name } : { id });
      setFollowedList(list);
      notice = follow ? `Following ${name}.` : `Stopped following ${name}.`;
      // Unfollowed artists may be worth suggesting again.
      if (!follow) suggestions = null;
      if (lane === 'following') void loadFeed();
    } catch (e) {
      failure(e);
    }
  }
  async function setSingles(id: number, name: string, on: boolean) {
    try {
      setFollowedList(await act<FollowedArtist[]>('followSingles', { id, on }));
      notice = on ? `New singles by ${name} will show in Following too.` : `Only albums and EPs by ${name} will show.`;
    } catch (e) {
      failure(e);
    }
  }
  async function setAutoWish(on: boolean) {
    try {
      autoWish = await act<boolean>('followAutoWish', { on });
      notice = on ? 'New releases will be saved to your Wishlist.' : 'New releases will only show here.';
    } catch (e) {
      failure(e);
    }
  }
  async function loadSuggestions() {
    try {
      suggestions = await act<FollowSuggestion[]>('followSuggestions');
    } catch (e) {
      suggestions = [];
      failure(e);
    }
  }
  /** Follows a library artist by exact catalog name; with no exact match, Search lets the listener pick. */
  async function followName(name: string) {
    try {
      const r = await act<{ followed: number | null; artists: FollowedArtist[] }>('followByName', { name });
      if (r.followed === null) {
        suggestions = suggestions?.filter((s) => s.name !== name) ?? null;
        setLane('search');
        query = name;
        searchBusy = false;
        await search();
        notice = `No catalog artist is named exactly ${name}. Pick the right one and use Follow.`;
        return;
      }
      setFollowedList(r.artists);
      suggestions = suggestions?.filter((s) => s.name !== name) ?? null;
      notice = `Following ${name}.`;
    } catch (e) {
      suggestions = suggestions?.filter((s) => s.name !== name) ?? null;
      failure(e);
    }
  }
  async function search() {
    const q = query.trim();
    if (!q || searchBusy) return;
    const token = ++searchEpoch;
    searchBusy = true;
    error = '';
    notice = '';
    try {
      if (listening || previewId || previewBusy) await stopListen();
      const f = await act<Found>('searchCatalog', { query: q });
      if (token !== searchEpoch) return;
      searchMode = true;
      hits = f.artists;
      albumMatches = f.records;
      ownedIds = [...f.owned];
      const lower = q.toLowerCase(),
        top = f.artists[0],
        name = top?.name.toLowerCase() ?? '';
      if (top && (name.includes(lower) || lower.includes(name) || !f.records.length)) await openArtist(top.id, token);
      else {
        pick = f.records.length ? 'albums' : null;
        showFound(f);
      }
    } catch (e) {
      if (token === searchEpoch) failure(e);
    } finally {
      if (token === searchEpoch) searchBusy = false;
    }
  }
  const providerLabel = $derived(providerName(provider));
  const providerReady = $derived(
    configReady &&
      configs.some(
        (c) => c.config.provider === provider && !!c.config.model && (isLocal(provider) || c.credentialPresent)
      )
  );
  const scopeChosen = $derived(
    !!reference ||
      (scopeMode === 'genre' ? !!genre.trim() : scopeMode === 'playlist' ? playlistId !== null : !!folderChoice)
  );
  let generationSnapshot = $state<Job | null>(null);
  const generationJob = $derived(
    jobs.find((j) => j.id === generation) ?? (generationSnapshot?.id === generation ? generationSnapshot : undefined)
  );
  const generationBusy = $derived(
    starting || (generation !== null && (!generationJob || ['running', 'retrying'].includes(generationJob.state)))
  );
  const contextPage = $derived(context);
  const catalogBusy = $derived(jobs.some((j) => j.kind === 'catalog' && ['running', 'retrying'].includes(j.state)));
  /** The newest running catalog lookup (jobs arrive newest first). */
  const catalogJob = $derived(
    jobs.find((j) => j.kind === 'catalog' && ['running', 'retrying'].includes(j.state)) ?? null
  );
  let catalogDone = $state(false),
    wasBusy = false,
    doneTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const b = catalogBusy;
    if (b) {
      wasBusy = true;
      catalogDone = false;
      clearTimeout(doneTimer);
    } else if (wasBusy) {
      wasBusy = false;
      catalogDone = true;
      doneTimer = setTimeout(() => {
        catalogDone = false;
      }, 6000);
    }
  });
  const visible = $derived(
    records.filter(
      (r) =>
        (!withPreviews || playable(r)) &&
        (tab === 'wishlist' || searchMode || r.state !== 'rejected') &&
        // Memory suggestions the catalog could not confirm are likely invented, so they are dropped.
        !(memoryRun && tab === 'discover' && !searchMode && r.catalog.status === 'unverified' && r.catalog.checkedAt)
    )
  );
  const inspectorRecord = $derived(records.find((r) => r.id === inspectId));
  const errorHelp = $derived(helpFor(error));
  function failure(e: unknown, source = 'other') {
    error = message(e).replace(/^Error:\s*/, '');
    errorSource = source;
  }
  function setConfig() {
    const c = configs.find((c) => c.config.provider === provider)?.config;
    model = c?.model ?? '';
    ollamaUrl = c?.ollamaUrl ?? defaultUrl(provider);
    key = '';
    configDirty = false;
    scopeChanged();
    void act('selectProvider', { provider }).catch((e) => failure(e));
  }
  function savePreferences() {
    clearTimeout(preferenceTimer);
    if (!Number.isInteger(count) || count < 1 || count > 24) return;
    preferenceTimer = setTimeout(() => {
      const preferences: Preferences = {
        scopeChoice,
        distance,
        direction,
        count,
        country,
        youtube,
        want,
        likedOnly,
      };
      preferenceWork = preferenceWork.then(() => act('discoveryPreferences', { preferences })).catch((e) => failure(e));
    }, 250);
  }
  function setYoutube(on: boolean) {
    youtube = on;
    savePreferences();
  }
  /** Install yt-dlp with winget (the user confirmed it in the options), then turn the fallback on. */
  async function installYtDlp() {
    const { installed } = await act<{ installed: boolean }>('installYtDlp');
    youtubeReady = installed;
    if (installed) setYoutube(true);
  }
  function setDistance(value: string) {
    if (distance === value) return;
    distance = value;
    tuningChanged();
  }
  function setWant(value: string) {
    if (want === value) return;
    want = value;
    tuningChanged();
  }
  function chooseScope(value: string, label: string, save = true) {
    if (save) reference = null;
    scopeChoice = value;
    scopeLabel = label;
    playlistId = null;
    if (value.startsWith('genre:')) {
      scopeMode = 'genre';
      genre = value.slice(6) || 'Unknown genre';
      folderChoice = '';
    } else if (value.startsWith('playlist:')) {
      scopeMode = 'playlist';
      playlistId = Number(value.slice(9));
      folderChoice = '';
      genre = '';
    } else {
      scopeMode = 'folder';
      folderChoice = value;
      genre = '';
    }
    scopeChanged();
    if (save) savePreferences();
  }
  let lastReference: DiscoveryReference | null = null;
  $effect(() => {
    const next = reference;
    if (configReady && next !== lastReference) {
      lastReference = next;
      // A new reference opens "For you", where it is used.
      if (next) setLane('ai');
      if (next && aiMode !== 'taste') setAiMode('taste');
      else scopeChanged();
    }
  });
  // "Open discography" from the library: search the catalog for the artist, which opens the best match.
  $effect(() => {
    const name = artist?.trim();
    if (!configReady || !name) return;
    artist = null;
    untrack(() => {
      setSource('catalog');
      query = name;
      searchBusy = false;
      void search();
    });
  });
  /** A tuning change, not a new scope: a review is being rebuilt behind the one on screen. */
  let retuning = $state(false),
    prepareRun: Promise<void> | null = null;
  /**
   * Distance, kind, Liked only, direction and count only change the request, so the finds, the album
   * review and any preview stay on screen while a new review is prepared quietly behind them. Find
   * records waits for that review. With nothing on screen yet, or a run in flight, it starts over.
   */
  function tuningChanged() {
    savePreferences();
    if (!review || generationBusy || tab !== 'discover' || !scopeChosen || !providerReady) {
      scopeChanged();
      return;
    }
    contextEpoch++;
    clearTimeout(prepareTimer);
    error = '';
    notice = '';
    retuning = true;
    prepareRun = null;
    prepareTimer = setTimeout(() => (prepareRun = prepare()), 350);
  }
  async function status(initial = false) {
    if (polling) return;
    polling = true;
    try {
      const first = initial || !configReady;
      const s = await invoke<{
        providers: typeof configs;
        jobs: Job[];
        generation: Job | null;
        appearance: SavedAppearance;
        activeProvider: Provider;
        discoveryPreferences: Preferences;
        youtubeReady: boolean;
        followNew: number;
      }>('discovery_status');
      if (!active) return;
      youtubeReady = s.youtubeReady;
      followNew = s.followNew;
      // While a newly followed artist's discography is being recorded, refresh the list so the status moves on.
      if (
        shown &&
        lane === 'following' &&
        feedArtists.some((a) => a.checked === null) &&
        Date.now() - lastFollowPoll > 4000
      ) {
        lastFollowPoll = Date.now();
        void loadFollowing();
      }
      // New releases arriving while the feed is on screen show at once (once per count, so a failure does not loop).
      if (s.followNew && s.followNew !== lastAutoFeed && shown && tab === 'discover' && lane === 'following') {
        lastAutoFeed = s.followNew;
        if (!searchBusy && !feedChecking) void loadFeed();
      }
      generationSnapshot = s.generation;
      jobs = s.jobs;
      onjobs(s.jobs);
      configs = s.providers;
      configReady = true;
      if (errorSource === 'status') error = '';
      if (first) {
        provider = s.activeProvider;
        loadSavedAppearance(s.appearance);
        void loadCustomFont().catch((e) => failure(e));
        applyAppearance();
        const c = configs.find((c) => c.config.provider === provider)?.config;
        if (c) {
          model = c.model;
          ollamaUrl = c.ollamaUrl;
        }
        lastFailure = Math.max(0, ...jobs.map((j) => j.id));
        const p = s.discoveryPreferences;
        distance = p.distance;
        direction = p.direction;
        count = p.count;
        country = p.country;
        youtube = !!p.youtube;
        // Older saves may hold '' (anything), which the Find menu no longer offers.
        want = p.want === 'tracks' ? 'tracks' : 'albums';
        likedOnly = !!p.likedOnly;
        if (p.scopeChoice && !scopeChoice && !reference)
          chooseScope(
            p.scopeChoice,
            p.scopeChoice.startsWith('genre:')
              ? p.scopeChoice.slice(6) || 'Unknown genre'
              : p.scopeChoice.startsWith('playlist:')
                ? 'Playlist'
                : 'Music folder',
            false
          );
        else if (scopeChosen) scopeChanged();
      }
      const id = generation,
        epoch = contextEpoch,
        job = jobs.find((j) => j.id === id) ?? (generationSnapshot?.id === id ? generationSnapshot : undefined);
      if (job && lastGeneration !== String(id) && ['success', 'failed', 'cancelled'].includes(job.state)) {
        if (job.state === 'success') {
          const result = await act<RecordRow[]>('records', { ids: job.resultIds });
          if (id !== generation || epoch !== contextEpoch) return;
          discoveryRecords = result;
          if (tab === 'discover' && !searchMode) records = result;
          notice = '';
        } else if (job.state === 'failed') {
          failure(job.error || 'The provider could not find records.', 'generate');
          notice = '';
        } else notice = 'Discovery cancelled. You can try again.';
        lastGeneration = String(id);
        generation = null;
      }
      const failed = jobs.find((j) => j.state === 'failed' && j.id > lastFailure && j.id !== generation);
      if (failed && settingsOpen) failure(failed.error || 'Discovery work failed');
      lastFailure = Math.max(lastFailure, ...jobs.map((j) => j.id));
      if ((tab === 'discover' || tab === 'wishlist') && records.length) {
        const ids = records.map((r) => r.id),
          currentTab = tab,
          updated = await act<RecordRow[]>('records', { ids });
        if (epoch === contextEpoch && tab === currentTab && ids.join() === records.map((r) => r.id).join()) {
          records = updated;
          if (tab === 'discover' && !searchMode) discoveryRecords = updated;
        }
      }
      if (previewId) {
        const state = await invoke<Session>('library_player');
        if (!state.preview) {
          previewId = null;
          previewTrackKey = null;
          played = null;
          listening = false;
        } else if (listening && !previewBusy && state.previewEnded) {
          await stepListen(1, true);
        }
      }
    } catch (e) {
      failure(e, 'status');
    } finally {
      polling = false;
    }
  }
  function invalidate() {
    contextEpoch++;
    clearTimeout(prepareTimer);
    retuning = false;
    prepareRun = null;
    review = null;
    context = null;
    preparing = false;
    contextLoading = false;
    generation = null;
    starting = false;
    discoveryRecords = [];
    memoryRun = false;
    if (tab === 'discover') records = [];
    focusId = null;
    inspectId = null;
    if (listening || previewId || previewBusy) void stopListen();
    cancellation = act('cancelGeneration').catch((e) => failure(e));
  }
  function scopeChanged() {
    leaveSearch();
    invalidate();
    error = '';
    notice = '';
    if (scopeChosen && providerReady && tab === 'discover') prepareTimer = setTimeout(() => void prepare(), 350);
  }
  async function genrePage() {
    try {
      genres = await invoke<string[]>('library_facets', { request: { kind: 'genre', prefix: '', offset: 0 } });
    } catch (e) {
      failure(e);
    }
  }
  async function prepare() {
    if (!scopeChosen || !providerReady) return;
    if (!Number.isInteger(count) || count < 1 || count > 24) {
      retuning = false;
      review = null;
      failure('Choose between 1 and 24 records.', 'context');
      return;
    }
    const epoch = ++contextEpoch;
    preparing = true;
    // While retuning, the previous review stays on screen until this one replaces it.
    if (!retuning) {
      review = null;
      context = null;
    }
    error = '';
    notice = '';
    const isGenre = scopeMode === 'genre',
      id = Number(folderChoice.split(':')[1]);
    const scopeRoot = scopeMode === 'folder' && folderChoice.startsWith('root:') ? id : null;
    folderId = scopeMode === 'folder' && folderChoice.startsWith('folder:') ? id : null;
    const { label: referenceLabel, ...nativeReference } = reference ?? { label: '' };
    void referenceLabel;
    const request = {
      provider,
      scope: {
        reference: reference ? nativeReference : null,
        rootId: reference ? null : scopeRoot,
        folderId: reference ? null : folderId,
        genre: reference ? null : isGenre ? (genre === 'Unknown genre' ? '' : genre.trim()) : null,
        playlistId: reference ? null : playlistId,
        distance,
        direction,
        count,
        want,
        likedOnly,
      },
    };
    const work = prepareWork.then(async () => {
      await cancellation;
      if (epoch !== contextEpoch || !active) return null;
      return act<Review>('prepare', request);
    });
    prepareWork = work.catch(() => null);
    try {
      const next = await work;
      if (!next || epoch !== contextEpoch || !active) return;
      const page = await act<ContextPage>('context', { id: next.id, offset: 0 });
      if (epoch === contextEpoch && active) {
        review = next;
        context = page;
        contextOffset = 0;
      }
    } catch (e) {
      if (epoch === contextEpoch) {
        review = null;
        context = null;
        failure(e, 'context');
      }
    } finally {
      if (epoch === contextEpoch) {
        preparing = false;
        retuning = false;
      }
    }
  }
  async function contextAt(offset: number) {
    if (!review || contextLoading) return;
    const epoch = contextEpoch,
      id = review.id;
    contextLoading = true;
    try {
      const result = await act<ContextPage>('context', { id, offset });
      if (epoch === contextEpoch) {
        context = result;
        contextOffset = offset;
      }
    } catch (e) {
      if (epoch === contextEpoch) failure(e, 'context');
    } finally {
      if (epoch === contextEpoch) contextLoading = false;
    }
  }
  async function generate(fresh = false) {
    if (retuning) {
      // Shows "Finding…" at once and ignores repeat clicks while the new review is finished.
      if (starting) return;
      starting = true;
      if (!prepareRun) {
        clearTimeout(prepareTimer);
        prepareRun = prepare();
      }
      await prepareRun;
      starting = false;
    }
    if (!review || preparing || generationBusy) return;
    leaveSearch();
    const id = review.id,
      epoch = contextEpoch;
    starting = true;
    error = '';
    notice = '';
    try {
      await preferenceWork;
      const next = await act<number>('generate', { contextId: id, fresh, explain: null });
      if (epoch !== contextEpoch) return;
      generation = next;
      lastGeneration = '';
      await status();
    } catch (e) {
      if (epoch === contextEpoch) failure(e, 'generate');
    } finally {
      if (epoch === contextEpoch) starting = false;
    }
  }
  async function retry() {
    if (errorSource === 'status') {
      error = '';
      await status(!configReady);
    } else if (errorSource === 'generate' && review && !/changed|expired|review again/i.test(error))
      await generate(true);
    else if (memoryRun) {
      if (await prepareMemory(memoryText)) await generate(false);
    } else await prepare();
  }
  /** Prepares a describe-a-memory request (no album seeds); the result is generated like any other review. */
  async function prepareMemory(text: string) {
    if (!providerReady) return false;
    const epoch = ++contextEpoch;
    preparing = true;
    review = null;
    context = null;
    error = '';
    const request = {
      provider,
      scope: {
        reference: null,
        rootId: null,
        folderId: null,
        genre: null,
        distance: 'adjacent',
        direction: '',
        count,
        memory: text,
      },
    };
    const work = prepareWork.then(async () => {
      await cancellation;
      if (epoch !== contextEpoch || !active) return null;
      return act<Review>('prepare', request);
    });
    prepareWork = work.catch(() => null);
    try {
      const next = await work;
      if (!next || epoch !== contextEpoch || !active) return false;
      review = next;
      return true;
    } catch (e) {
      if (epoch === contextEpoch) failure(e, 'context');
      return false;
    } finally {
      if (epoch === contextEpoch) preparing = false;
    }
  }
  const mode = $derived<DiscoverMode>(
    lane === 'search' ? 'catalog' : lane === 'following' ? 'following' : aiMode === 'memory' ? 'ask' : 'taste'
  );
  /**
   * Tracks-only finds read as a list rather than a cover grid. The finds decide, not the Find menu, so
   * switching to Tracks does not re-lay out albums already on screen; before any arrive, the menu does.
   */
  const trackList = $derived(
    tab === 'discover' &&
      !searchMode &&
      mode === 'taste' &&
      (records.length ? records.every((r) => r.candidate.kind === 'track') : want === 'tracks')
  );
  const canGenerate = $derived(
    !!review &&
      providerReady &&
      (!preparing || retuning) &&
      !generationBusy &&
      Number.isInteger(count) &&
      count >= 1 &&
      count <= 24
  );
  const emptyKind = $derived<EmptyKind>(
    mode === 'taste' && !generationBusy && !scopeChosen && configReady
      ? 'scope'
      : mode === 'taste' && scopeChosen && providerReady && !generationBusy && !aiRecords.length
        ? 'press'
        : mode === 'ask' &&
            configReady &&
            providerReady &&
            !generationBusy &&
            !preparing &&
            !starting &&
            !records.length
          ? 'ask'
          : mode === 'catalog' && !searchMode && !searchBusy && !records.length
            ? 'search'
            : null
  );
  function submitSearch() {
    if (mode === 'ask') void findByMemory();
    else {
      if (mode === 'taste') setSource('catalog');
      void search();
    }
  }
  function cancelGeneration() {
    void act('cancelGeneration').catch((e) => failure(e));
  }
  async function exportShelf(csv: boolean) {
    try {
      notice = (await act<string>('export', { csv })) ?? '';
    } catch (e) {
      failure(e);
    }
  }
  function setSource(next: DiscoverMode) {
    if (next === mode) return;
    if (next === 'catalog') setLane('search');
    else if (next === 'following') setLane('following');
    else {
      setLane('ai');
      setAiMode(next === 'ask' ? 'memory' : 'taste');
    }
  }
  function setAiMode(next: 'taste' | 'memory') {
    if (next === aiMode) return;
    aiMode = next;
    inspectId = null;
    if (next === 'taste') scopeChanged();
    else {
      leaveSearch();
      invalidate();
    }
    error = '';
    notice = '';
  }
  async function findByMemory() {
    const text = memory.trim();
    if (!text || !providerReady || preparing || generationBusy || starting) return;
    leaveSearch();
    invalidate();
    notice = '';
    memoryText = text;
    memoryRun = true;
    if (await prepareMemory(text)) await generate(false);
  }
  function configure() {
    settingsSection = 'providers';
    settingsOpen = true;
  }
  async function shelf() {
    const token = ++shelfEpoch;
    try {
      const result = await act<{ records: RecordRow[]; total: number }>('shelf', {
        state: shelfState,
        group,
        offset: shelfOffset,
      });
      if (token === shelfEpoch && tab === 'wishlist') {
        records = result.records;
        shelfTotal = result.total;
        selected = [];
        if (records.length) await act('hydrate', { ids: records.map((r) => r.id), retry: false });
      }
    } catch (e) {
      if (token === shelfEpoch) failure(e);
    }
  }
  async function shelve(ids: string[], state: string) {
    try {
      undo = await act<string>('shelve', { ids, state });
      review = null;
      if (tab === 'wishlist') await shelf();
      else if (searchMode) records = await act('records', { ids: records.map((r) => r.id) });
      else {
        records = await act('records', { ids: records.map((r) => r.id) });
        discoveryRecords = records;
        await (memoryRun ? prepareMemory(memoryText) : prepare());
      }
      notice =
        state === 'wish'
          ? 'Saved to Wishlist.'
          : state === 'rejected'
            ? 'Hidden. Less like this feedback saved.'
            : 'Removed from Wishlist.';
    } catch (e) {
      failure(e);
    }
  }
  async function undoShelf() {
    try {
      await act('undo', { token: undo });
      undo = '';
      if (tab === 'wishlist') await shelf();
      else if (searchMode) records = await act('records', { ids: records.map((r) => r.id) });
      else {
        records = await act('records', { ids: records.map((r) => r.id) });
        discoveryRecords = records;
        await (memoryRun ? prepareMemory(memoryText) : prepare());
      }
      notice = 'Shelf choice undone.';
    } catch (e) {
      failure(e);
    }
  }
  async function regionChanged() {
    clearTimeout(preferenceTimer);
    try {
      await Promise.all(
        jobs
          .filter((j) => j.kind === 'catalog' && ['running', 'retrying'].includes(j.state))
          .map((j) => act('cancel', { id: j.id }))
      );
      const preferences: Preferences = {
        scopeChoice,
        distance,
        direction,
        count,
        country,
        youtube,
        want,
        likedOnly,
      };
      preferenceWork = preferenceWork.then(() => act('discoveryPreferences', { preferences }));
      await preferenceWork;
      if (records.length) await act('hydrate', { ids: records.map((r) => r.id), retry: true });
    } catch (e) {
      failure(e);
    }
  }
  async function explain(r: RecordRow) {
    if (!review) return;
    try {
      await act('generate', { contextId: review.id, fresh: false, explain: r.id });
      notice = 'Explanation requested. See AI activity.';
    } catch (e) {
      failure(e);
    }
  }
  async function retryCatalog(id: string) {
    try {
      await act('hydrate', { ids: [id], retry: true });
      await status();
    } catch (e) {
      failure(e);
    }
  }
  /** The picker's label for a folder or playlist scope: the prepared label, without its "Playlist · " prefix. */
  function scopeLabelFor(prepared?: string) {
    return prepared?.replace(/^Playlist · /, '') || scopeLabel;
  }
  function connection(r: RecordRow) {
    const a = contextPage?.albums.find((a) => a.key === r.candidate.connections[0]?.ownedKey);
    return a ? `For your ${a.artist} side.` : (r.candidate.connections[0]?.reason ?? r.candidate.reason ?? '');
  }
  /** The album a suggested track is on; the catalog's answer wins over the AI's. */
  function albumOf(r: RecordRow) {
    return r.candidate.kind === 'track' ? (r.catalog.album ?? r.candidate.album ?? '') : '';
  }
  /**
   * Plays a record's clip. A click while another clip is still loading takes over from it.
   * `restart`: play again even when this clip is already playing (its source just changed).
   * Resolves true when the clip plays, false when it failed or the click stopped it, and null
   * when a newer click or Stop took over.
   */
  async function preview(r: RecordRow, trackKey?: string, reveal = true, restart = false): Promise<boolean | null> {
    if (reveal) inspectId = r.id;
    const key = trackKey ?? null;
    if (!restart && previewBusy && pendingId === r.id && pendingTrackKey === key) return null;
    if (!restart && previewId === r.id && (!trackKey || previewTrackKey === trackKey)) {
      await stopListen();
      return false;
    }
    previewBusy = true;
    pendingId = r.id;
    pendingTrackKey = key;
    const token = ++previewEpoch;
    try {
      await act('preview', { id: r.id, trackKey: key });
      played = { id: r.id, trackKey: key };
      if (token !== previewEpoch) {
        // A newer clip plays over this one by itself; only Stop needs it ended.
        if (stopEpoch === previewEpoch) await invoke('library_transport', { action: { kind: 'return' } });
        return null;
      }
      previewId = r.id;
      previewTrackKey = key;
      onplay();
      return true;
    } catch (e) {
      if (token !== previewEpoch) return null;
      failure(e);
      // The clip this click replaced may have started before it failed: show that one as playing.
      const last = played;
      if (last && last.id !== previewId) {
        const state = await invoke<Session>('library_player').catch(() => null);
        if (state?.preview && token === previewEpoch) {
          previewId = last.id;
          previewTrackKey = last.trackKey;
        }
      }
      return false;
    } finally {
      if (token === previewEpoch) {
        previewBusy = false;
        pendingId = null;
        pendingTrackKey = null;
      }
    }
  }
  /** The release panel switched this record's preview source: show it and play the new clip. */
  async function changeSource(id: string, catalog: RecordRow['catalog']) {
    records = records.map((r) => (r.id === id ? { ...r, catalog } : r));
    const r = records.find((x) => x.id === id);
    if (r) await preview(r, undefined, false, true);
  }
  async function listen(at = 0) {
    const clips = visible.filter(playable);
    if (!listening || at >= clips.length) {
      await stopListen();
      return;
    }
    const reveal = inspectId === null || inspectId === focusId;
    focusId = clips[at].id;
    if (previewId !== focusId && (await preview(clips[at], undefined, reveal)) === false) listening = false;
  }
  async function openListen() {
    listening = true;
    inspectId = null;
    await listen(0);
  }
  async function stepListen(delta: number, finish = false) {
    const clips = visible.filter(playable),
      at = clips.findIndex((r) => r.id === focusId) + delta;
    if (at >= 0 && at < clips.length) await listen(at);
    else if (finish) await stopListen();
  }
  /** Player bar Next/Previous during a preview: the adjacent playable clip in the visible list. */
  async function stepPreview(delta: 1 | -1) {
    if (listening) return stepListen(delta, delta > 0);
    // From the clip still loading, so pressing Next twice moves two clips on.
    const current = pendingId ?? previewId;
    if (!current) return;
    const clips = visible.filter(playable),
      from = clips.findIndex((r) => r.id === current),
      target = from < 0 ? undefined : clips[from + delta];
    if (target) await preview(target, undefined, inspectId === null || inspectId === current);
  }
  $effect(() => {
    previewNav.step = stepPreview;
    return () => {
      if (previewNav.step === stepPreview) previewNav.step = null;
    };
  });
  async function stopListen() {
    const token = ++previewEpoch;
    stopEpoch = token;
    previewBusy = true;
    pendingId = null;
    pendingTrackKey = null;
    try {
      await act('cancelPreview');
      await invoke('library_transport', { action: { kind: 'return' } });
      if (token === previewEpoch) {
        listening = false;
        previewId = null;
        previewTrackKey = null;
        played = null;
      }
      onplay();
    } catch (e) {
      failure(e);
    } finally {
      if (token === previewEpoch) previewBusy = false;
    }
  }

  $effect(() => {
    applyAppearance();
  });
  $effect(() => {
    if (!notice) return;
    const shown = notice;
    const t = setTimeout(() => {
      if (notice === shown) {
        notice = '';
        undo = '';
      }
    }, 5000);
    return () => clearTimeout(t);
  });
  const listenRecord = $derived(listening ? records.find((r) => r.id === focusId) : undefined);
  async function skipFocused() {
    const r = listenRecord;
    if (!r) return;
    const clips = visible.filter(playable),
      next = clips[clips.findIndex((c) => c.id === r.id) + 1];
    await shelve([r.id], 'rejected');
    if (next && listening) await listen(visible.filter(playable).findIndex((c) => c.id === next.id));
    else await stopListen();
  }
  function keys(e: KeyboardEvent) {
    if (tab !== 'discover' && tab !== 'wishlist') return;
    if (e.ctrlKey || e.metaKey || e.altKey || e.defaultPrevented) return;
    const t = e.target as HTMLElement | null;
    if (t?.closest('input,textarea,select,[contenteditable],dialog')) return;
    if (e.key === 'Escape' && (listening || previewId)) {
      e.preventDefault();
      void stopListen();
      return;
    }
    if (e.key === 'Escape' && inspectId) {
      e.preventDefault();
      closeInspector();
      return;
    }
    if (!listening) return;
    if (e.key === 'ArrowRight' || e.key === 'n') {
      e.preventDefault();
      void stepListen(1, true);
    } else if (e.key === 'ArrowLeft' || e.key === 'p') {
      e.preventDefault();
      void stepListen(-1);
    } else if (e.key === 'l' && listenRecord && !isOwned(listenRecord)) {
      e.preventDefault();
      void shelve([listenRecord.id], listenRecord.state === 'wish' ? 'available' : 'wish');
    } else if (e.key === 'x') {
      e.preventDefault();
      void skipFocused();
    }
  }
  $effect(() => {
    if (tab !== lastTab) {
      lastTab = tab;
      shelfEpoch++;
      error = '';
      if (tab !== 'discover') leaveSearch();
      if (tab === 'wishlist') {
        records = [];
        void shelf();
      } else if (tab === 'discover') {
        records = discoveryRecords;
        if (lane === 'following') void loadFeed();
        if (scopeChosen) void prepare();
      }
      if (tab !== 'discover' && tab !== 'wishlist' && (listening || previewId)) void stopListen();
    }
  });
  $effect(() => {
    const version = libraryVersion;
    if (version > 0)
      untrack(() => {
        if (tab === 'wishlist') {
          shelfOffset = 0;
          void shelf();
        } else if (tab === 'discover' && scopeChosen && providerReady) void prepare();
      });
  });
  onMount(() => {
    active = true;
    void status(true);
    void genrePage();
    void loadFollowing();
    const timer = setInterval(() => !document.hidden && void status(), 1000);
    return () => {
      active = false;
      contextEpoch++;
      clearInterval(timer);
      clearTimeout(prepareTimer);
      clearTimeout(preferenceTimer);
    };
  });
</script>

<svelte:window onkeydown={keys} />
<div class="discovery-shell" class:inspecting={!!inspectorRecord}>
  <section class="discovery" aria-label={tab}>
    <header hidden={tab === 'discover'}>
      <h1>{tab === 'wishlist' ? 'Your Wishlist' : 'Discover'}</h1>
    </header>
    <ErrorBanner
      {error}
      help={errorHelp}
      hidden={settingsOpen}
      actions={tab === 'discover'}
      busy={preparing || generationBusy}
      {motion}
      ondismiss={() => (error = '')}
      onretry={retry}
      onconfigure={configure}
      {onactivity}
    />
    {#if tab === 'discover'}
      <section class="discover-start" aria-label="Discovery collection">
        <DiscoverySearch
          {mode}
          bind:memory
          bind:query
          {searchMode}
          {searchBusy}
          {generationBusy}
          {preparing}
          {starting}
          {providerReady}
          {memoryRun}
          hasReview={!!review}
          recordCount={records.length}
          {hits}
          {albumMatches}
          {pick}
          {pickLabel}
          {counts}
          {kind}
          {typeTotal}
          onsubmit={submitSearch}
          onclear={clearSearch}
          oncancel={cancelGeneration}
          onmore={() => generate(true)}
          onsource={setSource}
          onartist={(id, type) => openArtist(id, undefined, type)}
          onalbums={openAlbums}
          {followed}
          singles={followedSingles}
          {followNew}
          onfollow={setFollow}
          onsingles={setSingles}
          {motion}
        />
        {#if mode === 'following'}<FollowingPanel
            artists={feedArtists}
            loaded={feedLoaded}
            busy={searchBusy}
            checking={feedChecking}
            releases={records.length}
            fresh={feedFresh.length}
            {motion}
            oncheck={() => loadFeed(true)}
            onartist={openFollowed}
            onunfollow={(a) => setFollow(a.id, a.name, false)}
            {autoWish}
            {suggestions}
            onautowish={setAutoWish}
            onsuggest={loadSuggestions}
            onfollowname={followName}
          />{/if}
        {#if mode === 'taste'}
          <DiscoveryTuning
            {reference}
            {scopeChoice}
            scopeLabel={scopeMode === 'genre' ? genre : scopeLabelFor(review?.label)}
            {roots}
            {distance}
            {want}
            {likedOnly}
            bind:direction
            bind:count
            bind:country
            {provider}
            {youtube}
            {youtubeReady}
            {canGenerate}
            {generationBusy}
            hasRecords={aiRecords.length > 0}
            {motion}
            onclearreference={() => {
              reference = null;
              scopeChanged();
            }}
            onchoose={chooseScope}
            ondistance={setDistance}
            onwant={setWant}
            onliked={(on) => {
              likedOnly = on;
              tuningChanged();
            }}
            ontune={tuningChanged}
            ongenerate={() => generate(aiRecords.length > 0)}
            oncancel={cancelGeneration}
            onregion={regionChanged}
            onprovider={(next) => {
              provider = next;
              setConfig();
            }}
            onyoutube={setYoutube}
            oninstallytdlp={installYtDlp}
            onconfigure={configure}
            {onactivity}
          />
        {/if}
        <ProviderGate
          show={mode === 'ask' || mode === 'taste'}
          {configReady}
          {providerReady}
          {motion}
          onsetup={configure}
        />
        {#if mode === 'taste' && review && contextPage}
          <AlbumContext
            {review}
            page={contextPage}
            offset={contextOffset}
            loading={contextLoading}
            busy={generationBusy || preparing}
            label={reference ? reference.label : scopeMode === 'genre' ? genre : scopeLabelFor(review.label)}
            {providerLabel}
            {likedOnly}
            {count}
            {distance}
            {motion}
            onpage={contextAt}
            onrefresh={prepare}
          />
        {:else if mode === 'taste' && preparing}<p class="context-progress dsc" role="status">
            <span class="spinner" aria-hidden="true"></span>{likedOnly || (scopeMode === 'playlist' && !reference)
              ? 'Reading your tracks…'
              : 'Reading your albums…'}
          </p>{/if}
        <DiscoveryEmpty
          kind={emptyKind}
          {genres}
          {motion}
          onlibrary={() => setSource('taste')}
          onscope={chooseScope}
          onexample={(text) => {
            memory = text;
            void findByMemory();
          }}
        />
      </section>
    {:else if tab === 'wishlist'}
      <WishlistFilters
        bind:shelfState
        bind:group
        selected={selected.length}
        onchange={() => void shelf()}
        onreset={() => (shelfOffset = 0)}
        onbulk={() => shelve(selected, shelfState === 'rejected' ? 'available' : 'removed')}
        onexport={exportShelf}
      />
    {/if}
    {#if tab === 'discover' || tab === 'wishlist'}
      <ResultToolbar
        hidden={tab === 'discover' && !records.length}
        label={`${records.length} ${tab === 'discover' ? (searchMode ? 'releases' : 'finds') : 'records'}`}
        bind:withPreviews
        {listening}
        canListen={visible.some(playable) && !previewBusy}
        returnable={!!previewId}
        onlisten={openListen}
        onstop={stopListen}
      />
      {#if records.length && (catalogBusy || catalogDone)}<CatalogProgress
          {records}
          busy={catalogBusy}
          job={catalogJob}
          {playable}
        />{/if}
      <div class="discovery-workspace" class:with-inspector={!!inspectorRecord}>
        {#if trackList}<TrackFinds
            records={visible}
            loading={generationBusy ? Math.min(count, 12) : 0}
            {previewId}
            {pendingId}
            {inspectId}
            {motion}
            {playable}
            checking={checkingNow}
            lookup={lookupState}
            retrying={retryMode}
            owned={isOwned}
            album={albumOf}
            onpreview={(r) => preview(r, undefined, false)}
            oninspect={(r, e) => inspectRelease(r.id, e)}
            onretry={(r) => retryCatalog(r.id)}
            onshelve={(r, state) => shelve([r.id], state)}
          />{:else}<div class="records-grid">
            {#if tab === 'discover' && ((generationBusy && !searchMode) || searchBusy) && !records.length}{#each Array.from({ length: Math.min(count, 12) }, (_, i) => i) as i (i)}<div
                  class="ghost"
                  style={`animation-delay:${i * 60}ms`}
                  aria-hidden="true"
                >
                  <div></div>
                  <span></span><span></span>
                </div>{/each}{/if}
            {#each visible as r, i (r.id)}
              <div
                class="record-slot"
                in:fly={{ y: 14, duration: 320 * motion, delay: Math.min(i, 12) * 40 * motion }}
                animate:flip={{ duration: 240 * motion }}
              >
                <RecordCard
                  record={r}
                  shelf={tab === 'wishlist'}
                  shelfLabel={group === 'genre' ? r.candidate.genre : r.scopeLabel}
                  selected={selected.includes(r.id)}
                  inspected={inspectId === r.id}
                  playing={previewId === r.id}
                  pending={pendingId === r.id}
                  owned={isOwned(r)}
                  fresh={mode === 'following' && feedFresh.includes(r.id)}
                  upcoming={mode === 'following' ? feedUpcoming[r.id] : undefined}
                  playable={playable(r)}
                  checking={checkingNow(r)}
                  lookup={lookupState(r)}
                  retrying={retryMode(r)}
                  source={source(r)}
                  connection={connection(r)}
                  album={albumOf(r)}
                  canExplain={!!review && !generationBusy}
                  {motion}
                  onselect={(on) => (selected = on ? [...selected, r.id] : selected.filter((id) => id !== r.id))}
                  oninspect={(e) => inspectRelease(r.id, e)}
                  onpreview={() => preview(r, undefined, false)}
                  onretry={() => retryCatalog(r.id)}
                  onshelve={(state) => shelve([r.id], state)}
                  onexplain={() => explain(r)}
                />
              </div>
            {/each}
          </div>{/if}
      </div>
      {#if !visible.length && !(mode === 'following' && !records.length) && (tab === 'wishlist' || records.length > 0 || (searchMode && !searchBusy) || generationJob?.state === 'success')}<p
          class="empty"
          in:fade={{ duration: 200 * motion }}
        >
          {records.length
            ? memoryRun && !withPreviews
              ? 'The catalog could not confirm any of these tracks. Try describing it another way.'
              : 'No playable finds yet. Turn off the headphones filter to see all.'
            : searchMode
              ? 'No releases listed for this search.'
              : tab === 'wishlist'
                ? 'No records on this shelf.'
                : 'No new records this time. Try another direction.'}
        </p>{/if}
      {#if tab === 'wishlist'}<WishlistPager
          total={shelfTotal}
          offset={shelfOffset}
          pageSize={50}
          onpage={(next) => {
            shelfOffset = next;
            void shelf();
          }}
        />{/if}
      {#if listenRecord}<ListenBar
          record={listenRecord}
          source={source(listenRecord)}
          owned={isOwned(listenRecord)}
          {motion}
          onprevious={() => stepListen(-1)}
          onstop={stopListen}
          onnext={() => stepListen(1, true)}
          onsave={() => shelve([listenRecord!.id], listenRecord!.state === 'wish' ? 'available' : 'wish')}
          onskip={skipFocused}
        />{/if}
    {/if}
    <ShelfNotice
      {notice}
      hidden={settingsOpen}
      canUndo={!!undo && (tab === 'discover' || tab === 'wishlist')}
      {motion}
      onundo={undoShelf}
    />
  </section>
  {#if inspectorRecord}{#key inspectorRecord.id}<ReleaseInspector
        record={inspectorRecord}
        {roots}
        {previewId}
        {previewTrackKey}
        playable={playable(inspectorRecord)}
        source={source(inspectorRecord)}
        onpreview={preview}
        onsource={changeSource}
        onclose={closeInspector}
        {onrun}
        onprograms={() => {
          settingsSection = 'programs';
          settingsOpen = true;
        }}
        onsave={() => shelve([inspectorRecord!.id], inspectorRecord!.state === 'wish' ? 'available' : 'wish')}
      />{/key}{/if}
</div>

<SettingsDialog
  bind:open={settingsOpen}
  bind:section={settingsSection}
  bind:error
  bind:notice
  {errorHelp}
  {roots}
  {playbackSettings}
  {librarySettings}
  {providerSettings}
  onerror={(e) => failure(e)}
/>

{#snippet providerSettings()}
  <ProviderSettings
    bind:provider
    bind:model
    bind:ollamaUrl
    bind:key
    bind:dirty={configDirty}
    {configs}
    {jobs}
    onprovider={setConfig}
    onsaved={() => {
      if (scopeChosen) void prepare();
    }}
    refresh={() => status()}
    onnotice={(text) => (notice = text)}
    onerror={(e) => failure(e)}
  />
  <PromptSettings onnotice={(text) => (notice = text)} onerror={(e) => failure(e)} />
{/snippet}

<style>
  .discovery {
    overflow: auto;
    min-height: 0;
    flex: 1;
    padding: 18px 22px;
    color: var(--ink);
    position: relative;
  }
  h1 {
    font-size: 26px;
    font-weight: 450;
    letter-spacing: -0.5px;
    margin: 8px 0;
  }
  header[hidden] {
    display: none;
  }
  .discover-start {
    margin: 0 0 18px;
    position: relative;
  }
  .empty {
    padding: 40px 10px;
    color: var(--muted);
    font-size: 13px;
    text-align: center;
  }
  .context-progress {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--muted);
    margin: 12px 0 0;
    font-size: 11px;
  }

  /* Cards */
  .records-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 172px), 1fr));
    gap: 26px 20px;
  }
  .record-slot {
    min-width: 0;
  }
  .ghost {
    animation: breathe 1.4s ease-in-out infinite both;
  }
  .ghost div {
    aspect-ratio: 1;
    border-radius: 8px;
    background: var(--panel);
  }
  .ghost span {
    display: block;
    height: 9px;
    border-radius: 5px;
    background: var(--panel);
    margin-top: 12px;
    width: 75%;
  }
  .ghost span + span {
    width: 45%;
    margin-top: 7px;
  }
  @keyframes breathe {
    0%,
    100% {
      opacity: 0.45;
    }
    50% {
      opacity: 1;
    }
  }
  /* The grid page and the release panel sit side by side, each scrolling on its own. */
  .discovery-shell {
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 0;
    position: relative;
  }
  .discovery-workspace {
    min-width: 0;
  }
  .discovery-workspace.with-inspector .records-grid {
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 160px), 1fr));
  }
  @media (max-width: 760px) {
    .records-grid,
    .discovery-workspace.with-inspector .records-grid {
      grid-template-columns: repeat(auto-fill, minmax(min(100%, 140px), 1fr));
      gap: 20px 14px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .ghost {
      animation: none;
    }
  }
</style>
