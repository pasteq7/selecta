<script lang="ts">
  import { likeFx } from './lib/likeFx';
  import Thumbnail from './Thumbnail.svelte';
  import Icon from './Icon.svelte';
  import StarRating from './StarRating.svelte';
  import { rate } from './lib/library/playback';
  import { lib } from './lib/library/store.svelte';
  import { creditLine } from './lib/credits';
  import { duration, resolution, suspectLabels, workLine, type Track } from './lib/types';
  let {
    tracks,
    currentId,
    onplay,
    onedit,
    onenqueue,
    onlike,
    onmove,
    atEnd = true,
    numberFrom,
    disabled = false,
  }: {
    tracks: Track[];
    currentId: number | null;
    onplay: (id: number) => void;
    onedit: (id: number) => void;
    onenqueue: (id: number) => void;
    onlike: (id: number, liked: boolean) => void;
    onmove?: (id: number, before: number | null) => void;
    atEnd?: boolean;
    /** Playlist order: number rows by position from this offset instead of by album track. */
    numberFrom?: number;
    disabled?: boolean;
  } = $props();
  // Pointer-based reordering (native file-drop handling can swallow HTML5 drag events in the webview).
  function ago(seconds: number) {
    const days = Math.floor((Date.now() / 1000 - seconds) / 86400);
    if (days < 1) return 'today';
    if (days < 2) return 'yesterday';
    if (days < 30) return `${days} days ago`;
    if (days < 365) return `${Math.floor(days / 30)} mo ago`;
    return `${Math.floor(days / 365)} yr ago`;
  }
  function playsTitle(t: Track) {
    const parts = [`${t.plays} ${t.plays === 1 ? 'play' : 'plays'}`];
    if (t.skips) parts.push(`${t.skips} ${t.skips === 1 ? 'skip' : 'skips'}`);
    if (t.lastPlayed) parts.push(`last played ${new Date(t.lastPlayed * 1000).toLocaleString()}`);
    return parts.join(' · ');
  }
  let drag = $state<{ id: number; over: number | null; after: boolean } | null>(null);
  function start(e: PointerEvent, id: number) {
    if (e.button !== 0 || !onmove || disabled) return;
    e.preventDefault();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    drag = { id, over: null, after: false };
  }
  function hover(e: PointerEvent) {
    if (!drag) return;
    const row = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>('tr[data-track-id]');
    if (!row) {
      drag = { ...drag, over: null };
      return;
    }
    const box = row.getBoundingClientRect();
    drag = { ...drag, over: Number(row.dataset.trackId), after: e.clientY > box.top + box.height / 2 };
  }
  function drop() {
    const d = drag;
    drag = null;
    if (!d || d.over === null || d.over === d.id || !onmove) return;
    const at = tracks.findIndex((t) => t.id === d.over);
    const before = d.after ? (tracks[at + 1]?.id ?? null) : d.over;
    if (before === d.id || (before === null && !atEnd)) return;
    onmove(d.id, before);
  }
</script>

