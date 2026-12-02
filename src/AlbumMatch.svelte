<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Thumbnail from './Thumbnail.svelte';
  import { message, type Group } from './lib/types';
  let { album, onclose, onsaved }: { album: Group; onclose: () => void; onsaved: () => void } = $props();

  type Candidate = {
    id: string;
    source: string;
    title: string;
    artist: string;
    year: number | null;
    tracks: number | null;
    detail: string;
    fit: number;
    artKey: string | null;
  };
  type Field = 'album' | 'albumArtist' | 'year' | 'genre';
  type Remote = { disc: number; track: number; title: string; artist: string; seconds: number | null };
  type Row = {
    id: number;
    disc: number;
    track: number;
    title: string;
    artist: string;
    seconds: number;
    match: Remote | null;
  };
  type Diff = {
    review: unknown;
    trackReview: string;
    confidence: 'exact' | 'good' | 'weak';
    matched: number;
    remote: number;
    releaseYear: number | null;
    album: Record<Field, { from: string | number | null; mixed: boolean; to: string | number | null }>;
    tracks: Row[];
  };
  const fields: Field[] = ['album', 'albumArtist', 'year', 'genre'];
  const labels: Record<Field, string> = { album: 'Title', albumArtist: 'Album artist', year: 'Year', genre: 'Genre' };
  const confidenceLabel = { exact: 'Exact match', good: 'Good match', weak: 'Weak match' };

  let dialog: HTMLDialogElement;
  let query = $state('');
  let candidates = $state<Candidate[]>([]);
  let failed = $state<string[]>([]);
  let searching = $state(false);
  let selected = $state<string | null>(null);
  let diff = $state<Diff | null>(null);
  let loading = $state(false);
  let applying = $state(false);
  let error = $state('');
  let notice = $state('');
  let writeTags = $state(true);
  let albumOn = $state<Record<Field, boolean>>({ album: false, albumArtist: false, year: false, genre: false });
  let rowOn = $state<Record<number, boolean>>({});
  let cols = $state({ title: true, artist: true, numbers: true });
  let active = true;
  let ticket = 0;

  void invoke<{ writeTags: boolean }>('collection_action', { action: { kind: 'settings' } })
    .then((info) => (writeTags = info.writeTags))
    .catch(() => {});

  const differs = (f: Field, d: Diff) => {
    const v = d.album[f];
    return v.to !== null && v.to !== '' && (v.mixed || v.from !== v.to);
  };
  function changes(row: Row) {
    const m = row.match;
    if (!m || !rowOn[row.id]) return null;
    const out: { id: number; title?: string; artist?: string; track?: number; disc?: number } = { id: row.id };
    if (cols.title && m.title !== row.title) out.title = m.title;
    if (cols.artist && m.artist !== row.artist) out.artist = m.artist;
    if (cols.numbers && m.track !== row.track) out.track = m.track;
    if (cols.numbers && m.disc !== row.disc) out.disc = m.disc;
    return Object.keys(out).length > 1 ? out : null;
  }
  const trackPatches = $derived(diff ? diff.tracks.map(changes).filter((p) => p !== null) : []);
  const albumCount = $derived(diff ? fields.filter((f) => albumOn[f] && differs(f, diff!)).length : 0);
  const total = $derived(albumCount + trackPatches.reduce((n, p) => n + Object.keys(p).length - 1, 0));
  const multiDisc = $derived(!!diff && new Set(diff.tracks.map((t) => t.match?.disc ?? t.disc)).size > 1);
  const busy = $derived(searching || loading || applying);

  function time(seconds: number | null) {
    if (seconds === null || !Number.isFinite(seconds)) return '';
    const s = Math.round(seconds);
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
  }
  function meta(c: Candidate) {
    return [c.year, c.tracks !== null ? `${c.tracks} track${c.tracks === 1 ? '' : 's'}` : null, c.detail]
      .filter(Boolean)
      .join(' · ');
  }
  const number = (disc: number, track: number) => (multiDisc ? `${disc || 1}.${track || '–'}` : String(track || '–'));

  async function search() {
    if (searching) return;
    searching = true;
    error = '';
    try {
      const result = await invoke<{ query: string; candidates: Candidate[]; failed: string[] }>('collection_action', {
        action: { kind: 'matchSearch', key: album.key, query },
      });
      if (!active) return;
      candidates = result.candidates;
      failed = result.failed;
      if (!query) query = result.query;
      if (candidates[0]) void pick(candidates[0].id);
      else diff = null;
    } catch (e) {
      if (active) error = message(e);
    } finally {
      if (active) searching = false;
    }
  }

  async function pick(id: string) {
    if (applying) return;
    const mine = ++ticket;
    selected = id;
    loading = true;
    error = '';
    try {
      const result = await invoke<Diff>('collection_action', { action: { kind: 'matchRelease', key: album.key, id } });
      if (!active || mine !== ticket) return;
      diff = result;
      for (const f of fields) albumOn[f] = f !== 'genre' && differs(f, result);
      rowOn = Object.fromEntries(result.tracks.map((t) => [t.id, !!t.match]));
    } catch (e) {
      if (active && mine === ticket) {
        diff = null;
        error = message(e);
      }
    } finally {
      if (active && mine === ticket) loading = false;
    }
  }

  async function apply() {
    if (!diff || busy || total === 0) return;
    applying = true;
    error = '';
    try {
      const patch = Object.fromEntries(
        fields.filter((f) => albumOn[f] && differs(f, diff!)).map((f) => [f, { value: diff!.album[f].to }])
      );
      const result = await invoke<{ files?: { keptInApp: number; reason: string | null } }>('collection_action', {
        action: {
          kind: 'matchApply',
          key: album.key,
          review: diff.review,
          trackReview: diff.trackReview,
          patch,
          tracks: trackPatches,
        },
      });
      if (!active) return;
      onsaved();
      if (result?.files?.keptInApp) {
        notice = `Applied. ${result.files.keptInApp} track${result.files.keptInApp === 1 ? '' : 's'} saved in Selecta only. ${result.files.reason ?? ''}`;
        diff = null;
        candidates = [];
      } else onclose();
    } catch (e) {
      if (active) error = message(e);
    } finally {
      if (active) applying = false;
    }
  }

  onMount(() => {
    dialog.showModal();
    void search();
    return () => {
      active = false;
    };
  });
