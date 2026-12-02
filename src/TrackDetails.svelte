<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { message, ripLabels, ripLine, suspectLabels, workLine, type Details, type Edits } from './lib/types';
  import Lyrics from './Lyrics.svelte';
  let {
    id,
    showLyrics = false,
    onclose,
    onsaved,
  }: { id: number; showLyrics?: boolean; onclose: () => void; onsaved: () => void } = $props();
  // Lyrics are read from disk only once the section is opened.
  let lyricsOpen = $state(false);
  let lyricsSection = $state<HTMLElement>();
  $effect(() => {
    if (showLyrics) lyricsOpen = true;
  });
  $effect(() => {
    if (showLyrics && details) lyricsSection?.scrollIntoView({ block: 'nearest' });
  });
  let modal: HTMLDialogElement;
  onMount(() => modal.showModal());
  let details = $state<Details | null>(null);
  let draft = $state<Edits | null>(null);
  let tags = $state('');
  let error = $state('');
  let notice = $state('');
  let writeTags = $state(true);
  // Tag writing is set in Settings; read it here so the hint matches.
  void invoke<{ writeTags: boolean }>('collection_action', { action: { kind: 'settings' } })
    .then((info) => (writeTags = info.writeTags))
    .catch(() => {});
  let pending = $state(false);
  $effect(() => {
    const trackId = id;
    let active = true;
    details = null;
    draft = null;
    void invoke<Details>('track_details', { id: trackId })
      .then((d) => {
        if (active) {
          details = d;
          draft = structuredClone(d.edits);
          tags = d.edits.tags.join(', ');
        }
      })
      .catch((e) => (error = message(e)));
    return () => {
      active = false;
    };
  });
  async function save() {
    if (!draft) return;
    pending = true;
    error = '';
    notice = '';
    try {
      const result = await invoke<{ files: { keptInApp: number; reason: string | null } }>('save_personal', {
        id,
        edits: {
          ...draft,
          tags: tags
            .split(',')
            .map((s) => s.trim())
            .filter(Boolean),
        },
      });
      onsaved();
      if (result.files.keptInApp) {
        // Saved in Selecta only: keep the dialog open so the reason is read.
        notice = result.files.reason ?? 'The audio file could not be changed.';
        return;
      }
      onclose();
    } catch (e) {
      error = message(e);
    } finally {
      pending = false;
    }
  }
  const strings = ['title', 'artist', 'album', 'albumArtist', 'genre'] as const;
  const numbers = ['year', 'track', 'disc'] as const;
</script>

