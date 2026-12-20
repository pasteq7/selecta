// Reactive state for the library window (browsing, playback, playlists, jobs, layout). Behaviour lives in the
// sibling modules, which read and write this single shared instance.
import {
  savedDescending,
  savedLastPlaylist,
  savedPlaylist,
  savedPlaylistGrid,
  savedPlaylistOrder,
  savedPlaylistsScroll,
  savedSort,
  savedText,
  savedUnknownGenre,
  savedView,
  type LibraryPlace,
} from '../savedState';
import {
  type Playlist,
  type PlaylistTask,
  type SideKind,
  type Root,
  type View,
  type Sort,
  type Request,
  type Page,
  type Group,
  type Track,
  type DiscoveryReference,
  type Job,
  type Session,
  type ViewMode,
  type Screen,
  type DiscoveryTab,
} from '../types';
import type { Draft, Key, Recipe } from './recipe';
import type { Look } from '../playlistCover.svelte';

export type MenuItem = {
  label: string;
  run?: () => void;
  submenu?: MenuItem[];
  danger?: boolean;
  separated?: boolean;
  /** Shows a tick; read as the menu draws, so it can change while the menu is open. */
  checked?: () => boolean;
  /** One of several choices, of which one is checked. */
  radio?: boolean;
  /** Small title above this item, where a new group starts. */
  heading?: string;
};

export type Source = { ids?: number[]; request?: Request };

const sidebarPositions = ['left', 'right', 'top', 'bottom'] as const;
export type SidebarPosition = (typeof sidebarPositions)[number];

class LibraryStore {
  viewMode = $state<ViewMode>('full');
  sidebarVisible = $state(localStorage.getItem('selecta.sidebarVisible') !== 'false');
  /** Where the sidebar sits: a column beside the collection, or a bar above or below it. */
  sidebarPosition = $state<SidebarPosition>(
    sidebarPositions.find((p) => p === localStorage.getItem('selecta.sidebarPosition')) ?? 'left'
  );
  /** Star ratings in track rows, the Rate menu and the 0–5 keys; off by default, since likes cover most people. */
  starRatings = $state(localStorage.getItem('selecta.starRatings') === 'true');
  sidebarKind = $state<SideKind>(
    (['genre', 'artist', 'composer', 'conductor', 'album', 'track'] as const).find(
      (k) => k === localStorage.getItem('selecta.sidebarKind')
    ) ?? 'genre'
  );
  playlists = $state<Playlist[]>([]);
  playlistId = $state<number | null>(savedPlaylist);
  // Where the user was browsing before a playlist was opened. Leaving the playlist restores the view and
  // sort; the sidebar Categories tab restores all of it (filters and scroll position too).
  beforePlaylist: LibraryPlace | null = null;
  // What the Playlists tab returns to: the grid (true), or the last opened playlist (false), where it was left.
  playlistGrid = savedPlaylistGrid;
  lastPlaylistId: number | null = savedLastPlaylist;
  // Scroll position of the Playlists grid, kept while another tab replaces it and between launches.
  playlistsScroll = savedPlaylistsScroll;
  playlistOrder = $state(savedPlaylistOrder);
  playlistTask = $state<PlaylistTask | null>(null);
  /** Playlist files are being dragged over the window. */
  playlistsHeld = $state(false);
  albumKey = $state('');
  // What the playlist maker last played without saving it. The queue shows its title and a Save button while the
  // playing track belongs to it.
  queueMix = $state.raw<{ title: string; ids: number[]; recipe: Recipe; look: Look | null; saved: boolean } | null>(
    null
  );
  /** The playlist whose cover is being changed. */
  coverPlaylist = $state.raw<Playlist | null>(null);
  /** The playlist maker: what is already chosen, a filter that opens with it, or the saved playlist it edits. */
  maker = $state.raw<{ start?: Partial<Draft>; menu?: Key; playlist?: Playlist } | null>(null);
  playlistDialog = $state<{
    mode: 'create' | 'rename' | 'delete';
    playlist?: Playlist;
    source?: { ids?: number[]; request?: Request };
  } | null>(null);
  sidebarWidth = $state(Math.max(160, Math.min(440, Number(localStorage.getItem('selecta.sidebarWidth')) || 230)));
  sidebarMaximum = $state(440);
  /** Rows of names the top or bottom bar shows; with more than one the names wrap. */
  sidebarRows = $state(Math.max(1, Math.min(4, Math.round(Number(localStorage.getItem('selecta.sidebarRows'))) || 1)));
  sidebarRowsMaximum = $state(4);
  /** Height of one such row in CSS pixels: albums and songs have the artist under the name. */
  sidebarRowPitch = $derived(this.sidebarKind === 'album' || this.sidebarKind === 'track' ? 38 : 30);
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
  /** Dragging the collection with the mouse scrolls it (off unless chosen), and how far fast drags go (10–100%). */
  dragScroll = $state(localStorage.getItem('selecta.dragScroll') === 'true');
  dragSensitivity = $state(Math.max(10, Math.min(100, Number(localStorage.getItem('selecta.dragSensitivity')) || 100)));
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
  /** The playlists already holding the track whose menu was opened last, for the ticks in "Add to playlist ▸". */
  heldIn = $state<{ id: number; playlists: number[] } | null>(null);
  discoveryReference = $state<DiscoveryReference | null>(null);
  discoveryArtist = $state<string | null>(null);
  discoveryFollowNew = $state(0);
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
  settingsSection = $state('library');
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
  // Genre whose playback is starting (null = all genres); undefined when none. Shown as a spinner on its Play button.
  startingGenre = $state<string | null | undefined>(undefined);
  currentId = $state<number | null>(null);
  // Album of the playing track (null during a Discovery preview): its open cover opens Theater.
  currentAlbum = $state<string | null>(null);
  playerToken = $state(0);
  profile = $state('');
  expanded = $state<string | null>(null);
  inline = $state<Page | null>(null);
  // The Recent tab keeps its own albums and expanded tracks; it registers them here for the context menu
  // and so a like made anywhere can patch its expanded tracks.
  recent: {
    groups: Group[];
    inline: Page | null;
    expand: (g: Group) => void;
    patch: (track: Track) => void;
  } | null = null;
  inlineOffset = $state(0);
  inlineLoading = $state(false);
  inlineError = $state('');
  recursive = $state(false);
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
  rowSidebar = $derived(this.showSidebar && (this.sidebarPosition === 'top' || this.sidebarPosition === 'bottom'));
  openPlaylistRecord = $derived(this.playlists.find((p) => p.id === this.playlistId));
  running = $derived(this.job?.state === 'running');
  // A one-off job owns the app; actions that would race it are disabled.
  locked = $derived(!!this.busy);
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
  // The scroll area spans the whole collection (see ../collectionSpace): spacers stand in for the rows outside the
  // loaded window, sized from the measured row pitch and the album grid's column count.
  columns = $state(1);
  pitch = $state(0);
  // Pixels the space above the window gives up while the reader is scrolling, to hold the rows still without moving
  // the scroll position; zero at rest.
  spaceShift = $state(0);
  // An open album or group whose row has left the loaded window keeps its measured extra height in the spacers.
  reserved = $state.raw<{ key: string; index: number; extra: number } | null>(null);
}

export const lib = new LibraryStore();
