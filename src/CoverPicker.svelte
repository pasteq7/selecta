<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import Icon from './Icon.svelte';
  import PlaylistCover from './PlaylistCover.svelte';
  import Thumbnail from './Thumbnail.svelte';
  import { message } from './lib/types';
  import {
    chooseCoverImage,
    COVER_STYLES,
    defaultStyle,
    usualLook,
    type CoverChoice,
    type CoverStyle,
    type Look,
  } from './lib/playlistCover.svelte';
  import type { Motif } from './lib/sleeve';
  // How one playlist's cover looks: a style, the album cover that leads it, or an image of the user's own. Nothing
  // changes until Use this cover.
  let {
    name,
    covers,
    motif,
    smart,
    look,
    choices,
    onsave,
    onclose,
  }: {
    name: string;
    covers: string[] | null;
    motif: Motif;
    smart: boolean;
    look: Look | null;
    /** The covers of its albums, to choose the main one from. */
    choices: () => Promise<CoverChoice[]>;
    onsave: (look: Look) => void;
    onclose: () => void;
  } = $props();

  let draft = $state.raw<Look>(untrack(() => look ?? usualLook()));
  // The image stays at hand while other styles are tried.
  let image = $state(untrack(() => look?.image ?? null));
  let albums = $state.raw<CoverChoice[] | null>(null);
  let busy = $state(false);
  let error = $state('');
  let dialog = $state<HTMLDialogElement>();

  const usual = $derived(defaultStyle(smart));
  const style = $derived(draft.style ?? usual);
  const lead = $derived(draft.lead ?? albums?.[0]?.key ?? null);
  // A chosen cover stays to pick from after its track has left a smart playlist.
  const kept = untrack(() => look?.lead ?? null);
  const offered = $derived(
    albums && kept && !albums.some((a) => a.key === kept)
      ? [{ key: kept, album: 'Chosen cover', artist: 'no longer in this playlist' }, ...albums]
      : albums
  );

  // The usual style is not written down, so the playlist goes on following Settings.
  const withStyle = (next: CoverStyle): Look => ({ ...draft, image: null, style: next === usual ? null : next });
  function choose(key: string) {
    // A sleeve shows no cover: choosing one asks to see it.
    const next = style === 'sleeve' ? withStyle('single') : { ...draft, image: null };
    draft = { ...next, lead: key };
  }
  async function own(another = false) {
    error = '';
    if (image && !another) {
      draft = { ...draft, image };
      return;
    }
    busy = true;
    try {
      const picked = await chooseCoverImage();
      if (picked) {
        image = picked;
        draft = { ...draft, image };
      }
    } catch (e) {
      error = message(e);
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    const before = document.activeElement;
    dialog?.showModal();
    choices()
      .then((found) => (albums = found))
      .catch((e) => {
        albums = [];
        error = message(e);
      });
    return () => {
      if (before instanceof HTMLElement && before.isConnected) before.focus();
    };
  });
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="cover-title"
  oncancel={(e) => {
    e.preventDefault();
    onclose();
  }}
  onkeydown={(e) => {
    // Plain keys here are not the library's shortcuts, and Escape closes only this window.
    if (!e.ctrlKey && !e.altKey && !e.metaKey) e.stopPropagation();
  }}
  onpointerdown={(e) => {
    // Outside the window, not on its own padding.
    const box = e.currentTarget.getBoundingClientRect();
    const inside = e.clientX >= box.left && e.clientX <= box.right && e.clientY >= box.top && e.clientY <= box.bottom;
    if (e.target === e.currentTarget && !inside) onclose();
  }}
