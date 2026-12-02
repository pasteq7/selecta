<script lang="ts">
  import { untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Thumbnail from './Thumbnail.svelte';
  import { emptyFilter, message, type Filter, type Session } from './lib/types';
  import { lib } from './lib/library/store.svelte';
  import { saveMix } from './lib/library/playlists';
  // Mood mix: pick a mood, optionally a source and a length, then Play or Save.
  // Each mood carries its own energy, tone and flow; often-skipped tracks are always left out.
  // "Now playing" builds around the current track. Saved mixes refresh themselves daily.
  type Source = { label: string; filter: Partial<Filter> };
  type MixTrack = { id: number; title: string; artist: string; artKey: string | null };
  type Mix = { ids: number[]; tracks: MixTrack[]; seconds: number; total: number; analysed: number };
  let {
    context = null,
    seed: seedTrack = null,
    onclose,
  }: { context?: Source | null; seed?: number | null; onclose: () => void } = $props();

  type Mood = {
    name: string;
    hint: string;
    energy: number;
    tone: number | null;
    shape: 'steady' | 'rise' | 'fall';
    seed?: boolean;
  };
  const moods: Mood[] = [
    { name: 'Calm', hint: 'Soft and slow', energy: 0.12, tone: null, shape: 'steady' },
    { name: 'Focus', hint: 'Steady and unobtrusive', energy: 0.35, tone: 0.45, shape: 'steady' },
    { name: 'Upbeat', hint: 'Bright and lively', energy: 0.65, tone: 0.7, shape: 'steady' },
    { name: 'Energetic', hint: 'Loud and fast', energy: 0.88, tone: null, shape: 'steady' },
    { name: 'Warm-up', hint: 'Starts easy, builds up', energy: 0.6, tone: null, shape: 'rise' },
    { name: 'Wind down', hint: 'Starts lively, settles down', energy: 0.3, tone: 0.3, shape: 'fall' },
    { name: 'Melancholy', hint: 'Slow and dark', energy: 0.2, tone: 0.15, shape: 'steady' },
  ];
  // A track chosen from a context menu, otherwise the one playing now.
  const picked = untrack(() => seedTrack);
  const nowId = picked ?? untrack(() => lib.currentId);
  const nowPlaying: Mood = {
    name: picked === null ? 'Now playing' : 'This track',
    hint: picked === null ? 'Like the track playing now' : 'Like the track you picked',
    energy: 0.5,
    tone: null,
    shape: 'steady',
    seed: true,
  };
  const choices = nowId === null ? moods : [nowPlaying, ...moods];
  const lengths = [
    [30, '30 min'],
    [60, '1 h'],
    [120, '2 h'],
  ] as const;

  const hasContext = (c: Source | null) => !!c && Object.keys(c.filter).length > 0;
  const fixed = $derived<Source[]>([
    { label: 'Whole library', filter: {} },
    { label: 'Liked tracks', filter: { favoritesOnly: true } },
    ...(context && hasContext(context) ? [context] : []),
  ]);
  const playlists = $derived<Source[]>(
    lib.playlists
      .filter((p) => p.count && context?.filter.playlistId !== p.id)
      .map((p) => ({ label: `Playlist: ${p.name}`, filter: { playlistId: p.id } }))
  );
  const genres = $derived<Source[]>(
    lib.genres
      .filter((g) => g && context?.filter.genre !== g)
      .map((g) => ({ label: `Genre: ${g}`, filter: { genre: g } }))
  );

  let mood = $state<Mood>(picked === null ? moods[0] : nowPlaying),
    sourceKey = $state(untrack(() => (context && hasContext(context) ? context.label : 'Whole library'))),
    minutes = $state(60),
    seed = $state(Math.floor(Math.random() * 2 ** 31)),
    mix = $state<Mix | null>(null),
    building = $state(true),
    error = $state('');
  const source = $derived([...fixed, ...playlists, ...genres].find((s) => s.label === sourceKey) ?? fixed[0]);
  const sourceName = $derived(source.label.replace(/^(Playlist|Genre|Artist): /, ''));
  let token = 0;

  const request = () => ({
    filter: { ...emptyFilter(), ...source.filter },
    energy: mood.energy,
    tone: mood.tone,
    minutes,
    shape: mood.shape,
    skipSkipped: true,
    seed,
    seedTrack: mood.seed ? nowId : null,
  });
  const leadTitle = $derived(mood.seed ? (mix?.tracks[0]?.title ?? '') : '');
  const title = $derived(mood.seed ? (leadTitle ? `Like “${leadTitle}”` : 'Now playing') : mood.name);

  $effect(() => {
    const body = request();
    const mine = ++token;
    building = true;
    const timer = setTimeout(async () => {
      try {
        const result = await invoke<Mix>('collection_action', { action: { kind: 'mixBuild', request: body } });
        if (mine !== token) return;
        mix = result;
        error = '';
      } catch (e) {
        if (mine !== token) return;
        mix = null;
        error = message(e);
      } finally {
        if (mine === token) building = false;
      }
    }, 120);
    return () => clearTimeout(timer);
  });

  const duration = (s: number) => {
    const m = Math.round(s / 60);
    return m >= 60 ? `${Math.floor(m / 60)} h ${m % 60} min` : `${m} min`;
  };
  const ready = $derived(!!mix?.ids.length && !building);
  const covers = $derived.by(() => {
    const seen = new Set<string>();
    const keys: string[] = [];
    for (const t of mix?.tracks ?? [])
      if (t.artKey && !seen.has(t.artKey) && keys.length < 4) {
        seen.add(t.artKey);
        keys.push(t.artKey);
      }
    return keys;
  });

  async function play() {
    if (!ready || !mix) return;
    try {
      const result = await invoke<Session>('play_library', {
        request: {
          requestId: 0,
          filter: emptyFilter(),
          view: 'tracks',
          sort: 'album',
          descending: false,
          offset: 0,
          limit: 50,
          revision: null,
        },
        shuffle: false,
        startId: null,
        ids: mix.ids,
      });
      lib.currentId = result.current?.id ?? null;
      lib.playerModes = { shuffled: result.shuffled, repeat: result.repeat };
      lib.playerToken++;
      // The queue becomes the mix's view: titled, in order, with Save.
      lib.queueMix = {
        title: mood.seed ? title : `${mood.name} mix`,
        name: saveName(),
        ids: mix.ids,
        request: request(),
        saved: false,
      };
      if (lib.viewMode !== 'theater') lib.queueOpen = true;
      onclose();
    } catch (e) {
      error = message(e);
    }
  }
  // Saves straight away under a free name as a living mix (fresh tracks daily);
  // rename it from the sidebar, or choose Keep tracks in its header to stop refreshing.
  const saveName = () =>
    mood.seed ? `Like ${leadTitle}` : `${mood.name} mix${source.label === 'Whole library' ? '' : ` · ${sourceName}`}`;
  async function save() {
    if (!ready || !mix) return;
    if (await saveMix(saveName(), request())) onclose();
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    }
  }}
