/** The main window mirrors its theme (data attributes and inline colour variables on <html>) into
 * localStorage, which the mini player shares (same origin and profile), so it always looks the same.
 * The next launch starts from it too, so the splash already has the theme. */
const KEY = 'selecta.look';
type Look = { dataset: Record<string, string>; style: string };

export function shareLook(): () => void {
  const root = document.documentElement;
  const save = () => {
    try {
      localStorage.setItem(
        KEY,
        JSON.stringify({ dataset: { ...root.dataset }, style: root.getAttribute('style') ?? '' })
      );
    } catch {}
  };
  save();
  const observer = new MutationObserver(save);
  observer.observe(root, { attributes: true, attributeFilter: ['data-theme', 'data-base', 'data-font', 'style'] });
  return () => observer.disconnect();
}

function savedLook(): Look | null {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? 'null');
  } catch {
    return null;
  }
}

/** Puts the last session's theme on the page before anything shows; the profile's saved one follows. */
export function restoreLook() {
  const look = savedLook();
  if (!look?.dataset) return;
  const root = document.documentElement;
  root.setAttribute('style', look.style ?? '');
  // Settle the colours before the theme is named: Album colours would otherwise fade in from the default.
  void getComputedStyle(root).getPropertyValue('--c-bg');
  for (const name of ['theme', 'base', 'font']) if (look.dataset[name]) root.dataset[name] = look.dataset[name];
}

export function followLook(): () => void {
  const root = document.documentElement;
  const apply = () => {
    const look = savedLook();
    if (!look) return;
    for (const name of Object.keys(root.dataset)) delete root.dataset[name];
    Object.assign(root.dataset, look.dataset);
    root.setAttribute('style', look.style);
  };
  apply();
  const changed = (e: StorageEvent) => e.key === KEY && apply();
  window.addEventListener('storage', changed);
  return () => window.removeEventListener('storage', changed);
}