>
  <header>
    <h2 id="cover-title">Cover of “{name}”</h2>
    <button class="close" aria-label="Close" title="Close (Esc)" onclick={onclose}>
      <Icon name="close" size={16} />
    </button>
  </header>

  <div class="body">
    <div class="preview"><PlaylistCover {name} {covers} {motif} {smart} look={draft} titled /></div>
    <div class="styles" role="group" aria-label="Style">
      {#each COVER_STYLES as [value, label, hint] (value)}<button
          aria-pressed={!draft.image && style === value}
          title={hint}
          onclick={() => (draft = withStyle(value))}
        >
          <span class="sample">
            <PlaylistCover {name} {covers} {motif} {smart} look={{ ...draft, image: null, style: value }} titled />
          </span>{label}{#if value === usual}<small>Default</small>{/if}
        </button>{/each}<button
        aria-pressed={!!draft.image}
        title="A picture from your computer: JPEG, PNG, WebP, GIF or BMP, up to 10 MB"
        disabled={busy}
        onclick={() => void own()}
      >
        <span class="sample">
          {#if image}<PlaylistCover {name} {motif} look={{ ...usualLook(), image }} />{:else}<span class="add">
              <Icon name="plus" size={20} />
            </span>{/if}
        </span>Your image
      </button>
    </div>
  </div>

  <div class="albums">
    <div class="heading">
      <h3>Main cover</h3>
      {#if draft.lead}<button class="link" onclick={() => (draft = { ...draft, lead: null })}>
          Go back to the first track's
        </button>{/if}
    </div>
    {#if offered?.length}<div class="choices" class:dim={!!draft.image}>
        {#each offered as album (album.key)}<button
            aria-pressed={!draft.image && style !== 'sleeve' && album.key === lead}
            aria-label={`Use the cover of ${album.album} by ${album.artist}`}
            title={`${album.album} · ${album.artist}`}
            onclick={() => choose(album.key)}
          >
            <Thumbnail artKey={album.key} label={album.album} />
          </button>{/each}
      </div>{:else if offered}<p>The covers of its albums show here once it has some.</p>{/if}
  </div>

  <footer>
    <p class="error" role="status">{error}</p>
    {#if image}<button class="quiet" disabled={busy} onclick={() => void own(true)}>Choose another image…</button>{/if}
    <button class="quiet" onclick={onclose}>Cancel</button><button
      class="primary"
      disabled={busy}
      onclick={() => onsave(draft)}
    >
      Use this cover
    </button>
  </footer>
</dialog>

<style>
  dialog[open] {
    display: flex;
    flex-direction: column;
    gap: 18px;
    width: min(720px, calc(100vw - 24px));
    max-height: min(88vh, 720px);
    padding: 20px 24px;
    overflow: hidden;
    background: var(--panel);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 14px;
  }
  dialog::backdrop {
    background: #000a;
  }
  header,
  footer {
    flex: none;
    display: flex;
    align-items: center;
    gap: 10px;
  }
  h2 {
    flex: 1;
    min-width: 0;
    margin: 0;
    font-size: 18px;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .close {
    flex: none;
    width: 30px;
    height: 30px;
    padding: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--muted);
  }
  .close:hover {
    background: var(--field);
    color: var(--ink);
  }
  .body {
    flex: none;
    display: flex;
    gap: 24px;
  }
  .preview {
    flex: none;
    width: 220px;
  }
  .styles {
    flex: 1;
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 10px;
    align-content: start;
  }
  .styles button {
    display: grid;
    justify-items: center;
    align-content: start;
    gap: 2px;
    min-width: 0;
    padding: 10px 6px 8px;
    border: 1px solid transparent;
    border-radius: 10px;
    background: transparent;
    font-size: 12px;
  }
  .styles button:hover:not(:disabled) {
    background: var(--field);
  }
  .styles button[aria-pressed='true'] {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }
  .styles small {
    font-size: 11px;
    color: var(--muted);
  }
  .sample {
    display: block;
    width: 64px;
    margin-bottom: 4px;
  }
  .add {
    display: grid;
    place-items: center;
    aspect-ratio: 1;
    border: 1px dashed var(--muted);
    border-radius: 8px;
    color: var(--muted);
  }
  .albums {
    flex: 0 1 auto;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .heading {
    display: flex;
    align-items: baseline;
    gap: 12px;
    margin-bottom: 10px;
  }
  .link {
    padding: 0;
    background: transparent;
    font-size: 12px;
    color: var(--accent);
  }
  h3 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }
  .albums p {
    margin: 0;
    font-size: 12px;
    color: var(--muted);
  }
  .choices {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(64px, 1fr));
    gap: 10px;
    min-height: 84px;
    padding: 4px;
    margin: -4px;
    overflow-y: auto;
  }
  .choices.dim {
    opacity: 0.6;
  }
  .choices button {
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: transparent;
  }
  .choices button[aria-pressed='true'] {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .choices :global(.cover) {
    display: flex;
    width: 100%;
    height: auto;
    aspect-ratio: 1;
    border-radius: 6px;
  }
  .error {
    flex: 1;
    margin: 0;
    font-size: 12px;
    color: #ff8a80;
  }
  footer button {
    padding: 7px 14px;
    border-radius: 999px;
    font-size: 13px;
  }
  .quiet {
    background: transparent;
  }
  .primary {
    background: var(--accent);
    color: var(--on-accent);
  }
  @media (max-width: 600px) {
    .preview {
      display: none;
    }
  }
</style>
