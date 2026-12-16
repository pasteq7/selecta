// Theme, text size, font and custom-colour state shared by the Settings dialog and the app shell.
// The saved values live in Rust (the `appearance` discovery action); this module applies them to the document.
import { invoke } from '@tauri-apps/api/core';
import { readAlbumBandColor, readAlbumMode } from './albumTheme';

export const THEMES = [
  'kanagawa',
  'dark',
  'light',
  'graphite',
  'paper',
  'spotlight',
  'dusk',
  'dracula',
  'nord',
  'nord-snow',
  'rose-pine-dawn',
  'album',
  'custom',
];

// Base colours of the built-in themes (mirror themes.css) so Custom can start from one.
export type Preset = { label: string; note: string; background: string; text: string; accent: string };
export const PRESETS: Record<string, Preset> = {
  kanagawa: {
    label: 'Kanagawa',
    note: 'Ink-wash indigo, parchment text',
    background: '#1f1f28',
    text: '#dcd7ba',
    accent: '#7e9cd8',
  },
  dark: {
    label: 'Catppuccin Mocha',
    note: 'Soft pastel darks, sapphire accent',
    background: '#181825',
    text: '#eeedf6',
    accent: '#74c7ec',
  },
  light: {
    label: 'Catppuccin Latte',
    note: 'Gentle lavender light',
    background: '#eeecf4',
    text: '#363449',
    accent: '#8944bd',
  },
  graphite: {
    label: 'Graphite',
    note: 'Colourless charcoal; artwork brings the hue',
    background: '#17181b',
    text: '#ededef',
    accent: '#5fd9c2',
  },
  paper: {
    label: 'Paper',
    note: 'Crisp white for bright rooms',
    background: '#fafafa',
    text: '#18191b',
    accent: '#0a7365',
  },
  spotlight: {
    label: 'Spotlight',
    note: 'Near-black with a vivid green accent',
    background: '#121212',
    text: '#ffffff',
    accent: '#1ed760',
  },
  dusk: {
    label: 'Dusk',
    note: 'Warm, low-blue night listening',
    background: '#1f171a',
    text: '#eedccd',
    accent: '#e9a3b5',
  },
  dracula: {
    label: 'Dracula',
    note: 'Purple-grey darks, pink accent',
    background: '#282a36',
    text: '#f8f8f2',
    accent: '#ff79c6',
  },
  nord: { label: 'Nord', note: 'Cool arctic slate', background: '#2e3440', text: '#eceff4', accent: '#88c0d0' },
  'nord-snow': {
    label: 'Nord Snow',
    note: 'Light Nord in pale snow greys',
    background: '#eceff4',
    text: '#2e3440',
    accent: '#5e81ac',
  },
  'rose-pine-dawn': {
    label: 'Rosé Pine Dawn',
    note: 'Warm parchment, pine accent',
    background: '#faf4ed',
    text: '#575279',
    accent: '#286983',
  },
};

/** Whether a #rrggbb colour reads as light (a theme on it is a light theme). */
export function isLight(hex: string) {
  const n = parseInt(hex.slice(1), 16);
  return (0.299 * (n >> 16) + 0.587 * ((n >> 8) & 255) + 0.114 * (n & 255)) / 255 > 0.5;
}

/** The name and one-line description of a theme, as the theme browser and Appearance show it. */
export function themeInfo(theme: string, custom: CustomTheme = appearance.custom) {
  if (theme === 'album') return { label: 'Album colours', note: "Follows the playing track's artwork" };
  if (theme === 'custom') {
    const base = custom.base && PRESETS[custom.base];
    return { label: 'Custom', note: base ? `Your accent on ${base.label}` : 'Your own three colours' };
  }
  const p = PRESETS[theme] ?? PRESETS.kanagawa;
  return { label: p.label, note: p.note };
}

export const FONT_CHOICES: [string, string, string][] = [
  ['system', 'Segoe UI (system default)', 'Familiar Windows look'],
  ['inter', 'Inter', 'Neutral and crisp; the modern default'],
  ['manrope', 'Manrope', 'Soft geometric, a little more character'],
  ['plex', 'IBM Plex Sans', 'Technical and editorial'],
  ['atkinson', 'Atkinson Hyperlegible', 'Built for maximum legibility'],
  ['source-serif', 'Source Serif 4', 'Bookish serif, like liner notes'],
  ['jetbrains-mono', 'JetBrains Mono', 'Monospaced, terminal-style'],
];

export const TEXT_SIZES = [80, 90, 100, 110, 120, 130, 140, 150, 160];

export type CustomTheme = { background: string; text: string; accent: string; base?: string };
export type SavedAppearance = { theme: string; scale: number; font?: string; custom?: CustomTheme };

