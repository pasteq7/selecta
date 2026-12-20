<script lang="ts">
  import { saveAlbumBandColor, saveAlbumMode } from './lib/albumTheme';
  import { seekView, setSeekMotion, setSeekStyle, type SeekMotion, type SeekStyle } from './lib/seekStyle.svelte';
  import {
    appearance,
    saveAppearance,
    importFont,
    removeFont,
    themeInfo,
    PRESETS,
    FONT_CHOICES,
    TEXT_SIZES,
  } from './lib/appearance.svelte';
  import { COVER_STYLES, coverDefaults, setCoverDefault, type CoverStyle } from './lib/playlistCover.svelte';
  import { phone } from './lib/phone.svelte';
  import {
    HIDEABLE_TABS,
    setKeepPhone,
    setTabStyle,
    showTab,
    tabs,
    TAB_STYLES,
    type TabStyle,
  } from './lib/tabs.svelte';
  import ThemeBrowser from './ThemeBrowser.svelte';
  import ThemePreview from './ThemePreview.svelte';

  let { onerror }: { onerror: (e: unknown) => void } = $props();

  // Every change applies at once and is saved; a failed save is reported but the change stays on screen.
  const save = () => saveAppearance().catch(onerror);
  const run = (task: () => Promise<void>) => task().catch(onerror);

  const COLOURS = [
    ['background', 'Background'],
    ['text', 'Text'],
    ['accent', 'Accent'],
  ] as const;

  // Restyling the whole app is costly, so a colour lands once it is chosen, not on every step of a drag in the picker.
  function setColour(key: (typeof COLOURS)[number][0], value: string) {
    appearance.custom[key] = value;
    if (key !== 'accent') delete appearance.custom.base;
    void save();
  }

  // As in the title bar: no Phone tab to choose before a phone was connected.
  const phoneKnown = $derived(!!(phone.status?.targets.length || phone.status?.locked.length));
  let browsing = $state(false);
  const current = $derived(themeInfo(appearance.theme, appearance.custom));
  const fontNote = $derived(FONT_CHOICES.find((f) => f[0] === appearance.font)?.[2] ?? 'Your imported font');
</script>