<div class="overlay">
  <dialog bind:this={modal} oncancel={onclose} aria-modal="true" aria-labelledby="details-title" class="details">
    <header>
      <div>
        <h2 id="details-title">{details?.track.title ?? 'Opening track…'}</h2>
        <p class="sub">Likes, ratings, tags and notes stay in Selecta</p>
        {#if details}{@const t = details.track}{@const credits = [
            ['Composer', t.composer],
            ['Work', workLine(t)],
            ['Conductor', t.conductor],
            ['Performers', t.performer],
          ].filter(([, value]) => value)}{#if credits.length}<p class="classical">
              {#each credits as [label, value]}<span>{label} <b>{value}</b></span>{/each}
            </p>{/if}{/if}
      </div>
      <button class="close" aria-label="Close track details" onclick={onclose}>×</button>
    </header>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if notice}<p class="error" role="status">Saved in Selecta only. {notice}</p>{/if}
    {#if draft && details}<form
        onsubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <div class="personal">
          <label class="check"><input type="checkbox" bind:checked={draft.favorite} /> Liked</label><label
            class="inline"
          >
            Rating<select bind:value={draft.rating}>
              <option value={0}>Unrated</option>{#each [1, 2, 3, 4, 5] as n}<option value={n}>{n} stars</option>{/each}
            </select>
          </label>
        </div>
        <div class="fields">
          {#each strings as field}<label class:wide={field === 'title'}>
              {field === 'albumArtist' ? 'Album artist' : field}<input
                aria-label={`Virtual ${field}`}
                maxlength="512"
                placeholder={String(details.source[field] ?? details.track[field])}
                value={draft[field] ?? ''}
                oninput={(e) => {
                  if (draft) draft[field] = e.currentTarget.value || null;
                }}
              />
            </label>{/each}{#each numbers as field}<label>
              {field}<input
                aria-label={`Virtual ${field}`}
                type="number"
                min="0"
                max="9999"
                placeholder={String(details.source[field] ?? details.track[field] ?? '')}
                value={draft[field] ?? ''}
                oninput={(e) => {
                  if (draft) draft[field] = e.currentTarget.value === '' ? null : Number(e.currentTarget.value);
                }}
              />
            </label>{/each}
        </div>
        <p class="hint">
          {writeTags
            ? 'Title, artist, album, genre, year, track and disc are written into the file. Blank fields stay as they are.'
            : 'Blank fields use the file’s original metadata.'}
        </p>
        <label>
          Tags<input aria-label="Personal tags" maxlength="4096" placeholder="Comma separated" bind:value={tags} />
        </label><label>
          Notes<textarea aria-label="Personal notes" maxlength="8192" rows="2" bind:value={draft.notes}></textarea>
        </label>
        {#if details.track.dr !== null || details.track.cutoff}<section class="rip-logs" aria-label="Signal check">
            <h3>{suspectLabels(details.track.suspect, details.track).join(', ') || 'Signal check'}</h3>
            <p>
              {[
                details.track.dr !== null && `DR ${Math.round(details.track.dr)} (${details.track.dr.toFixed(1)} dB)`,
                details.track.cutoff && `content up to ${(details.track.cutoff / 1000).toFixed(1)} kHz`,
              ]
                .filter(Boolean)
                .join(' · ')}
            </p>
            {#if details.track.suspect}<p>
                Measured from the decoded audio. A sharp cutoff below 20.5 kHz suggests an MP3/AAC source; nothing above
                24.5 kHz in a hi-res file suggests upsampling; only 16-bit values in a larger file suggest padding. Old
                or filtered masters can trip this too.
              </p>{/if}
          </section>{/if}
        {#if details.ripLogs.length}<section class="rip-logs" aria-label="Rip logs">
            <h3>{ripLabels[details.track.rip]}</h3>
            {#each details.ripLogs as log}<p title={[log.version, log.drive].filter(Boolean).join(' · ')}>
                <b>{log.file}</b>{ripLine(log)}
                {#if log.problems?.length}<br /><small>{log.problems.join(' · ')}</small>{/if}
              </p>{/each}
          </section>{/if}
        <details
          class="lyrics-section"
          bind:this={lyricsSection}
          open={lyricsOpen}
          ontoggle={(e) => (lyricsOpen = e.currentTarget.open)}
        >
          <summary>Lyrics</summary>
          {#if lyricsOpen}<div class="lyrics-box"><Lyrics trackId={id} follow={false} /></div>{/if}
        </details>
        <details>
          <summary>Technical details and file location</summary>
          <p class="location">{details.location}</p>
          <pre>{JSON.stringify(details.technical, null, 2)}</pre>
          <small>{details.track.format.toUpperCase()} · {details.track.metadataStatus}</small>
        </details>
        <footer>
          <button
            type="button"
            class="quiet"
            onclick={() => {
              if (draft) {
                for (const key of strings) draft[key] = null;
                for (const key of numbers) draft[key] = null;
              }
            }}
          >
            Reset fields
          </button><button type="submit" class="primary" disabled={pending}>
            {pending ? 'Saving…' : 'Save changes'}
          </button>
        </footer>
      </form>{/if}
  </dialog>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    background: #0b0919a6;
    backdrop-filter: blur(6px);
    z-index: 50; /* above Theater (40) when opened from its track menu */
    display: grid;
    place-items: center;
    padding: 12px;
  }
  .details {
    box-sizing: border-box;
    background: var(--panel);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 14px;
    width: min(500px, 100%);
    max-height: calc(100vh - 24px);
    overflow: auto;
    padding: 16px 18px;
    box-shadow: 0 20px 70px #0006;
  }
  header,
  .personal,
  footer {
    display: flex;
    gap: 12px;
    align-items: center;
    justify-content: space-between;
  }
  header {
    align-items: flex-start;
    margin-bottom: 12px;
  }
  header > div {
    min-width: 0;
  }
  h2 {
    font-size: 15px;
    font-weight: 600;
    letter-spacing: -0.2px;
    margin: 0;
    overflow-wrap: anywhere;
  }
  p {
    margin: 0;
  }
  .lyrics-box {
    max-height: 300px;
    margin-top: 8px;
    font-size: 13px;
  }
  .lyrics-box :global(.lyrics) {
    max-height: 300px;
  }
  .rip-logs {
    margin: 10px 0;
    font-size: 12px;
    color: var(--muted);
  }
  .rip-logs h3 {
    margin: 0 0 4px;
    font-size: 12px;
    font-weight: 600;
    color: var(--ink);
  }
  .rip-logs p {
    margin: 2px 0;
  }
  .rip-logs b {
    font-weight: 500;
    color: var(--ink);
    margin-right: 6px;
  }
  .classical {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 12px;
    margin: 4px 0 0;
    font-size: 12px;
    color: var(--muted);
  }
  .classical b {
    color: var(--ink);
    font-weight: 500;
  }
  .sub,
  small,
  .hint {
    color: var(--muted);
    font-size: 11px;
    line-height: 1.5;
  }
  .hint {
    margin: 8px 0 10px;
  }
  .error {
    color: var(--error);
    font-size: 12px;
    margin-bottom: 8px;
  }
  .personal {
    justify-content: flex-start;
    gap: 16px;
    margin-bottom: 12px;
  }
  .check,
  .inline {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--ink);
  }
  .inline select {
    margin: 0;
    width: auto;
  }
  .fields {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px 10px;
  }
  .wide {
    grid-column: 1/-1;
  }
  label {
    display: block;
    font-size: 11px;
    color: var(--muted);
    text-transform: capitalize;
    margin-bottom: 8px;
  }
  input:not([type='checkbox']),
  select,
  textarea {
    display: block;
    width: 100%;
    box-sizing: border-box;
    margin-top: 3px;
    padding: 6px 9px;
    font: inherit;
    font-size: 12px;
    background: var(--field);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 6px;
  }
  textarea {
    resize: vertical;
  }
  input:not([type='checkbox']):focus,
  select:focus,
  textarea:focus {
    outline: none;
    border-color: var(--accent);
  }
  button {
    font: inherit;
    font-size: 11px;
    background: var(--field);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 6px 12px;
    cursor: pointer;
  }
  button.quiet {
    background: transparent;
    color: var(--muted);
    border-color: transparent;
  }
  button.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-ink, #fff);
  }
  button:disabled {
    opacity: 0.5;
  }
  .close {
    font-size: 18px;
    line-height: 1;
    width: 26px;
    height: 26px;
    padding: 0;
    background: transparent;
    border: 0;
    color: var(--muted);
  }
  footer {
    margin-top: 12px;
  }
  details {
    font-size: 11px;
    color: var(--muted);
  }
  summary {
    cursor: pointer;
  }
  pre,
  .location {
    font-size: 10px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  @media (max-width: 480px) {
    .fields {
      grid-template-columns: 1fr 1fr;
    }
    .details {
      padding: 14px;
    }
  }
</style>
