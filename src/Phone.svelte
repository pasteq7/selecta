<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from './Icon.svelte';
  import PhoneChanges from './PhoneChanges.svelte';
  import PhoneFolder from './PhoneFolder.svelte';
  import PhoneMusic from './PhoneMusic.svelte';
  import PhoneOption from './PhoneOption.svelte';
  import {
    attempt,
    outcome,
    pending,
    phone,
    progress,
    savePhone,
    syncing,
    type Changes,
    type Format,
    type Place,
    type Settings,
    type SyncJob,
  } from './lib/phone.svelte';
  import { LIBRARY_CHANGED, onPush } from './lib/push';
  import { plural, size } from './lib/statsFormat';
  // Keeps chosen music on a phone connected by USB. The phone in the middle shows how full it gets and has the one
  // button; its settings are on its left, the music to keep is on its right.

  const formats: [Format, string, string, number][] = [
    ['opus', 'Opus', 'Opus · smallest', 128],
    ['vorbis', 'Ogg Vorbis', 'Ogg Vorbis', 160],
    ['mp3', 'MP3', 'MP3 · plays everywhere', 192],
    ['aac', 'AAC', 'AAC (M4A)', 192],
    ['original', 'Original files', 'Original files', 128],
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
  const formatLine = $derived.by(() => {
    const name = formats.find(([f]) => f === settings?.format)?.[1] ?? '';
    return settings?.format === 'original' ? name : `${name} ${settings?.kbps} kbps`;
  });

  const here = $derived(!!place?.storage);
  const locked = $derived(!here && !!status?.locked.length);
  const review = $derived(place?.review ?? null);
  const changes = $derived(here ? (review?.changes ?? null) : null);
  const checking = $derived(here && (!!phone.unsaved || !review || review.checking));
  const waiting = $derived(pending(changes));
  const onlyRemoves = $derived(!!changes && waiting === changes.remove);
  const upToDate = $derived(!!changes && !busy && !checking && !waiting && !!review?.tracks && !changes.unavailable);

  // The ring, in hundredths of a turn from the top: the phone's storage after a sync, or how far the sync is.
  const ring = $derived.by(() => {
    const s = place?.storage;
    if (busy && job) return [{ part: 'kept', from: 0, length: progress(job) * 100 }];
    if (!s?.capacity || !changes) return [];
    const share = (bytes: number) => Math.max(0, (bytes / s.capacity) * 100);
    const GAP = 0.8;
    let from = 0;
    const parts: { part: string; from: number; length: number }[] = [];
    for (const [part, bytes] of [
      ['other', s.capacity - changes.free - changes.used],
      ['kept', changes.used - changes.freed],
      [changes.short ? 'over' : 'added', changes.needed],
    ] as const) {
      if (bytes <= 0) continue;
      // However little it is, it can be seen.
      const length = Math.min(Math.max(share(bytes), 0.7), 100 - from - GAP);
      if (length <= 0) break;
      parts.push({ part, from, length });
      from += length + GAP;
    }
    return parts;
  });
  // What the ring's colours stand for, in its order. Like the ring, it is how the storage will be after a sync.
  const taken = (c: Changes) => c.used - c.freed + c.needed;
  const legend = $derived.by(() => {
    const s = place?.storage;
    if (busy || !s?.capacity || !changes) return [];
    return [
      { part: 'other', name: 'Other', bytes: s.capacity - changes.free - changes.used },
      { part: changes.short ? 'over' : 'kept', name: 'Selecta', bytes: taken(changes) },
      { part: 'free', name: waiting ? 'Free after' : 'Free', bytes: changes.free + changes.freed - changes.needed },
    ];
  });
  // Follows the format, so it is shown there. Without the phone it is what the songs should come to.
  const average = $derived.by(() => {
    if (!review?.tracks) return '';
    const bytes = changes && !changes.unavailable ? taken(changes) : review.bytes;
    return bytes > 0 ? `${(bytes / review.tracks / 1024 ** 2).toFixed(1)} MB per song` : '';
  });

  // A job's result stays until it is put away when something was left undone.
  const result = $derived(
    !busy && job && job.target === place?.id && (job.state !== 'done' || job.failed.length) ? job : null
  );
  // Reading the phone failed, or its connection broke with nothing known to be left: there is no Sync button then.
  const stuck = $derived(here && !busy && !checking && !waiting && (!!review?.error || result?.state === 'failed'));
  const left = $derived.by(() => {
    if (!job || job.phase !== 'copying' || job.copied < 5 || !job.bytes) return '';
    const spent = Date.now() - job.started;
    if (spent < 8000) return '';
    const minutes = Math.ceil(((spent / job.bytes) * Math.max(0, job.total - job.bytes)) / 60000);
    return minutes > 1 ? `, about ${minutes} min left` : ', less than a minute left';
  });
  function doing(job: SyncJob): string {
    const of = (n: number, all: number) => `${Math.min(n + 1, all).toLocaleString()} of ${all.toLocaleString()}`;
    if (job.state === 'stopping') return job.phase === 'copying' ? 'Stopping after this song…' : 'Stopping…';
    if (job.phase === 'comparing')
      return job.toRead ? `Reading the phone, ${Math.floor((job.read / job.toRead) * 100)}%` : 'Reading the phone…';
    if (job.phase === 'waiting') return 'Waiting for the phone to finish deleting. This can take two minutes.';
    if (job.phase === 'lists')
      return 'The songs are on the phone. Updating playlists, which can take two minutes after plugging in.';
    if (job.phase === 'removing')
      return `Removing ${of(job.removed, job.toRemove)}. Some phones take a few minutes for this.`;
    return `Copying ${of(job.copied + job.failed.length, job.toCopy)}${left}`;
  }
  function plan(c: Changes): string {
    const updated = c.move + c.replace;
    const parts = (
      [
        [c.add, 'to add'],
        [updated, 'to update'],
        [c.remove, 'to remove'],
      ] as const
    )
      .filter(([n]) => n)
      .map(([n, what], i) => `${i ? n.toLocaleString() : plural(n, 'song')} ${what}`);
    return parts.length ? parts.join(', ') : `${plural(c.lists, 'playlist')} to update`;
  }
  /** The one sentence on the phone. */
  const told = $derived.by((): { text: string; bad?: boolean } => {
    if (busy && job) return { text: doing(job) };
    if (locked) return { text: `Unlock ${status!.locked[0]} and choose File transfer in its USB notification.` };
    if (!place) return { text: 'Plug your phone in with its USB cable, unlock it and choose File transfer.' };
    if (!here)
      return { text: 'Plug the phone in, unlock it and choose File transfer. You can choose music meanwhile.' };
    if (result) return { text: outcome(result), bad: result.state === 'failed' };
    if (review?.error && !checking) return { text: review.error, bad: true };
    if (!changes || !review) return { text: 'Checking the phone…' };
    if (changes.short)
      return { text: `${size(changes.short)} too much. Choose less music or a lower quality.`, bad: true };
    if (!settings?.sources.length)
      return waiting
        ? { text: 'No music is ticked, so a sync removes everything Selecta copied here.', bad: true }
        : { text: 'Tick the music you want on the phone.' };
    if (waiting) return { text: `${plan(changes)}.` };
    if (checking) return { text: 'Checking the phone…' };
    if (changes.unavailable)
      return {
        text: `${plural(changes.unavailable, 'song')} can't be copied now: the music folder is not available on this PC.`,
      };
    return review.tracks ? { text: 'Up to date.' } : { text: 'The ticked music has no songs yet.' };
  });
  const syncedAt = $derived(
    place?.synced
      ? new Date(place.synced * 1000).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })
      : ''
  );

  let choosing = $state(false);
  let details = $state<'changes' | 'failed' | null>(null);
  $effect(() => {
    if (busy) choosing = false;
    if (busy || (details === 'failed' && !result)) details = null;
  });

  function stop() {
    // Not for the second click of a double click on Sync, which is in the same place.
    if (job && Date.now() - job.started > 700) void attempt('cancel');
  }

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
</script>

