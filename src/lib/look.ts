/** The main window mirrors its theme (data attributes and inline colour variables on <html>) into
 * localStorage, which the mini player shares (same origin and profile), so it always looks the same. */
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

export function followLook(): () => void {
  const root = document.documentElement;
  const apply = () => {
    let look: Look | null = null;
    try {
      look = JSON.parse(localStorage.getItem(KEY) ?? 'null');
    } catch {}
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
