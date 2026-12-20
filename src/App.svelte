<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import AlbumGrid from './AlbumGrid.svelte';
  import TrackTable from './TrackTable.svelte';
  import PlayerBar from './PlayerBar.svelte';
  import PlaybackSettings from './PlaybackSettings.svelte';
  import LibrarySettings from './LibrarySettings.svelte';
  import ContextMenu from './ContextMenu.svelte';
  import ArtworkPicker from './ArtworkPicker.svelte';
  import TrackDetails from './TrackDetails.svelte';
  import Duplicates from './Duplicates.svelte';
  import SplitAlbums from './SplitAlbums.svelte';
  import AlbumMetadata from './AlbumMetadata.svelte';
  import AlbumMatch from './AlbumMatch.svelte';
  import Transfers from './Transfers.svelte';
  import Discovery from './Discovery.svelte';
  import Sidebar from './Sidebar.svelte';
  import ViewPanel from './ViewPanel.svelte';
  import PlaylistDialog from './PlaylistDialog.svelte';
  import PlaylistMaker from './PlaylistMaker.svelte';
  import Recent from './Recent.svelte';
  import Stats from './Stats.svelte';
  import Phone from './Phone.svelte';
  import Recap, { type RecapPeriod } from './Recap.svelte';
  import TitleBar from './TitleBar.svelte';
  import StatusBanners from './StatusBanners.svelte';
  import Toasts from './Toasts.svelte';
  import { showToast } from './lib/toast.svelte';
  import { announceUpdates } from './lib/updates';
  import { badge, connected, phone, watchPhone } from './lib/phone.svelte';
  import PlaylistHeader from './PlaylistHeader.svelte';
  import CoverPicker from './CoverPicker.svelte';
  import { coverChoices, isSmart } from './lib/playlistCover.svelte';
  import { playlistMotif } from './lib/sleeve';
  import PlaylistsScreen from './PlaylistsScreen.svelte';
  import GroupList from './GroupList.svelte';
  import LibraryEmpty from './LibraryEmpty.svelte';
  import SidebarResizer from './SidebarResizer.svelte';
  import NowPill from './NowPill.svelte';
  import { message, type Filter, type Playlist } from './lib/types';
  import { lib, type MenuItem } from './lib/library/store.svelte';
  import {
    changeDirection,
    changeSort,
    clearFilter,
    clearFilters,
    findGenre,
    openDiscography,
    openSettings,
    playGenre,
    resetFocus,
    selectAlbum,
    selectArtist,
    setSidebar,
    setSidebarPosition,
    setView,
    toggleTheater,
    setViewMode,
    toggleLyrics,
    sideAll,
    showLibrary,
    sidePick,
    sidePlay,
    windowAction,
    setMissingArtwork,
    setQuality,
    playlistScrolled,
    rememberPlaylist,
    resumeLibrary,
    saveLibrary,
    savedLibraryPlace,
    savePlaylists,
  } from './lib/library/navigation';
  import {
    browsed,
    browsing,
    changed,
    expand,
    facets,
    favorited,
    genrePage,
    lazyCollection,
    load,
    playing,
    reveal,
    saved,
    scope,
    setColumns,
    toggle,
  } from './lib/library/browse';
  import { heldAnchor, restoreAnchor, spaces, type Anchor } from './lib/collectionSpace';
  import { glide } from './lib/collectionScroll';
  import { dragScroll } from './lib/dragScroll';
  import { enqueue, like, play, playFilter, playRecent, revealFolder } from './lib/library/playback';
  import { otherFilters, searchEverywhere, setSearch } from './lib/library/searchHelp';
  import { highlightSearch } from './lib/searchHighlight';
  import { LIBRARY_CHANGED, onPush, PLAYLISTS_DROPPED, PLAYLISTS_HELD, watchVisibility } from './lib/push';
  import { shareLook } from './lib/look';
  import { followThemeIcon } from './lib/taskbarIcon';
  import {
    addToPlaylist,
    saveLook,
    makePlain,
    refreshSmart,
    movePlaylistTrack,
    openPlaylist,
    allPlaylists,
    showPlaylists,
    resumePlaylist,
    refreshMix,
    refreshPlaylists,
    saveQueue,
    submitPlaylist,
  } from './lib/library/playlists';
  import { droppedPlaylists, exportPlaylist } from './lib/library/playlistFiles';
  import { openContext, shortcut } from './lib/library/menus';
  import {
    addRoot,
    cancelJob,
    poll,
    refreshRoots,
    resumeInterrupted,
    startJob,
    transferComplete,
  } from './lib/library/jobs';

  $effect(() => {
    try {
      localStorage.setItem('selecta.sidebarKind', lib.sidebarKind);
    } catch {}
  });

  $effect(() => {
    try {
      localStorage.setItem(
        'selecta.collection',
        JSON.stringify({
          genre: lib.genre,
          artist: lib.artist,
          composer: lib.composer,
          conductor: lib.conductor,
          view: lib.view,
          sort: lib.sort,
          descending: lib.descending,
          playlistId: lib.playlistId,
        })
      );
    } catch {}
  });

  // Filters, view, window and open album: saved as they change (scrolling saves on its own, debounced).
  // Not before the first load, so the saved place is not overwritten by the defaults it is about to replace.
  $effect(() => {
    if (lib.page) saveLibrary();
  });

  $effect(() => {
    if (!lib.notice) return;
    showToast(lib.notice, 'info');
    lib.notice = '';
  });

  $effect(() => {
    if (!lib.error) return;
    showToast(lib.error, 'warning');
    // Keep the error only when there is no library view to fall back on (initial load failure).
    if (lib.page) lib.error = '';
  });

  onMount(() => {
    lib.active = true;
    void (async () => {
      try {
        // Independent reads run together; the window is already showing the splash (main.ts).
        const [info] = await Promise.all([
          invoke<{ profile: string }>('foundation_info'),
          refreshRoots(),
          refreshPlaylists(),
        ]);
        lib.profile = info.profile;
        if (lib.playlistId !== null && !lib.playlists.some((p) => p.id === lib.playlistId)) {
          lib.playlistId = null;
          if (lib.sort === 'playlist') lib.sort = 'album';
        } else if (lib.playlistId === null && lib.sort === 'playlist') lib.sort = 'album';
        // Sidebar lists fill in when they arrive; the library view does not wait for them.
        void facets('genre');
        void facets('artist');
        // A playlist open at launch keeps the saved library behind it, for the Library tab.
        if (lib.playlistId !== null) lib.beforePlaylist = savedLibraryPlace();
        await Promise.all([lib.playlistId !== null ? resumePlaylist() : resumeLibrary(), poll()]);
        await resumeInterrupted();
      } catch (e) {
        lib.error = message(e);
        lib.loading = false;
      }
      await tick();
      await new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r())));
      document.getElementById('app')?.classList.add('ready');
      const splash = document.getElementById('splash');
      splash?.classList.add('gone');
      // Remove it once faded (0.35 s): a hidden splash would keep its record spinning,
      // and WebView2 repainting, for as long as the window is open.
      setTimeout(() => splash?.remove(), 600);
    })();
    // Rust pings on job progress and library changes while the window is visible (nothing while
    // hidden or minimized); showing the window reads once to catch up.
    const unwatch = watchVisibility();
    const unlook = shareLook();
    const unicon = followThemeIcon();
    const unupdates = announceUpdates();
    const unpush = onPush(LIBRARY_CHANGED, () => void poll());
    const unheld = onPush<boolean>(PLAYLISTS_HELD, (held) => (lib.playlistsHeld = held));
    const undropped = onPush(PLAYLISTS_DROPPED, droppedPlaylists);
    const unphone = watchPhone();
    const shown = () => !document.hidden && void poll();
    document.addEventListener('visibilitychange', shown);
    // Closing the window: keep exactly where the open playlist is for the next launch.
    const leaving = () => {
      if (lib.playlistId !== null) rememberPlaylist();
      else savePlaylists();
      saveLibrary();
    };
    window.addEventListener('pagehide', leaving);
    const browseEvents = ['wheel', 'pointerdown', 'keydown', 'touchstart'] as const;
    for (const name of browseEvents) window.addEventListener(name, browsing, { passive: true, capture: true });
    const unlistenView = listen('global-hotkey-toggle-theater', toggleTheater).catch(() => undefined);
    const unlistenLyrics = listen('global-hotkey-toggle-lyrics', toggleLyrics).catch(() => undefined);
    return () => {
      void unlistenView.then((off) => off?.());
      void unlistenLyrics.then((off) => off?.());
      lib.active = false;
      unwatch();
      unlook();
      unicon();
      unupdates();
      unpush();
      unheld();
      undropped();
      unphone();
      document.removeEventListener('visibilitychange', shown);
      window.removeEventListener('pagehide', leaving);
      leaving();
      clearTimeout(lib.debounce);
      for (const name of browseEvents) window.removeEventListener(name, browsing, { capture: true });
    };
  });
  let recap = $state<RecapPeriod | null>(null);
  // Recap covers the window: a menu choice that moves elsewhere (Show artist, album or genre, Open discography)
  // closes it so the destination is in view. Playing from it does not.
  let recapPlace = '';
  $effect(() => {
    const place = [lib.screen, lib.artist, lib.albumKey, lib.genre, lib.unknownGenre, lib.composer, lib.conductor].join(
      '|'
    );
    if (place === recapPlace) return;
    recapPlace = place;
    untrack(() => (recap = null));
  });
  /** Opens a menu under a button, from its left or right edge. */
  function buttonMenu(title: string, actions: MenuItem[], origin: HTMLElement, edge: 'left' | 'right') {
    const box = origin.getBoundingClientRect();
    lib.context = { x: box[edge], y: box.bottom + 4, title, actions, origin };
  }
  // The playing album's open cover opens Theater, its cover growing from the one clicked.
  function openTheater(from: HTMLElement | null) {
    lib.queueOpen = false;
    setViewMode('theater', from);
  }
  let results = $state<HTMLElement>();
  // What the search finds, said short beside the field. The last count stays while the next one loads.
  let searchFound = $state('');
  $effect(() => {
    const page = lib.page;
    if (!lib.search.trim() || lib.screen !== 'library') return void (searchFound = '');
    if (lib.loading || !page) return;
    const n = (count: number, one: string) => `${count.toLocaleString()} ${count === 1 ? one : `${one}s`}`;
    const units = { albums: 'album', artists: 'artist', folders: 'folder', tracks: 'track' } as const;
    if (!page.total) searchFound = 'No matches';
    else if (lib.view === 'tracks') searchFound = n(page.total, 'track');
    else searchFound = `${n(page.matchingTracks, 'track')} · ${n(page.total, units[lib.view])}`;
  });
  /** Down from the search field: the first result takes the focus. */
  function focusResults() {
    const first = results?.querySelector<HTMLElement>('.album-cover, .group-open, .track-title');
    if (!first || lib.screen !== 'library') return false;
    first.focus();
    first.scrollIntoView({ block: 'nearest' });
    return true;
  }
  function playResults(queue: boolean) {
    if (lib.loading || !lib.page?.total) return;
    if (queue) void enqueue();
    else void play(false);
  }
  // Spacers for the rows outside the loaded window. Whatever changes the space above (another window, row height or
  // open album) leaves the row at the top of the screen where it was.
  const space = $derived(spaces());
  let held: Anchor | null = null;
  $effect.pre(() => {
    void space.above;
    held = untrack(() => (results && !glide.active ? heldAnchor(results, space.above) : null));
  });
  $effect(() => {
    void space.above;
    untrack(() => {
      if (results && held && !glide.active) restoreAnchor(results, held);
      held = null;
    });
  });
  const playTopTrack = (t: { id: number; title: string; albumKey: string | null }) =>
    t.albumKey && void playFilter({ group: { kind: 'album', key: t.albumKey } }, t.title, { startId: t.id });
  const saveTop = (ids: number[], name: string) =>
    void addToPlaylist(null, { ids }, `${name} · ${new Date().toLocaleDateString()}`);
