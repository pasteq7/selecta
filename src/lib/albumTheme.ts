import { artworkTone } from './palette';

export type AlbumMode = 'auto' | 'dark' | 'light';
const storeKey = 'selecta.albumThemeMode';

export function readAlbumMode(): AlbumMode {
  try {
    const v = localStorage.getItem(storeKey);
    return v === 'dark' || v === 'light' ? v : 'auto';
  } catch {
    return 'auto';
  }
}

export function saveAlbumMode(mode: AlbumMode) {
  try {
    localStorage.setItem(storeKey, mode);
  } catch {
    /* preference only */
  }
  window.dispatchEvent(new Event('selecta-album-theme'));
}

// Whether an open album's band takes its colour from the cover ('artwork', the default) or from the theme.
export type AlbumBandColor = 'artwork' | 'theme';
const bandKey = 'selecta.albumBandColor';

export function readAlbumBandColor(): AlbumBandColor {
  try {
    return localStorage.getItem(bandKey) === 'theme' ? 'theme' : 'artwork';
  } catch {
    return 'artwork';
  }
}

export function saveAlbumBandColor(choice: AlbumBandColor) {
  try {
    localStorage.setItem(bandKey, choice);
  } catch {
    /* preference only */
  }
}

function paint(bg: string, text: string, accent: string, onAccent: string, light: boolean) {
  const root = document.documentElement;
  root.style.setProperty('--c-bg', bg);
  root.style.setProperty('--c-text', text);
  root.style.setProperty('--c-accent', accent);
  root.style.setProperty('--on-accent', onAccent);
  root.style.colorScheme = light ? 'light' : 'dark';
}

/** Applies the artwork's colours while the Album colours theme is active; returns a cancel function. */
export function watchAlbumTheme(artKey: string | null): () => void {
  const root = document.documentElement;
  if (root.dataset.theme !== 'album') return () => {};
  const mode = readAlbumMode();
  // Nothing playing (or no artwork): the dark default until a track with art plays.
  if (!artKey) {
    paint('#1f1f28', '#dcd7ba', '#7e9cd8', '#111a2e', false);
    return () => {};
  }
  return artworkTone(artKey, mode, (t) => {
    if (root.dataset.theme === 'album') paint(t.bg, t.text, t.accent, t.onAccent, t.light);
  });
}
