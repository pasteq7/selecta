<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from './Icon.svelte';
  import PhoneFolder from './PhoneFolder.svelte';
  import PhoneSources from './PhoneSources.svelte';
  import {
    act,
    attempt,
    outcome,
    pending,
    phone,
    progress,
    savePhone,
    syncing,
    type Format,
    type Place,
    type Settings,
  } from './lib/phone.svelte';
  import { LIBRARY_CHANGED, onPush } from './lib/push';
  import { plural, size } from './lib/statsFormat';
  import { message } from './lib/types';
  // Keeps chosen music on a phone connected by USB: what to keep, in which format, and one button to bring it up to date.

  const formats: [Format, string, number][] = [
    ['opus', 'Opus · smallest', 128],
    ['vorbis', 'Ogg Vorbis', 160],
    ['mp3', 'MP3 · plays everywhere', 192],
    ['aac', 'AAC (M4A)', 192],
    ['original', 'Original files', 128],
  ];
  const bitrates = [96, 128, 160, 192, 256, 320];

  const status = $derived(phone.status);
  const places = $derived(status?.targets ?? []);
  const job = $derived(status?.job ?? null);
  const busy = $derived(syncing(job));

  // The storage shown: the one picked last, unless only another one is connected.
  let picked = $state(Number(localStorage.getItem('selecta.phonePlace')) || 0);
  const rank = (p: Place) => [p.storage ? 1 : 0, p.synced, p.settings.sources.length, p.storage?.free ?? 0];
  const best = $derived(
    [...places].sort((a, b) => {
      const [x, y] = [rank(a), rank(b)];
      const i = x.findIndex((v, n) => v !== y[n]);
      return i < 0 ? 0 : y[i] - x[i];
    })[0]
  );
  const place = $derived.by(() => {
    if (busy) return places.find((p) => p.id === job!.target) ?? best;
    const last = places.find((p) => p.id === picked);
    return last && (last.storage || !places.some((p) => p.storage)) ? last : best;
  });
  function pick(id: number) {
    picked = id;
    localStorage.setItem('selecta.phonePlace', String(id));
  }
  const phones = $derived(new Set(places.map((p) => p.phone)).size);

  const settings = $derived(phone.unsaved?.id === place?.id ? phone.unsaved!.settings : place?.settings);
  const change = (patch: Partial<Settings>) => {
    if (place && settings) savePhone(place.id, { ...$state.snapshot(settings), ...patch });
  };

  const review = $derived(place?.review ?? null);
  const changes = $derived(place?.storage ? (review?.changes ?? null) : null);
  const checking = $derived(!!phone.unsaved || !review || review.checking);
  const waiting = $derived(pending(changes));
  const onlyRemoves = $derived(!!changes && !changes.add && !changes.move && !changes.replace && !!changes.remove);

  // How the storage will be filled after the sync, in shares of its size.
  const space = $derived.by(() => {
    const s = place?.storage;
    if (!s?.capacity || !changes) return null;
    const share = (bytes: number) => Math.max(0, Math.min(100, (bytes / s.capacity) * 100));
    return {
      other: share(s.capacity - changes.free - changes.used),
      kept: share(changes.used - changes.freed),
      added: share(changes.needed),
      after: Math.max(0, changes.free + changes.freed - changes.needed),
      capacity: s.capacity,
    };
  });

  // The tracks behind a count, read when it is opened and again when the count changes.
  type Change = 'add' | 'move' | 'replace' | 'remove' | 'lists';
  const PAGE = 200;
  let choosing = $state(false);
  let open = $state<Change | null>(null);
  let rows = $state<{ title: string; detail: string }[]>([]);
  let listError = $state('');
  let asked = 0;
  async function list(next = false) {
    const mine = ++asked;
    if (!place || !open) return;
    listError = '';
    try {
      const found = await act<typeof rows>('changes', {
        target: place.id,
        change: open,
        offset: next ? rows.length : 0,
      });
      if (mine === asked) rows = next ? [...rows, ...found] : found;
    } catch (e) {
      if (mine === asked) listError = message(e);
    }
  }
  $effect(() => {
    void [open, place?.id, changes?.add, changes?.move, changes?.replace, changes?.remove, changes?.lists];
    if (open && !changes?.[open]) open = null;
    else if (open && !checking) void list();
  });
  const counts = $derived<[Change, number, string][]>(
    changes
      ? [
          ['add', changes.add, 'to add'],
          ['move', changes.move, 'to move'],
          ['replace', changes.replace, 'to update'],
          ['remove', changes.remove, 'to remove'],
          ['lists', changes.lists, changes.lists === 1 ? 'playlist' : 'playlists'],
        ]
      : []
  );

  // A storage not looked at since Selecta started has no count yet.
  $effect(() => {
    if (place && !place.review) void attempt('check', { target: place.id });
  });
  onMount(() => {
    // What a sync would do follows the library, once it is quiet.
    let timer: ReturnType<typeof setTimeout>;
    const unpush = onPush(LIBRARY_CHANGED, () => {
      clearTimeout(timer);
      timer = setTimeout(() => {
        if (place && !busy) void attempt('check', { target: place.id });
      }, 2000);
    });
    return () => {
      clearTimeout(timer);
      unpush();
    };
  });

  const left = $derived.by(() => {
    if (!job || job.phase !== 'copying' || job.copied < 5 || !job.bytes) return '';
    const spent = Date.now() - job.started;
    if (spent < 8000) return '';
    const minutes = Math.ceil(((spent / job.bytes) * Math.max(0, job.total - job.bytes)) / 60000);
    return minutes > 1 ? `about ${minutes} min left` : 'less than a minute left';
  });
  const syncedAt = $derived(
    place?.synced
      ? new Date(place.synced * 1000).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })
      : ''
  );
