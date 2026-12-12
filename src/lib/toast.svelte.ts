export type ToastKind = 'info' | 'success' | 'warning' | 'error';
export type Toast = { id: number; kind: ToastKind; text: string };

const LIFETIME: Record<ToastKind, number> = { info: 4000, success: 4000, warning: 6000, error: 8000 };
const MAX = 4;

let next = 1;
const timers = new Map<number, ReturnType<typeof setTimeout>>();

export const toasts = $state<{ list: Toast[] }>({ list: [] });

export function dismissToast(id: number) {
  clearTimeout(timers.get(id));
  timers.delete(id);
  toasts.list = toasts.list.filter((t) => t.id !== id);
}

export function showToast(text: string, kind: ToastKind = 'info'): number {
  if (!text) return 0;
  // An identical toast refreshes instead of stacking.
  const dupe = toasts.list.find((t) => t.text === text && t.kind === kind);
  if (dupe) dismissToast(dupe.id);
  const id = next++;
  toasts.list = [...toasts.list, { id, kind, text }].slice(-MAX);
  timers.set(
    id,
    setTimeout(() => dismissToast(id), LIFETIME[kind])
  );
  return id;
}