/>
<div
  class="scrim"
  role="presentation"
  onpointerdown={(e) => {
    if (e.target === e.currentTarget) onclose();
  }}
>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="mix-title">
    <section class="hero">
      <div class="mosaic" class:single={covers.length < 4} aria-hidden="true">
        {#if covers.length >= 4}{#each covers as key (key)}<Thumbnail artKey={key} small />{/each}
        {:else if covers.length}<Thumbnail artKey={covers[0]} />
        {:else}<span class="blank"></span>{/if}
      </div>
      <div class="lead">
        <span class="eyebrow">MOOD MIX</span>
        <h2 id="mix-title" {title}>{title}</h2>
        <span class="sub">
          {#if mix?.ids.length}{mix.ids.length} tracks · {duration(mix.seconds)} · {sourceName}{:else}{mood.hint}{/if}
        </span>
      </div>
      <button class="icon close" aria-label="Close" onclick={onclose}>×</button>
    </section>

    <div class="controls">
      <div class="segmented moods" role="radiogroup" aria-label="Mood">
        {#each choices as m}<button
            role="radio"
            aria-checked={mood.name === m.name}
            class:selected={mood.name === m.name}
            title={m.hint}
            onclick={() => (mood = m)}
          >
            {m.name}
          </button>{/each}
      </div>
      <div class="row">
        <select bind:value={sourceKey} aria-label="Mix from">
          {#each fixed as s (s.label)}<option value={s.label}>{s.label}</option>{/each}
          {#if playlists.length}<optgroup label="Playlists">
              {#each playlists as s (s.label)}<option value={s.label}>{s.label.slice(10)}</option>{/each}
            </optgroup>{/if}
          {#if genres.length}<optgroup label="Genres">
              {#each genres as s (s.label)}<option value={s.label}>{s.label.slice(7)}</option>{/each}
            </optgroup>{/if}
        </select>
        <div class="segmented" role="radiogroup" aria-label="Length">
          {#each lengths as [value, label]}<button
              role="radio"
              aria-checked={minutes === value}
              class:selected={minutes === value}
              onclick={() => (minutes = value)}
            >
              {label}
            </button>{/each}
        </div>
      </div>
    </div>

    <div class="list" aria-live="polite">
      {#if error}<p class="note">{error}</p>
      {:else if mix && !mix.ids.length}<p class="note">
          Nothing in {sourceName} fits {mood.name.toLowerCase()} yet. Try another mood or source.
        </p>
      {:else if mix}
        <ol class:dim={building}>
          {#each mix.tracks as t, i (t.id)}<li>
              <span class="n">{i + 1}</span>
              <Thumbnail artKey={t.artKey} label={t.title} small />
              <span class="name"><b>{t.title}</b><small>{t.artist}</small></span>
            </li>{/each}
        </ol>
      {:else}<p class="note">Building your mix…</p>{/if}
    </div>

    <footer>
      {#if mix && mix.analysed < mix.total}<span class="learning">
          Still learning your music · {Math.floor((mix.analysed / Math.max(1, mix.total)) * 100)}% analysed
        </span>{/if}
      <button class="quiet again" disabled={building} onclick={() => (seed = Math.floor(Math.random() * 2 ** 31))}>
        ↻ Another mix
      </button>
      <span class="grow"></span>
      <button class="secondary" disabled={!ready} onclick={save}>Save</button>
      <button class="primary" disabled={!ready} onclick={play}>Play</button>
    </footer>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 70;
    display: grid;
    place-items: center;
    background: #0008;
  }
  .dialog {
    width: min(540px, calc(100vw - 32px));
    max-height: calc(100vh - 48px);
    display: flex;
    flex-direction: column;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 14px;
    box-shadow: 0 24px 70px #0009;
    overflow: hidden;
  }

  /* Hero: same tinted gradient as Stats, with the mix's covers as its artwork. */
  .hero {
    position: relative;
    display: flex;
    align-items: center;
    gap: 18px;
    padding: 22px 24px;
    border-bottom: 1px solid var(--line);
    background: linear-gradient(135deg, color-mix(in srgb, var(--accent) 18%, var(--field)), var(--field) 75%);
  }
  .mosaic {
    flex: none;
    width: 88px;
    height: 88px;
    display: grid;
    grid-template-columns: 1fr 1fr;
    border-radius: 8px;
    overflow: hidden;
    background: var(--panel);
    box-shadow: 0 8px 24px #0006;
  }
  .mosaic :global(.cover) {
    width: 100%;
    height: 100%;
    border: 0;
    border-radius: 0;
  }
  .mosaic.single {
    grid-template-columns: 1fr;
  }
  .blank {
    background: linear-gradient(135deg, color-mix(in srgb, var(--accent) 35%, var(--panel)), var(--panel));
  }
  .lead {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .eyebrow {
    color: var(--muted);
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 1.7px;
  }
  h2 {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    margin: 0;
    font-size: 26px;
    font-weight: 650;
    letter-spacing: -0.5px;
    line-height: 1.15;
  }
  .sub {
    font-size: 12px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .close {
    position: absolute;
    top: 10px;
    right: 10px;
    font-size: 20px;
    line-height: 1;
  }

  .controls {
    display: grid;
    gap: 10px;
    padding: 16px 24px 12px;
  }
  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 10px;
  }
  select {
    font-size: 12px;
    padding: 6px 8px;
    background: var(--field);
  }
  /* Segmented control, as in Stats' range switch. */
  .segmented {
    display: flex;
    gap: 2px;
    padding: 2px;
    border-radius: 8px;
    background: var(--field);
  }
  .segmented button {
    flex: 1;
    padding: 6px 10px;
    border-radius: 6px;
    background: transparent;
    color: var(--muted);
    font-size: 12px;
    white-space: nowrap;
  }
  .segmented button.selected {
    background: var(--panel);
    color: var(--ink);
    box-shadow: 0 1px 3px #0003;
  }
  .moods button {
    padding: 7px 4px;
  }

  .list {
    min-height: 0;
    flex: 1;
    display: flex;
    flex-direction: column;
    padding: 0 12px;
  }
  ol {
    list-style: none;
    margin: 0;
    padding: 0 0 8px;
    height: 264px;
    overflow: auto;
    transition: opacity 0.15s;
  }
  ol.dim {
    opacity: 0.5;
  }
  li {
    display: grid;
    grid-template-columns: 22px 36px minmax(0, 1fr);
    align-items: center;
    gap: 10px;
    padding: 4px 12px;
    border-radius: 6px;
  }
  li:hover {
    background: color-mix(in srgb, var(--ink) 5%, transparent);
  }
  .n {
    font-size: 11px;
    color: var(--muted);
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .name {
    display: grid;
    min-width: 0;
  }
  .name b,
  .name small {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name b {
    font-size: 13px;
    font-weight: 500;
  }
  .name small {
    font-size: 11px;
    color: var(--muted);
  }
  .note {
    height: 264px;
    margin: 0 12px 8px;
    display: grid;
    place-items: center;
    padding: 24px;
    text-align: center;
    font-size: 12px;
    line-height: 1.6;
    color: var(--muted);
    border: 1px dashed var(--line);
    border-radius: 12px;
  }

  footer {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    padding: 12px 24px 16px;
    border-top: 1px solid var(--line);
  }
  .learning {
    flex-basis: 100%;
    font-size: 11px;
    color: var(--muted);
  }
  .again {
    padding: 8px 4px;
    font-size: 12px;
  }
  .again:hover:enabled {
    color: var(--ink);
  }
  .grow {
    flex: 1;
  }
  footer .primary,
  footer .secondary {
    min-width: 80px;
    padding: 8px 16px;
  }
  @media (max-width: 520px) {
    .moods {
      flex-wrap: wrap;
    }
    .moods button {
      flex: 1 1 30%;
    }
    .row {
      grid-template-columns: 1fr;
    }
  }
</style>
