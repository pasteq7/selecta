<script lang="ts">
  import { fade } from 'svelte/transition';
  import Icon from './Icon.svelte';

  type ContextPage = {
    albums: { key: string; artist: string; title: string; year: number | null; edition: string }[];
    tracks?: { key: number; artist: string; title: string; album: string; liked?: boolean }[];
    feedback: { state: string; artist: string; title: string }[];
  };
  type Review = {
    albums: number;
    trimmed: number;
    tracks?: number;
    tracksTrimmed?: number;
    feedback: number;
    owned: number;
    /** The library-wide taste summary is sent too (whole-library requests only). */
    taste?: boolean;
    bytes: number;
    instructions: string;
  };

  // "What goes to the AI": the album list a request is built from, paged, plus the feedback and request text.
  let {
    review,
    page,
    offset,
    loading,
    busy,
    label,
    providerLabel,
    likedOnly = false,
    count,
    distance,
    motion = 1,
    onpage,
    onrefresh,
  }: {
    review: Review;
    page: ContextPage;
    /** Index of the first album shown. */
    offset: number;
    /** A page is being fetched. */
    loading: boolean;
    /** A request is being prepared or generated. */
    busy: boolean;
    /** Where the albums came from: a genre, folder or reference album. */
    label: string;
    providerLabel: string;
    /** Only liked tracks are sent as seeds. */
    likedOnly?: boolean;
    count: number;
    distance: string;
    motion?: number;
    onpage: (offset: number) => void;
    onrefresh: () => void;
  } = $props();
  // A playlist scope is reviewed by its tracks; the albums they are on are sent alongside.
  const tracks = $derived(review.tracks ?? 0);
  const rows = $derived(tracks || review.albums);
  const plural = (n: number, one: string, many: string) => `${n.toLocaleString()} ${n === 1 ? one : many}`;
  // What the seeds are, in the words the summary line uses.
  const seedNoun = $derived(
    tracks ? (likedOnly ? ['liked track', 'liked tracks'] : ['track', 'tracks']) : ['album name', 'album names']
  );
  /** Everything the request carries, as one sentence. */
  const sent = $derived.by(() => {
    const parts = [
      tracks
        ? review.tracksTrimmed
          ? `${plural(tracks, 'track', 'tracks')} of ${(tracks + review.tracksTrimmed).toLocaleString()} (an even spread, in order), each with its album name`
          : likedOnly
            ? `The ${plural(tracks, 'track', 'tracks')} you liked here, each with its album name`
            : `The playlist’s ${plural(tracks, 'track', 'tracks')} in order, each with its album name`
        : review.trimmed
          ? `${plural(review.albums, 'album name', 'album names')} of ${(review.albums + review.trimmed).toLocaleString()} (albums with liked tracks first, then an even spread)`
          : `${plural(review.albums, 'album name', 'album names')} with artist and year`,
    ];
    if (review.owned)
      parts.push(`${plural(review.owned, 'other album', 'other albums')} you own by the same artists, to avoid`);
    if (review.feedback)
      parts.push(`${plural(review.feedback, 'wishlisted or hidden release', 'wishlisted or hidden releases')}`);
    if (review.taste) parts.push('a summary of your liked tracks and genres');
    const list = parts.length > 1 ? `${parts.slice(0, -1).join(', ')} and ${parts[parts.length - 1]}` : parts[0];
    return `${list} ${parts.length > 1 ? 'go' : 'goes'} to ${providerLabel}. Nothing else from your library is sent; audio, file paths and keys never leave this device.`;
  });
  const DISTANCE_LABELS: Record<string, string> = { safe: 'Familiar', adjacent: 'Further', wildcard: 'Wild' };
</script>