<section class="appearance-settings card" aria-label="Appearance settings">
  <h2>Appearance</h2>
  <p class="intro">Changes apply and save immediately.</p>

  <div class="group">
    <h3>Theme</h3>
    <div class="current">
      <button
        class="current-preview"
        aria-label="Browse themes"
        title="Browse themes"
        onclick={() => (browsing = true)}
      >
        <ThemePreview theme={appearance.theme} />
      </button>
      <span class="text"><b>{current.label}</b><small>{current.note}</small></span>
      <button onclick={() => (browsing = true)}>Browse themes</button>
    </div>

    {#if appearance.theme === 'album'}
      <div class="sub">
        <label class="row">
          <span class="text">
            <b>Brightness</b><small>Colours the app from the playing track's artwork, changing with each track.</small>
          </span>
          <select
            aria-label="Album theme brightness"
            bind:value={appearance.albumMode}
            onchange={() => saveAlbumMode(appearance.albumMode)}
          >
            <option value="auto">Follow artwork</option>
            <option value="dark">Always dark</option>
            <option value="light">Always light</option>
          </select>
        </label>
      </div>
    {/if}

    {#if appearance.theme === 'custom'}
      <div class="sub">
        <label class="row">
          <span class="text">
            <b>Start from</b><small>
              Keeps that theme's exact shades while only the accent changes. Editing background or text derives new
              shades from your colours.
            </small>
          </span>
          <select
            aria-label="Start custom theme from"
            value={appearance.custom.base ?? ''}
            onchange={(e) => {
              const base = e.currentTarget.value;
              const p = PRESETS[base];
              if (p) appearance.custom = { background: p.background, text: p.text, accent: p.accent, base };
              else delete appearance.custom.base;
              void save();
            }}
          >
            <option value="">Own colours</option>
            {#each Object.entries(PRESETS) as [value, p] (value)}<option {value}>{p.label}</option>{/each}
          </select>
        </label>
        {#each COLOURS as [key, label]}
          <div class="row">
            <span class="text"><b>{label}</b></span>
            <span class="control color-pick">
              <input
                type="color"
                aria-label={label + ' color'}
                value={appearance.custom[key]}
                onchange={(e) => setColour(key, e.currentTarget.value)}
              /><input
                type="text"
                aria-label={label + ' hex'}
                maxlength="7"
                spellcheck="false"
                value={appearance.custom[key]}
                onchange={(e) => {
                  const v = e.currentTarget.value.trim();
                  if (/^#[0-9a-fA-F]{6}$/.test(v)) setColour(key, v.toLowerCase());
                  else e.currentTarget.value = appearance.custom[key];
                }}
              />
            </span>
          </div>
        {/each}
      </div>
    {/if}
    <label class="row">
      <span class="text">
        <b>Open album colour</b><small>
          The band under an opened album, tinted from its cover or kept in the theme's colours.
        </small>
      </span>
      <select
        aria-label="Open album colour"
        bind:value={appearance.albumBandColor}
        onchange={() => saveAlbumBandColor(appearance.albumBandColor)}
      >
        <option value="artwork">Match the cover · Default</option>
        <option value="theme">Theme colours</option>
      </select>
    </label>
  </div>

  <div class="group">
    <h3>Tabs</h3>
    <label class="row">
      <span class="text">
        <b>Tab style</b><small>
          {tabs.style === 'both'
            ? 'Shows text only while the window is too small for both.'
            : 'How the tabs in the title bar look.'}
        </small>
      </span>
      <select
        aria-label="Tab style"
        value={tabs.style}
        onchange={(e) => setTabStyle(e.currentTarget.value as TabStyle)}
      >
        {#each TAB_STYLES as [value, label]}<option {value}>
            {label}{value === 'text' ? ' · Default' : ''}
          </option>{/each}
      </select>
    </label>
    <div class="row">
      <span class="text">
        <b>Show tabs</b><small>Library always shows. Right-clicking the tabs offers the same choices.</small>
      </span>
      <span class="checks" role="group" aria-label="Show tabs">
        {#each HIDEABLE_TABS as [key, label]}{#if key !== 'phone' || phoneKnown}<label>
              <input
                type="checkbox"
                checked={!tabs.hidden.includes(key)}
                onchange={(e) => showTab(key, e.currentTarget.checked)}
              />{label}
            </label>{/if}{/each}
      </span>
    </div>
    {#if phoneKnown && !tabs.hidden.includes('phone')}<label class="row">
        <span class="text">
          <b>Keep Phone when unplugged</b><small>Otherwise the Phone tab shows only while a phone is connected.</small>
        </span>
        <input type="checkbox" checked={tabs.keepPhone} onchange={(e) => setKeepPhone(e.currentTarget.checked)} />
      </label>{/if}
  </div>

  <div class="group">
    <h3>Playlist covers</h3>
    {#each [['plain', 'Playlists', 'stack'], ['smart', 'Smart playlists', 'sleeve']] as const as [kind, label, usual]}
      <label class="row">
        <span class="text">
          <b>{label}</b><small>{COVER_STYLES.find(([value]) => value === coverDefaults[kind])?.[2]}.</small>
        </span>
        <select
          aria-label={`Cover style of ${label.toLowerCase()}`}
          value={coverDefaults[kind]}
          onchange={(e) => setCoverDefault(kind, e.currentTarget.value as CoverStyle)}
        >
          {#each COVER_STYLES as [value, name]}<option {value}>
              {name}{value === usual ? ' · Default' : ''}
            </option>{/each}
        </select>
      </label>
    {/each}
    <p class="aside">To give one playlist a cover of its own, right-click it and choose Change cover.</p>
  </div>

  <div class="group">
    <h3>Text</h3>
    <label class="row">
      <span class="text"><b>Text size</b></span>
      <select aria-label="Text size" bind:value={appearance.scale} onchange={save}>
        {#if !TEXT_SIZES.includes(appearance.scale)}<option value={appearance.scale}>{appearance.scale}%</option>{/if}
        {#each TEXT_SIZES as value}<option {value}>{value}%{value === 100 ? ' · Default' : ''}</option>{/each}
      </select>
    </label>
    <label class="row">
      <span class="text"><b>Font</b><small>{fontNote}</small></span>
      <select aria-label="Font" bind:value={appearance.font} onchange={save}>
        {#each FONT_CHOICES as [value, label]}<option {value}>{label}</option>{/each}
        {#if appearance.customFontName}<option value="custom">Custom: {appearance.customFontName}</option>{/if}
      </select>
    </label>
    <p class="sample" aria-label="Font preview">Sunday Morning · Aphex Twin · 0123456789 · Ålesund</p>
    <div class="row">
      <span class="text">
        <b>Your own font</b><small>
          .ttf, .otf, .woff or .woff2, up to 12 MB. Selecta keeps its own copy; letters the font lacks use the system
          font.
        </small>
      </span>
      <span class="control">
        {#if appearance.customFontName}<button onclick={() => run(removeFont)}>Remove</button>{/if}
        <button onclick={() => run(importFont)}>Import font…</button>
      </span>
    </div>
  </div>

  <div class="group">
    <h3>Player bar</h3>
    <label class="row">
      <span class="text">
        <b>Seek bar</b><small>The waveform uses the same analysis as Theater's visualizer.</small>
      </span>
      <select
        aria-label="Seek bar style"
        value={seekView.style}
        onchange={(e) => setSeekStyle(e.currentTarget.value as SeekStyle)}
      >
        <option value="line">Plain line · Default</option>
        <option value="wave">Waveform</option>
      </select>
    </label>
    <label class="row">
      <span class="text">
        <b>Seek bar motion</b><small>
          Linear glides at a steady speed; step jumps each time the player reports, twice a second.
        </small>
      </span>
      <select
        aria-label="Seek bar motion"
        value={seekView.motion}
        onchange={(e) => setSeekMotion(e.currentTarget.value as SeekMotion)}
      >
        <option value="linear">Linear · Default</option>
        <option value="step">Step</option>
      </select>
    </label>
  </div>
  <ThemeBrowser
    bind:open={browsing}
    onpick={(theme) => {
      appearance.theme = theme;
      void save();
    }}
  />
</section>

<style>
  .card {
    min-width: 0;
    max-width: 1000px;
  }
  h2 {
    font-size: 22px;
    font-weight: 500;
    margin: 0 0 4px;
  }
  .intro {
    margin: 0 0 6px;
    font-size: 12px;
    color: var(--muted);
  }
  .group {
    padding: 14px 0 8px;
    border-bottom: 1px solid var(--line);
  }
  .group:last-child {
    border-bottom: 0;
  }
  h3 {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
    margin: 0 0 4px;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 24px;
    min-height: 40px;
    padding: 5px 0;
  }
  .text {
    display: flex;
    flex: 1 1 200px;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    max-width: 520px;
  }
  b {
    font-size: 13px;
    font-weight: 400;
  }
  small {
    font-size: 12px;
    color: var(--muted);
    line-height: 1.5;
  }
  /* Options that only exist for the chosen theme sit indented under it. */
  .sub {
    margin: 2px 0 6px 2px;
    padding-left: 14px;
    border-left: 2px solid var(--line);
  }
  .control {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  select {
    width: 240px;
    max-width: 100%;
    padding: 6px 8px;
    background: var(--field);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 5px;
    font: inherit;
    font-size: 13px;
  }
  button {
    padding: 6px 10px;
    background: var(--field);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 5px;
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  button:hover {
    border-color: var(--muted);
  }
  :is(select, input, button):focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .checks {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px 16px;
    width: 240px;
    max-width: 100%;
    font-size: 13px;
  }
  .checks label {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  /* Swatch plus hex field, together as wide as a select so the right edge lines up. */
  .color-pick {
    width: 240px;
    max-width: 100%;
  }
  .color-pick input {
    box-sizing: border-box;
    height: 31px;
    background: var(--field);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 5px;
  }
  .color-pick input[type='color'] {
    width: 44px;
    flex: none;
    padding: 2px;
    cursor: pointer;
  }
  .color-pick input[type='text'] {
    flex: 1;
    min-width: 0;
    padding: 0 8px;
    font:
      13px Consolas,
      monospace;
  }
  /* The chosen theme as a miniature; it and the button both open the theme browser. */
  .current {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 6px 0 10px;
  }
  .current .text {
    flex: 1 1 auto;
  }
  .current-preview {
    flex: none;
    width: 128px;
    padding: 0;
    border: 0;
    border-radius: 7px;
    background: none;
    box-shadow: 0 0 0 1px var(--line);
    overflow: hidden;
    transition: box-shadow 0.15s;
  }
  .current-preview:hover {
    border: 0;
    box-shadow: 0 0 0 1px var(--muted);
  }
  .aside {
    margin: 4px 0 0;
    font-size: 12px;
    color: var(--muted);
  }
  .sample {
    margin: 2px 0 8px;
    padding: 12px 14px;
    background: var(--panel);
    border-radius: 8px;
    font-size: 16px;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
</style>
