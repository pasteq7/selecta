// Reactive state for the library window (browsing, playback, playlists, jobs, layout). Behaviour lives in the
// sibling modules, which read and write this single shared instance.
import {
  savedDescending,
  savedLastPlaylist,
  savedPlaylist,
  savedPlaylistGrid,
  savedPlaylistsScroll,
  savedSort,
  savedText,
  savedUnknownGenre,
  savedView,
} from '../savedState';
import {
  type Playlist,
  type SideKind,
  type Root,
  type View,
  type Sort,
  type Request,
  type Page,
  type Group,
  type DiscoveryReference,
  type Job,
  type Session,
  type Trace,
  type ViewMode,
  type Screen,
  type DiscoveryTab,
  type Filter,
} from '../types';

export type MenuItem = { label: string; run?: () => void; submenu?: MenuItem[]; danger?: boolean; separated?: boolean };

export type Source = { ids?: number[]; request?: Request };

class LibraryStore {
  viewMode = $state<ViewMode>('full');
  sidebarVisible = $state(localStorage.getItem('selecta.sidebarVisible') !== 'false');
  sidebarKind = $state<SideKind>(
    (['genre', 'artist', 'composer', 'conductor', 'album', 'track'] as const).find(
      (k) => k === localStorage.getItem('selecta.sidebarKind')
    ) ?? 'genre'
  );
  playlists = $state<Playlist[]>([]);
  playlistId = $state<number | null>(savedPlaylist);
  // Where the user was browsing before a playlist was opened. Leaving the playlist restores the view and
  // sort; the sidebar Categories tab restores all of it (filters and scroll position too).
  beforePlaylist: {
    view: View;
    sort: Sort;
    descending: boolean;
    search: string;
    genre: string;
    unknownGenre: boolean;
    artist: string;
    composer: string;
    conductor: string;
    yearFrom: string;
    yearTo: string;
    minRating: number;
    rootId: number | null;
    missingArtwork: boolean;
    quality: string;
    albumKey: string;
    albumLabel: string;
    offset: number;
    scroll: number;
  } | null = null;
  // What the Playlists tab returns to: the grid (true), or the last opened playlist (false), where it was left.
  playlistGrid = savedPlaylistGrid;
  lastPlaylistId: number | null = savedLastPlaylist;
  // Scroll position of the Playlists grid, kept while another tab replaces it and between launches.
  playlistsScroll = savedPlaylistsScroll;
  albumKey = $state('');
  // Mood mix dialog: a preselected source (playlist, genre, artist) and/or a track to build around.
  // The mood mix last played from the dialog. The queue shows its name and a Save button while
  // the playing track belongs to it; `name` is the save name, `request` its rules.
  queueMix = $state<{
    title: string;
    name: string;
    ids: number[];
    request: Record<string, unknown>;
    saved: boolean;
  } | null>(null);
  mixDialog = $state<{ context: { label: string; filter: Partial<Filter> } | null; seed?: number } | null>(null);
  /** Smart playlist editor; `playlist` set when editing an existing one. */
  smartDialog = $state<{ playlist: Playlist | null } | null>(null);
  playlistDialog = $state<{
    mode: 'create' | 'rename' | 'delete';
    playlist?: Playlist;
    source?: { ids?: number[]; request?: Request };
  } | null>(null);
  sidebarWidth = $state(Math.max(160, Math.min(440, Number(localStorage.getItem('selecta.sidebarWidth')) || 230)));
  sidebarMaximum = $state(440);
  resizingSidebar = $state(false);
  discoveryVersion = $state(0);
  aiJobs = $state<import('../discovery').DiscoveryJob[]>([]);
  activityOpen = $state(false);
  activityCount = $state(0);
  requestedRun = $state<number | null>(null);
  queueOpen = $state(false);
  playerModes = $state<{ shuffled: boolean; repeat: Session['repeat'] }>({ shuffled: false, repeat: 'off' });
  sidebarButton = $state<HTMLElement>();
  unknownGenre = $state(savedUnknownGenre);
  genreNav = 0;
  genreFind = $state('');
  genreOffset = $state(0);
  genreMore = $state(false);
  genreToken = 0;
  artworkMode = $state<'artwork' | 'below' | 'overlay'>(
    localStorage.getItem('selecta.artworkMode') === 'artwork'
      ? 'artwork'
      : localStorage.getItem('selecta.artworkMode') === 'overlay'
        ? 'overlay'
        : 'below'
  );
  librarySearch = $state<HTMLInputElement>();
  coverSize = $state(Number(localStorage.getItem('selecta.coverSize')) || 130);
  artworkRadius = $state(Math.max(0, Math.min(50, Number(localStorage.getItem('selecta.artworkRadius') ?? 3) || 0)));
  collectionPadding = $state(
    Math.max(0, Math.min(32, Number(localStorage.getItem('selecta.collectionPadding') ?? 12) || 0))
  );
  roots = $state<Root[]>([]);
  page = $state<Page | null>(null);
  view = $state<View>(savedView);
  editing = $state<number | null>(null);
  // Track details opened from "Show lyrics": the Lyrics section starts open.
  editingLyrics = $state(false);
  followRequest = 0;
  activeNavigation = 0;
  editingAlbum = $state<Group | null>(null);
  matchingAlbum = $state<Group | null>(null);
  duplicatesOpen = $state(false);
  splitAlbumsOpen = $state(false);
  context = $state<{ x: number; y: number; title: string; actions: MenuItem[]; origin: HTMLElement } | null>(null);
  discoveryReference = $state<DiscoveryReference | null>(null);
  artworkAlbum = $state<Group | null>(null);
  missingArtwork = $state(false);
  quality = $state('');
  navigating = $state(false);
  liking = 0;
  albumLabel = $state('');
  genreTimer: ReturnType<typeof setTimeout> | undefined;
  // Automatic follow leaves the reader alone while they scroll the collection (wheel, touch, scrollbar, paging keys); clicks still follow; the next track change re-checks.
  lastBrowse = 0;
  // Collection scroll kept while another tab replaces the Library, so returning lands where it left off.
  libraryScroll = 0;
  screen = $state<Screen>('library');
  discoveryTab = $state<DiscoveryTab>('discover');
  settingsOpen = $state(false);
  transferTab = $state<import('../transfers').TransferTab>('imports');
  rootId = $state<number | null>(null);
  search = $state('');
  genre = $state(savedText('genre'));
  artist = $state(savedText('artist'));
  composer = $state(savedText('composer'));
  conductor = $state(savedText('conductor'));
  yearFrom = $state('');
  yearTo = $state('');
  minRating = $state(0);
  genres = $state<string[]>([]);
  artists = $state<string[]>([]);
  sort = $state<Sort>(savedSort);
  descending = $state(savedDescending);
  offset = $state(0);
  loading = $state(true);
  error = $state('');
  notice = $state('');
  job = $state<Job | null>(null);
  busy = $state('');
  // The harness playback regression check is running; the player bar stays hands-off meanwhile.
  checkingPlayback = $state(false);
  // Genre whose playback is starting (null = all genres); undefined when none. Shown as a spinner on its Play button.
  startingGenre = $state<string | null | undefined>(undefined);
  currentId = $state<number | null>(null);
  playerToken = $state(0);
  profile = $state('');
  expanded = $state<string | null>(null);
  inline = $state<Page | null>(null);
  // The Recent tab keeps its own albums and expanded tracks; it registers them here for the context menu.
  recent: { groups: Group[]; inline: Page | null; expand: (g: Group) => void } | null = null;
  inlineOffset = $state(0);
  inlineLoading = $state(false);
  inlineError = $state('');
  recursive = $state(false);
  traces = $state<Trace[]>([]);
  measuring = $state(false);
  foundationReport = $state<unknown>(null);
  browseEpoch = 0;
  requestId = 0;
  inlineRequest = 0;
  debounce: ReturnType<typeof setTimeout> | undefined;
  active = true;
  pollInFlight = false;
  synchronizing = false;
  finishedJob = 0;
  // The Browse rail belongs to the library; an open playlist gets the full width.
  showSidebar = $derived(this.sidebarVisible && this.screen === 'library' && this.playlistId === null);
  openPlaylistRecord = $derived(this.playlists.find((p) => p.id === this.playlistId));
  running = $derived(this.job?.state === 'running');
  verifying = $derived(this.running && this.job?.kind === 'verify');
  // A one-off job or library verification owns the app; actions that would race it are disabled.
  locked = $derived(!!this.busy || this.verifying);
  totalTracks = $derived(this.roots.reduce((sum, root) => sum + root.tracks, 0));
  selectedRoot = $derived(this.roots.find((root) => root.id === this.rootId));
  filtered = $derived(
    !!(
      this.search ||
      this.genre ||
      this.unknownGenre ||
      this.artist ||
      this.composer ||
      this.conductor ||
      this.yearFrom ||
      this.yearTo ||
      this.minRating > 0 ||
      this.rootId !== null ||
      this.missingArtwork ||
      !!this.quality ||
      this.playlistId !== null ||
      !!this.albumKey
    )
  );
  movingWindow = $state(false);
  // A far reveal is fading the list through; album bands open without their slide.
  jumping = $state(false);
  // Whether playback follow (or shuffle) is on, for the now-playing pill.
  following = $state(false);
  followShuffled = false;
  loadingWindow = $state(false);
  windowError = $state('');
  windowGeneration = 0;
  pumpWindow: (() => void) | undefined;
}

export const lib = new LibraryStore();
