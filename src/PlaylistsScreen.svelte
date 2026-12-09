<script lang="ts">
  import Icon from './Icon.svelte';
  import Thumbnail from './Thumbnail.svelte';
  import type { Playlist } from './lib/types';
  // Playlists tab: every playlist as a cover tile, grouped by kind. Right-click a tile for
  // its menu (the same one the sidebar list used: data-side="playlist").
  let {
    playlists,
    openId,
    size,
    scroll,
    onscrolled,
    disabled,
    onopen,
    onplay,
    onnew,
    onnewsmart,
    onnewmix,
    onimport,
  }: {
    playlists: Playlist[];
    openId: number | null;
    size: number;
    /** Where the grid was left; it opens there again. */
    scroll: number;
    onscrolled: (top: number) => void;
    disabled: boolean;
    onopen: (id: number) => void;
    onplay: (id: number) => void;
    onnew: () => void;
    onnewsmart: () => void;
    onnewmix: () => void;
    onimport: () => void;
  } = $props();

  const sections = $derived(
    [
      { label: 'Playlists', items: playlists.filter((p) => !p.smart && !p.mix) },
      { label: 'Smart playlists', items: playlists.filter((p) => p.smart) },
      { label: 'Mood mixes', items: playlists.filter((p) => p.mix) },
    ].filter((s) => s.items.length)
  );
  // Coming back from another tab: put the grid back where it was left. Tiles keep their size before their
  // covers load, so the height is right at once; a few frames cover a late layout.
  function keepScroll(node: HTMLElement) {
    const target = scroll;
    let restoring = target > 0;
    let tries = 0;
    let frame = 0;
    const settle = () => {
      node.scrollTop = target;
      if (Math.abs(node.scrollTop - target) > 1 && tries++ < 12) frame = requestAnimationFrame(settle);
      else restoring = false;
    };
    if (restoring) settle();
    const remember = () => {
      if (!restoring) onscrolled(node.scrollTop);
    };
    node.addEventListener('scroll', remember, { passive: true });
    return {
      destroy() {
        cancelAnimationFrame(frame);
        node.removeEventListener('scroll', remember);
      },
    };
  }
  const tracks = (n: number) => `${n.toLocaleString()} ${n === 1 ? 'track' : 'tracks'}`;
</script>

<div class="playlists" use:keepScroll>
  <header class="heading">
    <div class="title">
      <h1>Playlists</h1>
      {#if playlists.length}<small>{playlists.length.toLocaleString()}</small>{/if}
    </div>
    <div class="actions">
      <button
        title="Make a playlist from an M3U or M3U8 file, using the tracks found in your library"
        onclick={onimport}
      >
        <Icon name="import" size={14} /> Import
      </button><button title="A playlist built from calm or energetic tracks that refreshes daily" onclick={onnewmix}>
        <Icon name="sparkle" size={14} /> Mood mix
      </button><button title="Fills itself from rules such as liked, unplayed or recently added" onclick={onnewsmart}>
        <Icon name="sliders" size={14} /> Smart playlist
      </button><button class="primary" onclick={onnew}><Icon name="plus" size={14} /> New playlist</button>
    </div>
  </header>

  {#if !playlists.length}<div class="empty">
      <p>No playlists yet.</p>
      <small>
        Right-click any track, album or artist and choose Add to playlist, start one here, or import an M3U playlist.
      </small>
    </div>{/if}

  {#each sections as section (section.label)}
    {#if sections.length > 1}<h2>{section.label}</h2>{/if}
    <div class="grid" style:--tile={`${size}px`}>
      {#each section.items as p (p.id)}<div class="tile" class:open={p.id === openId}>
          <div class="frame">
            <button
              class="art"
              class:mosaic={(p.covers?.length ?? 0) >= 4}
              data-side="playlist"
              data-id={p.id}
              data-label={p.name}
              aria-label={`Open ${p.name}`}
              onclick={() => onopen(p.id)}
            >
              {#if (p.covers?.length ?? 0) >= 4}{#each p.covers!.slice(0, 4) as key (key)}<Thumbnail
                    artKey={key}
                    label={p.name}
                  />{/each}{:else}<Thumbnail artKey={p.covers?.[0] ?? null} label={p.name} />{/if}
            </button><button
              class="play"
              aria-label={`Play ${p.name}`}
              title={`Play ${p.name}`}
              disabled={disabled || !p.count}
              onclick={() => onplay(p.id)}
            >
              <Icon name="play" size={14} />
            </button>
          </div>
          <span class="name" title={p.name}>{p.name}</span>
          <small>{tracks(p.count)}</small>
        </div>{/each}
    </div>
  {/each}
</div>

<style>
  .playlists {
    flex: 1;
    min-height: 0;
    overflow: auto;
    /* The same page margin as Recent: independent of the collection padding setting. */
    padding: 0 clamp(16px, 3vw, 32px) 32px;
  }
  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 12px 0 0;
    flex-wrap: wrap;
  }
  .title {
    display: flex;
    align-items: baseline;
    gap: 10px;
  }
  h1 {
    margin: 0;
    font-size: 20px;
    font-weight: 600;
    letter-spacing: -0.3px;
  }
  .title small {
    font-size: 12px;
    color: var(--muted);
  }
  .actions {
    display: flex;
    gap: 6px;
  }
  .actions button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    padding: 6px 12px;
    border-radius: 999px;
  }
  h2 {
    margin: 28px 0 0;
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.8px;
    color: var(--muted);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(var(--tile), 1fr));
    gap: 22px 18px;
    margin-top: 14px;
  }
  .tile {
    display: grid;
    gap: 2px;
    min-width: 0;
  }
  .frame {
    position: relative;
    margin-bottom: 6px;
  }
  .art {
    display: grid;
    aspect-ratio: 1;
    width: 100%;
    padding: 0;
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: var(--artwork-radius, 8px);
    background: var(--panel);
    transition:
      transform 0.15s,
      box-shadow 0.15s;
  }
  .art.mosaic {
    grid-template-columns: 1fr 1fr;
    grid-template-rows: 1fr 1fr;
  }
  .art :global(.cover) {
    width: 100%;
    height: 100%;
    border: 0;
    border-radius: 0;
  }
  .art:hover,
  .art:focus-visible {
    transform: translateY(-2px);
    box-shadow: 0 6px 18px #0004;
  }
  .open .art {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .play {
    position: absolute;
    right: 8px;
    bottom: 8px;
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: var(--accent);
    color: var(--on-accent);
    box-shadow: 0 2px 8px #0005;
    opacity: 0;
    transform: translateY(4px);
    transition:
      opacity 0.15s,
      transform 0.15s;
  }
  .tile:hover .play:enabled,
  .play:focus-visible {
    opacity: 1;
    transform: none;
  }
  .name {
    overflow: hidden;
    font-size: 13px;
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tile small {
    font-size: 11px;
    color: var(--muted);
  }
  .empty {
    display: grid;
    gap: 6px;
    padding: 48px 0;
    text-align: center;
  }
  .empty p {
    margin: 0;
    font-size: 15px;
  }
  .empty small {
    font-size: 12px;
    color: var(--muted);
  }
</style>