</script>

{#if choosing && place && settings && !busy}<PhoneFolder
    {place}
    folder={settings.folder}
    onchoose={(folder) => change({ folder })}
    onclose={() => (choosing = false)}
  />{/if}
<section class="phone">
  <div class="page">
    <header class="heading">
      <div>
        <h1>{place?.phone ?? status?.locked[0] ?? 'Phone'}</h1>
        <p class="state" role="status">
          <span class="dot" class:on={!!place?.storage} aria-hidden="true"></span>
          {#if place?.storage}Connected{:else if status?.locked.length}Connected, but locked{:else}Not connected{/if}
          {#if syncedAt}<span class="muted">· Last synced {syncedAt}</span>{/if}
        </p>
      </div>
      <div class="tools">
        {#if places.length > 1}<div class="places" role="group" aria-label="Storage">
            {#each places as p (p.id)}<button
                aria-pressed={p.id === place?.id}
                disabled={busy}
                title={p.storage ? `${size(p.storage.free)} free` : 'Not connected'}
                onclick={() => pick(p.id)}
              >
                {phones > 1 ? `${p.phone} · ${p.label}` : p.label}
              </button>{/each}
          </div>{/if}
        <button
          class="secondary again"
          disabled={busy || status?.looking}
          title="Look for the phone and read its files again"
          onclick={() => void attempt('look')}
        >
          <Icon name="refresh" size={14} />{status?.looking ? 'Looking…' : 'Refresh'}
        </button>
      </div>
    </header>

    {#if !place?.storage}<p class="hint">
        {#if status?.locked.length}Unlock {status.locked[0]} and choose <strong>File transfer</strong> in its USB notification.{:else}Plug
          the phone in with its USB cable, unlock it and choose <strong>File transfer</strong>.{/if}
        {#if place}You can choose music meanwhile.{/if}
      </p>{/if}

    {#if place && settings}<div class="columns">
        <PhoneSources sources={settings.sources} disabled={busy} onchange={(sources) => change({ sources })} />

        <div class="side">
          <section class="card" aria-labelledby="phone-format">
            <h2 id="phone-format">Format</h2>
            <div class="fields">
              <select
                aria-label="Format"
                disabled={busy}
                value={settings.format}
                onchange={(e) => {
                  const format = e.currentTarget.value as Format;
                  change({ format, kbps: formats.find(([f]) => f === format)![2] });
                }}
              >
                {#each formats as [value, label] (value)}<option {value}>{label}</option>{/each}
              </select>
              {#if settings.format !== 'original'}<select
                  aria-label="Bitrate"
                  disabled={busy}
                  value={settings.kbps}
                  onchange={(e) => change({ kbps: Number(e.currentTarget.value) })}
                >
                  {#each bitrates as b (b)}<option value={b}>{b} kbps</option>{/each}
                </select>{/if}
            </div>
            {#if settings.format === 'original'}<p class="note">Files are copied as they are.</p>{:else}<label
                class="check"
              >
                <input
                  type="checkbox"
                  disabled={busy}
                  checked={settings.convertLossy}
                  onchange={(e) => change({ convertLossy: e.currentTarget.checked })}
                /><span>
                  Convert compressed files too
                  <small>Off, MP3s and other small files are copied as they are and keep their quality.</small>
                </span>
              </label>{/if}
          </section>

          <section class="card" aria-labelledby="phone-sync" aria-busy={checking}>
            <h2 id="phone-sync">On the phone</h2>
            {#if review && !review.error}<p class="total">
                <strong>{plural(review.tracks, 'song')}</strong>{#if review.tracks}&nbsp;· about {size(
                    review.bytes
                  )}{/if}
              </p>{/if}
            {#if space}<div
                class="space"
                role="img"
                aria-label={`${size(space.after)} free of ${size(space.capacity)} after the sync`}
              >
                <i class="other" style:width={`${space.other}%`}></i><i class="kept" style:width={`${space.kept}%`}
                ></i><i class="added" class:over={!!changes?.short} style:width={`${space.added}%`}></i>
              </div>
              <p class="legend">
                <span class="other">Other files</span><span class="kept">Selecta</span>{#if changes?.needed}<span
                    class="added"
                  >
                    To copy
                  </span>{/if}<span class="after">{size(space.after)} free after</span>
              </p>{/if}

            <div class="folder">
              <Icon name="folder" size={16} /><span title={settings.folder}>{settings.folder}</span><button
                class="secondary"
                disabled={busy}
                onclick={() => (choosing = true)}
              >
                Change folder
              </button>
            </div>

            {#if busy && job}<div class="running">
                <progress value={progress(job)} aria-label="Sync progress"></progress>
                <p>
                  {#if job.state === 'stopping'}<strong>Stopping…</strong>{:else if job.phase === 'comparing'}<strong>
                      Reading the phone…
                    </strong>{:else if job.phase === 'lists'}<strong>
                      Updating playlists…
                    </strong>{:else if job.phase === 'removing'}<strong>
                      Removing {Math.min(job.removed + 1, job.toRemove).toLocaleString()} of {job.toRemove.toLocaleString()}
                    </strong>{:else}<strong>
                      Copying {Math.min(job.copied + job.failed.length + 1, job.toCopy).toLocaleString()} of {job.toCopy.toLocaleString()}
                    </strong>{#if left}<span class="muted">· {left}</span>{/if}{/if}
                </p>
                <p class="muted last" title={job.last}>
                  {job.phase === 'removing' || job.phase === 'lists'
                    ? 'A phone that was just plugged in can take a few minutes for this. Leave it connected.'
                    : job.last}
                </p>
                <button class="secondary" disabled={job.state === 'stopping'} onclick={() => void attempt('cancel')}>
                  Stop
                </button>
              </div>{:else}
              {#if job && job.target === place.id}<div
                  class="result"
                  class:bad={job.state === 'failed'}
                  role={job.state === 'failed' ? 'alert' : 'status'}
                >
                  <div>
                    <p>{outcome(job)}</p>
                    {#if job.failed.length}<details>
                        <summary>Songs that could not be copied</summary>
                        <ul>
                          {#each job.failed as [name, why], i (i)}<li>{name}<small>{why}</small></li>{/each}
                        </ul>
                      </details>{/if}
                  </div>
                  <button class="icon" aria-label="Dismiss" onclick={() => void attempt('dismiss')}>
                    <Icon name="close" size={14} />
                  </button>
                </div>{/if}
              {#if review?.error}<p class="problem" role="alert">{review.error}</p>{:else if changes}
                {#if waiting}<div class="counts" role="group" aria-label="What a sync changes">
                    {#each counts.filter((c) => c[1]) as [key, n, text] (key)}<button
                        aria-expanded={open === key}
                        onclick={() => (open = open === key ? null : key)}
                      >
                        <strong>{n.toLocaleString()}</strong>
                        {text}
                      </button>{/each}
                  </div>
                  {#if open}<ul class="rows">
                      {#each rows as r, i (i)}<li>
                          <span>{r.title}</span><small>{r.detail}</small>
                        </li>{/each}
                      {#if listError}<li role="alert">
                          {listError}
                        </li>{:else if rows.length && rows.length % PAGE === 0 && rows.length < (changes[open] ?? 0)}<li>
                          <button class="quiet" onclick={() => void list(true)}>Show more</button>
                        </li>{/if}
                    </ul>{/if}{:else if !settings.sources.length}<p class="muted">
                    Tick the music you want on the phone.
                  </p>{:else if !checking}<p class="uptodate">
                    <Icon name="check" size={16} />{changes.unavailable ? 'Nothing to copy now' : 'Up to date'}
                  </p>{/if}
                {#if changes.unavailable}<p class="note">
                    {plural(changes.unavailable, 'song')} can't be copied now: the music folder is not available on this PC.
                  </p>{/if}
                {#if !settings.sources.length && changes.remove}<p class="problem">
                    No music is ticked, so a sync removes everything Selecta copied here.
                  </p>{/if}
                {#if changes.short}<p class="problem" role="alert">
                    This does not fit. Free up {size(changes.short)} on the phone, or choose less music or a lower bitrate.
                  </p>{/if}
              {/if}
              {#if checking && place.storage}<p class="muted">Working out what changes…</p>{/if}
              <button
                class="primary sync"
                disabled={!place.storage || checking || !waiting || !!changes?.short}
                onclick={() => void attempt('sync', { target: place.id })}
              >
                {onlyRemoves ? `Remove ${plural(changes!.remove, 'song')}` : 'Sync'}
              </button>
            {/if}
          </section>
        </div>
      </div>{/if}
  </div>
</section>

<style>
  .phone {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0 2px 20px;
  }
  .page {
    display: flex;
    flex-direction: column;
    max-width: 1180px;
    min-height: 100%;
    margin: 0 auto;
    padding: 0 20px;
  }
  .heading {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px 20px;
    padding: 16px 0 14px;
    border-bottom: 1px solid var(--line);
  }
  h1 {
    margin: 0;
    font-size: 22px;
    font-weight: 600;
    letter-spacing: -0.4px;
  }
  h2 {
    margin: 0 0 12px;
    font-size: 14px;
    font-weight: 600;
  }
  p {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
  }
  .state {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 4px;
    font-size: 12px;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--muted);
  }
  .dot.on {
    background: var(--accent);
  }
  .tools {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }
  .places {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
    padding: 2px;
    border-radius: 8px;
    background: var(--field);
  }
  .places button {
    padding: 5px 12px;
    background: transparent;
    color: var(--muted);
    font-size: 12px;
  }
  .places button[aria-pressed='true'] {
    background: var(--panel);
    color: var(--ink);
  }
  .again {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 11px;
  }
  .hint {
    margin-top: 16px;
    padding: 12px 16px;
    border-radius: 10px;
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }
  .columns {
    flex: 1;
    display: grid;
    grid-template-columns: minmax(0, 1.2fr) minmax(300px, 1fr);
    gap: 20px;
    min-height: 420px;
    margin-top: 18px;
  }
  .columns > :global(.phone-music) {
    /* As tall as the page leaves it; its own list scrolls. */
    height: 0;
    min-height: 100%;
  }
  .side {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .card {
    padding: 16px 18px 18px;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--field);
  }
  .fields {
    display: flex;
    gap: 8px;
  }
  .fields select {
    font-size: 13px;
  }
  .fields select:first-child {
    flex: 1;
  }
  .check {
    display: flex;
    align-items: flex-start;
    gap: 9px;
    margin-top: 12px;
    font-size: 13px;
    cursor: pointer;
  }
  .check input {
    margin: 2px 0 0;
  }
  .check small,
  .note {
    display: block;
    margin-top: 3px;
    color: var(--muted);
    font-size: 11.5px;
    line-height: 1.45;
  }
  .note {
    margin-top: 10px;
  }
  .total {
    margin-bottom: 10px;
    color: var(--muted);
  }
  .total strong {
    color: var(--ink);
  }
  .space {
    display: flex;
    height: 10px;
    overflow: hidden;
    border-radius: 999px;
    background: var(--panel);
  }
  .space i {
    flex: none;
    transition: width 0.25s;
  }
  .other {
    --part: color-mix(in srgb, var(--muted) 55%, transparent);
  }
  .kept {
    --part: var(--accent);
  }
  .added {
    --part: color-mix(in srgb, var(--accent) 45%, transparent);
  }
  .added.over {
    --part: var(--error);
  }
  .space i {
    background: var(--part);
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
    margin: 8px 0 14px;
    color: var(--muted);
    font-size: 11.5px;
  }
  .legend span:not(.after)::before {
    content: '';
    display: inline-block;
    width: 8px;
    height: 8px;
    margin-right: 5px;
    border-radius: 2px;
    background: var(--part);
  }
  .after {
    margin-left: auto;
  }
  .folder {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 14px;
    font-size: 13px;
  }
  .folder :global(svg) {
    flex: none;
    color: var(--muted);
  }
  .folder span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .folder button {
    margin-left: auto;
    flex: none;
    padding: 5px 10px;
  }
  .counts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .counts button {
    padding: 7px 12px;
    font-size: 12px;
    color: var(--muted);
  }
  .counts strong {
    color: var(--ink);
    font-size: 14px;
  }
  .counts button[aria-expanded='true'] {
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  ul {
    margin: 10px 0 0;
    padding: 0;
    list-style: none;
  }
  .rows {
    max-height: 220px;
    overflow: auto;
    border-radius: 8px;
    background: var(--panel);
  }
  li {
    display: grid;
    padding: 6px 12px;
    font-size: 12px;
  }
  li > * {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  li small {
    color: var(--muted);
    font-size: 11px;
  }
  .uptodate {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  .uptodate :global(svg) {
    color: var(--accent);
  }
  .problem {
    margin-top: 10px;
    color: var(--error);
  }
  .sync {
    display: block;
    width: 100%;
    margin-top: 14px;
    padding: 11px;
    font-size: 13px;
    color: var(--on-accent);
  }
  .running progress {
    display: block;
    width: 100%;
    height: 8px;
    margin: 4px 0 10px;
    accent-color: var(--accent);
  }
  .last {
    min-height: 1.5em;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: 12px;
  }
  .running button {
    margin-top: 12px;
  }
  .result {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 12px;
    padding: 10px 8px 10px 12px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }
  .result.bad {
    background: color-mix(in srgb, var(--error) 14%, transparent);
  }
  .result > div {
    min-width: 0;
  }
  .result summary {
    margin-top: 4px;
    color: var(--muted);
    font-size: 12px;
    cursor: pointer;
  }
  .result li {
    padding: 4px 0;
  }
  @media (max-width: 1000px) {
    .columns {
      grid-template-columns: minmax(0, 1fr);
    }
    .columns > :global(.phone-music) {
      height: 420px;
      min-height: 0;
    }
  }
</style>
