<script lang="ts">
  import { saveAlbumMode } from './lib/albumTheme';
  import { seekView, setSeekStyle, type SeekStyle } from './lib/seekStyle.svelte';
  import {
    appearance,
    applyAppearance,
    saveAppearance,
    importFont,
    removeFont,
    PRESETS,
    FONT_CHOICES,
    TEXT_SIZES,
  } from './lib/appearance.svelte';
  import './settings-form.css';

  let { onerror }: { onerror: (e: unknown) => void } = $props();

  // Every change applies at once and is saved; a failed save is reported but the change stays on screen.
  const save = () => saveAppearance().catch(onerror);
  const run = (task: () => Promise<void>) => task().catch(onerror);
</script>

<section class="settings-card">
  <h2>Appearance</h2>
  <p>Changes apply and save immediately.</p>
  <div class="controls">
    <label>
      Theme<select aria-label="Theme" bind:value={appearance.theme} onchange={save}>
        <option value="kanagawa">Kanagawa</option><option value="dark">Catppuccin Mocha</option>
        <option value="light">Catppuccin Latte</option><option value="graphite">Graphite</option>
        <option value="paper">Paper</option><option value="spotlight">Spotlight</option>
        <option value="dusk">Dusk</option><option value="dracula">Dracula</option>
        <option value="nord">Nord</option><option value="nord-snow">Nord Snow</option>
        <option value="rose-pine-dawn">Rosé Pine Dawn</option>
        <option value="album">Album colours</option><option value="custom">Custom…</option>
      </select>
    </label>
    {#if appearance.theme === 'album'}
      <label>
        Brightness<select
          aria-label="Album theme brightness"
          bind:value={appearance.albumMode}
          onchange={() => saveAlbumMode(appearance.albumMode)}
        >
          <option value="auto">Follow artwork (dark or light)</option>
          <option value="dark">Always dark</option><option value="light">Always light</option>
        </select>
      </label>
      <p class="scope-hint">
        Colours the whole app from the playing track's artwork, and changes as the track changes.
      </p>
    {/if}
    {#if appearance.theme === 'custom'}
      <label>
        Start from<select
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
          <option value="">Own colours (shades derived)</option>
          {#each Object.entries(PRESETS) as [value, p] (value)}<option {value}>{p.label}</option>{/each}
        </select>
      </label>
      <p class="scope-hint">
        Copies a theme's colours and keeps its exact shades. Change just the accent to keep the rest of the look;
        changing background or text switches to shades derived from your colours.
      </p>
      {#each [['background', 'Background'], ['text', 'Text'], ['accent', 'Accent']] as const as [key, label]}
        <label>
          {label}<span class="color-pick">
            <input
              type="color"
              aria-label={label + ' color'}
              bind:value={appearance.custom[key]}
              oninput={() => {
                if (key !== 'accent') delete appearance.custom.base;
                applyAppearance();
              }}
              onchange={save}
            /><input
              type="text"
              aria-label={label + ' hex'}
              maxlength="7"
              spellcheck="false"
              value={appearance.custom[key]}
              onchange={(e) => {
                const v = e.currentTarget.value.trim();
                if (/^#[0-9a-fA-F]{6}$/.test(v)) {
                  appearance.custom[key] = v.toLowerCase();
                  if (key !== 'accent') delete appearance.custom.base;
                  void save();
                } else e.currentTarget.value = appearance.custom[key];
              }}
            />
          </span>
        </label>
      {/each}
    {/if}
    <label>
      Seek bar<select
        aria-label="Seek bar style"
        value={seekView.style}
        onchange={(e) => setSeekStyle(e.currentTarget.value as SeekStyle)}
      >
        <option value="line">Plain line · Default</option>
        <option value="wave">Waveform of the playing track</option>
      </select>
    </label>
    <p class="scope-hint">The waveform is drawn from the same analysis as Theater's visualizer.</p>
    <label>
      Text size<select aria-label="Text size" bind:value={appearance.scale} onchange={save}>
        {#if !TEXT_SIZES.includes(appearance.scale)}<option value={appearance.scale}>{appearance.scale}%</option>{/if}
        {#each TEXT_SIZES as value}<option {value}>{value}%{value === 100 ? ' · Default' : ''}</option>{/each}
      </select>
    </label>
    <label>
      Font<select aria-label="Font" bind:value={appearance.font} onchange={save}>
        {#each FONT_CHOICES as [value, label]}<option {value}>{label}</option>{/each}
        {#if appearance.customFontName}<option value="custom">Custom: {appearance.customFontName}</option>{/if}
      </select>
    </label>
    <p class="scope-hint font-sample">
      {FONT_CHOICES.find((f) => f[0] === appearance.font)?.[2] ?? 'Your imported font'}<br />
      <span>Sunday Morning · Aphex Twin · 0123456789 · Ålesund</span>
    </p>
    <div class="font-actions">
      <button onclick={() => run(importFont)}>Import font…</button>{#if appearance.customFontName}<button
          onclick={() => run(removeFont)}
        >
          Remove custom font
        </button>{/if}
    </div>
    <p class="scope-hint">
      Custom fonts (.ttf, .otf, .woff, .woff2, up to 12 MB) are copied into Selecta's own data folder; the original file
      is untouched. Letters your font lacks fall back to the system font.
    </p>
  </div>
</section>