export const appearance = $state({
  theme: 'kanagawa',
  albumMode: readAlbumMode(),
  albumBandColor: readAlbumBandColor(),
  scale: 100,
  font: 'system',
  customFontName: null as string | null,
  custom: { background: '#1f1f28', text: '#dcd7ba', accent: '#7e9cd8', base: 'kanagawa' } as CustomTheme,
});

function discoveryAction<T = unknown>(kind: string, data: object = {}) {
  return invoke<T>('discovery_action', { action: { kind, ...data } });
}

function collectionAction<T = unknown>(kind: string) {
  return invoke<T>('collection_action', { action: { kind } });
}

/** Starts from the look restored at launch (look.ts), so applying the appearance before the profile's saved
 * values arrive keeps the splash's theme instead of resetting it to the default. */
export function startFromLook() {
  const root = document.documentElement;
  const { theme, font, base } = root.dataset;
  if (!theme || !THEMES.includes(theme)) return;
  appearance.theme = theme;
  appearance.font = font ?? 'system';
  const scale = Number(root.style.getPropertyValue('--font-scale'));
  if (scale) appearance.scale = Math.round((scale * 100) / 1.2);
  // Album colours uses the same three variables for the artwork, so only the other themes hold Custom's.
  if (theme === 'album') return;
  const [background, text, accent] = ['--c-bg', '--c-text', '--c-accent'].map((v) => root.style.getPropertyValue(v));
  if (background && text && accent) appearance.custom = { background, text, accent, base };
}

/** Adopts the values saved in the profile (a theme that has since been removed falls back to the default). */
export function loadSavedAppearance(saved: SavedAppearance) {
  appearance.theme = THEMES.includes(saved.theme) ? saved.theme : 'kanagawa';
  appearance.scale = saved.scale;
  appearance.font = saved.font ?? 'system';
  if (saved.custom) {
    appearance.custom = saved.custom;
    if (appearance.custom.base && !PRESETS[appearance.custom.base]) delete appearance.custom.base;
  }
}

/** Writes the current choices onto the document. Reads state, so calling it in an effect keeps the page in sync. */
export function applyAppearance() {
  const { theme, font, custom, scale } = appearance;
  const root = document.documentElement;
  root.dataset.theme = theme;
  root.dataset.font = font;
  if (theme === 'custom' && custom.base) root.dataset.base = custom.base;
  else delete root.dataset.base;
  if (theme !== 'album') {
    root.style.setProperty('--c-bg', custom.background);
    root.style.setProperty('--c-text', custom.text);
    root.style.setProperty('--c-accent', custom.accent);
    const n = parseInt(custom.accent.slice(1), 16);
    const lum = (0.299 * (n >> 16) + 0.587 * ((n >> 8) & 255) + 0.114 * (n & 255)) / 255;
    root.style.setProperty('--on-accent', theme === 'custom' ? (lum > 0.6 ? '#111111' : '#ffffff') : '');
    root.style.colorScheme =
      theme === 'custom' ? (parseInt(custom.background.slice(1), 16) > 0x808080 ? 'light' : 'dark') : '';
  }
  root.style.setProperty('--font-scale', String(Math.round(scale * 1.2) / 100)); // 100% = 1.2x, matching common web UI size
}

/** Applies and persists the current choices. Rejects if the profile cannot be written. */
export async function saveAppearance() {
  applyAppearance();
  const { theme, scale, font, custom } = appearance;
  await discoveryAction('appearance', { appearance: { theme, scale, font, custom: { ...custom } } });
}

const CUSTOM_FAMILY = 'Selecta Custom Font';
let fontLoaded = false;

function dropCustomFace() {
  for (const old of [...document.fonts]) if (old.family.replace(/"/g, '') === CUSTOM_FAMILY) document.fonts.delete(old);
}

/** Loads the imported font (if any) into the document. Rejects on a read or decode failure. */
export async function loadCustomFont(force = false) {
  if (fontLoaded && !force) return;
  const f = await collectionAction<{ name: string; data: string } | null>('customFont');
  appearance.customFontName = f?.name ?? null;
  if (!f) return;
  const bytes = Uint8Array.from(atob(f.data), (c) => c.charCodeAt(0));
  const face = new FontFace(CUSTOM_FAMILY, bytes.buffer);
  await face.load();
  dropCustomFace();
  document.fonts.add(face);
  fontLoaded = true;
}

export async function importFont() {
  const picked = await collectionAction<{ name: string } | null>('importFont');
  if (!picked) return;
  await loadCustomFont(true);
  appearance.font = 'custom';
  await saveAppearance();
}

export async function removeFont() {
  await collectionAction('removeFont');
  dropCustomFace();
  appearance.customFontName = null;
  fontLoaded = false;
  if (appearance.font === 'custom') appearance.font = 'system';
  await saveAppearance();
}
