<script lang="ts" module>
  export type RecapPeriod = { kind: 'month' | 'year'; key: string };
  /** "2026-11" → "November 2026", "2026" → "2026". */
  export function periodLabel(p: RecapPeriod) {
    if (p.kind === 'year') return p.key;
    const [y, m] = p.key.split('-').map(Number);
    return new Date(y, m - 1, 1).toLocaleDateString(undefined, { month: 'long', year: 'numeric' });
  }
</script>

<script lang="ts">
  import Busy from './Busy.svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { onMount } from 'svelte';
  import Thumbnail from './Thumbnail.svelte';
  import TheaterSmoke from './TheaterSmoke.svelte';
  import { artistLine, creditLine } from './lib/credits';
  import { artworkPalette, type RGB } from './lib/palette';
  import { lib } from './lib/library/store.svelte';
  import { message } from './lib/types';

  type Track = {
    id: number;
    title: string;
    artist: string;
    albumArtist: string;
    album: string;
    plays: number;
    artKey: string | null;
    albumKey: string | null;
  };
  type Named = { name: string; plays: number; heardMs: number; artKey?: string | null };
  type Data = {
    heardMs: number;
    plays: number;
    skips: number;
    tracks: number;
    artists: number;
    albums: number;
    newArtists: number;
    topTracks: Track[];
    topArtists: Named[];
    topAlbums: { label: string; artist: string; plays: number; artKey: string | null; albumKey?: string | null }[];
    topGenres: Named[];
    hours: [number, number, number][];
    discovery: Named | null;
  };

  let {
    period,
    disabled = false,
    onclose,
    onplaytrack,
    onsave,
  }: {
    period: RecapPeriod;
    disabled?: boolean;
    onclose: () => void;
    onplaytrack: (t: Track) => void;
    onsave: (ids: number[], name: string) => void;
  } = $props();

  let data = $state<Data | null>(null),
    error = $state(''),
    index = $state(0),
    palette = $state<RGB[]>([]),
    note = $state('');
  const live = {
    bass: 0.15,
    mid: 0.1,
    high: 0.05,
    loud: 0.2,
    kick: 0,
    lift: 0.2,
    mood: 0.25,
    tension: 0,
    burst: 0,
    beat: 0,
  };
  const label = $derived(periodLabel(period));

  function bounds(p: RecapPeriod): [number, number] {
    const [y, m] = p.key.split('-').map(Number);
    const start = p.kind === 'year' ? new Date(y, 0, 1) : new Date(y, m - 1, 1);
    const end = p.kind === 'year' ? new Date(y + 1, 0, 1) : new Date(y, m, 1);
    return [Math.floor(start.getTime() / 1000), Math.floor(end.getTime() / 1000)];
  }
  onMount(() => {
    const [from, to] = bounds(period);
    invoke<Data>('collection_action', {
      action: { kind: 'stats', from, to, offset: -new Date().getTimezoneOffset() * 60 },
    })
      .then((d) => (data = d))
      .catch((e) => (error = message(e)));
  });
  $effect(() => {
    const key = data?.topAlbums[0]?.artKey ?? data?.topTracks[0]?.artKey;
    if (!key) return;
    return artworkPalette(key, (p) => (palette = p));
  });

  const hoursText = (ms: number) => {
    const h = ms / 3600000;
    return h < 1
      ? `${Math.round(ms / 60000)} minutes`
      : `${h < 10 ? h.toFixed(1) : Math.round(h).toLocaleString()} hours`;
  };
  const plural = (n: number, word: string) => `${n.toLocaleString()} ${word}${n === 1 ? '' : 's'}`;

  const personality = $derived.by(() => {
    if (!data) return { title: '', line: '' };
    const total = data.hours.reduce((n, h) => n + h[2], 0) || 1;
    const share = (test: (d: number, h: number) => boolean) =>
      data!.hours.filter(([d, h]) => test(d, h)).reduce((n, h) => n + h[2], 0) / total;
    const night = share((_, h) => h >= 22 || h < 4),
      morning = share((_, h) => h >= 5 && h < 10),
      weekend = share((d) => d === 0 || d === 6),
      repeat = data.plays / Math.max(1, data.tracks),
      explore = data.newArtists / Math.max(1, data.artists);
    if (night > 0.3) return { title: 'Night owl', line: `${Math.round(night * 100)}% of your plays came after 10 pm.` };
    if (morning > 0.3)
      return { title: 'Early bird', line: `${Math.round(morning * 100)}% of your plays came before 10 am.` };
    if (repeat >= 3)
      return { title: 'On repeat', line: `You played each track ${repeat.toFixed(1)} times on average.` };
    if (explore > 0.4 && data.newArtists >= 3)
      return { title: 'Explorer', line: `${plural(data.newArtists, 'artist')} you'd never played before.` };
    if (weekend > 0.5)
      return { title: 'Weekend listener', line: `${Math.round(weekend * 100)}% of your plays fell on weekends.` };
    return {
      title: 'All-rounder',
      line: `${plural(data.tracks, 'different track')} across ${plural(data.artists, 'artist')}.`,
    };
  });

  type Card = 'intro' | 'artist' | 'tracks' | 'albums' | 'genres' | 'personality' | 'discovery' | 'summary';
  const cards = $derived.by(() => {
    if (!data || !data.plays) return [] as Card[];
    const out: Card[] = ['intro'];
    if (data.topArtists.length) out.push('artist');
    if (data.topTracks.length) out.push('tracks');
    if (data.topAlbums.length) out.push('albums');
    if (data.topGenres.length) out.push('genres');
    out.push('personality');
    if (data.discovery) out.push('discovery');
    out.push('summary');
    return out;
  });
  const card = $derived(cards[index]);
  const go = (step: number) => (index = Math.max(0, Math.min(cards.length - 1, index + step)));
  function key(e: KeyboardEvent) {
    if (lib.context) return; // a right-click menu over the recap takes the keys first
    if (e.key === 'Escape') onclose();
    else if (e.key === 'ArrowRight') go(1);
    else if (e.key === 'ArrowLeft') go(-1);
    else return;
    e.preventDefault();
  }
  const genreMax = $derived(Math.max(1, ...(data?.topGenres ?? []).map((g) => g.plays)));

  function rgb(c: RGB | undefined, fallback: string) {
    return c ? `rgb(${c[0]},${c[1]},${c[2]})` : fallback;
  }
  async function exportImage() {
    if (!data) return;
    note = '';
    const w = 1080,
      h = 1350,
      canvas = document.createElement('canvas');
    canvas.width = w;
    canvas.height = h;
    const g = canvas.getContext('2d')!;
    const bg = g.createLinearGradient(0, 0, w, h);
    bg.addColorStop(0, rgb(palette[0], '#6d4aa8'));
    bg.addColorStop(1, rgb(palette[1], '#1f1f28'));
    g.fillStyle = bg;
    g.fillRect(0, 0, w, h);
    g.fillStyle = 'rgba(0,0,0,0.35)';
    g.fillRect(0, 0, w, h);
    const font = getComputedStyle(document.body).fontFamily || 'sans-serif';
    const text = (s: string, x: number, y: number, size: number, weight = 400, alpha = 1) => {
      g.font = `${weight} ${size}px ${font}`;
      g.fillStyle = `rgba(255,255,255,${alpha})`;
      let out = s;
      while (g.measureText(out).width > w - 2 * x && out.length > 4) out = out.slice(0, -2).trimEnd() + '…';
      g.fillText(out === s ? s : out, x, y);
    };
    text('SELECTA RECAP', 80, 120, 30, 600, 0.75);
    text(label, 80, 200, 72, 700);
    text(hoursText(data.heardMs), 80, 320, 96, 700);
    text(`${plural(data.plays, 'play')} · ${plural(data.artists, 'artist')}`, 80, 375, 34, 400, 0.8);
    if (data.topArtists[0]) {
      text('TOP ARTIST', 80, 490, 26, 600, 0.65);
      text(artistLine(data.topArtists[0].name), 80, 555, 56, 700);
    }
    text('TOP TRACKS', 80, 670, 26, 600, 0.65);
    data.topTracks.slice(0, 5).forEach((t, i) => {
      text(`${i + 1}. ${t.title}`, 80, 735 + i * 82, 38, 600);
      text(creditLine(t.artist, t.albumArtist), 122, 770 + i * 82, 26, 400, 0.7);
    });
    text(personality.title, 80, 1230, 44, 700);
    if (data.topGenres[0]) text(`Mostly ${data.topGenres[0].name}`, 80, 1280, 30, 400, 0.75);
    const png = canvas.toDataURL('image/png').split(',')[1];
    try {
      const saved = await invoke<string | null>('collection_action', {
        action: { kind: 'recapExport', name: `Selecta recap ${period.key}`, png },
      });
      if (saved) note = `Saved to ${saved}`;
    } catch (e) {
      note = message(e);
    }
  }
