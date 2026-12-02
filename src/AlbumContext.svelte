<script lang="ts">
  import { fade } from 'svelte/transition';
  import Icon from './Icon.svelte';

  type ContextPage = {
    albums: { key: string; artist: string; title: string; year: number | null; edition: string }[];
    feedback: { state: string; artist: string; title: string }[];
  };
  type Review = {
    albums: number;
    trimmed: number;
    feedback: number;
    owned: number;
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
    count: number;
    distance: string;
    motion?: number;
    onpage: (offset: number) => void;
    onrefresh: () => void;
  } = $props();
</script>

<details class="review album-review" aria-label="Album context" in:fade|global={{ duration: 160 * motion }}>
  <summary>
    <span class="context-summary">
      <Icon name="info" size={12} /><strong>
        {review.albums.toLocaleString()}
        {review.albums === 1 ? 'album' : 'albums'} from {label}
      </strong><span>· {providerLabel}</span>
    </span>
  </summary>
  <p class="scope-hint">
    {review.trimmed
      ? `${review.albums.toLocaleString()} of ${(review.albums + review.trimmed).toLocaleString()} albums (all with liked tracks first, then an even spread)`
      : 'The deduplicated album list'}{review.owned
      ? `, ${review.owned.toLocaleString()} other owned ${review.owned === 1 ? 'album' : 'albums'} to avoid`
      : ''} and your shelf feedback go to {providerLabel}. Audio, paths and keys never leave this device.
  </p>
  <div class="context-table">
    <table>
      <thead><tr><th>Artist</th><th>Album</th><th>Year</th></tr></thead><tbody>
        {#each page.albums as album (album.key)}<tr>
            <td>{album.artist}</td><td>
              {album.title}{#if album.edition}<small> · {album.edition}</small>{/if}
            </td><td>{album.year ?? '—'}</td>
          </tr>{/each}
      </tbody>
    </table>
  </div>
  <div class="context-pagination">
    <span>
      {Math.min(offset + 1, review.albums)}–{Math.min(offset + 50, review.albums)} of {review.albums.toLocaleString()}
    </span><button disabled={loading || !offset} onclick={() => onpage(Math.max(0, offset - 50))}>
      Previous 50
    </button><button
      disabled={loading || offset + 50 >= Math.max(review.albums, review.feedback)}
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
    <p>{review.bytes.toLocaleString()} bytes · {count} records · {distance}</p>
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
