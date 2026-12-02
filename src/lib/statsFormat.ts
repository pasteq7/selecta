// Number and duration formatting for the Stats screen.

export function hours(ms: number) {
  const minutes = Math.round(ms / 60000);
  if (minutes < 60) return `${minutes} min`;
  const h = minutes / 60;
  return h < 10 ? `${h.toFixed(1)} h` : `${Math.round(h).toLocaleString()} h`;
}
export const plural = (n: number, word: string) => `${n.toLocaleString()} ${word}${n === 1 ? '' : 's'}`;
export function size(bytes: number) {
  const gb = bytes / 1024 ** 3;
  if (gb >= 1) return `${gb.toFixed(gb < 10 ? 1 : 0)} GB`;
  return `${Math.max(1, Math.round(bytes / 1024 ** 2)).toLocaleString()} MB`;
}
export const percent = (n: number, of: number) => (of ? Math.round((n / of) * 100) : 0);
/** Seconds east of UTC, so the native side can bucket plays into local days. */
export const tzOffset = () => -new Date().getTimezoneOffset() * 60;