</script>

<svelte:window onkeydowncapture={key} />

<div
  class="recap"
  role="dialog"
  aria-modal="true"
  aria-label={`Recap for ${label}`}
  style:--tint={rgb(palette[0], 'var(--accent)')}
>
  <TheaterSmoke {live} {palette} playing />
  <button class="close" aria-label="Close recap" onclick={onclose}>✕</button>
  {#if cards.length > 1}<div class="dots" aria-hidden="true">
      {#each cards as c, i (c)}<span class:on={i <= index}></span>{/each}
    </div>{/if}

  <div class="stage">
    {#if error}<p class="muted">{error}</p>
    {:else if !data}<Busy size="large" text={`Gathering your ${label}`} />
    {:else if !data.plays}<p class="muted">No plays in {label} yet.</p>
    {:else}
      {#key card}
        <div class="card">
          {#if card === 'intro'}
            <small>Your {label}</small>
            <h1>{hoursText(data.heardMs)}</h1>
            <p>
              of music · {plural(data.plays, 'play')} · {plural(data.tracks, 'track')} · {plural(
                data.artists,
                'artist'
              )}
            </p>
          {:else if card === 'artist'}
            {@const a = data.topArtists[0]}
            <small>Your top artist</small>
            <div class="cover round" data-side="artist" data-label={a.name}>
              <Thumbnail artKey={a.artKey ?? null} label={artistLine(a.name)} />
            </div>
            <h2 data-side="artist" data-label={a.name}>{artistLine(a.name)}</h2>
            <p>{plural(a.plays, 'play')} · {hoursText(a.heardMs)}</p>
            {#if data.topArtists.length > 1}<p class="muted">
                Then {data.topArtists
                  .slice(1, 4)
                  .map((x) => artistLine(x.name))
                  .join(' · ')}
              </p>{/if}
            {@const top = data.topTracks.find((t) => t.artist === a.name && t.albumKey)}
            {#if top}<button class="action" {disabled} onclick={() => onplaytrack(top)}>
                ▶ Play “{top.title}”
              </button>{/if}
          {:else if card === 'tracks'}
            <small>Your top tracks</small>
            <ol>
              {#each data.topTracks.slice(0, 5) as t, i (t.id)}
                <li>
                  <span class="rank">{i + 1}</span>
                  <Thumbnail artKey={t.artKey} label={t.album} small />
                  <button
                    class="row"
                    disabled={disabled || !t.albumKey}
                    data-track-id={t.albumKey ? t.id : undefined}
                    data-title={t.title}
                    data-artist={t.artist}
                    data-album={t.album}
                    data-album-key={t.albumKey ?? undefined}
                    onclick={() => onplaytrack(t)}
                  >
                    <strong>{t.title}</strong><span>
                      {[creditLine(t.artist, t.albumArtist), plural(t.plays, 'play')].filter(Boolean).join(' · ')}
                    </span>
                  </button>
                </li>
              {/each}
            </ol>
          {:else if card === 'albums'}
            <small>Your top albums</small>
            <div class="albums">
              {#each data.topAlbums.slice(0, 3) as al, i (al.albumKey ?? i)}
                <div
                  class:first={i === 0}
                  data-side={al.albumKey ? 'album' : undefined}
                  data-key={al.albumKey ?? undefined}
                  data-label={al.label}
                  data-artist={al.artist}
                >
                  <div class="cover"><Thumbnail artKey={al.artKey} label={al.label} /></div>
                  <strong>{al.label}</strong><span>
                    {[artistLine(al.artist), plural(al.plays, 'play')].filter(Boolean).join(' · ')}
                  </span>
                </div>
              {/each}
            </div>
          {:else if card === 'genres'}
            <small>Your sound</small>
            <h2>Mostly {data.topGenres[0].name}</h2>
            <ul class="genres">
              {#each data.topGenres.slice(0, 6) as g (g.name)}
                <li data-genre={g.name}>
                  <span>{g.name}</span><span class="bar">
                    <span style:width={`${(g.plays / genreMax) * 100}%`}></span>
                  </span><span class="n">{g.plays}</span>
                </li>
              {/each}
            </ul>
          {:else if card === 'personality'}
            <small>Your listening style</small>
            <h1>{personality.title}</h1>
            <p>{personality.line}</p>
          {:else if card === 'discovery' && data.discovery}
            <small>Biggest new find</small>
            <div class="cover round" data-side="artist" data-label={data.discovery.name}>
              <Thumbnail artKey={data.discovery.artKey ?? null} label={artistLine(data.discovery.name)} />
            </div>
            <h2 data-side="artist" data-label={data.discovery.name}>{artistLine(data.discovery.name)}</h2>
            <p>New to you in {label} · {plural(data.discovery.plays, 'play')}</p>
          {:else if card === 'summary'}
            <small>{label} in short</small>
            <div class="summary">
              <div><strong>{hoursText(data.heardMs)}</strong><span>listened</span></div>
              <div data-side={data.topArtists[0] ? 'artist' : undefined} data-label={data.topArtists[0]?.name}>
                <strong>{data.topArtists[0] ? artistLine(data.topArtists[0].name) : '—'}</strong><span>top artist</span>
              </div>
              <div><strong>{data.topTracks[0]?.title ?? '—'}</strong><span>top track</span></div>
              <div><strong>{personality.title}</strong><span>style</span></div>
            </div>
            <div class="actions">
              <button
                class="action"
                disabled={!data.topTracks.some((t) => t.albumKey)}
                onclick={() =>
                  onsave(
                    data!.topTracks.filter((t) => t.albumKey).map((t) => t.id),
                    `Recap · ${label}`
                  )}
              >
                Save top tracks as playlist
              </button><button class="action ghost" onclick={() => void exportImage()}>Export image…</button>
            </div>
            {#if note}<p class="muted note">{note}</p>{/if}
          {/if}
        </div>
      {/key}
    {/if}
  </div>

  {#if cards.length > 1}
    <button class="nav prev" aria-label="Previous card" disabled={index === 0} onclick={() => go(-1)}>‹</button>
    <button class="nav next" aria-label="Next card" disabled={index === cards.length - 1} onclick={() => go(1)}>
      ›
    </button>
  {/if}
</div>

<style>
  .recap {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: flex;
    align-items: center;
    justify-content: center;
    background: #0d0c12;
    color: #fff;
    overflow: hidden;
  }
  .recap :global(canvas) {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 0.85;
  }
  .stage {
    position: relative;
    width: min(620px, calc(100% - 140px));
    max-height: calc(100% - 120px);
    overflow: auto;
  }
  .card {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 10px;
    animation: rise 0.35s ease-out;
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(14px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .card {
      animation: none;
    }
  }
  small {
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 1.4px;
    text-transform: uppercase;
    color: rgba(255, 255, 255, 0.7);
  }
  h1 {
    margin: 4px 0;
    font-size: clamp(40px, 7vw, 72px);
    font-weight: 700;
    letter-spacing: -1px;
  }
  h2 {
    margin: 4px 0;
    font-size: clamp(28px, 4.5vw, 44px);
    font-weight: 700;
  }
  p {
    margin: 0;
    font-size: 15px;
    color: rgba(255, 255, 255, 0.85);
  }
  .muted {
    color: rgba(255, 255, 255, 0.65);
  }
  .note {
    font-size: 12px;
    word-break: break-all;
  }
  .cover {
    width: min(240px, 40vh);
    box-shadow: 0 18px 50px rgba(0, 0, 0, 0.45);
    border-radius: 10px;
    overflow: hidden;
  }
  .cover :global(.cover) {
    width: 100%;
    height: auto;
    aspect-ratio: 1;
    border: 0;
  }
  .round,
  .round :global(.cover) {
    border-radius: 50%;
  }
  ol,
  ul {
    list-style: none;
    margin: 8px 0 0;
    padding: 0;
    width: 100%;
  }
  ol li {
    display: grid;
    grid-template-columns: 34px auto minmax(0, 1fr);
    align-items: center;
    gap: 14px;
    padding: 9px 0;
    text-align: left;
  }
  .rank {
    font-size: 26px;
    font-weight: 700;
    color: var(--tint);
    filter: brightness(1.4);
  }
  .row {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    padding: 0;
    border: 0;
    background: transparent !important;
    color: #fff;
    text-align: left;
  }
  .row strong,
  .row span,
  .albums strong,
  .albums span,
  .summary strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 100%;
  }
  .row strong {
    font-size: 17px;
  }
  .row span,
  .albums span,
  .summary span {
    font-size: 12px;
    color: rgba(255, 255, 255, 0.7);
  }
  .row:hover:enabled strong {
    text-decoration: underline;
  }
  .albums {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 18px;
    width: 100%;
    margin-top: 10px;
    align-items: end;
  }
  .albums > div {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    align-items: center;
  }
  .albums .cover {
    width: 100%;
  }
  .albums .first {
    order: -1;
  }
  .genres li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 2fr) 40px;
    gap: 12px;
    align-items: center;
    padding: 6px 0;
    text-align: left;
    font-size: 14px;
  }
  .bar {
    height: 8px;
    border-radius: 4px;
    background: rgba(255, 255, 255, 0.15);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    border-radius: 4px;
    background: #fff;
  }
  .n {
    text-align: right;
    font-variant-numeric: tabular-nums;
    color: rgba(255, 255, 255, 0.7);
  }
  .summary {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
    width: 100%;
    margin: 8px 0 6px;
  }
  .summary div {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 16px;
    border-radius: 10px;
    background: rgba(0, 0, 0, 0.3);
    min-width: 0;
  }
  .summary strong {
    font-size: 20px;
  }
  .actions {
    display: flex;
    gap: 10px;
    flex-wrap: wrap;
    justify-content: center;
  }
  .action {
    margin-top: 8px;
    padding: 9px 16px;
    border-radius: 999px;
    border: 0;
    background: #fff;
    color: #111;
    font-weight: 600;
  }
  .action.ghost {
    background: rgba(255, 255, 255, 0.14);
    color: #fff;
  }
  .close {
    position: absolute;
    top: 18px;
    right: 18px;
    width: 36px;
    height: 36px;
    border-radius: 50%;
    border: 0;
    background: rgba(255, 255, 255, 0.12);
    color: #fff;
    z-index: 2;
  }
  .dots {
    position: absolute;
    top: 30px;
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    gap: 4px;
    width: min(420px, 60%);
    z-index: 2;
  }
  .dots span {
    flex: 1;
    height: 3px;
    border-radius: 2px;
    background: rgba(255, 255, 255, 0.25);
  }
  .dots span.on {
    background: #fff;
  }
  .nav {
    position: absolute;
    top: 50%;
    transform: translateY(-50%);
    width: 48px;
    height: 48px;
    border-radius: 50%;
    border: 0;
    font-size: 26px;
    background: rgba(255, 255, 255, 0.12);
    color: #fff;
    z-index: 2;
  }
  .nav:disabled {
    opacity: 0.25;
  }
  .prev {
    left: 22px;
  }
  .next {
    right: 22px;
  }
</style>
