<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Thumbnail from './Thumbnail.svelte';
  import { menuUnder } from './lib/menuUnder';
  import { creditLine } from './lib/credits';
  import { likeFxBar } from './lib/likeFx';
  import Equalizer from './Equalizer.svelte';
  import SignalPath from './SignalPath.svelte';
  import Icon from './Icon.svelte';
  import ContextMenu from './ContextMenu.svelte';
  import QueuePanel from './QueuePanel.svelte';
  import Theater from './Theater.svelte';
  import { watchAlbumTheme } from './lib/albumTheme';
  import { duration, message, resolution, type Session, type QueuePage } from './lib/types';
  import type { Layout, Part, Zone } from './lib/barLayout';
  import { theaterMorph } from './lib/theaterMorph';
  import { prefetchArtwork } from './lib/thumbnails';
  import { previewNav } from './lib/previewNav.svelte';
  import Waveform from './Waveform.svelte';
  import { seekView, setSeekStyle } from './lib/seekStyle.svelte';
  import { artworkPalette, artworkTone } from './lib/palette';
  import { onPush, PLAYER_STATUS } from './lib/push';
  import { playhead } from './lib/playhead.svelte';
  import SeekBar from './SeekBar.svelte';
  let {
    refreshToken,
    ontrack,
    onerror,
    onedit,
    blocked = false,
    queueOpen = $bindable(false),
    viewMode = $bindable('full'),
    currentAlbum = $bindable(null),
    onmodes,
    onlike,
    onfavorite,
    mix = null,
    onsavemix,
  }: {
    mix?: { title: string; ids: number[]; saved: boolean } | null;
    onsavemix?: () => void;
    onfavorite: () => void;
    refreshToken: number;
    ontrack: (id: number | null, follow: boolean, shuffled: boolean, skipped: boolean) => void;
    onerror: (e: string) => void;
    onedit: (id: number) => void;
    blocked?: boolean;
    queueOpen?: boolean;
    viewMode?: 'full' | 'theater';
    /** Album key of the playing library track; null for a preview or nothing playing. */
    currentAlbum?: string | null;
    /** Resolves to false when the like could not be saved. */
    onlike: (id: number, liked: boolean) => Promise<boolean>;
    onmodes: (modes: { shuffled: boolean; repeat: Session['repeat'] }) => void;
  } = $props();
  // Customizable bar. Movable controls live in three zones (left of Play, right of Play, right edge)
  // and can be hidden; the rest only toggle. Edited in place in "edit mode", saved on Done. Theater follows it.
  const PARTS: { id: Part; label: string }[] = [
    { id: 'art', label: 'Album art' },
    { id: 'format', label: 'Format badge' },
    { id: 'like', label: 'Like' },
    { id: 'shuffle', label: 'Shuffle' },
    { id: 'likedOnly', label: 'Liked only' },
    { id: 'previous', label: 'Previous' },
    { id: 'next', label: 'Next' },
    { id: 'eq', label: 'Equalizer' },
    { id: 'repeat', label: 'Repeat' },
    { id: 'timeline', label: 'Seek bar' },
    { id: 'volume', label: 'Volume' },
    { id: 'theater', label: 'Theater' },
    { id: 'queue', label: 'Queue' },
  ];
  const ZONES: Zone[] = ['start', 'end', 'output'];
  const MOVABLE: Part[] = ['shuffle', 'likedOnly', 'previous', 'next', 'eq', 'repeat', 'volume', 'theater', 'queue'];
  const labelOf = (id: Part) => PARTS.find((p) => p.id === id)?.label ?? id;
  const defaultLayout = (hidden: Part[] = [], more = false): Layout => ({
    hidden,
    more,
    zones: {
      start: ['shuffle', 'likedOnly', 'previous'],
      end: ['next', 'eq', 'repeat'],
      output: ['volume', 'queue', 'theater'],
    },
  });
  function loadLayout(): Layout {
    try {
      const v = JSON.parse(localStorage.getItem('selecta.barLayout') ?? '{}');
      const all: Part[] = ZONES.flatMap((z) => (Array.isArray(v.zones?.[z]) ? v.zones[z] : []));
      const valid =
        all.length === MOVABLE.length && MOVABLE.every((m) => all.includes(m)) && new Set(all).size === all.length;
      const ids = PARTS.map((p) => p.id);
      const hidden: Part[] = Array.isArray(v.hidden) ? v.hidden.filter((h: Part) => ids.includes(h)) : [];
      return valid ? { hidden, zones: v.zones, more: v.more === true } : defaultLayout();
    } catch {
      return defaultLayout();
    }
  }
  let layout = $state(loadLayout());
  function saveLayout() {
    try {
      localStorage.setItem('selecta.barLayout', JSON.stringify(layout));
    } catch {
      /* storage unavailable: the layout lasts for this run */
    }
  }
  const shows = (id: Part) => !layout.hidden.includes(id);
  const visible = (z: Zone) => layout.zones[z].filter(shows);
  const zoneOf = (id: Part) => ZONES.find((z) => layout.zones[z].includes(id));
  function togglePart(id: Part) {
    layout.hidden = shows(id) ? [...layout.hidden, id] : layout.hidden.filter((h) => h !== id);
  }
  // Put `id` in `zone`, before the visible control `before` (or at the end).
  function moveTo(id: Part, zone: Zone, before: Part | null) {
    const zones = {} as Record<Zone, Part[]>;
    for (const z of ZONES) zones[z] = layout.zones[z].filter((p) => p !== id);
    const at = before ? zones[zone].indexOf(before) : -1;
    if (at < 0) zones[zone].push(id);
    else zones[zone].splice(at, 0, id);
    layout.zones = zones;
  }
  let editing = $state(false);
  let snapshot = '';
  let barMenu = $state<{ x: number; y: number } | null>(null);
  async function startEditing() {
    barMenu = null;
    queueOpen = false;
    snapshot = JSON.stringify(layout);
    editing = true;
    await tick();
    document.querySelector<HTMLElement>('.editbar .done')?.focus();
  }
  function finishEditing(save: boolean) {
    if (save) saveLayout();
    else layout = JSON.parse(snapshot);
    editing = false;
    drag = null;
    drop = null;
  }
  const MINIMAL: Part[] = ['format', 'shuffle', 'likedOnly', 'eq', 'repeat', 'theater'];
  function openBarMenu(event: MouseEvent) {
    // Track details keep their own menu.
    if (editing || (event.target instanceof Element && event.target.closest('[data-track-id],[data-side]'))) return;
    event.preventDefault();
    barMenu = { x: event.clientX, y: event.clientY };
  }
  // More tray (Minimal layout): one row of icons for every hidden control, Queue last beside the button.
  // Toggles keep the tray open so a few can be flipped in a row; anything that opens a view closes it.
  type MoreItem = {
    id: Part;
    icon: string;
    label: string;
    run: () => void;
    pressed?: boolean;
    disabled?: boolean;
    keep?: boolean;
    badge?: string;
  };
  let moreOpen = $state(false);
  let moreButton = $state<HTMLButtonElement>();
  let moreTray = $state<HTMLDivElement>();
  const moreItems = $derived.by(() => {
    const s = session;
    const off = dimmed || blocked || !!s?.preview;
    const all: MoreItem[] = [
      {
        id: 'like',
        icon: 'heart',
        label: s?.current?.favorite ? 'Unlike' : 'Like',
        pressed: !!s?.current?.favorite,
        disabled: blocked || !s?.current || s.preview,
        keep: true,
        run: () => void likeCurrent(),
      },
      {
        id: 'shuffle',
        icon: 'shuffle',
        label: 'Shuffle',
        pressed: !!s?.shuffled,
        disabled: off,
        keep: true,
        run: () => void transport('shuffle', { enabled: !session?.shuffled }),
      },
      {
        id: 'likedOnly',
        icon: 'liked-only',
        label: 'Liked only',
        pressed: !!s?.likedOnly,
        disabled: off,
        keep: true,
        run: () => void transport('likedOnly', { enabled: !session?.likedOnly }),
      },
      {
        id: 'previous',
        icon: 'previous',
        label: 'Previous',
        disabled: dimmed || blocked || (s?.preview ? !previewNav.step : !s?.selectionCount),
        keep: true,
        run: () => step(-1),
      },
      {
        id: 'next',
        icon: 'next',
        label: 'Next',
        disabled: dimmed || blocked || (s?.preview ? !previewNav.step : !s?.selectionCount),
        keep: true,
        run: () => step(1),
      },
      {
        id: 'repeat',
        icon: 'repeat',
        label: s?.repeat === 'one' ? 'Repeat one' : s?.repeat === 'all' ? 'Repeat all' : 'Repeat',
        pressed: !!s && s.repeat !== 'off',
        badge: s?.repeat === 'one' ? '1' : undefined,
        disabled: off,
        keep: true,
        run: () =>
          void transport('repeat', {
            mode: session?.repeat === 'off' ? 'all' : session?.repeat === 'all' ? 'one' : 'off',
          }),
      },
      {
        id: 'eq',
        icon: 'equalizer',
        label: 'Equalizer',
        pressed: !!s?.equalizerEnabled,
        disabled: blocked,
        run: () => {
          queueOpen = false;
          eqOpen = true;
        },
      },
      {
        id: 'format',
        icon: 'activity',
        label: formatLabel ? `Signal path · ${formatLabel}` : 'Signal path',
        disabled: blocked || !formatLabel || !!s?.preview,
        run: () => {
          queueOpen = false;
          signalOpen = true;
        },
      },
      {
        id: 'theater',
        icon: 'expand',
        label: 'Theater',
        run: () => {
          queueOpen = false;
          theaterMorph(true, () => (viewMode = 'theater'));
        },
      },
    ];
    return [
      ...all.filter((item) => !shows(item.id)),
      {
        id: 'queue',
        icon: 'queue',
        label: 'Queue',
        pressed: queueOpen,
        run: () => (queueOpen = !queueOpen),
      } satisfies MoreItem,
    ];
  });
  function chooseMore(item: MoreItem) {
    if (!item.keep) moreOpen = false;
    item.run();
  }
  async function openMore() {
    moreOpen = !moreOpen;
    if (!moreOpen) return;
    await tick();
    moreTray?.querySelector<HTMLButtonElement>('button:not(:disabled)')?.focus();
  }
  async function closeMore(refocus: boolean) {
    moreOpen = false;
    if (!refocus) return;
    await tick();
    moreButton?.focus();
  }
  function moreKey(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      void closeMore(true);
      return;
    }
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
    event.preventDefault();
    const buttons = Array.from(moreTray?.querySelectorAll<HTMLButtonElement>('button:not(:disabled)') ?? []);
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    const step = event.key === 'ArrowRight' ? 1 : -1;
    buttons[(at + step + buttons.length) % buttons.length]?.focus();
  }
  $effect(() => {
    if (!moreOpen) return;
    const outside = (event: PointerEvent) => {
      const target = event.target as Node;
      if (!moreTray?.contains(target) && !moreButton?.contains(target)) moreOpen = false;
    };
    document.addEventListener('pointerdown', outside, true);
    return () => document.removeEventListener('pointerdown', outside, true);
  });
  const barActions = $derived([
    { label: 'Customize control bar…', run: () => void startEditing() },
    {
      label: seekView.style === 'wave' ? 'Seek bar: use plain line' : 'Seek bar: show waveform',
      run: () => setSeekStyle(seekView.style === 'wave' ? 'line' : 'wave'),
    },
    {
      label: 'Reset to default',
      run: () => {
        layout = defaultLayout();
        saveLayout();
      },
    },
  ]);
  // Drag a control to another place (pointer), or move it with the arrow keys / hide it with Delete.
  let drag = $state<{ id: Part; x: number; y: number; moved: boolean } | null>(null);
  let drop = $state<{ zone: Zone; before: Part | null } | null>(null);
  function dragStart(event: PointerEvent, id: Part) {
    if (event.button !== 0 || (event.target instanceof Element && event.target.closest('.slot-x'))) return;
    drag = { id, x: event.clientX, y: event.clientY, moved: false };
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }
  function dragMove(event: PointerEvent) {
    if (!drag) return;
    if (!drag.moved && Math.hypot(event.clientX - drag.x, event.clientY - drag.y) < 5) return;
    drag.moved = true;
    const el = document.elementFromPoint(event.clientX, event.clientY)?.closest<HTMLElement>('[data-zone]');
    if (!el) {
      drop = null;
      return;
    }
    const before = Array.from(el.querySelectorAll<HTMLElement>(':scope > .slot'))
      .filter((slot) => slot.dataset.part !== drag!.id)
      .find((slot) => {
        const box = slot.getBoundingClientRect();
        return event.clientX < box.left + box.width / 2;
      })?.dataset.part as Part | undefined;
    drop = { zone: el.dataset.zone as Zone, before: before ?? null };
  }
  function dragEnd() {
    if (drag?.moved && drop) moveTo(drag.id, drop.zone, drop.before);
    drag = null;
    drop = null;
  }
  async function slotKey(event: KeyboardEvent, id: Part) {
    const zone = zoneOf(id);
    if (!zone || event.target !== event.currentTarget) return;
    if (event.key === 'Delete' || event.key === 'Backspace') {
      event.preventDefault();
      togglePart(id);
      return;
    }
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
    event.preventDefault();
    const list = visible(zone);
    const pos = list.indexOf(id);
    const zi = ZONES.indexOf(zone);
    if (event.key === 'ArrowLeft') {
      if (pos > 0) moveTo(id, zone, list[pos - 1]);
      else if (zi > 0) moveTo(id, ZONES[zi - 1], null);
    } else if (pos < list.length - 1) moveTo(id, zone, list[pos + 2] ?? null);
    else if (zi < ZONES.length - 1) moveTo(id, ZONES[zi + 1], visible(ZONES[zi + 1])[0] ?? null);
    await tick();
    document.querySelector<HTMLElement>(`.slot[data-part="${id}"]`)?.focus();
  }
  $effect(() => {
    if (viewMode === 'theater' && editing) finishEditing(false);
  });
  let queueButton = $state<HTMLButtonElement>();
  let expandButton = $state<HTMLButtonElement>();
  const wantQueue = $derived(queueOpen || viewMode === 'theater');
  let eqOpen = $state(false);
  let eqButton = $state<HTMLButtonElement>();
  let signalOpen = $state(false);
  let formatButton = $state<HTMLButtonElement>();
  let likeButton = $state<HTMLButtonElement>();
  let artButton = $state<HTMLButtonElement>();
  // "FLAC 24/96" for lossless/PCM, "MP3 320" for lossy (no bit depth); '' when nothing is known.
  const formatLabel = $derived.by(() => {
    const t = session?.current;
    if (!t) return '';
    const detail = t.bitDepth ? resolution(t) : t.bitrate ? String(t.bitrate) : '';
    return [t.format.toUpperCase(), detail].filter(Boolean).join(' ');
  });
  let volumeTarget = $state<number | null>(null);
  let volumeSending = false;
  let session = $state<Session | null>(null);
  const artistLine = $derived(session?.current ? creditLine(session.current.artist, session.current.albumArtist) : '');
  // The queue still is what the playlist maker played while its current track belongs to that and the queue
  // is at least as long (another selection that happens to contain the track is shorter).
  const mixActive = $derived(
    !!mix &&
      !!session?.current &&
      mix.ids.includes(session.current.id) &&
      (session.selectionCount ?? 0) >= mix.ids.length
  );
  let pending = $state(false);
  // Handlers already ignore clicks while a command runs; only dim the bar when one is slow,
  // so a normal Next/Previous doesn't flash every control. A skip fades out, opens the next
  // file and fades back in (~300-500 ms), so it gets a longer grace than other commands.
  let dimmed = $state(false);
  let dimAfter = 250;
  $effect(() => {
    if (!pending) {
      dimmed = false;
      return;
    }
    const timer = setTimeout(() => (dimmed = true), dimAfter);
    return () => clearTimeout(timer);
  });
  let queue = $state<QueuePage | null>(null);
  // Null: the page holding the playing track, until the reader turns a page.
  let queueOffset = $state<number | null>(null);
  let active = true;
  let inflight = false;
  let lastId: number | null = null;
  let lastFollow = false;
  let lastShuffled = false;
  let lastError = '';
  let queueRevision = -1;
  let lastModes = '';
  let lastFav: boolean | null = null;
  const likeReward = (id: number) => likeFxBar(id, likeButton, artButton?.firstElementChild as HTMLElement | null);
  // A like or unlike from this bar that no status update shows yet. Updates taken before it was saved still have the old
  // value; read as a change, an unlike looked like a new like and played the effect.
  let unseen: { id: number; fav: boolean; until: number } | null = null;
  async function likeCurrent() {
    const track = session?.current;
    if (!track) return;
    const fav = !track.favorite;
    const mine = (unseen = { id: track.id, fav, until: Infinity });
    lastFav = fav;
    if (fav) likeReward(track.id);
    const saved = await onlike(track.id, fav);
    // Kept a moment longer for an update already on its way; a failed save goes back to the old value at once.
    mine.until = saved ? Date.now() + 2000 : 0;
  }
  // A status update taken before a skip can arrive after the skip's reply; applied, it showed the old track again
  // and sent the collection back to it and forward once more.
  let order = 0;
  function apply(next: Session, skipped = false) {
    if (next.order < order) return;
    order = next.order;
    session = next;
    currentAlbum = next.preview ? null : (next.current?.albumKey ?? null);
    const id = next.current?.id ?? null;
    const sameTrack = id === lastId; // before lastId moves on: liking, not navigating to a liked track
    if (id !== lastId || next.follow !== lastFollow || next.shuffled !== lastShuffled) {
      lastId = id;
      lastFollow = next.follow;
      lastShuffled = next.shuffled;
      ontrack(id, next.follow && !next.preview, next.shuffled && !next.preview, skipped);
    }
    const fav = next.current && !next.preview ? next.current.favorite : null;
    const stale = unseen !== null && unseen.id === id && unseen.fav !== fav;
    if (!stale) unseen = null;
    if (!stale && fav !== null && lastFav !== null && fav !== lastFav && id === lastId) {
      onfavorite();
      if (fav && sameTrack && id !== null) likeReward(id);
    }
    if (stale && Date.now() >= unseen!.until) unseen = null;
    if (!unseen) lastFav = fav;
    const e = next.errors.at(-1);
    if (e && e !== lastError) {
      lastError = e;
      onerror(e);
    }
    const modes = `${next.shuffled}:${next.repeat}`;
    if (modes !== lastModes) {
      lastModes = modes;
      onmodes({ shuffled: next.shuffled, repeat: next.repeat });
    }
    // A new track also changes the list: its number, and with Liked only which tracks show.
    if (wantQueue && (queueRevision !== next.selectionId || queue?.playing !== next.selectionIndex)) void loadQueue();
  }
  // Scrubbing: the thumb follows the pointer and the slider stays enabled. While a seek is in
  // flight only the newest target is kept, so quick repeated seeks are never dropped.
  let scrub = $state<number | null>(null);
  let scrubbing = false;
  let seekTarget: number | null = null;
  let seekSending = false;
  const head = playhead(() => session?.player);
  const shownPosition = $derived(scrub ?? head.value);
  let waveReady = $state(false);
  const positionFill = $derived(Math.min(100, (100 * shownPosition) / Math.max(0.01, session?.player.duration ?? 0)));
  function onscrub(seconds: number) {
    scrubbing = true;
    scrub = seconds;
  }
  function seekTo(seconds: number) {
    if (blocked) return;
    scrubbing = false;
    scrub = seconds;
    seekTarget = seconds;
    void flushSeek();
  }
  // Pointer released without a change event (dragged back to the start): drop the held thumb.
  function settleScrub() {
    setTimeout(() => {
      scrubbing = false;
      if (!seekSending && seekTarget === null) scrub = null;
    }, 0);
  }
  async function flushSeek() {
    if (seekSending) return;
    seekSending = true;
    try {
      while (seekTarget !== null && active) {
        const seconds = seekTarget;
        seekTarget = null;
        try {
          const next = await invoke<Session>('library_transport', {
            action: { kind: 'seek', seconds },
          });
          if (seekTarget === null && !pending) apply(next);
        } catch (e) {
          onerror(message(e));
        }
      }
    } finally {
      seekSending = false;
      if (!scrubbing) scrub = null;
    }
  }
  async function update() {
    if (!active || pending || inflight || seekSending) return;
    inflight = true;
    try {
      const s = await invoke<Session>('library_player');
      if (active && !volumeSending && !seekSending) apply(s);
    } catch (e) {
      if (active && message(e) !== lastError) {
        lastError = message(e);
        onerror(lastError);
      }
    } finally {
      inflight = false;
    }
  }
  /** Next/Previous: through Discovery's previews while a preview plays, otherwise the queue. */
  function step(delta: 1 | -1) {
    if (session?.preview) {
      if (!blocked) void previewNav.step?.(delta);
    } else void transport(delta > 0 ? 'next' : 'previous');
  }
  async function transport(kind: string, data: Record<string, unknown> = {}) {
    if (pending || blocked) return;
    dimAfter = kind === 'next' || kind === 'previous' ? 1200 : 250;
    pending = true;
    try {
      // Next/Previous is a deliberate move, so the library follows it even right after browsing.
      apply(
        await invoke<Session>('library_transport', { action: { kind, ...data } }),
        kind === 'next' || kind === 'previous'
      );
    } catch (e) {
      onerror(message(e));
    } finally {
      pending = false;
      void flushVolume();
    }
  }
  // Direct output fixes the engine at 100%; the saved volume comes back when it is turned off.
  const direct = $derived(session?.direct ?? false);
  const shownVolume = $derived(direct ? 100 : (volumeTarget ?? session?.volume ?? 35));
  function setVolume(value: number) {
    if (blocked || direct) return;
    volumeTarget = Math.max(0, Math.min(100, value));
    void flushVolume();
  }
  async function flushVolume() {
    if (pending || volumeSending || blocked || volumeTarget === null || !active) return;
    volumeSending = true;
    try {
      while (volumeTarget !== null && active && !blocked) {
        const value: number = volumeTarget;
        const next = await invoke<Session>('library_transport', { action: { kind: 'volume', value } });
        if (session) session = { ...session, volume: next.volume, muted: next.muted };
        else apply(next);
        if (volumeTarget === value) volumeTarget = null;
      }
    } catch (e) {
      volumeTarget = null;
      onerror(message(e));
    } finally {
      volumeSending = false;
    }
  }
  function volumeWheel(node: HTMLInputElement) {
    const wheel = (event: WheelEvent) => {
      if (blocked || event.ctrlKey || !event.deltaY) return;
      event.preventDefault();
      setVolume(shownVolume - Math.sign(event.deltaY) * 2);
    };
    node.addEventListener('wheel', wheel, { passive: false });
    return {
      destroy() {
        node.removeEventListener('wheel', wheel);
      },
    };
  }
  async function loadQueue() {
    try {
      const result = await invoke<QueuePage>('queue_page', { offset: queueOffset });
      if (active) {
        queue = result;
        queueRevision = result.revision;
        // A shorter list ends before the page asked for; go on from the one shown.
        if (queueOffset !== null && queueOffset > result.offset && queueOffset >= result.total)
          queueOffset = result.offset;
      }
    } catch (e) {
      onerror(message(e));
    }
  }
  async function editQueue(kind: string, data: Record<string, unknown> = {}) {
    if (!queue || pending || blocked) return;
    pending = true;
    try {
      apply(await invoke<Session>('edit_queue', { revision: queue.revision, action: { kind, ...data } }));
      await loadQueue();
    } catch (e) {
      onerror(message(e));
      await loadQueue();
    } finally {
      pending = false;
      void flushVolume();
    }
  }
  async function closeQueue() {
    queueOpen = false;
    await tick();
    (queueButton ?? moreButton)?.focus();
  }
  function key(event: KeyboardEvent) {
    if (editing) {
      if (event.key === 'Escape' && !event.defaultPrevented) {
        event.preventDefault();
        finishEditing(false);
      }
      return;
    }
    if (event.key === 'Escape' && queueOpen && !event.defaultPrevented && !document.querySelector('dialog[open]')) {
      event.preventDefault();
      void closeQueue();
      return;
    }
    if (document.querySelector('dialog[open]')) return;
    if (
      event.defaultPrevented ||
      event.altKey ||
      event.ctrlKey ||
      event.metaKey ||
      (event.target instanceof HTMLElement &&
        event.target.closest('input,textarea,select,[contenteditable=true],[role=dialog]'))
    )
      return;
    if (event.code === 'Space' && event.target instanceof HTMLElement && event.target.closest('button')) return;
    // Hardware media keys reach Rust through Windows media controls (focused or not), so handling
    // them here too would act twice.
    if (event.code === 'Space') {
      event.preventDefault();
      void transport(session?.player.running && !session.player.paused ? 'pause' : 'play');
    }
  }
  $effect(() => {
    void refreshToken;
    void update();
    if (wantQueue) void loadQueue();
  });
  // Theater has no pager: its queue stays on the playing track's page.
  $effect(() => {
    if (viewMode === 'theater') queueOffset = null;
  });
  // Theater's cover and colours for the playing track are fetched ahead, so entering Theater shows them at once.
  // The size matches Theater's frame (min of the window less padding and the title/controls band).
  $effect(() => {
    const key = session?.preview ? null : (session?.current?.artKey ?? null);
    if (!key) return;
    const stop = prefetchArtwork(key, Math.min(innerWidth - 84, innerHeight - 222));
    const unpalette = artworkPalette(key, () => {});
    return () => (stop(), unpalette());
  });
  // The covers of the tracks Previous and Next would play are loaded ahead, with their colours: at the bar's size, and at
  // Theater's while it is open. A skip then finds its cover decoded, so cover and title change in the same frame.
  let neighbourArt = $state<(string | null)[]>([]);
  const queueShape = $derived(
    session && !session.preview
      ? `${session.current?.id}:${session.selectionId}:${session.selectionIndex}:${session.shuffled}:${session.repeat}:${session.likedOnly}`
      : null
  );
  $effect(() => {
    if (!queueShape) {
      neighbourArt = [];
      return;
    }
    let live = true;
    invoke<(string | null)[]>('queue_neighbour_art').then(
      (keys) => live && (neighbourArt = keys),
      () => {} // Only a head start; the cover still loads when its track plays.
    );
    return () => (live = false);
  });
  $effect(() => {
    const keys = [...new Set(neighbourArt.filter((key): key is string => !!key))];
    const bar = artButton?.querySelector('.cover')?.getBoundingClientRect().width ?? 0;
    const theater = viewMode === 'theater' ? Math.min(innerWidth - 84, innerHeight - 222) : 0;
    const stops = keys.flatMap((key) => [
      ...[bar, theater].filter(Boolean).map((pixels) => prefetchArtwork(key, pixels)),
      artworkTone(key, 'auto', () => {}),
    ]);
    return () => stops.forEach((stop) => stop());
  });
  // The Album colours theme follows the playing track's artwork.
  let albumTick = $state(0);
  $effect(() => {
    void albumTick;
    // Until the player has answered, keep the colours restored at launch (look.ts).
    if (!session) return;
    return watchAlbumTheme(session.current?.artKey ?? null);
  });
  onMount(() => {
    active = true;
    const retheme = () => albumTick++;
    const themeWatch = new MutationObserver(retheme);
    themeWatch.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
    window.addEventListener('selecta-album-theme', retheme);
    const escape = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && queueOpen && !document.querySelector('dialog[open],.context-menu')) {
        event.preventDefault();
        event.stopImmediatePropagation();
        void closeQueue();
      }
    };
    document.addEventListener('keydown', escape, true);
    // Rust pushes the status while the window is visible: on every change, and twice a second while playing.
    const unpush = onPush<Session>(PLAYER_STATUS, (s) => {
      if (active && !pending && !volumeSending && !seekSending) apply(s);
    });
    const shown = () => !document.hidden && void update();
    document.addEventListener('visibilitychange', shown);
    return () => {
      active = false;
      unpush();
      document.removeEventListener('visibilitychange', shown);
      document.removeEventListener('keydown', escape, true);
      themeWatch.disconnect();
      window.removeEventListener('selecta-album-theme', retheme);
    };
  });
