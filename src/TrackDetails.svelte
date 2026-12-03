<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import {
    duration,
    message,
    resolution,
    ripLabels,
    ripLine,
    suspectLabels,
    workLine,
    type Details,
    type Edits,
  } from './lib/types';
  import Lyrics from './Lyrics.svelte';
  import Thumbnail from './Thumbnail.svelte';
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
      <span class="art"><Thumbnail artKey={details?.track.artKey ?? null} label={details?.track.album ?? ''} /></span>
      <div class="head-copy">
        <h2 id="details-title">{details?.track.title ?? 'Opening track…'}</h2>
        {#if details}{@const t = details.track}{@const credits = [
            ['Composer', t.composer],
            ['Work', workLine(t)],
            ['Conductor', t.conductor],
            ['Performers', t.performer],
          ].filter(([, value]) => value)}
          <p class="sub">{[t.artist, t.album].filter(Boolean).join(' · ')}</p>
          <p class="facts">
            <span class="badge">
              {[t.format.toUpperCase(), resolution(t)].filter(Boolean).join(' ')}
            </span>{#if t.duration}<span>{duration(t.duration)}</span>{/if}
          </p>
          {#if credits.length}<p class="classical">
              {#each credits as [label, value]}<span>{label} <b>{value}</b></span>{/each}
            </p>{/if}{/if}
      </div>
      <button class="close" aria-label="Close track details" onclick={onclose}>×</button>
    </header>
    {#if error || notice}<div class="alerts">
        {#if error}<p class="error" role="alert">{error}</p>{/if}
        {#if notice}<p class="error" role="status">Saved in Selecta only. {notice}</p>{/if}
      </div>{/if}
    {#if draft && details}<form
        id="track-details-form"
        class="body"
        onsubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <div class="columns">
          <section aria-labelledby="details-file">
            <h3 id="details-file">Metadata</h3>
            <p class="hint">
              {writeTags
                ? 'Written into the file. Blank fields keep the file’s own value.'
                : 'Blank fields use the file’s original metadata.'}
            </p>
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
                </label>{/each}
              <div class="numbers">
                {#each numbers as field}<label>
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
            </div>
          </section>
          <section aria-labelledby="details-mine">
            <h3 id="details-mine">In Selecta</h3>
            <p class="hint">Likes, rating, tags and notes stay in Selecta.</p>
            <div class="personal">
              <label class="check"><input type="checkbox" bind:checked={draft.favorite} /> Liked</label><label
                class="inline"
              >
                Rating<select bind:value={draft.rating}>
                  <option value={0}>Unrated</option>{#each [1, 2, 3, 4, 5] as n}<option value={n}>
                      {n} stars
                    </option>{/each}
                </select>
              </label>
            </div>
            <label>
              Tags<input aria-label="Personal tags" maxlength="4096" placeholder="Comma separated" bind:value={tags} />
            </label><label>
              Notes<textarea aria-label="Personal notes" maxlength="8192" rows="3" bind:value={draft.notes}></textarea>
            </label>
            {#if details.track.dr !== null || details.track.cutoff}<section class="card" aria-label="Signal check">
                <h4>{suspectLabels(details.track.suspect, details.track).join(', ') || 'Signal check'}</h4>
                <p>
                  {[
                    details.track.dr !== null &&
                      `DR ${Math.round(details.track.dr)} (${details.track.dr.toFixed(1)} dB)`,
                    details.track.cutoff && `content up to ${(details.track.cutoff / 1000).toFixed(1)} kHz`,
                  ]
                    .filter(Boolean)
                    .join(' · ')}
                </p>
                {#if details.track.suspect}<p>
                    Measured from the decoded audio. A sharp cutoff below 20.5 kHz suggests an MP3/AAC source; nothing
                    above 24.5 kHz in a hi-res file suggests upsampling; only 16-bit values in a larger file suggest
                    padding. Old or filtered masters can trip this too.
                  </p>{/if}
              </section>{/if}
            {#if details.ripLogs.length}<section class="card" aria-label="Rip logs">
                <h4 class:good={details.track.rip === 1} class:bad={details.track.rip > 1}>
                  {ripLabels[details.track.rip]}
                </h4>
                {#each details.ripLogs as log}<p title={[log.version, log.drive].filter(Boolean).join(' · ')}>
                    <b>{log.file}</b>{ripLine(log)}
                    {#if log.problems?.length}<br /><small>{log.problems.join(' · ')}</small>{/if}
                  </p>{/each}
              </section>{/if}
          </section>
        </div>
        <details
          class="more"
          bind:this={lyricsSection}
          open={lyricsOpen}
          ontoggle={(e) => (lyricsOpen = e.currentTarget.open)}
        >
          <summary>Lyrics</summary>
          {#if lyricsOpen}<div class="lyrics-box"><Lyrics trackId={id} follow={false} /></div>{/if}
        </details>
        <details class="more">
          <summary>Technical details and file location</summary>
          <p class="location">{details.location}</p>
          <pre>{JSON.stringify(details.technical, null, 2)}</pre>
          <small>{details.track.format.toUpperCase()} · {details.track.metadataStatus}</small>
        </details>
      </form>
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
        </button><span class="spacer"></span><button type="button" onclick={onclose}>Cancel</button><button
          type="submit"
          form="track-details-form"
          class="primary"
          disabled={pending}
        >
          {pending ? 'Saving…' : 'Save changes'}
        </button>
      </footer>{/if}
  </dialog>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    background: #0b0919a6;
    backdrop-filter: blur(6px);
    z-index: 50; /* above Theater (40) when opened from its track menu */
  }
  /* Text size zooms the whole page (body zoom), so viewport units here are divided by it to fit the real window.
     Header and footer stay put; only the middle scrolls, so Save is always in reach. */
  .details {
    --fit-w: calc(100vw / var(--font-scale, 1));
    --fit-h: calc(100vh / var(--font-scale, 1));
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    width: min(820px, var(--fit-w) - 32px);
    max-width: none;
    max-height: calc(var(--fit-h) - 32px);
    margin: auto;
    padding: 0;
    overflow: hidden;
    background: var(--panel);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 14px;
    box-shadow: 0 24px 80px #0007;
  }
  .details[open] {
    animation: details-in 200ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  @keyframes details-in {
    from {
      opacity: 0;
      transform: translateY(8px) scale(0.98);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .details[open] {
      animation: none;
    }
  }
  header {
    flex: none;
    display: flex;
    gap: 14px;
    align-items: flex-start;
    padding: 16px 18px 14px;
    border-bottom: 1px solid var(--line);
    background: linear-gradient(180deg, color-mix(in srgb, var(--accent) 7%, transparent), transparent);
  }
  .art {
    flex: none;
    line-height: 0;
  }
  .art :global(.cover) {
    width: 64px;
    height: 64px;
    border-radius: var(--artwork-radius, 8px);
    box-shadow: 0 6px 18px #0004;
  }
  .head-copy {
    flex: 1;
    min-width: 0;
  }
  h2 {
    font-size: 16px;
    font-weight: 600;
    letter-spacing: -0.2px;
    margin: 0;
    overflow-wrap: anywhere;
  }
  p {
    margin: 0;
  }
  .sub {
    margin-top: 2px;
    font-size: 12px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .facts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-top: 6px;
    font-size: 11px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .badge {
    padding: 1px 6px;
    border: 1px solid var(--line);
    border-radius: 4px;
    letter-spacing: 0.3px;
  }
  .classical {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 12px;
    margin-top: 6px;
    font-size: 12px;
    color: var(--muted);
  }
  .classical b {
    color: var(--ink);
    font-weight: 500;
  }
  .alerts {
    flex: none;
    padding: 10px 18px 0;
  }
  .error {
    color: var(--error);
    font-size: 12px;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 16px 18px;
    container-type: inline-size;
  }
  /* Side by side once there is room for both (wide windows, smaller text); stacked otherwise. */
  .columns {
    display: grid;
    gap: 18px 24px;
  }
  @container (min-width: 600px) {
    .columns {
      grid-template-columns: minmax(0, 1.35fr) minmax(0, 1fr);
    }
  }
  h3 {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.4px;
    text-transform: uppercase;
    color: var(--ink);
  }
  .hint {
    margin: 2px 0 10px;
    color: var(--muted);
    font-size: 11px;
    line-height: 1.45;
  }
  .fields {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0 10px;
  }
  .wide,
  .numbers {
    grid-column: 1/-1;
  }
  .numbers {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0 10px;
  }
  .personal {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 16px;
    margin-bottom: 8px;
  }
  .check,
  .inline {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--ink);
    font-size: 12px;
  }
  .inline select {
    margin: 0;
    width: auto;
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
    min-height: 54px;
  }
  input:not([type='checkbox']):focus,
  select:focus,
  textarea:focus {
    outline: none;
    border-color: var(--accent);
  }
  .card {
    margin-top: 10px;
    padding: 9px 11px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: color-mix(in srgb, var(--field) 60%, transparent);
    font-size: 11px;
    line-height: 1.45;
    color: var(--muted);
  }
  .card h4 {
    margin: 0 0 3px;
    font-size: 12px;
    font-weight: 600;
    color: var(--ink);
  }
  .card h4.good {
    color: var(--accent);
  }
  .card h4.bad {
    color: var(--error);
  }
  .card p {
    margin: 2px 0;
    overflow-wrap: anywhere;
  }
  .card b {
    font-weight: 500;
    color: var(--ink);
    margin-right: 6px;
  }
  .more {
    margin-top: 12px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
    font-size: 12px;
    color: var(--muted);
  }
  .more + .more {
    margin-top: 0;
  }
  summary {
    cursor: pointer;
    color: var(--ink);
  }
  .lyrics-box {
    max-height: 300px;
    margin-top: 8px;
    font-size: 13px;
  }
  .lyrics-box :global(.lyrics) {
    max-height: 300px;
  }
  pre,
  .location {
    margin-top: 6px;
    font-size: 10px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  small {
    color: var(--muted);
    font-size: 11px;
  }
  footer {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 18px;
    border-top: 1px solid var(--line);
    background: color-mix(in srgb, var(--field) 45%, var(--panel));
  }
  .spacer {
    flex: 1;
  }
  button {
    font: inherit;
    font-size: 12px;
    background: var(--field);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 6px 14px;
    cursor: pointer;
  }
  button.quiet {
    background: transparent;
    color: var(--muted);
    border-color: transparent;
    padding-inline: 4px;
  }
  button.primary {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent, #fff);
    font-weight: 600;
  }
  button:disabled {
    opacity: 0.5;
  }
  .close {
    flex: none;
    font-size: 18px;
    line-height: 1;
    width: 28px;
    height: 28px;
    padding: 0;
    background: transparent;
    border: 0;
    border-radius: 6px;
    color: var(--muted);
  }
  .close:hover {
    background: var(--field);
    color: var(--ink);
  }
  @media (max-height: 720px) {
    header {
      padding-block: 10px;
    }
    .art :global(.cover) {
      width: 44px;
      height: 44px;
    }
  }
</style>