</script>

{#if recap}{#key recap.kind + recap.key}<Recap
      period={recap}
      disabled={lib.locked}
      onclose={() => (recap = null)}
      onplaytrack={playTopTrack}
      onsave={saveTop}
    />{/key}{/if}
{#if lib.context}<ContextMenu
    x={lib.context.x}
    y={lib.context.y}
    title={lib.context.title}
    actions={lib.context.actions}
    onclose={(restore) => {
      const origin = lib.context?.origin;
      lib.context = null;
      if (restore) origin?.focus();
    }}
  />{/if}
{#if lib.maker}<PlaylistMaker
    start={lib.maker.start}
    menu={lib.maker.menu}
    playlist={lib.maker.playlist}
    onclose={() => (lib.maker = null)}
  />{/if}
{#if lib.coverPlaylist}{@const p = lib.coverPlaylist}<CoverPicker
    name={p.name}
    covers={p.covers ?? []}
    motif={playlistMotif(p)}
    smart={isSmart(p)}
    look={p.look ?? null}
    choices={() => coverChoices({ playlist: p.id })}
    onsave={(look) => {
      // Before closing: `p` follows coverPlaylist, so it is null after.
      void saveLook(p.id, look);
      lib.coverPlaylist = null;
    }}
    onclose={() => (lib.coverPlaylist = null)}
  />{/if}
{#if lib.playlistDialog}<PlaylistDialog
    mode={lib.playlistDialog.mode}
    name={lib.playlistDialog.playlist?.name ?? ''}
    count={lib.playlistDialog.playlist?.count ?? 0}
    onsubmit={(name) => void submitPlaylist(name)}
    oncancel={() => (lib.playlistDialog = null)}
  />{/if}
{#if lib.artworkAlbum}<ArtworkPicker
    album={lib.artworkAlbum}
    onclose={() => (lib.artworkAlbum = null)}
    onsaved={(note) => {
      lib.artworkAlbum = null;
      lib.playerToken++;
      void load(true, 'artwork selected');
      lib.notice = note || 'Artwork applied.';
    }}
  />{/if}
{#if lib.editing !== null}<TrackDetails
    id={lib.editing}
    showLyrics={lib.editingLyrics}
    onclose={() => ((lib.editing = null), (lib.editingLyrics = false))}
    onsaved={() => void saved()}
  />{/if}
{#if lib.duplicatesOpen}<Duplicates
    onclose={() => (lib.duplicatesOpen = false)}
    onplay={(t) => void playFilter({ group: { kind: 'album', key: t.albumKey } }, t.album, { startId: t.id })}
    onshow={(t) => {
      lib.duplicatesOpen = false;
      void reveal(t.id, true, true);
    }}
    onfolder={(id) => void revealFolder(id)}
  />{/if}
{#if lib.splitAlbumsOpen}<SplitAlbums
    onclose={() => (lib.splitAlbumsOpen = false)}
    onplay={(key, name) => void playFilter({ group: { kind: 'album', key } }, name)}
    onsaved={() => {
      lib.discoveryVersion++;
      void saved();
    }}
  />{/if}
{#if lib.matchingAlbum}<AlbumMatch
    album={lib.matchingAlbum}
    onclose={() => (lib.matchingAlbum = null)}
    onsaved={() => {
      lib.discoveryVersion++;
      void saved();
    }}
  />{/if}
{#if lib.editingAlbum}<AlbumMetadata
    album={lib.editingAlbum}
    onclose={() => (lib.editingAlbum = null)}
    onsaved={() => {
      lib.discoveryVersion++;
      void saved();
    }}
  />{/if}
<svelte:head><title>Selecta · Your collection</title></svelte:head>
<svelte:window onkeydown={shortcut} oncontextmenu={openContext} />
{#snippet viewPanel()}<ViewPanel
    bind:artworkMode={lib.artworkMode}
    bind:coverSize={lib.coverSize}
    bind:artworkRadius={lib.artworkRadius}
    bind:collectionPadding={lib.collectionPadding}
    bind:dragScroll={lib.dragScroll}
    bind:dragSensitivity={lib.dragSensitivity}
    bind:summary={lib.sidebarButton}
    view={lib.view}
    sort={lib.sort}
    descending={lib.descending}
    playlistOpen={lib.playlistId !== null}
    sidebarVisible={lib.sidebarVisible}
    sidebarPosition={lib.sidebarPosition}
    missingArtwork={lib.missingArtwork}
    quality={lib.quality}
    total={lib.playlistId === null && !lib.loading ? lib.page?.total : undefined}
    onview={setView}
    onsort={changeSort}
    onreverse={changeDirection}
    onsidebar={(visible) => void setSidebar(visible)}
    onsidebarposition={(position) => void setSidebarPosition(position)}
    onmissingartwork={setMissingArtwork}
    onquality={setQuality}
  />{/snippet}
<TitleBar
  bind:screen={lib.screen}
  bind:discoveryTab={lib.discoveryTab}
  followNew={lib.discoveryFollowNew}
  phone={!!(phone.status?.targets.length || phone.status?.locked.length)}
  phoneHere={connected()}
  phoneBadge={badge()}
  bind:search={lib.search}
  bind:activityOpen={lib.activityOpen}
  bind:librarySearch={lib.librarySearch}
  playlistOpen={lib.playlistId !== null}
  activities={lib.activityCount + lib.aiJobs.filter((j) => ['running', 'retrying'].includes(j.state)).length}
  found={searchFound}
  actionable={!!lib.page?.total && !lib.loading}
  onsearch={() => changed('search')}
  onresults={focusResults}
  onplayresults={playResults}
  onsettings={openSettings}
  onmini={() => void invoke('mini_player', { open: true }).catch((e) => (lib.error = message(e)))}
  onwindow={windowAction}
  onlibrary={() => void showLibrary()}
  onplaylists={showPlaylists}
  tools={lib.screen === 'library' && lib.playlistId === null ? viewPanel : undefined}
/>
<div
  class="app-shell"
  class:resizing-sidebar={lib.resizingSidebar}
  style:--artwork-radius={`${lib.artworkRadius}%`}
  style:--sidebar-width={`${Math.min(lib.sidebarWidth, lib.sidebarMaximum)}px`}
  class:no-sidebar={!lib.showSidebar}
  style:--sidebar-rows={Math.min(lib.sidebarRows, lib.sidebarRowsMaximum)}
  style:--sidebar-row-pitch={`${lib.sidebarRowPitch}px`}
  class:row-sidebar={lib.rowSidebar}
  class:many-rows={lib.rowSidebar && Math.min(lib.sidebarRows, lib.sidebarRowsMaximum) > 1}
  data-sidebar={lib.showSidebar ? lib.sidebarPosition : undefined}
>
  <aside class="genre-rail" hidden={!lib.showSidebar} aria-label="Library sidebar">
    <Sidebar
      horizontal={lib.rowSidebar}
      kind={lib.sidebarKind}
      genres={lib.genres}
      bind:genreFind={lib.genreFind}
      genreMore={lib.genreMore}
      genreOffset={lib.genreOffset}
      genre={lib.genre}
      unknownGenre={lib.unknownGenre}
      albumLabel={lib.albumLabel}
      artist={lib.artist}
      composer={lib.composer}
      conductor={lib.conductor}
      albumKey={lib.albumKey}
      currentId={lib.currentId}
      revision={lib.page?.revision}
      disabled={lib.locked}
      starting={lib.startingGenre}
      ongenrepage={genrePage}
      onfindgenre={findGenre}
      onpick={sidePick}
      onplay={sidePlay}
      onall={sideAll}
      onclear={clearFilter}
      onerror={(value) => (lib.error = value)}
      onkind={(kind) => (lib.sidebarKind = kind)}
    />
  </aside>
  {#if lib.rowSidebar}<SidebarResizer
      position={lib.sidebarPosition}
      bind:value={lib.sidebarRows}
      bind:maximum={lib.sidebarRowsMaximum}
      bind:resizing={lib.resizingSidebar}
      minimum={1}
      limit={(shell) => Math.min(4, 1 + Math.floor((shell.clientHeight - 300) / lib.sidebarRowPitch))}
      unit={lib.sidebarRowPitch}
      step={1}
      key="selecta.sidebarRows"
      text={(rows) => (rows === 1 ? '1 row' : `${rows} rows`)}
    />{:else if lib.showSidebar}<SidebarResizer
      position={lib.sidebarPosition}
      bind:value={lib.sidebarWidth}
      bind:maximum={lib.sidebarMaximum}
      bind:resizing={lib.resizingSidebar}
      minimum={160}
      limit={(shell) => Math.min(440, shell.clientWidth - 280)}
      step={10}
      key="selecta.sidebarWidth"
    />{/if}
  <main>
    <StatusBanners
      busy={lib.busy}
      quiet={lib.startingGenre !== undefined && lib.showSidebar && lib.sidebarKind === 'genre'}
      job={lib.job}
      running={lib.running}
      oncancel={cancelJob}
    />

    {#if lib.screen === 'library'}
      <div class="screen">
        {#if lib.playlistId !== null}<PlaylistHeader
            tools={viewPanel}
            name={lib.openPlaylistRecord?.name ?? 'Playlist'}
            total={lib.page?.total ?? lib.openPlaylistRecord?.count ?? 0}
            covers={lib.openPlaylistRecord?.covers}
            look={lib.openPlaylistRecord?.look}
            motif={playlistMotif(lib.openPlaylistRecord)}
            seconds={lib.search ? undefined : lib.openPlaylistRecord?.seconds}
            empty={!lib.page?.total}
            blocked={lib.locked}
            mix={!!lib.openPlaylistRecord?.mix}
            smart={!!lib.openPlaylistRecord?.smart}
            onedit={() => (lib.maker = { playlist: lib.openPlaylistRecord })}
            onrefresh={() => void (lib.openPlaylistRecord?.smart ? refreshSmart : refreshMix)(lib.playlistId as number)}
            onplain={() => lib.openPlaylistRecord && void makePlain(lib.openPlaylistRecord)}
            onplay={() => void playFilter({ playlistId: lib.playlistId }, lib.openPlaylistRecord?.name ?? 'Playlist')}
            onshuffle={() =>
              void playFilter({ playlistId: lib.playlistId }, lib.openPlaylistRecord?.name ?? 'Playlist', {
                shuffle: true,
              })}
            onexport={() => void exportPlaylist(lib.playlistId as number, lib.openPlaylistRecord?.name ?? 'Playlist')}
            onrename={() => (lib.playlistDialog = { mode: 'rename', playlist: lib.openPlaylistRecord })}
            oncover={() => (lib.coverPlaylist = lib.openPlaylistRecord ?? null)}
            onback={allPlaylists}
            ondelete={() => (lib.playlistDialog = { mode: 'delete', playlist: lib.openPlaylistRecord })}
            onmenu={(actions, origin, edge) =>
              buttonMenu(lib.openPlaylistRecord?.name ?? 'Playlist', actions, origin, edge)}
          />{/if}
        <section class="collection" aria-busy={lib.loading}>
          <div
            class="results"
            bind:this={results}
            use:highlightSearch={lib.search}
            class:loading={lib.loading}
            use:lazyCollection
            use:dragScroll={{
              enabled: lib.dragScroll && lib.playlistId === null,
              sensitivity: lib.dragSensitivity,
              ondrag: browsed,
            }}
            data-library-revision={lib.page?.revision}
            data-loaded-offset={lib.offset}
            data-loaded-count={lib.page ? (lib.view === 'tracks' ? lib.page.tracks.length : lib.page.groups.length) : 0}
          >
            <div
              class="collection-space"
              aria-hidden="true"
              data-view={lib.view}
              style:height={`${space.above}px`}
              style:--pitch={`${lib.pitch}px`}
              style:--columns={lib.columns}
              style:--gap={`${lib.collectionPadding}px`}
            ></div>
            <div class="collection-list">
              {#if lib.page && (lib.page.tracks.length || lib.page.groups.length)}
                {#if lib.view === 'tracks'}<TrackTable
                    tracks={lib.page.tracks}
                    currentId={lib.currentId}
                    onmove={lib.playlistId !== null &&
                    !lib.openPlaylistRecord?.smart &&
                    lib.sort === 'playlist' &&
                    !lib.descending
                      ? movePlaylistTrack
                      : undefined}
                    atEnd={lib.offset + lib.page.tracks.length >= lib.page.total}
                    numberFrom={lib.playlistId !== null && lib.sort === 'playlist' && !lib.descending
                      ? lib.offset
                      : undefined}
                    disabled={lib.locked || lib.loading}
                    onplay={(id) => play(false, id)}
                    onlike={like}
                    onedit={(id) => (lib.editing = id)}
                    onenqueue={(id) => enqueue(id)}
                  />
                {:else if lib.view === 'albums'}<AlbumGrid
                    padding={lib.collectionPadding}
                    movingWindow={lib.movingWindow || lib.jumping}
                    following={lib.jumping}
                    artworkMode={lib.artworkMode}
                    size={lib.coverSize}
                    groups={lib.page.groups}
                    expanded={lib.expanded}
                    inline={lib.inline}
                    loading={lib.inlineLoading}
                    error={lib.inlineError}
                    offset={lib.inlineOffset}
                    currentId={lib.currentId}
                    playingAlbum={lib.currentAlbum}
                    ontheater={openTheater}
                    disabled={lib.locked || lib.loading}
                    onexpand={(g, at = 0) => {
                      if (lib.expanded === g.key && at === 0 && !lib.inlineError) {
                        lib.expanded = null;
                        lib.inline = null;
                        lib.inlineRequest++;
                      } else void expand(g, at);
                    }}
                    onclose={() => {
                      lib.expanded = null;
                      lib.inline = null;
                      lib.inlineRequest++;
                    }}
                    onplay={(g, id) => play(false, id ?? null, scope(g))}
                    onlike={like}
                    onpage={(g, at) => expand(g, at)}
                    oncolumns={setColumns}
                  />
                {:else}<GroupList
                    groups={lib.page.groups}
                    view={lib.view}
                    expanded={lib.expanded}
                    inline={lib.inline}
                    inlineLoading={lib.inlineLoading}
                    inlineError={lib.inlineError}
                    inlineOffset={lib.inlineOffset}
                    bind:recursive={lib.recursive}
                    currentId={lib.currentId}
                    loading={lib.loading}
                    blocked={lib.locked}
                    ontoggle={toggle}
                    onexpand={(group, at) => expand(group, at)}
                    onplay={(shuffle, id, group) => play(shuffle, id, scope(group))}
                    onlike={like}
                    onedit={(id) => (lib.editing = id)}
                    onenqueue={(id) => enqueue(id)}
                  />{/if}
              {:else}<LibraryEmpty
                  loading={lib.loading}
                  error={lib.error}
                  hasRoots={lib.roots.length > 0}
                  emptyPlaylist={lib.playlistId !== null && !lib.search}
                  filtered={lib.filtered}
                  running={lib.running}
                  busy={!!lib.busy}
                  search={lib.search}
                  others={lib.search.trim() ? otherFilters() : []}
                  onsearch={setSearch}
                  oneverywhere={searchEverywhere}
                  oncatalog={openDiscography}
                  onretry={() => void load(true, 'retry')}
                  onaddroot={addRoot}
                  onclear={clearFilters}
                  onscan={() => startJob('scan')}
                />{/if}
            </div>
            <div
              class="collection-space below"
              aria-hidden="true"
              data-view={lib.view}
              style:height={`${space.below}px`}
              style:--pitch={`${lib.pitch}px`}
              style:--columns={lib.columns}
              style:--gap={`${lib.collectionPadding}px`}
            ></div>
            <div class="scroll-edge" aria-live="polite">
              {#if lib.windowError}<span role="alert">
                  {lib.windowError}
                </span><button onclick={() => void load(true, 'refresh changed collection')}>
                  Refresh collection
                </button>{/if}
            </div>
          </div>
          <NowPill scroller={results} />
        </section>
      </div>
    {:else if lib.screen === 'playlists'}
      <div class="screen">
        <PlaylistsScreen
          playlists={lib.playlists}
          size={lib.coverSize}
          scroll={lib.playlistsScroll}
          onscrolled={(top) => {
            lib.playlistsScroll = top;
            playlistScrolled();
          }}
          disabled={lib.locked}
          onopen={openPlaylist}
          onplay={(id) =>
            void playFilter({ playlistId: id }, lib.playlists.find((p) => p.id === id)?.name ?? 'Playlist')}
          onnew={() => (lib.playlistDialog = { mode: 'create' })}
          onmake={() => (lib.maker = {})}
          onmenu={(actions, origin) => buttonMenu('Playlists', actions, origin, 'right')}
        />
      </div>
    {:else if lib.screen === 'recent'}
      <div class="screen">
        <Recent
          size={lib.coverSize}
          padding={lib.collectionPadding}
          artworkMode={lib.artworkMode}
          revision={lib.page?.revision ?? null}
          disabled={lib.locked}
          currentId={lib.currentId}
          playingAlbum={lib.currentAlbum}
          ontheater={openTheater}
          onplay={(g, id) =>
            void playFilter({ group: { kind: 'album', key: g.key } }, g.label, { startId: id ?? null })}
          onlike={like}
          onrecap={(p) => (recap = p)}
          onplaylist={(list, id) => void playRecent(list, id)}
          onplayalbum={(key, label) => void playFilter({ group: { kind: 'album', key } }, label)}
        />
      </div>
    {:else if lib.screen === 'stats'}
      <div class="screen">
        <Stats
          revision={lib.playerToken}
          disabled={lib.locked}
          onartist={(name) => void selectArtist(name)}
          onalbum={(key, label) => void selectAlbum(key, label)}
          onplayalbum={(key, label) => void playFilter({ group: { kind: 'album', key } }, label)}
          onplayartist={(name) => void playFilter({ artist: name }, name)}
          onplaygenre={(name) => void playGenre(name)}
          onplaytrack={playTopTrack}
          onsave={saveTop}
          onrecap={(p) => (recap = p)}
        />
      </div>
    {:else if lib.screen === 'phone'}
      <div class="screen">
        <Phone />
      </div>
    {/if}
    <div class="discovery-host" class:inactive={lib.screen != 'discovery'}>
      <Discovery
        onactivity={() => {
          lib.activityOpen = true;
          lib.transferTab = 'ai';
        }}
        onjobs={(jobs) => (lib.aiJobs = jobs)}
        libraryVersion={lib.discoveryVersion}
        bind:reference={lib.discoveryReference}
        bind:artist={lib.discoveryArtist}
        bind:followNew={lib.discoveryFollowNew}
        shown={lib.screen === 'discovery'}
        bind:tab={lib.discoveryTab}
        bind:settingsOpen={lib.settingsOpen}
        bind:settingsSection={lib.settingsSection}
        roots={lib.roots}
        onplay={() => lib.playerToken++}
        {playbackSettings}
        {librarySettings}
        onrun={(id) => {
          lib.requestedRun = id;
        }}
      />
    </div>
  </main>
</div>
<Transfers
  aiJobs={lib.aiJobs}
  onaiclear={() => (lib.aiJobs = lib.aiJobs.filter((j) => ['running', 'retrying'].includes(j.state)))}
  bind:open={lib.activityOpen}
  bind:tab={lib.transferTab}
  roots={lib.roots}
  selectedRoot={lib.rootId}
  requestedRun={lib.requestedRun}
  onstatus={(count) => (lib.activityCount = count)}
  onprograms={() => {
    lib.settingsSection = 'programs';
    openSettings();
  }}
  oncomplete={transferComplete}
  onlibrary={(id) => {
    clearTimeout(lib.debounce);
    resetFocus();
    lib.rootId = id;
    lib.search = '';
    lib.genre = '';
    lib.unknownGenre = false;
    lib.artist = '';
    lib.composer = '';
    lib.conductor = '';
    lib.yearFrom = '';
    lib.yearTo = '';
    lib.minRating = 0;
    lib.missingArtwork = false;
    lib.quality = '';
    lib.view = 'albums';
    // Keeps the user's order, which is remembered between launches; only one the album grid lacks falls back.
    if (!['album', 'artist', 'year', 'added', 'path'].includes(lib.sort)) {
      lib.sort = 'album';
      lib.descending = false;
    }
    lib.screen = 'library';
    lib.activityOpen = false;
    void load(true, 'imported collection');
  }}
/>
{#snippet librarySettings()}<LibrarySettings
    roots={lib.roots}
    scanning={lib.running}
    busy={!!lib.busy}
    onadd={addRoot}
    onscan={(id) => void startJob('scan', id)}
    onchanged={() => void saved()}
    onduplicates={() => {
      lib.settingsOpen = false;
      lib.duplicatesOpen = true;
    }}
    onsplit={() => {
      lib.settingsOpen = false;
      lib.splitAlbumsOpen = true;
    }}
  />{/snippet}
{#snippet playbackSettings()}{#if lib.settingsOpen}<PlaybackSettings
      onerror={(value) => (lib.error = value)}
    />{/if}{/snippet}
<PlayerBar
  mix={lib.queueMix}
  onsavemix={() => void saveQueue()}
  onlike={like}
  onfavorite={() => void favorited()}
  bind:queueOpen={lib.queueOpen}
  bind:viewMode={lib.viewMode}
  bind:currentAlbum={lib.currentAlbum}
  onmodes={(value) => (lib.playerModes = value)}
  refreshToken={lib.playerToken}
  ontrack={playing}
  onedit={(id) => (lib.editing = id)}
  onerror={(value) => (lib.error = value)}
/>

{#if lib.playlistsHeld}<div class="held">Drop to import</div>{/if}
<Toasts />

<style>
  .held {
    position: fixed;
    inset: 0;
    z-index: 70;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--canvas) 88%, transparent);
    font-size: 22px;
    font-weight: 600;
    pointer-events: none;
  }
  .discovery-host {
    display: flex;
    min-height: 0;
    overflow: hidden;
  }
  /* Off-screen Discovery stays mounted (it owns appearance and provider state) and the Settings dialog lives in it. */
  .discovery-host.inactive {
    display: contents;
  }
  .discovery-host.inactive > :global(.discovery-shell) {
    display: none;
  }
  .screen,
  .discovery-host:not(.inactive) {
    animation: screen-in 240ms cubic-bezier(0.22, 0.8, 0.3, 1) both;
  }
  .screen {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    min-width: 0;
  }
  .discovery-host:not(.inactive) {
    flex: 1;
  }
  @keyframes screen-in {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .screen,
    .discovery-host:not(.inactive) {
      animation: none;
    }
  }
  .app-shell {
    /* Title bar (50 + 1 border) and fixed player bar (84 + 16 padding + 1 border) */
    height: calc(100vh / var(--font-scale, 1) - 152px);
    display: grid;
    grid-template-columns: 218px minmax(0, 1fr);
  }
  @media (max-width: 480px) {
    .app-shell {
      height: calc(100vh / var(--font-scale, 1) - 188px);
    }
  }
  aside {
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: 25px 18px 18px;
    background: var(--panel);
    border-right: 1px solid var(--panel);
    /* Never scroll sideways: the open category menu would otherwise add a horizontal bar. */
    overflow: hidden auto;
  }
  main {
    padding: 26px 28px 14px;
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
  }
  .collection {
    position: relative;
    border: 1px solid var(--line);
    border-radius: 9px;
    overflow: hidden;
    flex: 1;
    min-height: 190px;
    display: flex;
    flex-direction: column;
    background: var(--panel);
  }
  .results {
    /* Never scroll sideways: a card mid-animation on a track switch would otherwise flash a horizontal bar. */
    overflow: hidden auto;
    flex: 1;
    min-height: 0;
    transition: opacity 0.15s;
  }
  .results.loading {
    opacity: 0.6;
  }
  .results:global(.dragging),
  .results:global(.dragging) :global(*) {
    cursor: grabbing;
  }
  /* Rows not loaded yet: faint placeholders at the rows' own pitch, seen while a drag outruns the loading. */
  .collection-space {
    --placeholder: color-mix(in srgb, var(--ink) 5%, transparent);
    flex: none;
  }
  .collection-space:not([data-view='albums']) {
    background: linear-gradient(transparent calc(var(--pitch) - 1px), var(--line) 0) 0 0 / 100% var(--pitch);
  }
  .collection-space[data-view='albums'] {
    margin-inline: var(--gap);
    background: linear-gradient(var(--placeholder) calc(var(--pitch) - var(--gap)), transparent 0) 0 var(--gap) / 100%
      var(--pitch);
    mask: linear-gradient(to right, #000 calc(100% - var(--gap)), transparent 0) 0 0 /
      calc((100% + var(--gap)) / var(--columns)) 100%;
  }
  .collection-space.below[data-view='albums'] {
    background-position: 0 0;
  }
  .scroll-edge:has([role='alert']) {
    position: sticky;
    bottom: 0;
    background: var(--panel);
  }
  @media (max-width: 1050px) {
    .app-shell {
      grid-template-columns: 190px minmax(0, 1fr);
    }
    main {
      padding: 20px 18px 12px;
    }
    aside {
      padding: 22px 12px;
    }
  }
</style>