<details class="review album-review" aria-label="What goes to the AI" in:fade|global={{ duration: 160 * motion }}>
  <summary>
    <span class="context-summary">
      <Icon name="info" size={12} /><span>Sends</span><strong>
        {plural(rows, seedNoun[0], seedNoun[1])} from {label}
      </strong><span>· {providerLabel}</span>
    </span>
  </summary>
  <p class="scope-hint">{sent}</p>
  <div class="context-table">
    <table>
      {#if tracks}<thead class="tracks"><tr><th>Track</th><th>Artist</th><th>Album</th></tr></thead><tbody>
          {#each page.tracks ?? [] as track (track.key)}<tr>
              <td>
                {track.title}{#if track.liked}<small> · liked</small>{/if}
              </td><td>{track.artist}</td><td>
                {track.album}
              </td>
            </tr>{/each}
        </tbody>{:else}<thead><tr><th>Artist</th><th>Album</th><th>Year</th></tr></thead><tbody>
          {#each page.albums as album (album.key)}<tr>
              <td>{album.artist}</td><td>
                {album.title}{#if album.edition}<small> · {album.edition}</small>{/if}
              </td><td>{album.year ?? '—'}</td>
            </tr>{/each}
        </tbody>{/if}
    </table>
  </div>
  <div class="context-pagination">
    <span>
      {Math.min(offset + 1, rows)}–{Math.min(offset + 50, rows)} of {rows.toLocaleString()}
    </span><button disabled={loading || !offset} onclick={() => onpage(Math.max(0, offset - 50))}>
      Previous 50
    </button><button
      disabled={loading || offset + 50 >= Math.max(rows, review.feedback)}
      onclick={() => onpage(offset + 50)}
    >
      Next 50
    </button><button disabled={busy} onclick={onrefresh}>Refresh</button>
  </div>
  {#if review.feedback}<details class="feedback-review">
      <summary>Wishlist & hidden feedback · {review.feedback}</summary>
      <ul>
        {#each page.feedback as entry}<li>
            {entry.artist} — {entry.title} · {entry.state === 'wish' ? 'Wishlist' : 'Less like this'}
          </li>{/each}
      </ul>
    </details>{/if}
  <details class="request-details">
    <summary>Request details</summary>
    <p>{review.instructions}</p>
    <p>{review.bytes.toLocaleString()} bytes · {count} records · {DISTANCE_LABELS[distance] ?? distance}</p>
  </details>
</details>

<style>
  .album-review {
    margin: 10px 0 0;
  }
  small {
    color: var(--muted);
    font-size: 11px;
  }
  .scope-hint {
    font-size: 12px;
    color: var(--muted);
    line-height: 1.7;
  }
  button {
    background: var(--field);
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 8px 11px;
    color: var(--ink);
    font: inherit;
    font-size: 11px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  summary {
    cursor: pointer;
  }
  :is(button, summary):focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .context-table {
    max-height: 290px;
    overflow: auto;
  }
  .context-table table {
    border-collapse: collapse;
    width: 100%;
    font-size: 12px;
    table-layout: fixed;
  }
  .context-table th {
    position: sticky;
    top: 0;
    background: var(--panel);
    font-weight: 500;
    color: var(--muted);
    text-align: left;
  }
  .context-table th,
  .context-table td {
    padding: 9px 14px;
    border-bottom: 1px solid var(--line);
    overflow-wrap: anywhere;
  }
  .context-table th:first-child {
    width: 35%;
  }
  .context-table .tracks th:last-child {
    width: 30%;
  }
  .context-table th:last-child {
    width: 75px;
  }
  .context-pagination {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
    padding: 12px 0;
  }
  .context-pagination span {
    margin-right: auto;
    color: var(--muted);
    font-size: 11px;
  }
  .feedback-review,
  .request-details {
    font-size: 11px;
    color: var(--muted);
    margin-top: 12px;
  }
  .feedback-review ul {
    padding-left: 18px;
    line-height: 1.8;
  }
  .request-details p {
    line-height: 1.7;
  }
  .album-review > summary {
    list-style: none;
    display: inline-block;
    border-radius: 999px;
    padding: 3px 9px 3px 7px;
    margin-left: -7px;
    transition: background 0.15s;
  }
  .album-review > summary:hover {
    background: var(--panel);
  }
  .album-review > summary::-webkit-details-marker {
    display: none;
  }
  .context-summary {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--muted);
    font-size: 11px;
  }
  .context-summary strong {
    font-size: 11px;
    font-weight: 400;
  }
  .album-review[open] {
    padding-bottom: 12px;
    border-bottom: 1px solid var(--line);
  }
  .context-table {
    background: var(--panel);
    margin-top: 10px;
    border-radius: 6px;
  }
</style>