</script>

<svelte:window onkeydown={key} />
{#if viewMode === 'theater'}<Theater
    {session}
    {queue}
    busy={dimmed || blocked}
    {transport}
    onjump={(position) => void editQueue('jump', { position })}
    position={shownPosition}
    {onscrub}
    onseek={seekTo}
    onscrubend={settleScrub}
    {onlike}
    volume={shownVolume}
    onvolume={setVolume}
    oneq={() => (eqOpen = true)}
    onclose={async () => {
      theaterMorph(false, () => (viewMode = 'full'));
      await tick();
      (expandButton ?? queueButton ?? moreButton)?.focus();
    }}
  />{/if}
{#if eqOpen}<Equalizer
    onchange={(enabled) => {
      if (session) session = { ...session, equalizerEnabled: enabled };
    }}
    onclose={async () => {
      eqOpen = false;
      await tick();
      (eqButton ?? queueButton ?? moreButton)?.focus();
    }}
  />{/if}
{#if signalOpen}<SignalPath
    {session}
    onclose={async () => {
      signalOpen = false;
      await tick();
      (formatButton ?? queueButton ?? moreButton)?.focus();
    }}
  />{/if}
{#if queueOpen}<QueuePanel
    {session}
    {queue}
    bind:offset={queueOffset}
    mixTitle={mixActive ? (mix?.title ?? '') : null}
    mixSaved={!!mix?.saved}
    busy={dimmed || blocked}
    ignoreOutside={(target) =>
      !!queueButton?.contains(target) || !!moreButton?.contains(target) || !!moreTray?.contains(target)}
    onclose={closeQueue}
    onload={loadQueue}
    onedit={editQueue}
    ontransport={transport}
    onsavemix={() => onsavemix?.()}
  />{/if}
<section
  class="player-bar"
  class:editing
  class:preview={session?.preview}
  aria-label="Native music player"
  oncontextmenu={openBarMenu}
>
  <div class="now">
    {#if shows('art')}<button
        bind:this={artButton}
        class="art"
        style:view-transition-name={viewMode === 'theater' ? null : 'theater-cover'}
        aria-label="Open Theater view"
        title="Theater (Ctrl+3)"
        onclick={() => {
          queueOpen = false;
          theaterMorph(true, () => (viewMode = 'theater'));
        }}
      >
        <span class:preview-art={session?.preview}>
          {#if session?.preview}<Icon name="play" size={24} />{:else}<Thumbnail
              artKey={session?.current?.artKey ?? null}
              label={session?.current?.album ?? ''}
              hold
            />{/if}
        </span>
      </button>{/if}
    <div>
      <button
        data-track-id={session?.current?.id}
        data-liked={session?.current?.favorite}
        data-rating={session?.current?.rating}
        data-title={session?.current?.title}
        data-artist={session?.current?.artist}
        data-album={session?.current?.album}
        data-album-key={session?.current?.albumKey}
        class="track-info"
        aria-label={`Details for ${session?.previewLabel ?? session?.current?.title ?? 'current track'}`}
        disabled={!session?.current || session.preview}
        onclick={() => {
          if (session?.current) onedit(session.current.id);
        }}
      >
        <strong>
          {session?.previewLabel ?? session?.current?.title ?? 'Your music, ready.'}
        </strong>{#if !session?.preview && !session?.current}<small>Choose an album to get started.</small>{/if}
      </button>{#if !session?.preview && session?.current && artistLine}<button
          class="track-artist"
          data-side="artist"
          data-label={session.current.artist}
          aria-haspopup="menu"
          title={`${artistLine}: show, play or follow`}
          onclick={menuUnder}
        >
          {artistLine}
        </button>{/if}{#if session?.preview}<span class="preview-tag">
          <span class="preview-from"><Icon name="sparkle" size={10} />Discovery preview</span><button
            class="preview-exit"
            aria-label="Exit preview and return to your music"
            title="Exit preview · back to your music"
            disabled={pending || blocked}
            onclick={() => transport('return')}
          >
            <Icon name="close" size={10} />
          </button>
        </span>{/if}{#if formatLabel && !session?.preview && shows('format')}<button
          bind:this={formatButton}
          class="format-badge"
          aria-label={`Signal path, ${formatLabel}`}
          aria-haspopup="dialog"
          aria-expanded={signalOpen}
          title="Signal path"
          disabled={blocked}
          onclick={() => {
            queueOpen = false;
            signalOpen = true;
          }}
        >
          {formatLabel}
        </button>{/if}
    </div>
    {#if session?.current && !session.preview && shows('like')}<button
        bind:this={likeButton}
        class="like-current"
        aria-label={session.current.favorite ? 'Unlike current track' : 'Like current track'}
        aria-pressed={session.current.favorite}
        disabled={blocked}
        onclick={likeCurrent}
      >
        {session.current.favorite ? '♥' : '♡'}
      </button>{/if}
  </div>
  <div class="transport">
    <div class="buttons">
      <div
        class="side start zone"
        data-zone="start"
        class:over={drop?.zone === 'start'}
        class:drop-end={drop?.zone === 'start' && !drop.before}
      >
        {@render items('start')}
      </div>
      <button
        class="play"
        aria-label={session?.player.running && !session.player.paused ? 'Pause music' : 'Resume music'}
        disabled={dimmed || blocked || (!session?.selectionCount && !session?.preview)}
        onclick={() => transport(session?.player.running && !session.player.paused ? 'pause' : 'play')}
      >
        <Icon name={session?.player.running && !session.player.paused ? 'pause' : 'play'} size={21} />
      </button>
      <div
        class="side end zone"
        data-zone="end"
        class:over={drop?.zone === 'end'}
        class:drop-end={drop?.zone === 'end' && !drop.before}
      >
        {@render items('end')}
      </div>
    </div>
    {#if shows('timeline')}<div class="timeline">
        <span>{duration(Math.floor(shownPosition))}</span>
        <div class="seek" class:wave={waveReady && seekView.style === 'wave'}>
          {#if seekView.style === 'wave'}<Waveform
              trackId={session?.preview ? null : (session?.current?.id ?? null)}
              live={!!session?.player.running}
              duration={session?.player.duration ?? 0}
              fill={positionFill}
              bind:ready={waveReady}
            />{/if}<SeekBar
            value={shownPosition}
            max={Math.max(0.01, (session?.player.duration ?? 0) - 0.01)}
            disabled={blocked || !session?.player.running}
            thumb={waveReady && seekView.style === 'wave' ? 'bar' : 'dot'}
            line={!(waveReady && seekView.style === 'wave')}
            height={waveReady && seekView.style === 'wave' ? 22 : 18}
            oninput={onscrub}
            onchange={seekTo}
            onrelease={settleScrub}
          />
        </div>
        <span>{duration(session?.player.duration ?? 0)}</span>
      </div>{/if}
  </div>
  <div
    class="output zone"
    data-zone="output"
    class:over={drop?.zone === 'output'}
    class:drop-end={drop?.zone === 'output' && !drop.before}
  >
    {@render items('output')}
  </div>
  {#if editing}<div class="editbar" role="toolbar" aria-label="Customize control bar">
      <div class="edit-head">
        <strong>Customize control bar</strong>
        <small>
          Drag controls to rearrange (or focus one and use ← → and Delete). Click a part to show or hide it.
        </small>
      </div>
      <div class="chips">
        {#each PARTS as p (p.id)}<button
            class="chip"
            class:on={shows(p.id)}
            aria-pressed={shows(p.id)}
            onclick={() => togglePart(p.id)}
          >
            {shows(p.id) ? '✓' : '+'}
            {p.label}
          </button>{/each}
      </div>
      <div class="edit-actions">
        <button onclick={() => (layout = defaultLayout(MINIMAL, true))}>Minimal</button>
        <button onclick={() => (layout = defaultLayout())}>Default</button>
        <button onclick={() => finishEditing(false)}>Cancel</button>
        <button class="done" onclick={() => finishEditing(true)}>Done</button>
      </div>
    </div>{/if}
</section>
{#if barMenu}<ContextMenu
    x={barMenu.x}
    y={barMenu.y}
    title="Control bar"
    actions={barActions}
    onclose={() => (barMenu = null)}
  />{/if}

{#snippet items(
  z: Zone
)}{#each layout.zones[z] as id (id)}{#if shows(id)}<!-- svelte-ignore a11y_no_noninteractive_tabindex --><span
        class="slot"
        class:dragging={drag?.moved && drag.id === id}
        class:drop-before={drop?.before === id}
        data-part={id}
        role={editing ? 'button' : undefined}
        aria-label={editing ? `${labelOf(id)}, drag to move` : undefined}
        tabindex={editing ? 0 : undefined}
        onpointerdown={editing ? (e) => dragStart(e, id) : undefined}
        onpointermove={editing ? dragMove : undefined}
        onpointerup={editing ? dragEnd : undefined}
        onpointercancel={editing ? dragEnd : undefined}
        onkeydown={editing ? (e) => slotKey(e, id) : undefined}
      >
        {@render part(id)}{#if editing}<button
            class="slot-x"
            tabindex="-1"
            aria-label={`Hide ${labelOf(id)}`}
            onclick={() => togglePart(id)}
          >
            ×
          </button>{/if}
      </span>{/if}{/each}{/snippet}

{#snippet part(id: Part)}
  {#if id === 'shuffle'}<button
      class="shuffle"
      aria-label="Shuffle"
      aria-pressed={session?.shuffled ?? false}
      title={session?.shuffled ? 'Shuffle on' : 'Shuffle off'}
      disabled={dimmed || blocked || session?.preview}
      onclick={() => transport('shuffle', { enabled: !session?.shuffled })}
    >
      <Icon name="shuffle" size={17} />
    </button>
  {:else if id === 'likedOnly'}<button
      class="liked-only"
      aria-label="Liked only"
      aria-pressed={session?.likedOnly ?? false}
      title={session?.likedOnly ? 'Liked only on · skipping unliked tracks' : 'Liked only off · play everything'}
      disabled={dimmed || blocked || session?.preview}
      onclick={() => transport('likedOnly', { enabled: !session?.likedOnly })}
    >
      <Icon name="liked-only" size={17} filled={session?.likedOnly ?? false} />
    </button>
  {:else if id === 'previous'}<button
      aria-label="Previous track"
      disabled={dimmed || blocked || (session?.preview ? !previewNav.step : !session?.selectionCount)}
      onclick={() => step(-1)}
      title="Previous track"
    >
      <Icon name="previous" size={18} />
    </button>
  {:else if id === 'next'}<button
      aria-label="Next track"
      disabled={dimmed || blocked || (session?.preview ? !previewNav.step : !session?.selectionCount)}
      onclick={() => step(1)}
      title="Next track"
    >
      <Icon name="next" size={18} />
    </button>
  {:else if id === 'eq'}<button
      bind:this={eqButton}
      class="eq-toggle"
      aria-label="Equalizer"
      aria-haspopup="dialog"
      aria-expanded={eqOpen}
      aria-pressed={session?.equalizerEnabled ?? false}
      title="Equalizer"
      disabled={blocked}
      onclick={() => {
        queueOpen = false;
        eqOpen = true;
      }}
    >
      <Icon name="equalizer" size={18} />
    </button>
  {:else if id === 'repeat'}<button
      class="repeat"
      aria-label={`Repeat: ${session?.repeat ?? 'off'}`}
      aria-pressed={!!session && session.repeat !== 'off'}
      title={session?.repeat === 'one' ? 'Repeat one' : session?.repeat === 'all' ? 'Repeat all' : 'Repeat off'}
      disabled={dimmed || blocked || session?.preview}
      onclick={() =>
        transport('repeat', { mode: session?.repeat === 'off' ? 'all' : session?.repeat === 'all' ? 'one' : 'off' })}
    >
      <Icon name="repeat" size={17} />{#if session?.repeat === 'one'}<span class="one" aria-hidden="true">
          1
        </span>{/if}
    </button>
  {:else if id === 'volume'}<div
      class="volume"
      title={direct
        ? 'Direct output: volume fixed at 100%, use your DAC or amplifier'
        : `Volume ${shownVolume}% - scroll to adjust`}
    >
      <button
        class="mute"
        aria-label={session?.muted ? 'Unmute' : 'Mute'}
        aria-pressed={session?.muted ?? false}
        title={session?.muted ? 'Unmute' : 'Mute'}
        disabled={dimmed || blocked}
        onclick={() => transport('mute')}
      >
        <Icon name={session?.muted ? 'muted' : 'volume'} size={19} />
      </button><input
        use:volumeWheel
        aria-label="Volume"
        aria-valuetext={`${shownVolume}%`}
        type="range"
        min="0"
        max="100"
        value={shownVolume}
        disabled={blocked || direct}
        style={`--range-fill:${shownVolume}%`}
        oninput={(e) => setVolume(Number(e.currentTarget.value))}
      />
    </div>
  {:else if id === 'theater'}<button
      bind:this={expandButton}
      class="queue-toggle expand-toggle"
      aria-label="Open Theater view"
      title="Theater (Ctrl+3)"
      onclick={() => {
        queueOpen = false;
        theaterMorph(true, () => (viewMode = 'theater'));
      }}
    >
      <Icon name="expand" size={18} />
    </button>
  {:else if id === 'queue' && layout.more}<span class="more-wrap">
      <button
        bind:this={moreButton}
        class="queue-toggle more-toggle"
        class:lit={queueOpen}
        aria-label="More controls"
        title="More"
        aria-haspopup="true"
        aria-expanded={moreOpen}
        onclick={openMore}
      >
        <Icon name="more" size={19} />
      </button>{#if moreOpen}<!-- svelte-ignore a11y_interactive_supports_focus -->
        <div
          bind:this={moreTray}
          class="more-tray"
          role="toolbar"
          aria-label="More controls"
          tabindex="-1"
          onkeydown={moreKey}
        >
          {#each moreItems as item (item.id)}<button
              class:on={item.pressed}
              aria-label={item.label}
              aria-pressed={item.pressed ?? undefined}
              title={item.label}
              disabled={item.disabled}
              onclick={() => chooseMore(item)}
            >
              <Icon name={item.icon} size={18} filled={item.pressed} />{#if item.badge}<span class="badge">
                  {item.badge}
                </span>{/if}
            </button>{/each}
        </div>{/if}
    </span>
  {:else if id === 'queue'}<button
      bind:this={queueButton}
      class="queue-toggle"
      aria-label={`Open queue${session?.shuffled ? ', shuffle on' : ''}${session?.likedOnly ? ', liked only' : ''}${session && session.repeat !== 'off' ? `, repeat ${session.repeat}` : ''}`}
      title="Queue"
      aria-expanded={queueOpen}
      aria-controls="playback-queue"
      onclick={() => (queueOpen = !queueOpen)}
    >
      <Icon name="queue" size={19} />
    </button>
  {/if}
{/snippet}

<style>
  /* Every command briefly disables all controls while it runs; delay the dimming so clicks don't make
     the whole bar blink. Controls that stay disabled still dim after the delay. */
  :is(button, input):disabled {
    transition: opacity 0s 0.4s;
  }
  .slot .shuffle {
    color: var(--muted);
  }
  .slot .shuffle[aria-pressed='true'] {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    border-radius: 5px;
  }
  .slot .liked-only {
    color: var(--muted);
    font-size: 18px;
    line-height: 1;
  }
  .slot .liked-only[aria-pressed='true'] {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    border-radius: 5px;
  }
  .slot .eq-toggle,
  .slot .repeat {
    color: var(--muted);
  }
  .slot .repeat {
    position: relative;
  }
  .slot .repeat[aria-pressed='true'] {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    border-radius: 5px;
  }
  .slot .repeat .one {
    position: absolute;
    top: 1px;
    right: 1px;
    min-width: 11px;
    height: 11px;
    font-size: 8px;
    font-weight: 700;
    line-height: 11px;
    text-align: center;
    border-radius: 6px;
    background: var(--accent);
    color: var(--on-accent);
  }
  .slot .eq-toggle[aria-pressed='true'] {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    border-radius: 5px;
  }
  .player-bar {
    position: fixed;
    inset: auto 0 0;
    height: 84px;
    padding: 8px 22px;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(220px, min(52%, 680px)) minmax(0, 1fr);
    align-items: center;
    gap: 24px;
    background: var(--field);
    border-top: 1px solid var(--line);
    z-index: 15;
  }
  .now {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }
  .now > div {
    min-width: 0;
  }
  .art {
    padding: 0;
    background: transparent;
    border: 0;
    flex: none;
  }
  /* Wraps the cover exactly (no inline line gap), so the like flash in base.css fits the art. */
  .art > span {
    /* Like effect scaled to this small cover: at the album cover's size its border looked heavy. */
    --like-fx-edge: 0.5px;
    --like-fx-glow: 10px;
    display: flex;
    line-height: 0;
    border-radius: 4px;
  }
  .art :global(.cover) {
    width: 68px;
    height: 68px;
    border: 0;
    border-radius: 4px;
  }
  .track-info {
    display: block;
    max-width: 100%;
    padding: 0;
    background: transparent;
    text-align: left;
    border: 0;
  }
  .track-info strong,
  .track-info small {
    display: block;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .track-info strong {
    font-size: 13px;
    font-weight: 500;
  }
  .track-info small,
  .track-artist {
    font-size: 11px;
    color: var(--muted);
    margin-top: 5px;
  }
  .track-artist {
    display: block;
    max-width: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    text-align: left;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    text-decoration: underline transparent;
    text-underline-offset: 2px;
  }
  .track-artist:hover,
  .track-artist:focus-visible {
    color: var(--ink);
    text-decoration-color: currentColor;
  }
  .transport {
    min-width: 0;
    width: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 5px;
  }
  .buttons {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
    align-items: center;
    gap: 20px;
    width: 100%;
  }
  .buttons .side {
    display: flex;
    align-items: center;
    gap: inherit;
  }
  .buttons .start {
    justify-content: flex-end;
  }
  .slot > button,
  .buttons .play {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    padding: 3px;
    background: transparent;
    border: 0;
    color: var(--ink);
  }
  .buttons .play {
    width: 34px;
    height: 34px;
    background: var(--accent);
    color: var(--on-accent);
    border-radius: 50%;
  }
  .timeline {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    font-size: 10px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .seek {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    height: 22px;
  }
  .output {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 12px;
    min-width: 0;
  }
  .slot .queue-toggle {
    display: flex;
    align-items: center;
    justify-content: center;
    flex: none;
    width: 30px;
    height: 30px;
    padding: 5px;
    background: transparent;
    color: var(--muted);
  }
  .slot .queue-toggle.lit,
  .slot .queue-toggle[aria-expanded='true'] {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }
  /* More tray: a quiet row of icons floating just above the ⋯ button. */
  .more-wrap {
    position: relative;
    display: flex;
  }
  .more-tray {
    position: absolute;
    right: -6px;
    bottom: calc(100% + 12px);
    display: flex;
    gap: 2px;
    padding: 5px;
    background: color-mix(in srgb, var(--panel) 92%, transparent);
    backdrop-filter: blur(14px);
    border: 1px solid color-mix(in srgb, var(--line) 70%, transparent);
    border-radius: 14px;
    box-shadow: 0 10px 30px rgb(0 0 0 / 0.28);
    animation: tray-in 0.14s ease-out;
    z-index: 20;
  }
  .more-tray button {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 34px;
    height: 34px;
    padding: 0;
    background: transparent;
    border: 0;
    border-radius: 10px;
    color: var(--muted);
    transition:
      background 0.12s,
      color 0.12s;
  }
  .more-tray button:hover:not(:disabled),
  .more-tray button:focus-visible {
    color: var(--ink);
    background: color-mix(in srgb, var(--ink) 8%, transparent);
  }
  .more-tray button.on {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 13%, transparent);
  }
  .more-tray button:disabled {
    opacity: 0.3;
  }
  .more-tray .badge {
    position: absolute;
    top: 4px;
    right: 4px;
    min-width: 11px;
    height: 11px;
    font-size: 8px;
    font-weight: 700;
    line-height: 11px;
    text-align: center;
    border-radius: 6px;
    background: var(--accent);
    color: var(--on-accent);
  }
  @keyframes tray-in {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .more-tray {
      animation: none;
    }
  }
  .volume {
    display: flex;
    align-items: center;
    min-width: 0;
    gap: 8px;
    color: var(--muted);
  }
  .volume .mute {
    display: flex;
    padding: 0;
    background: transparent;
    color: inherit;
  }
  .volume .mute[aria-pressed='true'] {
    color: var(--accent);
  }
  .volume input {
    width: clamp(56px, 10vw, 150px);
    min-width: 20px;
  }
  .like-current {
    flex: none;
    background: transparent;
    border: 0;
    padding: 4px;
    color: var(--muted);
    font-size: 20px;
  }
  .like-current[aria-pressed='true'] {
    color: var(--accent);
  }
  /* Quiet technical tag under the artist; it only reads as a control on hover/focus. */
  .format-badge {
    display: block;
    margin-top: 5px;
    padding: 1px 5px;
    font-size: 9px;
    font-weight: 600;
    letter-spacing: 0.06em;
    line-height: 13px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    color: color-mix(in srgb, var(--muted) 80%, transparent);
    background: transparent;
    border: 1px solid color-mix(in srgb, var(--muted) 28%, transparent);
    border-radius: 3px;
    transition:
      color 0.15s,
      border-color 0.15s;
  }
  .format-badge:hover:not(:disabled),
  .format-badge:focus-visible,
  .format-badge[aria-expanded='true'] {
    color: var(--ink);
    border-color: color-mix(in srgb, var(--accent) 60%, transparent);
  }
  /* Discovery preview: a faint accent wash on the bar plus a source chip whose × returns to the library. */
  .player-bar.preview {
    background: color-mix(in srgb, var(--accent) 5%, var(--field));
    border-top-color: color-mix(in srgb, var(--accent) 45%, var(--line));
  }
  .preview-tag {
    display: inline-flex;
    align-items: center;
    max-width: 100%;
    margin-top: 5px;
    border: 1px solid color-mix(in srgb, var(--accent) 40%, transparent);
    border-radius: 999px;
    color: var(--accent);
    font-size: 9px;
    font-weight: 600;
    letter-spacing: 0.06em;
    line-height: 14px;
    text-transform: uppercase;
  }
  .preview-from {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    padding: 0 2px 0 7px;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .preview-exit {
    flex: none;
    display: grid;
    place-items: center;
    width: 16px;
    height: 14px;
    margin-right: 2px;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: color-mix(in srgb, var(--accent) 70%, var(--muted));
    transition:
      background 0.15s,
      color 0.15s;
  }
  .preview-exit:hover:not(:disabled),
  .preview-exit:focus-visible {
    background: var(--accent);
    color: var(--on-accent);
  }
  button:disabled {
    opacity: 0.45;
  }
  /* Edit mode: controls are inert, outlined and draggable; the toolbar floats above the bar. */
  .slot {
    display: contents;
  }
  .player-bar.editing .slot {
    display: inline-flex;
    position: relative;
    align-items: center;
    padding: 2px;
    border: 1px dashed color-mix(in srgb, var(--accent) 70%, transparent);
    border-radius: 7px;
    cursor: grab;
    touch-action: none;
    user-select: none;
  }
  .player-bar.editing .slot:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .player-bar.editing .slot.dragging {
    opacity: 0.35;
    cursor: grabbing;
  }
  .player-bar.editing :is(.now, .transport, .output) :is(button, input) {
    pointer-events: none;
  }
  .player-bar.editing .slot .slot-x {
    pointer-events: auto;
    position: absolute;
    top: -8px;
    right: -8px;
    width: 16px;
    height: 16px;
    padding: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 12px;
    line-height: 1;
    border-radius: 50%;
    background: var(--panel);
    color: var(--ink);
    border: 1px solid var(--line);
  }
  .player-bar.editing .zone {
    min-width: 44px;
    min-height: 36px;
    border-radius: 8px;
    outline: 1px dashed var(--line);
    outline-offset: 2px;
  }
  .player-bar.editing .zone.over {
    outline-color: var(--accent);
  }
  .player-bar.editing .slot.drop-before {
    box-shadow: -4px 0 0 -1px var(--accent);
  }
  .player-bar.editing .zone.drop-end {
    box-shadow: inset -3px 0 0 var(--accent);
  }
  .player-bar.editing {
    box-shadow: 0 -2px 0 var(--accent);
  }
  .editbar {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 100%;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 16px;
    padding: 10px 16px;
    background: var(--panel);
    border-top: 1px solid var(--line);
    z-index: 1;
  }
  .edit-head {
    display: grid;
    gap: 2px;
    min-width: 0;
  }
  .edit-head small {
    color: var(--muted);
    font-size: 11px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    flex: 1;
    min-width: 200px;
  }
  .chip {
    padding: 4px 9px;
    font-size: 11px;
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
    border: 1px dashed var(--line);
  }
  .chip.on {
    color: var(--ink);
    border-style: solid;
    border-color: color-mix(in srgb, var(--accent) 60%, transparent);
  }
  .edit-actions {
    display: flex;
    gap: 6px;
  }
  .edit-actions button {
    padding: 5px 11px;
    font-size: 12px;
  }
  .edit-actions .done {
    background: var(--accent);
    color: var(--on-accent);
  }
  @media (max-width: 1100px) {
    .player-bar {
      grid-template-columns: minmax(0, 1fr) minmax(260px, 48%) minmax(0, 1fr);
      gap: 14px;
      padding-inline: 16px;
    }
    .buttons {
      gap: 12px;
    }
    .output {
      gap: 4px;
    }
    .volume input {
      width: clamp(40px, 7vw, 96px);
    }
  }
  @media (max-width: 800px) {
    .player-bar {
      grid-template-columns: minmax(0, 1fr) minmax(200px, 48%) minmax(0, 1fr);
      gap: 10px;
      padding-inline: 12px;
    }
    .volume .mute {
      display: flex;
      padding: 0;
      background: transparent;
      color: inherit;
    }
    .volume .mute[aria-pressed='true'] {
      color: var(--accent);
    }
    .volume input {
      width: clamp(32px, 7vw, 80px);
    }
    .output {
      gap: 5px;
    }
    .now {
      gap: 8px;
    }
    .art :global(.cover) {
      width: 36px;
      height: 36px;
    }
    .track-info strong {
      font-size: 12px;
    }
    .track-info small,
    .track-artist {
      font-size: 10px;
    }
    .format-badge {
      display: none;
    }
  }
  @media (max-width: 480px) {
    .player-bar {
      height: 120px;
      grid-template-columns: minmax(0, 1fr) 125px;
      grid-template-rows: 46px 54px;
      gap: 4px 10px;
    }
    .transport {
      grid-column: 1/-1;
      grid-row: 2;
    }
    .output {
      grid-column: 2;
      grid-row: 1;
    }
    .now {
      grid-column: 1;
      grid-row: 1;
    }
  }
  .preview-art {
    width: 68px;
    height: 68px;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--panel);
    color: var(--accent);
    border-radius: 4px;
  }
  @media (max-width: 800px) {
    .preview-art {
      width: 36px;
      height: 36px;
    }
  }
  .track-info:disabled,
  .art:disabled {
    opacity: 1;
    cursor: default;
  }
</style>