</script>

<dialog
  bind:this={dialog}
  oncancel={(event) => {
    if (applying) event.preventDefault();
    else onclose();
  }}
  aria-labelledby="album-match-title"
>
  <header>
    <div class="heading">
      <p class="eyebrow">Match online</p>
      <h2 id="album-match-title">{album.label}</h2>
    </div>
    <button type="button" class="close" aria-label="Close" disabled={applying} onclick={onclose}>×</button>
  </header>

  {#if notice}
    <div class="done" role="status">
      <p>{notice}</p>
      <button type="button" class="primary" onclick={onclose}>Done</button>
    </div>
  {:else}
    <form
      class="search"
      onsubmit={(event) => {
        event.preventDefault();
        void search();
      }}
    >
      <input
        aria-label="Search MusicBrainz and Deezer"
        placeholder="Artist and album"
        maxlength="256"
        bind:value={query}
        disabled={applying}
      />
      <button type="submit" disabled={busy}>{searching ? 'Searching…' : 'Search'}</button>
    </form>

    {#if candidates.length}
      <div class="candidates" role="listbox" aria-label="Releases">
        {#each candidates as c (c.id)}
          <button
            type="button"
            role="option"
            aria-selected={selected === c.id}
            class="candidate"
            class:on={selected === c.id}
            disabled={applying}
            onclick={() => void pick(c.id)}
            title={`${c.title} — ${c.artist}`}
          >
            <span class="art"><Thumbnail artKey={c.artKey} label={c.title} small /></span>
            <span class="text">
              <strong>{c.title}</strong>
              <small>{c.artist}</small>
              <small class="meta">{meta(c)}</small>
            </span>
            <em>{c.source === 'MusicBrainz' ? 'MB' : 'DZ'}</em>
          </button>
        {/each}
      </div>
    {:else if !searching}
      <p class="empty">{error ? '' : 'No releases found. Try fewer or different words.'}</p>
    {/if}
    {#if failed.length}<p class="quiet-note">{failed.join(' · ')}</p>{/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}

    <div class="body" class:dim={loading} aria-busy={loading}>
      {#if diff}
        <div class="summary">
          <span class={`pill ${diff.confidence}`}>{confidenceLabel[diff.confidence]}</span>
          <span>
            {diff.matched} of {diff.tracks.length} tracks paired{diff.remote !== diff.tracks.length
              ? ` · release has ${diff.remote}`
              : ''}
          </span>
          {#if diff.releaseYear && diff.album.year.to && diff.releaseYear !== diff.album.year.to}
            <span class="muted">Original {diff.album.year.to} · this edition {diff.releaseYear}</span>
          {/if}
        </div>

        <section>
          <h3>Album</h3>
          <div class="album">
            {#each fields as f}
              {@const v = diff.album[f]}
              {@const change = differs(f, diff)}
              <label class="arow" class:same={!change} class:off={change && !albumOn[f]}>
                <input type="checkbox" disabled={!change || applying} bind:checked={albumOn[f]} />
                <span class="k">{labels[f]}</span>
                {#if v.to === null || v.to === ''}
                  <span class="muted">Not provided</span>
                {:else if change}
                  <span class="v">
                    <s>{v.mixed ? 'Mixed' : (v.from ?? 'Empty')}</s><span class="arrow">→</span><b>{v.to}</b>
                  </span>
                {:else}
                  <span class="v muted">{v.to}</span>
                {/if}
              </label>
            {/each}
          </div>
        </section>

        <section>
          <div class="tracks-head">
            <h3>Tracks</h3>
            <div class="chips" role="group" aria-label="Fields to apply to tracks">
              <button type="button" class="chip" aria-pressed={cols.title} onclick={() => (cols.title = !cols.title)}>
                Titles
              </button><button
                type="button"
                class="chip"
                aria-pressed={cols.artist}
                onclick={() => (cols.artist = !cols.artist)}
              >
                Artists
              </button><button
                type="button"
                class="chip"
                aria-pressed={cols.numbers}
                onclick={() => (cols.numbers = !cols.numbers)}
              >
                Numbers
              </button>
            </div>
          </div>
          <ol class="tracks">
            {#each diff.tracks as t (t.id)}
              {@const m = t.match}
              {@const on = !!m && rowOn[t.id]}
              <li class:unmatched={!m} class:off={!!m && !rowOn[t.id]}>
                <input
                  type="checkbox"
                  aria-label={`Apply match to ${t.title}`}
                  disabled={!m || applying}
                  bind:checked={rowOn[t.id]}
                />
                {#if m}
                  {@const numberChange = cols.numbers && (m.track !== t.track || m.disc !== t.disc)}
                  <span class="n" class:changed={on && numberChange}>
                    {numberChange && on ? number(m.disc, m.track) : number(t.disc, t.track)}
                  </span>
                  <span class="cell">
                    {#if on && cols.title && m.title !== t.title}<b>{m.title}</b><s>{t.title}</s>{:else}<span>
                        {t.title}
                      </span>{/if}
                  </span>
                  <span class="cell artist">
                    {#if on && cols.artist && m.artist !== t.artist}<b>{m.artist}</b><s>{t.artist}</s>{:else}<span
                        class="muted"
                      >
                        {t.artist}
                      </span>{/if}
                  </span>
                  <span class="time" title={m.seconds !== null ? `Release: ${time(m.seconds)}` : ''}>
                    {time(t.seconds)}
                  </span>
                {:else}
                  <span class="n">{number(t.disc, t.track)}</span>
                  <span class="cell"><span>{t.title}</span></span>
                  <span class="cell artist muted">No match · kept</span>
                  <span class="time">{time(t.seconds)}</span>
                {/if}
              </li>
            {/each}
          </ol>
        </section>
      {:else if loading || searching}
        <div class="skeleton" aria-hidden="true"><i></i><i></i><i></i><i></i></div>
      {/if}
    </div>

    <footer>
      <p class="hint">
        {writeTags
          ? 'Checked changes are written into the files, with backups.'
          : 'Checked changes are kept in Selecta.'}
      </p>
      <button type="button" class="primary" disabled={busy || total === 0} onclick={() => void apply()}>
        {applying ? 'Applying…' : total ? `Apply ${total} change${total === 1 ? '' : 's'}` : 'Nothing to change'}
      </button>
    </footer>
  {/if}
</dialog>

<style>
  dialog[open] {
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: min(820px, calc(100vw - 24px));
    max-height: min(88vh, 860px);
    padding: 18px 20px 16px;
    overflow: hidden;
    background: var(--panel);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 14px;
    box-shadow: 0 20px 70px #0006;
  }
  dialog::backdrop {
    background: #0b0919a6;
    backdrop-filter: blur(6px);
  }
  header,
  footer,
  .tracks-head,
  .done {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  header {
    align-items: flex-start;
  }
  .heading {
    min-width: 0;
  }
  .eyebrow {
    color: var(--muted);
    font-size: 10px;
    letter-spacing: 0.6px;
    text-transform: uppercase;
  }
  h2 {
    margin: 2px 0 0;
    font-size: 16px;
    font-weight: 600;
    letter-spacing: -0.2px;
    overflow-wrap: anywhere;
  }
  h3 {
    margin: 0;
    font-size: 11px;
    font-weight: 600;
    color: var(--muted);
    letter-spacing: 0.3px;
  }
  p {
    margin: 0;
  }
  .muted,
  .hint,
  .quiet-note,
  .empty {
    color: var(--muted);
  }
  .hint,
  .quiet-note,
  .empty {
    font-size: 11px;
  }
  .error {
    color: var(--error);
    font-size: 12px;
  }
  button,
  input:not([type='checkbox']) {
    font: inherit;
    font-size: 12px;
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 8px;
  }
  button {
    background: var(--field);
    padding: 7px 14px;
    cursor: pointer;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  button.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent, #fff);
  }
  .close {
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--muted);
    font-size: 18px;
    line-height: 1;
  }
  input[type='checkbox'] {
    margin: 0;
    accent-color: var(--accent);
  }

  .search {
    display: flex;
    gap: 8px;
  }
  .search input {
    flex: 1;
    min-width: 0;
    padding: 8px 11px;
    background: var(--field);
  }
  .search input:focus {
    outline: none;
    border-color: var(--accent);
  }

  .candidates {
    display: flex;
    gap: 8px;
    overflow-x: auto;
    padding-bottom: 4px;
    scrollbar-width: thin;
  }
  .candidate {
    position: relative;
    flex: 0 0 214px;
    display: flex;
    gap: 10px;
    align-items: center;
    padding: 8px;
    text-align: left;
    background: transparent;
    border-color: var(--line);
    border-radius: 10px;
    transition:
      border-color 0.12s,
      background 0.12s;
  }
  .candidate:hover:not(:disabled) {
    background: var(--field);
  }
  .candidate.on {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }
  .art {
    flex: 0 0 44px;
    width: 44px;
    height: 44px;
    border-radius: 6px;
    overflow: hidden;
    background: var(--field);
  }
  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
    gap: 1px;
  }
  .text strong,
  .text small {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .text strong {
    font-size: 12px;
    font-weight: 600;
    padding-right: 18px;
  }
  .text small {
    font-size: 11px;
    color: var(--muted);
  }
  .text .meta {
    font-size: 10px;
  }
  .candidate em {
    position: absolute;
    top: 7px;
    right: 8px;
    font-style: normal;
    font-size: 9px;
    letter-spacing: 0.4px;
    color: var(--muted);
  }

  .body {
    flex: 1;
    min-height: 160px;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 16px;
    transition: opacity 0.15s;
  }
  .body.dim {
    opacity: 0.45;
    pointer-events: none;
  }
  .summary {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
    font-size: 12px;
  }
  .pill {
    font-size: 11px;
    font-weight: 600;
    padding: 3px 9px;
    border-radius: 999px;
    border: 1px solid currentColor;
  }
  .pill.exact {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }
  .pill.good {
    color: var(--ink);
    border-color: var(--line);
    background: var(--field);
  }
  .pill.weak {
    color: var(--error);
    background: color-mix(in srgb, var(--error) 10%, transparent);
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .album {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 2px 16px;
  }
  .arow {
    display: grid;
    grid-template-columns: 16px 86px minmax(0, 1fr);
    align-items: center;
    gap: 8px;
    min-height: 30px;
    font-size: 12px;
    cursor: pointer;
  }
  .arow.same,
  .arow.same input {
    cursor: default;
  }
  .arow .k {
    color: var(--muted);
    font-size: 11px;
  }
  .v {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .arrow {
    margin: 0 6px;
    color: var(--muted);
  }
  s {
    color: var(--muted);
    text-decoration-color: color-mix(in srgb, var(--muted) 60%, transparent);
  }
  b {
    font-weight: 600;
    color: var(--ink);
  }
  .arow.off b,
  li.off b {
    font-weight: 400;
    color: var(--muted);
  }

  .chips {
    display: flex;
    gap: 4px;
  }
  .chip {
    padding: 3px 10px;
    font-size: 11px;
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
  }
  .chip[aria-pressed='true'] {
    color: var(--ink);
    border-color: color-mix(in srgb, var(--accent) 60%, var(--line));
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }

  .tracks {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .tracks li {
    display: grid;
    grid-template-columns: 16px 34px minmax(0, 1.3fr) minmax(0, 1fr) 40px;
    gap: 10px;
    align-items: center;
    padding: 6px 4px;
    border-top: 1px solid color-mix(in srgb, var(--line) 60%, transparent);
    font-size: 12px;
  }
  .tracks li:first-child {
    border-top: 0;
  }
  .tracks li.unmatched {
    opacity: 0.55;
  }
  .n,
  .time {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    font-size: 11px;
  }
  .n.changed {
    color: var(--accent);
    font-weight: 600;
  }
  .time {
    text-align: right;
  }
  .cell {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .cell > * {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .cell s {
    font-size: 10px;
  }
  .artist {
    font-size: 11px;
  }

  .skeleton {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .skeleton i {
    display: block;
    height: 14px;
    border-radius: 6px;
    background: var(--field);
    animation: pulse 1.2s ease-in-out infinite;
  }
  .skeleton i:nth-child(2) {
    width: 80%;
  }
  .skeleton i:nth-child(3) {
    width: 90%;
  }
  .skeleton i:nth-child(4) {
    width: 60%;
  }
  @keyframes pulse {
    50% {
      opacity: 0.5;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .skeleton i {
      animation: none;
    }
  }

  footer {
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }
  .done {
    flex-direction: column;
    align-items: flex-start;
    font-size: 12px;
  }

  @media (max-width: 560px) {
    dialog[open] {
      padding: 14px;
    }
    .album {
      grid-template-columns: 1fr;
    }
    .tracks li {
      grid-template-columns: 16px 30px minmax(0, 1fr) 36px;
    }
    .tracks .artist {
      display: none;
    }
  }
</style>