<div class="track-table">
  <table>
    <thead>
      <tr>
        <th class="track-number">#</th><th class="title">Title</th><th class="artist">Artist / album</th><th
          class="genre"
        >
          Genre
        </th><th class="year">Year</th><th class="audio">Audio</th><th class="plays">Plays</th><th class="time">
          Time
        </th><th class="actions"><span class="sr-only">Actions</span></th>
      </tr>
    </thead><tbody>
      {#each tracks as track, index (track.id)}{@const by = creditLine(track.artist, track.albumArtist)}<tr
          data-track-id={track.id}
          class:playing={track.id === currentId}
          class:drop-before={drag?.over === track.id && !drag.after && drag.id !== track.id}
          class:drop-after={drag?.over === track.id && drag.after && drag.id !== track.id}
          class:dragging={drag?.id === track.id}
        >
          <td class="track-number">
            <span class="slot">
              <span class="number">
                {track.id === currentId
                  ? '♪'
                  : numberFrom !== undefined
                    ? numberFrom + index + 1
                    : (track.disc > 1 ? `${track.disc}.` : '') + (track.track || '—')}
              </span>{#if onmove}<span
                  class="grip"
                  role="button"
                  tabindex="-1"
                  aria-label={`Drag to reorder ${track.title}`}
                  title="Drag to reorder"
                  onpointerdown={(e) => start(e, track.id)}
                  onpointermove={hover}
                  onpointerup={drop}
                  onpointercancel={() => (drag = null)}
                >
                  ⠿
                </span>{/if}
            </span>
          </td><!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions --><td
            class="playable"
            onclick={(e) => {
              if (!disabled && !(e.target as HTMLElement).closest('.track-title')) onplay(track.id);
            }}
          >
            <div class="title-cell">
              <span class="art">
                <Thumbnail artKey={track.artKey} label={track.album} small /><span class="art-play" aria-hidden="true">
                  <Icon name="play" size={14} filled />
                </span>
              </span>
              <div>
                <button
                  class="track-title"
                  {disabled}
                  onclick={() => onplay(track.id)}
                  title={track.title}
                  data-tip-clipped
                >
                  {track.title}
                </button><small class="by">{[by, track.album].filter(Boolean).join(' · ')}</small><small class="meta">
                  <span title={`${track.rootLabel} / ${track.relative}`}>
                    {track.format.toUpperCase()} · {track.metadataStatus}{track.rootStatus === 'offline'
                      ? ' · Root offline'
                      : ''}{track.favorite ? ' · ♥' : ''}
                  </span>{#if lib.starRatings && !disabled}<StarRating
                      class="row-stars"
                      value={track.rating}
                      size={12}
                      focusable={false}
                      label={`Rate ${track.title}`}
                      onchange={(n) => void rate(track.id, n)}
                    />{:else if lib.starRatings && track.rating}<span class="rating-text">
                      {'★'.repeat(track.rating)}
                    </span>{/if}
                </small>
              </div>
            </div>
          </td><!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions --><td
            class="artist playable"
            onclick={() => {
              if (!disabled) onplay(track.id);
            }}
            title={[
              by,
              track.composer && `Composer: ${track.composer}`,
              workLine(track),
              track.conductor && `Conductor: ${track.conductor}`,
              track.performer && `Performers: ${track.performer}`,
              track.album,
            ]
              .filter(Boolean)
              .join(' / ')}
          >
            {#if by}<span>{by}</span>{/if}<small>{track.composer ? `${track.composer} · ` : ''}{track.album}</small>
          </td><td class="genre">{track.genre}</td><td class="year">{track.year ?? '—'}</td><td
            class="audio"
            title={[
              track.format.toUpperCase(),
              track.bitDepth > 1 && `${track.bitDepth}-bit`,
              track.sampleRate && `${track.sampleRate.toLocaleString()} Hz`,
              track.channels && `${track.channels} ch`,
              track.bitrate && `${track.bitrate.toLocaleString()} kbps`,
              track.dr !== null && `DR ${Math.round(track.dr)}`,
              track.cutoff && `content to ${(track.cutoff / 1000).toFixed(1)} kHz`,
              ...suspectLabels(track.suspect, track),
            ]
              .filter(Boolean)
              .join(' · ')}
          >
            <span>
              {resolution(track) || track.format.toUpperCase()}{#if track.suspect}<b
                  class="suspect"
                  aria-label="Signal check warning"
                >
                  ?
                </b>{/if}
            </span><small>
              {track.format.toUpperCase()}{track.bitrate ? ` · ${track.bitrate.toLocaleString()}k` : ''}
            </small>
          </td><td class="plays" title={playsTitle(track)}>
            <span>{track.plays || '—'}</span>{#if track.lastPlayed}<small>{ago(track.lastPlayed)}</small>{/if}
          </td><td class="time">
            {track.duration ? duration(track.duration) : '—'}
          </td><td class="actions">
            <button
              class="like"
              aria-label={`${track.favorite ? 'Unlike' : 'Like'} ${track.title}`}
              aria-pressed={track.favorite}
              title={track.favorite ? 'Unlike' : 'Like'}
              {disabled}
              onclick={(event) => {
                if (!track.favorite) likeFx(event.currentTarget, 'tr');
                onlike(track.id, !track.favorite);
              }}
            >
              <Icon name="heart" size={15} filled={track.favorite} />
            </button><button
              aria-label={`Enqueue ${track.title}`}
              title="Add to queue"
              {disabled}
              onclick={() => onenqueue(track.id)}
            >
              <Icon name="plus" size={15} />
            </button><button aria-label={`Edit ${track.title}`} title="Details / edit" onclick={() => onedit(track.id)}>
              <Icon name="more" size={15} />
            </button>
          </td>
        </tr>{/each}
    </tbody>
  </table>
</div>

<style>
  .track-table {
    overflow: auto;
    container-type: inline-size;
  }
  table {
    border-collapse: collapse;
    width: 100%;
    font-size: 12px;
    text-align: left;
    table-layout: fixed;
  }
  th {
    background: var(--bg-elevated, var(--panel));
    position: sticky;
    top: 0;
    color: var(--muted);
    font-weight: 500;
    font-size: 10px;
    letter-spacing: 0.6px;
    text-transform: uppercase;
    padding: 9px 10px;
    border-bottom: 1px solid var(--line);
    z-index: 1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .artist {
    width: 26%;
  }
  .genre {
    width: 13%;
  }
  .year {
    width: 52px;
  }
  td {
    padding: 7px 10px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  td span,
  td small {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .track-number {
    width: 40px;
    padding-inline: 4px;
    text-align: center;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .audio {
    width: 88px;
    font-variant-numeric: tabular-nums;
  }
  .suspect {
    margin-left: 3px;
    color: var(--error);
    font-weight: 650;
  }
  .plays {
    width: 70px;
    font-variant-numeric: tabular-nums;
  }
  .time {
    width: 56px;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .actions {
    width: 92px;
    padding-inline: 4px 8px;
    text-align: right;
  }
  .actions button {
    display: inline-grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    margin: 0 1px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
    opacity: 0;
    transition: opacity 0.12s;
  }
  tr:hover .actions button,
  tr:focus-within .actions button,
  .actions .like[aria-pressed='true'] {
    opacity: 1;
  }
  .actions button:hover:not(:disabled),
  .actions button:focus-visible {
    color: var(--ink);
    background: color-mix(in srgb, var(--ink) 8%, transparent);
  }
  .like[aria-pressed='true'] {
    color: var(--accent);
  }
  .title-cell {
    display: flex;
    gap: 10px;
    align-items: center;
    min-width: 0;
  }
  .title-cell > div {
    min-width: 0;
  }
  /* Title and artist/album cells play the track on click (the title button stays for keyboard use). */
  .playable {
    cursor: pointer;
  }
  .art {
    position: relative;
    flex: none;
    display: block;
    line-height: 0;
  }
  /* Quiet play hint over the cover while the row is hovered. */
  .art-play {
    position: absolute;
    inset: 0;
    display: grid !important;
    place-items: center;
    border-radius: 5px;
    background: rgb(0 0 0 / 0.45);
    color: #fff;
    opacity: 0;
    transform: scale(0.92);
    transition:
      opacity 0.14s ease,
      transform 0.14s ease;
    pointer-events: none;
  }
  tr:hover .art-play {
    opacity: 1;
    transform: scale(1);
  }
  .playing .art-play {
    display: none !important;
  }
  .track-title,
  .artist > span {
    transition: color 0.12s ease;
  }
  .playable:hover .track-title,
  .playable:hover > span {
    color: var(--accent);
  }
  .playable:active .art-play {
    transform: scale(0.94);
  }
  .track-title {
    padding: 0 !important;
    background: transparent !important;
    border: 0 !important;
    text-align: left;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink);
    font-size: 12.5px;
  }
  small {
    font-size: 10.5px;
    color: var(--muted);
    margin-top: 3px;
  }
  .by {
    display: none;
  }
  /* A rating shows as filled stars; the empty ones appear only while pointing at or focused in the row. */
  .meta {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .meta > span {
    min-width: 0;
  }
  .meta :global(.row-stars) {
    flex: none;
  }
  .meta :global(.row-stars .star:not(.on)) {
    opacity: 0;
  }
  tr:hover .meta :global(.row-stars .star),
  tr:focus-within .meta :global(.row-stars .star) {
    opacity: 1;
  }
  .rating-text {
    flex: none;
    color: var(--accent);
  }
  /* The number and the drag grip share the cell; the grip replaces the number on hover. */
  .slot {
    display: inline-grid;
    place-items: center;
    overflow: visible;
  }
  .slot > span {
    grid-area: 1 / 1;
  }
  .grip {
    cursor: grab;
    touch-action: none;
    user-select: none;
    color: var(--muted);
    padding: 4px 6px;
    opacity: 0;
  }
  /* Faded out, the number still paints above the grip: let presses through to it. */
  .number:has(+ .grip) {
    pointer-events: none;
    transition: opacity 0.12s;
  }
  tr:hover .grip,
  .dragging .grip,
  .grip:focus-visible {
    opacity: 1;
  }
  tr:hover .number:has(+ .grip),
  .dragging .number:has(+ .grip) {
    opacity: 0;
  }
  .dragging {
    opacity: 0.45;
  }
  .drop-before td {
    box-shadow: inset 0 2px 0 var(--accent);
  }
  .drop-after td {
    box-shadow: inset 0 -2px 0 var(--accent);
  }
  tbody tr {
    border-radius: 8px;
  }
  .playing {
    background: color-mix(in srgb, var(--accent) 8%, transparent);
  }
  .playing .track-title {
    color: var(--accent);
  }
  tbody tr {
    transition: background-color 0.12s ease;
  }
  tbody tr:hover {
    background: var(--panel);
  }
  tbody tr:hover td {
    color: color-mix(in srgb, var(--ink) 72%, var(--muted));
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
  }
  /* Narrow: keep what matters for picking a track; details live in the hover titles and Details dialog. */
  @container (max-width: 900px) {
    .genre,
    .year,
    .audio {
      display: none;
    }
    .artist {
      width: 32%;
    }
  }
  @container (max-width: 640px) {
    .artist,
    .plays,
    .meta {
      display: none;
    }
    .by {
      display: block;
    }
  }
  @container (max-width: 420px) {
    .track-number {
      display: none;
    }
  }
  /* Touch / no hover: keep the actions visible. */
  @media (hover: none) {
    .actions button,
    .grip,
    .meta :global(.row-stars .star) {
      opacity: 1;
    }
    .number:has(+ .grip) {
      opacity: 0;
    }
  }
</style>