{#if choosing && place && settings && !busy}<PhoneFolder
    {place}
    folder={settings.folder}
    onchoose={(folder) => change({ folder })}
    onclose={() => (choosing = false)}
  />{/if}
{#if details === 'changes' && place && changes}<PhoneChanges
    target={place.id}
    {changes}
    onclose={() => (details = null)}
  />{:else if details === 'failed' && result}<PhoneChanges
    failed={result.failed}
    onclose={() => (details = null)}
  />{/if}

<section class="phone">
  <div class="page">
    <section class="about" aria-label="Phone">
      {#if place || locked}<h1>
          <span
            class="dot"
            class:on={here}
            role="img"
            aria-label={here ? 'Connected' : locked ? 'Connected, but locked' : 'Not connected'}
            title={here ? 'Connected' : locked ? 'Connected, but locked' : 'Not connected'}
          ></span><span class="device">{place?.phone ?? status?.locked[0]}</span>
        </h1>{/if}
      {#if place && settings}
        <PhoneOption text={place.label} label="Storage">
          {#snippet children(close)}
            {#if places.length > 1}<div class="places" role="radiogroup" aria-label="Storage">
                {#each places as p (p.id)}<button
                    role="radio"
                    aria-checked={p.id === place.id}
                    disabled={busy}
                    onclick={() => {
                      pick(p.id);
                      close();
                    }}
                  >
                    <span>{phones > 1 ? `${p.phone} · ${p.label}` : p.label}</span><small>
                      {p.storage ? `${size(p.storage.free)} free` : 'Not connected'}
                    </small>
                  </button>{/each}
              </div>{/if}
            <p class="note">{syncedAt ? `Last synced ${syncedAt}` : 'Not synced yet'}</p>
            <button
              class="secondary again"
              disabled={busy || status?.looking}
              title="Look for the phone and read its files again"
              onclick={() => void attempt('look')}
            >
              <Icon name="refresh" size={14} />{status?.looking ? 'Looking…' : 'Refresh'}
            </button>
          {/snippet}
        </PhoneOption>
        <PhoneOption text={formatLine} note={average} label="Format">
          {#snippet children()}
            <label class="field">
              Format<select
                disabled={busy}
                value={settings.format}
                onchange={(e) => {
                  const format = e.currentTarget.value as Format;
                  change({ format, kbps: formats.find(([f]) => f === format)![3] });
                }}
              >
                {#each formats as [value, , name] (value)}<option {value}>{name}</option>{/each}
              </select>
            </label>
            {#if settings.format === 'original'}<p class="note">Files are copied as they are.</p>{:else}<label
                class="field"
              >
                Quality<select
                  disabled={busy}
                  value={settings.kbps}
                  onchange={(e) => change({ kbps: Number(e.currentTarget.value) })}
                >
                  {#each bitrates as b (b)}<option value={b}>{b} kbps</option>{/each}
                </select>
              </label>
              <label class="check">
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
          {/snippet}
        </PhoneOption>
        <button
          class="folder"
          disabled={busy}
          aria-label={`Folder: ${settings.folder}`}
          title={settings.folder}
          onclick={() => (choosing = true)}
        >
          {settings.folder}
        </button>
      {/if}
    </section>

    <section class="middle" aria-label="Sync" aria-busy={checking}>
      <div class="body" class:away={!here && !busy}>
        <i class="ear" aria-hidden="true"></i>
        <div class="screen-of">
          <div class="ring">
            <svg viewBox="0 0 224 224" aria-hidden="true">
              <circle class="track" cx="112" cy="112" r="107" />
              {#each ring as { part, from, length } (part)}<circle
                  class="arc {part}"
                  cx="112"
                  cy="112"
                  r="107"
                  pathLength="100"
                  stroke-dasharray="{length} 100"
                  stroke-dashoffset={-from}
                />{/each}
            </svg>
            <div class="number">
              {#if busy && job}<strong>{Math.floor(progress(job) * 100)}%</strong><span>done</span>
              {:else if place}<strong>{review ? review.tracks.toLocaleString() : '…'}</strong><span>
                  {review?.tracks === 1 ? 'song' : 'songs'}
                </span>{:else}<Icon name="library" size={64} />{/if}
            </div>
          </div>
          <div class="below">
            {#if legend.length}<dl>
                {#each legend as { part, name, bytes } (name)}<div>
                    <dt><i class={part} aria-hidden="true"></i>{name}</dt>
                    <dd>{bytes > 0 ? size(bytes) : '0 GB'}</dd>
                  </div>{/each}
              </dl>{/if}
            <div class="told">
              <p role={told.bad ? 'alert' : 'status'} class:bad={told.bad} title={busy ? job?.last : undefined}>
                {told.text}
              </p>
              {#if !busy && here}<div class="links">
                  {#if result?.failed.length}<button onclick={() => (details = 'failed')}>
                      See which songs
                    </button>{:else if waiting && !result}<button onclick={() => (details = 'changes')}>
                      See changes
                    </button>{/if}
                  {#if result}<button onclick={() => void attempt('dismiss')}>Dismiss</button>{/if}
                </div>{/if}
            </div>
          </div>
        </div>
        <div class="action">
          {#if busy && job}<button class="wide stop" disabled={job.state === 'stopping'} onclick={stop}>Stop</button>
          {:else if !place && !locked}<button
              class="wide stop"
              disabled={status?.looking}
              onclick={() => void attempt('look')}
            >
              {status?.looking ? 'Looking…' : 'Look again'}
            </button>
          {:else if place && waiting && !changes?.short}<button
              class="wide go"
              disabled={!!phone.unsaved}
              onclick={() => void attempt('sync', { target: place.id })}
            >
              {onlyRemoves ? `Remove ${plural(changes!.remove, 'song')}` : 'Sync'}
            </button>
          {:else if stuck}<button
              class="wide stop"
              disabled={status?.looking}
              onclick={() => {
                void attempt('dismiss');
                void attempt('look');
              }}
            >
              {status?.looking ? 'Looking…' : 'Try again'}
            </button>
          {:else if upToDate}<span class="whole"><Icon name="check" size={30} /></span>{/if}
        </div>
      </div>
      <div class="cable" class:flows={busy} class:out={!here && !busy && !locked} aria-hidden="true">
        <i class="plug"></i><i class="wire"></i>
      </div>
    </section>

    <div class="choice">
      {#if place && settings}{#key place.id}<PhoneMusic
            sources={settings.sources}
            disabled={busy}
            onchange={(sources) => change({ sources })}
          />{/key}{/if}
    </div>
  </div>
</section>

<style>
  /* Reaches down to the player bar, where the cable comes from. */
  .phone {
    flex: 1;
    min-height: 0;
    overflow: auto;
    container-type: size;
  }
  .page {
    --tall: clamp(340px, calc(100cqh - 66px), 540px);
    --ring: clamp(120px, calc(var(--tall) - 222px), 224px);
    --edge: color-mix(in srgb, var(--ink) 50%, var(--canvas));
    display: grid;
    grid-template-columns: minmax(0, 1fr) 284px minmax(0, 1fr);
    gap: clamp(26px, calc(10cqw - 62px), 60px);
    box-sizing: border-box;
    max-width: 1240px;
    min-height: 100%;
    margin: 0 auto;
    padding: max(16px, calc((100cqh - 540px) * 0.22)) clamp(20px, calc(10cqw - 68px), 40px) 0;
  }
  p {
    margin: 0;
  }
  .about {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    justify-content: center;
    gap: 2px;
    height: var(--tall);
    min-width: 0;
  }
  h1 {
    display: flex;
    align-items: center;
    gap: 10px;
    max-width: 100%;
    margin: 0 0 8px;
    font-size: 18px;
    font-weight: 600;
  }
  .device {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--muted);
  }
  .dot.on {
    background: var(--accent);
  }
  .folder {
    max-width: calc(100% + 10px);
    min-height: 36px;
    margin-right: -10px;
    padding: 0 10px;
    border-radius: 8px;
    background: transparent;
    color: var(--muted);
    font-size: 14px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .folder:hover:enabled {
    background: color-mix(in srgb, var(--ink) 6%, transparent);
    color: var(--ink);
    filter: none;
  }
  .places {
    display: grid;
    margin: -8px -8px 0;
  }
  .places button {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 40px;
    padding: 6px 10px;
    border-radius: 8px;
    background: transparent;
    font-size: 13.5px;
    text-align: left;
  }
  .places button:hover:enabled {
    background: color-mix(in srgb, var(--ink) 6%, transparent);
    filter: none;
  }
  .places button[aria-checked='true'] span {
    color: var(--accent);
    font-weight: 600;
  }
  .places small {
    flex: none;
    color: var(--muted);
    font-size: 12px;
  }
  .note,
  .check small {
    color: var(--muted);
    font-size: 12px;
    line-height: 1.45;
  }
  .again {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
  }
  .field {
    display: grid;
    gap: 6px;
    color: var(--muted);
    font-size: 12px;
  }
  .field select {
    width: 100%;
    background: var(--field);
    font-size: 13.5px;
  }
  .check {
    display: flex;
    align-items: flex-start;
    gap: 9px;
    font-size: 13px;
    line-height: 1.4;
    cursor: pointer;
  }
  .check input {
    flex: none;
    margin: 2px 0 0;
  }
  .check small {
    display: block;
    margin-top: 3px;
  }

  .middle {
    display: flex;
    flex-direction: column;
    align-items: center;
  }
  .body {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: center;
    width: 284px;
    height: var(--tall);
    padding: 18px 0 22px;
    border: 1.5px solid var(--edge);
    border-radius: 46px;
    background: color-mix(in srgb, var(--field) 55%, var(--canvas));
  }
  .body.away {
    --edge: color-mix(in srgb, var(--muted) 45%, var(--canvas));
    border-style: dashed;
  }
  .ear {
    flex: none;
    width: 44px;
    height: 4px;
    border-radius: 2px;
    background: var(--line);
  }
  .screen-of {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: clamp(10px, calc(100cqh - 500px), 20px);
    min-height: 0;
  }
  .ring {
    position: relative;
    flex: none;
    width: var(--ring);
    height: var(--ring);
  }
  svg {
    display: block;
    width: 100%;
    height: 100%;
    transform: rotate(-90deg);
  }
  circle {
    fill: none;
    stroke: var(--line);
    stroke-width: 2;
  }
  .arc {
    stroke-width: 5;
    transition:
      stroke-dasharray 0.3s,
      stroke-dashoffset 0.3s;
  }
  .other {
    stroke: color-mix(in srgb, var(--muted) 50%, var(--canvas));
    stroke-width: 2.5;
  }
  .kept {
    stroke: var(--accent);
  }
  .added {
    stroke: color-mix(in srgb, var(--accent) 50%, var(--canvas));
  }
  .over {
    stroke: var(--error);
  }
  .number {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    color: var(--muted);
    font-size: 14px;
  }
  .number strong {
    color: var(--ink);
    font-size: calc(var(--ring) * 0.27);
    font-weight: 300;
    font-variant-numeric: tabular-nums;
    letter-spacing: -2px;
    line-height: 1;
  }
  /* The legend and three lines, so the circle stays where it is whatever is said. */
  .below {
    flex: none;
    width: 236px;
    height: 104px;
  }
  dl {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    margin: 0 0 2px;
    text-align: center;
  }
  @container (height >= 560px) {
    .below {
      height: 114px;
    }
    dl {
      margin-bottom: 12px;
    }
  }
  dl div {
    display: flex;
    flex-direction: column-reverse;
    gap: 2px;
  }
  dt {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    color: var(--muted);
    font-size: 12px;
    line-height: 16px;
    white-space: nowrap;
  }
  dt i {
    --tone: var(--accent);
    box-sizing: border-box;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--tone);
  }
  dt .other {
    --tone: color-mix(in srgb, var(--muted) 50%, var(--canvas));
  }
  dt .over {
    --tone: var(--error);
  }
  dt .free {
    border: 1.5px solid var(--edge);
    background: none;
  }
  dd {
    margin: 0;
    font-size: 14px;
    font-variant-numeric: tabular-nums;
    line-height: 20px;
  }
  .told {
    display: flex;
    flex-direction: column;
    align-items: center;
    font-size: 13.5px;
    line-height: 1.5;
    text-align: center;
  }
  .told p {
    text-wrap: balance;
  }
  .told .bad {
    color: var(--error);
  }
  .links {
    display: flex;
    gap: 4px;
  }
  .links button {
    padding: 2px 8px;
    background: transparent;
    color: var(--muted);
    font-size: 12.5px;
  }
  .links button:hover {
    color: var(--ink);
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  .action {
    display: grid;
    flex: none;
    place-items: center;
    height: 54px;
  }
  .wide {
    width: 236px;
    height: 54px;
    padding: 0 16px;
    border-radius: 27px;
    font-size: 17px;
    font-weight: 600;
  }
  .go {
    background: var(--accent);
    color: var(--on-accent);
  }
  .stop {
    border: 1px solid var(--line);
    background: transparent;
    font-weight: 400;
  }
  .whole {
    display: grid;
    color: var(--accent);
  }

  .cable {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    min-height: 50px;
  }
  .cable i {
    background: var(--edge);
  }
  .plug {
    flex: none;
    width: 14px;
    height: 9px;
    border-radius: 0 0 4px 4px;
  }
  .wire {
    flex: 1;
    width: 2px;
  }
  .cable.out {
    --edge: color-mix(in srgb, var(--muted) 45%, var(--canvas));
    padding-top: 22px;
  }
  .out .plug {
    position: relative;
    height: 13px;
    border-radius: 4px;
    margin-top: 7px;
  }
  .out .plug::before {
    content: '';
    position: absolute;
    bottom: 100%;
    left: 4px;
    width: 6px;
    height: 7px;
    border-radius: 2px 2px 0 0;
    background: inherit;
  }
  .flows .plug {
    background: var(--accent);
  }
  .flows .wire {
    background: repeating-linear-gradient(
      to top,
      var(--accent) 0 10px,
      color-mix(in srgb, var(--accent) 25%, var(--canvas)) 10px 24px
    );
    background-size: 100% 24px;
    animation: flow 1.2s linear infinite;
  }
  @keyframes flow {
    to {
      background-position-y: -24px;
    }
  }

  .choice {
    display: flex;
    flex-direction: column;
    max-width: 382px;
    height: var(--tall);
    margin: 0 -12px;
    padding-top: calc(var(--tall) * 0.17);
  }
  .choice > :global(.music) {
    min-height: 0;
  }
  @media (prefers-reduced-motion: reduce) {
    .arc {
      transition: none;
    }
    .flows .wire {
      animation: none;
    }
  }
</style>
