<script lang="ts">
  import Skeleton from './Skeleton.svelte';
  import Busy from './Busy.svelte';
  // The release panel beside Discover's grid. Everyday actions sit in a fixed header (play, save,
  // open in a store); the track list scrolls under it; sending to a program and rare link tools
  // stay folded away until asked for.
  import Icon from './Icon.svelte';
  import { subscribePrograms } from './lib/programChanges';
  import { invoke } from '@tauri-apps/api/core';
  import { onMount, onDestroy, untrack, tick } from 'svelte';
  import { message, type Root } from './lib/types';
  import type { DiscoveryRecord, PreviewOption, ReleasePage, StoreLink } from './lib/discovery';
  import type { Program, RunDestination, TransferStatus } from './lib/transfers';
  import DestinationPicker from './DestinationPicker.svelte';
  import TrackPopularity from './TrackPopularity.svelte';
  import { popularTracks } from './lib/popularity.svelte';
  let {
    record,
    roots,
    previewId,
    previewTrackKey,
    onpreview,
    onsource,
    onclose,
    onrun,
    onprograms,
    onsave,
    playable = !!record.catalog.preview,
    source = '',
  }: {
    playable?: boolean;
    source?: string;
    record: DiscoveryRecord;
    roots: Root[];
    previewId: string | null;
    previewTrackKey: string | null;
    onpreview: (record: DiscoveryRecord, key?: string) => Promise<boolean | null>;
    onsource: (id: string, catalog: DiscoveryRecord['catalog']) => Promise<void>;
    onclose: () => void;
    onrun: (id: number) => void;
    onprograms: () => void;
    onsave: () => void;
  } = $props();
  function stored(key: string) {
    try {
      return localStorage.getItem(key);
    } catch {
      return null;
    }
  }
  function remember(key: string, value: string) {
    try {
      localStorage.setItem(key, value);
    } catch {
      /* the choice just isn't remembered */
    }
  }
  let tracks = $state<ReleasePage | null>(null),
    trackError = $state(''),
    trackLoading = $state(false),
    offset = $state(0),
    stores = $state<StoreLink[]>([]),
    store = $state(stored('selecta.store') ?? 'amazonMusic'),
    linkLoading = $state(false),
    sources = $state<PreviewOption[]>([]),
    sourcesLoading = $state(false),
    sourcesError = $state(''),
    choosing = $state(''),
    error = $state(''),
    notice = $state(''),
    programs = $state<Program[]>([]),
    program = $state(stored('selecta.defaultProgram') ?? ''),
    targets = $state<RunDestination[]>([]),
    selected = $state<RunDestination | null>(null),
    targetsLoaded = $state(false),
    sending = $state(false),
    sendOpen = $state(stored('selecta.sendOpen') === '1'),
    mapping = $state(''),
    menu = $state<'' | 'source' | 'store' | 'more'>('');
  let menuEl = $state<HTMLElement>();
  /** Amazon Music is what Send to program uses; it needs an exact release link. */
  const link = $derived(stores.find((l) => l.id === 'amazonMusic') ?? null);
  const storeLink = $derived(stores.find((l) => l.id === store) ?? stores[0] ?? null);
  const currentSource = $derived(sources.find((s) => s.current) ?? null);
  const playingClip = $derived(previewId === record.id && !previewTrackKey);
  const owned = $derived(record.state === 'owned');
  const wished = $derived(record.state === 'wish');
  const why = $derived(record.candidate.connections[0]?.reason ?? record.candidate.reason ?? '');
  const year = $derived(record.catalog.year ?? record.candidate.year);
  let epoch = 0,
    trackEpoch = 0,
    linkEpoch = 0,
    sourceEpoch = 0,
    lastCatalog = '';
  async function act<T>(kind: string, data: object = {}): Promise<T> {
    return invoke('discovery_action', { action: { kind, ...data } });
  }
  async function loadTracks(retry = false, at = 0) {
    const token = ++trackEpoch,
      id = record.id;
    trackLoading = true;
    trackError = '';
    try {
      const page = await act<ReleasePage>('releaseTracks', { id, offset: at, retry });
      if (token === trackEpoch) {
        tracks = page;
        offset = at;
      }
    } catch (e) {
      if (token === trackEpoch) trackError = message(e);
    } finally {
      if (token === trackEpoch) trackLoading = false;
    }
  }
  async function resolve(retry = false) {
    const token = ++linkEpoch,
      id = record.id;
    linkLoading = true;
    try {
      const value = await act<StoreLink[]>('storeLinks', { id, retry });
      if (token === linkEpoch) stores = value;
    } catch (e) {
      if (token === linkEpoch) error = message(e);
    } finally {
      if (token === linkEpoch) linkLoading = false;
    }
  }
  async function loadSources(retry = false) {
    const token = ++sourceEpoch,
      id = record.id;
    sourcesLoading = true;
    sourcesError = '';
    try {
      const value = await act<PreviewOption[]>('previewSources', { id, retry });
      if (token === sourceEpoch) sources = value;
    } catch (e) {
      // A newer check (or a switch) cancels this one; only a real failure is shown.
      if (token === sourceEpoch && message(e) !== 'Cancelled') sourcesError = message(e);
    } finally {
      if (token === sourceEpoch) sourcesLoading = false;
    }
  }
  async function pickSource(s: PreviewOption) {
    closeMenu(true);
    if (s.current || choosing || s.state !== 'ready') return;
    const token = ++sourceEpoch,
      id = record.id;
    choosing = s.id;
    sourcesLoading = false;
    sourcesError = '';
    try {
      const catalog = await act<DiscoveryRecord['catalog']>('choosePreview', { id, source: s.id });
      if (token !== sourceEpoch) return;
      sources = sources.map((x) => ({ ...x, current: x.id === s.id }));
      await onsource(id, catalog);
    } catch (e) {
      if (token === sourceEpoch) error = message(e);
    } finally {
      if (token === sourceEpoch) choosing = '';
    }
  }
  function sourceNote(s: PreviewOption) {
    if (choosing === s.id) return 'Switching…';
    return s.state === 'ready' ? (s.title ?? s.detail) : s.detail;
  }
  function sourceLabel() {
    if (choosing) return 'Switching…';
    if (currentSource) return currentSource.label;
    if (sourcesLoading && !sources.length) return 'Checking…';
    return source.split(' · ')[0] || 'Source';
  }
  function selectStore(id: string) {
    store = id;
    remember('selecta.store', id);
    closeMenu(true);
  }
  async function setup() {
    const token = epoch,
      id = record.id;
    const results = await Promise.allSettled([
      invoke<TransferStatus>('transfer_status'),
      act<{ choices: RunDestination[] }>('runTargets', { id }),
    ]);
    if (token !== epoch) return;
    const [p, t] = results;
    if (p.status === 'fulfilled') {
      programs = p.value.programs;
      if (!programs.some((p) => String(p.id) === program)) program = String(programs[0]?.id ?? '');
    } else error = message(p.reason);
    if (t.status === 'fulfilled') {
      targets = t.value.choices;
      selected = targets[0] ?? null;
    } else error = message(t.reason);
    targetsLoaded = true;
  }
  async function refreshPrograms() {
    const token = epoch;
    try {
      const next = (await invoke<TransferStatus>('transfer_status')).programs;
      if (token !== epoch) return;
      programs = next;
      const preferred = stored('selecta.defaultProgram');
      if (preferred && next.some((p) => String(p.id) === preferred)) program = preferred;
      else if (!next.some((p) => String(p.id) === program)) program = String(next[0]?.id ?? '');
    } catch (e) {
      if (token === epoch) error = message(e);
    }
  }
  $effect(() => {
    const key = [
      record.id,
      record.catalog.id,
      record.catalog.provider,
      record.catalog.country,
      record.catalog.checkedAt,
    ].join('|');
    if (key !== lastCatalog) {
      lastCatalog = key;
      untrack(() => {
        void loadTracks();
        void loadSources();
        if (!linkLoading && !link?.exact) void resolve();
      });
    }
  });
  // Show popular tracks switched in Settings: the listing is cached, so asking again is cheap.
  let popularChanges = popularTracks.changes;
  $effect(() => {
    if (popularTracks.changes === popularChanges) return;
    popularChanges = popularTracks.changes;
    untrack(() => void loadTracks(false, offset));
  });
  const bars = $derived(popularTracks.style === 'bars');
  // Notices are brief confirmations; errors stay until the next action.
  $effect(() => {
    if (!notice) return;
    const t = setTimeout(() => (notice = ''), 3200);
    return () => clearTimeout(t);
  });
  onMount(() => {
    void setup();
    return subscribePrograms(() => void refreshPrograms());
  });
  onDestroy(() => {
    epoch++;
    trackEpoch++;
    linkEpoch++;
    sourceEpoch++;
  });
  async function send() {
    if (!selected || !program || !link?.exact || sending) return;
    const token = epoch,
      id = record.id;
    sending = true;
    error = '';
    try {
      const run = await act<number>('send', {
        id,
        programId: Number(program),
        rootId: selected.rootId,
        destination: selected.destination,
      });
      remember('selecta.defaultProgram', program);
      onrun(run);
      if (token === epoch) notice = 'Queued. Follow it in Activity.';
    } catch (e) {
      if (token === epoch) error = message(e);
    } finally {
      sending = false;
    }
  }
  async function confirm() {
    const token = epoch;
    try {
      await act('confirmLink', { id: record.id, url: mapping });
      if (token === epoch) {
        mapping = '';
        await resolve();
      }
    } catch (e) {
      if (token === epoch) error = message(e);
    }
  }
  async function copyLink() {
    closeMenu(true);
    const token = epoch,
      chosen = storeLink;
    if (!chosen) return;
    try {
      await act('copyStore', { id: record.id, store: chosen.id });
      if (token === epoch) notice = `${chosen.label} link copied.`;
    } catch (e) {
      if (token === epoch) error = message(e);
    }
  }
  async function openStore() {
    if (!storeLink) return;
    error = '';
    try {
      await act('openStore', { id: record.id, store: storeLink.id });
    } catch (e) {
      error = message(e);
    }
  }
  async function openLink(kind: string) {
    closeMenu(true);
    error = '';
    try {
      await act('open', { id: record.id, linkKind: kind });
    } catch (e) {
      error = message(e);
    }
  }
  function more(run: () => void) {
    closeMenu(true);
    run();
  }

  // One small menu at a time, anchored under the header's actions.
  let opener: HTMLElement | null = null;
  async function toggleMenu(which: typeof menu, e: MouseEvent) {
    if (menu === which) return closeMenu(false);
    opener = e.currentTarget as HTMLElement;
    menu = which;
    await tick();
    (
      menuEl?.querySelector<HTMLButtonElement>('[aria-checked="true"]:not(:disabled)') ??
      menuEl?.querySelector<HTMLButtonElement>('button:not(:disabled)')
    )?.focus();
  }
  function closeMenu(restore: boolean) {
    if (!menu) return;
    menu = '';
    if (restore) opener?.focus();
  }
  function menuKey(e: KeyboardEvent) {
    const items = Array.from(menuEl?.querySelectorAll<HTMLButtonElement>('button:not(:disabled)') ?? []);
    const at = items.indexOf(document.activeElement as HTMLButtonElement);
    const move = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: items.length - 1 }[e.key];
    if (move !== undefined) {
      e.preventDefault();
      items[(move + items.length) % items.length]?.focus();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      closeMenu(true);
    } else if (e.key === 'Tab') closeMenu(false);
  }
  $effect(() => {
    if (!menu) return;
    const outside = (e: PointerEvent) => {
      if (e.target instanceof Node && !menuEl?.contains(e.target) && !opener?.contains(e.target)) closeMenu(false);
    };
    document.addEventListener('pointerdown', outside, true);
    return () => document.removeEventListener('pointerdown', outside, true);
  });
  function panelKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && !menu && !e.defaultPrevented) {
      const t = e.target as HTMLElement | null;
      if (t?.closest('input,select,textarea')) return;
      e.preventDefault();
      onclose();
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<aside class="release-panel" aria-label="Release details" onkeydown={panelKey}>
  <header class="head">
    <div class="identity">
      <div class="cover">
        {#if record.catalog.artwork}<img src={record.catalog.artwork} alt="" />{:else}<Icon name="box" size={20} />{/if}
      </div>
      <div class="names">
        <h2 title={record.candidate.title}>{record.candidate.title}</h2>
        <p>{record.candidate.artist}</p>
        <small>{[year, record.candidate.kind].filter(Boolean).join(' · ')}</small>
      </div>
      <div class="corner">
        <button
          class="icon-button"
          aria-label="More release actions"
          aria-haspopup="menu"
          aria-expanded={menu === 'more'}
          onclick={(e) => toggleMenu('more', e)}
        >
          <Icon name="more" size={18} />
        </button><button class="icon-button" aria-label="Close release details" onclick={onclose}>
          <Icon name="close" size={16} />
        </button>
      </div>
    </div>

    <div class="actions">
      <div class="split play-split">
        <button
          class="play"
          disabled={!playable || !!choosing}
          aria-pressed={playingClip}
          onclick={() => onpreview(record)}
        >
          <Icon name={playingClip ? 'pause' : 'play'} size={13} />{playingClip ? 'Pause' : 'Play'}
        </button><button
          class="caret"
          aria-label={`Preview source: ${sourceLabel()}`}
          aria-haspopup="menu"
          aria-expanded={menu === 'source'}
          onclick={(e) => toggleMenu('source', e)}
        >
          <span class="caret-label">{sourceLabel()}</span><span class="chevron" aria-hidden="true"></span>
        </button>
      </div>
      <button
        class="icon-button save"
        class:on={wished}
        disabled={owned}
        aria-pressed={wished}
        aria-label={owned ? 'In your library' : wished ? 'Remove from Wishlist' : 'Save to Wishlist'}
        title={owned ? 'In your library' : wished ? 'Saved to Wishlist' : 'Save to Wishlist'}
        onclick={onsave}
      >
        <Icon name="heart" size={17} filled={wished || owned} />
      </button>
      <div class="split store-split">
        <button
          class="open"
          disabled={!storeLink}
          title={storeLink ? `${storeLink.label} · ${storeLink.exact ? 'this release' : 'search'}` : ''}
          onclick={openStore}
        >
          <span class="open-label">{linkLoading && !storeLink ? 'Store…' : (storeLink?.label ?? 'Store')}</span><Icon
            name="external"
            size={12}
          />
        </button><button
          class="caret"
          aria-label="Choose store"
          aria-haspopup="menu"
          aria-expanded={menu === 'store'}
          onclick={(e) => toggleMenu('store', e)}
        >
          <span class="chevron" aria-hidden="true"></span>
        </button>
      </div>
    </div>

    {#if menu === 'source'}<div
        class="menu"
        role="menu"
        aria-label="Preview source"
        bind:this={menuEl}
        onkeydown={menuKey}
        tabindex="-1"
      >
        <p class="menu-title">Preview source</p>
        {#each sources as s (s.id)}<button
            role="menuitemradio"
            aria-checked={s.current}
            disabled={s.state !== 'ready' && !s.current}
            data-state={s.state}
            title={s.detail}
            onclick={() => pickSource(s)}
          >
            <span class="dot" aria-hidden="true"></span><span class="option">
              <span>{s.label}</span><small>{sourceNote(s)}</small>
            </span>{#if s.current}<span class="check" aria-hidden="true">✓</span>{/if}
          </button>{/each}
        {#if !sources.length}<p class="menu-note" role="status">
            {sourcesLoading ? 'Checking which sources have a clip…' : sourcesError || 'No preview sources checked yet.'}
          </p>{/if}
        <div class="menu-foot">
          <button disabled={sourcesLoading || !!choosing} onclick={() => loadSources(true)}>
            <Icon name="refresh" size={13} />{sourcesLoading ? 'Checking…' : 'Check again'}
          </button>
        </div>
      </div>{:else if menu === 'store'}<div
        class="menu store-menu"
        role="menu"
        aria-label="Store"
        bind:this={menuEl}
        onkeydown={menuKey}
        tabindex="-1"
      >
        <p class="menu-title">Open in</p>
        {#each stores as l (l.id)}<button
            role="menuitemradio"
            aria-checked={storeLink?.id === l.id}
            data-state={l.exact ? 'ready' : 'search'}
            title={l.detail}
            onclick={() => selectStore(l.id)}
          >
            <span class="dot" aria-hidden="true"></span><span class="option">
              <span>{l.label}</span><small>{l.exact ? 'This release' : 'Search'}</small>
            </span>{#if storeLink?.id === l.id}<span class="check" aria-hidden="true">✓</span>{/if}
          </button>{/each}
        {#if !stores.length}<p class="menu-note" role="status">
            {linkLoading ? 'Matching store links…' : 'No store links yet.'}
          </p>{/if}
        <div class="menu-foot">
          <button disabled={!storeLink} onclick={copyLink}>Copy {storeLink?.label ?? ''} link</button>
        </div>
      </div>{:else if menu === 'more'}<div
        class="menu more-menu"
        role="menu"
        aria-label="More release actions"
        bind:this={menuEl}
        onkeydown={menuKey}
        tabindex="-1"
      >
        <button role="menuitem" disabled={!storeLink} onclick={copyLink}>
          Copy {storeLink?.label ?? 'store'} link
        </button>
        <button role="menuitem" disabled={!record.catalog.url} onclick={() => openLink('provider')}>
          Open catalog page
        </button>
        <button role="menuitem" onclick={() => openLink('youtube')}>Search on YouTube</button>
        <button role="menuitem" disabled={linkLoading} onclick={() => more(() => resolve(true))}>
          Retry store links
        </button>
        <button role="menuitem" onclick={() => more(onprograms)}>Program settings</button>
      </div>{/if}

    {#if error}<p class="status error" role="alert">{error}</p>{:else if notice}<p class="status" role="status">
        {notice}
      </p>{/if}
  </header>

  <div class="body">
    {#if why}<p class="why">{why}</p>{/if}
    {#if record.candidate.kind === 'track' && tracks?.releaseTitle}<p class="from">
        From <span>{tracks.releaseTitle}</span>
      </p>{/if}

    <section class="tracks" aria-label="Tracks">
      {#if trackLoading && !tracks}<Skeleton count={5} label="Loading tracks" />{/if}
      {#if trackError}<p class="quiet error">
          {trackError}
          <button class="text-button" disabled={trackLoading} onclick={() => loadTracks(true)}>Retry</button>
        </p>{/if}
      {#if tracks}<ol class:flames={tracks.popular && !bars} class:bars={tracks.popular && bars}>
          {#each tracks.tracks as track, i (track.key)}{@const on =
              previewId === record.id && previewTrackKey === track.key}
            <li>
              <button
                class="track"
                class:playing={on}
                disabled={!track.preview}
                aria-label={track.preview ? `${on ? 'Pause' : 'Play'} ${track.title}` : `${track.title}, no preview`}
                aria-pressed={on}
                onclick={() => onpreview(record, track.key)}
              >
                <span class="num">
                  <span class="digits">{track.disc > 1 ? `${track.disc}.` : ''}{track.number}</span><span
                    class="glyph"
                    aria-hidden="true"
                  >
                    <Icon name={on ? 'pause' : 'play'} size={12} />
                  </span>
                </span><span class="title">
                  {track.title}{#if track.artist && track.artist !== record.candidate.artist}<small>
                      {track.artist}
                    </small>{/if}
                </span>{#if tracks.popular}<TrackPopularity
                    score={track.popularity}
                    {bars}
                    arriving={false}
                    order={i}
                  />{/if}
              </button>
            </li>{/each}
        </ol>
        {#if !tracks.total}<p class="quiet">No track listing for this release.</p>{/if}
        {#if tracks.total > 50}<div class="pager">
            <button
              class="icon-button"
              aria-label="Previous tracks"
              disabled={trackLoading || !offset}
              onclick={() => loadTracks(false, Math.max(0, offset - 50))}
            >
              ‹
            </button><small>{offset + 1}–{Math.min(offset + 50, tracks.total)} of {tracks.total}</small><button
              class="icon-button"
              aria-label="Next tracks"
              disabled={trackLoading || offset + 50 >= tracks.total}
              onclick={() => loadTracks(false, offset + 50)}
            >
              ›
            </button>
          </div>{/if}
        {#if tracks.truncated}<p class="quiet">Showing the first 200 tracks.</p>{/if}{/if}
    </section>

    <details class="send" bind:open={sendOpen} ontoggle={() => remember('selecta.sendOpen', sendOpen ? '1' : '0')}>
      <summary>
        <span class="chevron" aria-hidden="true"></span>Send to program{#if link && !linkLoading}<small
            class="badge"
            class:ready={link.exact}
          >
            {link.exact ? 'Ready' : 'Needs Amazon match'}
          </small>{/if}
      </summary>
      <div class="send-body">
        {#if linkLoading}<Busy size="small" text="Matching Amazon Music" />{:else if link && !link.exact}<p
            class="quiet"
          >
            Programs get the Amazon Music link, and no exact match was found. Paste the release page to use it.
          </p>
          <div class="confirm">
            <input
              aria-label="Exact Amazon Music release URL"
              bind:value={mapping}
              placeholder="https://music.amazon…/albums/…"
            /><button disabled={!mapping} onclick={confirm}>Use</button>
          </div>{/if}
        {#if programs.length}<label>
            Program<select aria-label="Release external program" bind:value={program}>
              {#each programs as p (p.id)}<option value={String(p.id)}>{p.label}</option>{/each}
            </select>
          </label>{/if}
        {#key targetsLoaded}<DestinationPicker {roots} bind:value={selected} suggested={targets} hint />{/key}
        {#if programs.length}<button
            class="send-button"
            disabled={sending || !link?.exact || !selected || !program}
            onclick={send}
          >
            {sending ? 'Queuing…' : 'Send to program'}
          </button>{:else}<button class="send-button" onclick={onprograms}>Set up a program</button>{/if}
      </div>
    </details>
  </div>
</aside>

<style>
  .release-panel {
    flex: none;
    width: clamp(300px, 30%, 380px);
    min-height: 0;
    display: flex;
    flex-direction: column;
    border-left: 1px solid var(--line);
    background: var(--canvas);
    animation: panel-in 0.18s ease-out;
  }
  /* ---- Fixed header ---- */
  .head {
    position: relative;
    flex: none;
    padding: 20px 20px 14px;
    border-bottom: 1px solid var(--line);
  }
  .identity {
    display: grid;
    grid-template-columns: 64px minmax(0, 1fr) auto;
    gap: 14px;
    align-items: start;
  }
  .cover {
    width: 64px;
    height: 64px;
    border-radius: 6px;
    overflow: hidden;
    background: var(--panel);
    display: grid;
    place-items: center;
    color: var(--muted);
  }
  .cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .names {
    min-width: 0;
    padding-top: 2px;
  }
  h2 {
    margin: 0;
    font-size: 17px;
    font-weight: 550;
    line-height: 1.25;
    letter-spacing: -0.2px;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
  .names p {
    margin: 3px 0 0;
    font-size: 13px;
    color: var(--ink);
    opacity: 0.85;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .names small {
    display: block;
    margin-top: 2px;
    font-size: 11px;
    color: var(--muted);
    text-transform: capitalize;
  }
  .corner {
    display: flex;
    gap: 2px;
    margin: -4px -6px 0 0;
  }
  .icon-button {
    display: inline-grid;
    place-items: center;
    width: 30px;
    height: 30px;
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--muted);
  }
  .icon-button:hover:not(:disabled),
  .icon-button:focus-visible,
  .icon-button[aria-expanded='true'] {
    background: var(--panel);
    color: var(--ink);
  }
  .icon-button:disabled {
    opacity: 0.4;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 16px;
  }
  .split {
    display: flex;
    min-width: 0;
    height: 32px;
    border-radius: 16px;
  }
  .split > button {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    height: 100%;
    border: 1px solid var(--line);
    background: transparent;
    color: var(--ink);
    font-size: 12px;
    padding: 0 12px;
    min-width: 0;
  }
  .split > button:first-child {
    border-radius: 16px 0 0 16px;
  }
  .split > button:last-child {
    border-radius: 0 16px 16px 0;
    margin-left: -1px;
    padding: 0 10px 0 9px;
  }
  .split > button:hover:not(:disabled),
  .split > button[aria-expanded='true'] {
    background: var(--panel);
  }
  .play-split {
    flex: 1 1 auto;
  }
  .play-split .play {
    flex: none;
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
    padding: 0 14px 0 12px;
  }
  .play-split .play:hover:not(:disabled) {
    background: var(--accent);
    filter: brightness(1.08);
  }
  .play-split .play:disabled {
    background: var(--panel);
    border-color: var(--line);
    color: var(--muted);
  }
  .play-split .caret {
    flex: 0 1 auto;
    color: var(--muted);
  }
  .caret-label,
  .open-label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .store-split {
    flex: 0 1 auto;
    margin-left: auto;
  }
  .store-split .open {
    color: var(--muted);
  }
  .store-split .open:hover:not(:disabled) {
    color: var(--ink);
  }
  .save {
    flex: none;
  }
  .save.on {
    color: var(--accent);
  }
  .chevron {
    flex: none;
    width: 5px;
    height: 5px;
    margin-top: -3px;
    border-right: 1.5px solid currentColor;
    border-bottom: 1.5px solid currentColor;
    transform: rotate(45deg);
    opacity: 0.7;
  }
  .status {
    margin: 12px 0 0;
    font-size: 12px;
    color: var(--muted);
    line-height: 1.5;
  }
  .error {
    color: var(--error);
  }

  /* ---- Menus ---- */
  .menu {
    position: absolute;
    top: calc(100% - 8px);
    left: 16px;
    right: 16px;
    z-index: 40;
    display: grid;
    padding: 6px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--panel);
    box-shadow: 0 12px 32px #0005;
    animation: menu-in 0.12s ease-out;
    outline: none;
  }
  .more-menu {
    left: auto;
    width: 210px;
    top: 52px;
  }
  .menu-title {
    margin: 4px 8px 6px;
    font-size: 11px;
    color: var(--muted);
    letter-spacing: 0.2px;
  }
  .menu button {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--ink);
    text-align: left;
    font-size: 12.5px;
    padding: 8px 9px;
  }
  .menu button:hover:not(:disabled),
  .menu button:focus-visible {
    background: color-mix(in srgb, var(--ink) 7%, transparent);
    outline: none;
  }
  .menu button:disabled {
    opacity: 1;
    color: var(--muted);
  }
  .option {
    display: grid;
    flex: 1;
    min-width: 0;
    gap: 1px;
  }
  .option small {
    font-size: 11px;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .check {
    color: var(--accent);
    font-size: 12px;
  }
  .dot {
    flex: none;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    border: 1.5px solid var(--muted);
    box-sizing: border-box;
    opacity: 0.7;
  }
  [data-state='ready'] > .dot {
    background: var(--accent);
    border-color: var(--accent);
    opacity: 1;
  }
  [data-state='error'] > .dot {
    border-color: var(--error);
  }
  [data-state='off'] > .dot {
    border-style: dashed;
  }
  .menu-note {
    margin: 6px 9px 8px;
    font-size: 12px;
    color: var(--muted);
  }
  .menu-foot {
    margin-top: 4px;
    padding-top: 4px;
    border-top: 1px solid var(--line);
  }
  .menu-foot button {
    color: var(--muted);
    gap: 7px;
  }

  /* ---- Scrolling body ---- */
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 14px 20px 28px;
  }
  .why {
    margin: 0 0 14px;
    font-size: 12.5px;
    line-height: 1.6;
    color: var(--muted);
  }
  .from {
    margin: -6px 0 14px;
    font-size: 12px;
    color: var(--muted);
  }
  .from span {
    color: var(--ink);
  }
  .quiet {
    margin: 8px 0;
    font-size: 12px;
    color: var(--muted);
    line-height: 1.55;
  }
  .text-button {
    border: 0;
    background: transparent;
    padding: 0 0 0 4px;
    font-size: 12px;
    color: var(--ink);
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .tracks ol {
    list-style: none;
    margin: 0 -8px;
    padding: 0;
  }
  .track {
    display: flex;
    align-items: baseline;
    gap: 12px;
    width: 100%;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--ink);
    text-align: left;
    font-size: 13px;
    padding: 7px 8px;
  }
  .track:hover:not(:disabled),
  .track:focus-visible {
    background: var(--panel);
  }
  .track:disabled {
    opacity: 1;
    color: var(--muted);
  }
  .track.playing {
    color: var(--accent);
  }
  .num {
    position: relative;
    flex: none;
    width: 22px;
    text-align: right;
    font-size: 11.5px;
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }
  .glyph {
    position: absolute;
    right: 0;
    top: 50%;
    transform: translateY(-50%);
    display: none;
    color: var(--ink);
  }
  .track:hover:not(:disabled) .digits,
  .track:focus-visible:not(:disabled) .digits,
  .track.playing .digits {
    visibility: hidden;
  }
  .track:hover:not(:disabled) .glyph,
  .track:focus-visible:not(:disabled) .glyph,
  .track.playing .glyph {
    display: block;
  }
  .track.playing .glyph {
    color: var(--accent);
  }
  .title {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
    line-height: 1.4;
  }
  .title small {
    margin-left: 6px;
    font-size: 11.5px;
    color: var(--muted);
  }
  /* Track popularity in the album colours' place, at the end of every row so the titles stay lined up. */
  .tracks ol {
    --album-ink: var(--ink);
    --album-muted: var(--muted);
    --album-emphasis: var(--ink);
  }
  .track :global(:is(.popularity, .no-popularity)) {
    flex: none;
    align-self: center;
  }
  .flames :global(:is(.popularity, .no-popularity)) {
    width: 15px;
  }
  .bars :global(:is(.popularity, .no-popularity)) {
    width: 48px;
  }
  .track.playing :global(.popularity) {
    color: var(--accent);
  }
  .pager {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    margin-top: 10px;
  }
  .pager small {
    font-size: 11px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }

  /* ---- Send to program ---- */
  .send {
    margin-top: 22px;
    border-top: 1px solid var(--line);
    padding-top: 6px;
  }
  .send summary {
    display: flex;
    align-items: center;
    gap: 10px;
    list-style: none;
    cursor: pointer;
    padding: 10px 0;
    font-size: 13px;
    color: var(--ink);
  }
  .send summary::-webkit-details-marker {
    display: none;
  }
  .send summary .chevron {
    transform: rotate(-45deg);
    margin: 0 2px 0 0;
    transition: transform 0.15s;
  }
  .send[open] summary .chevron {
    transform: rotate(45deg);
    margin-top: -3px;
  }
  .badge {
    margin-left: auto;
    font-size: 11px;
    color: var(--muted);
  }
  .badge.ready {
    color: var(--accent);
  }
  .send-body {
    display: grid;
    gap: 12px;
    padding: 4px 0 6px;
  }
  .send-body .quiet {
    margin: 0;
  }
  .send-body label {
    display: grid;
    gap: 6px;
    font-size: 11px;
    color: var(--muted);
  }
  .confirm {
    display: flex;
    gap: 6px;
  }
  select,
  input {
    font-size: 12px;
    width: 100%;
    min-width: 0;
  }
  .confirm button,
  .send-button {
    font-size: 12px;
    border: 1px solid var(--line);
    background: var(--field);
    padding: 8px 12px;
    border-radius: 6px;
  }
  .send-button {
    font-weight: 600;
    padding: 10px 12px;
  }

  @keyframes panel-in {
    from {
      opacity: 0;
    }
  }
  @keyframes menu-in {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .release-panel,
    .menu {
      animation: none;
    }
    .send summary .chevron {
      transition: none;
    }
  }
  /* Narrow windows: the panel covers the grid instead of squeezing it. */
  @media (max-width: 760px) {
    .release-panel {
      position: absolute;
      inset: 0;
      width: auto;
      z-index: 30;
      border-left: 0;
    }
  }
</style>
