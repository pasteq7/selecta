export type ToastKind = 'info' | 'success' | 'warning' | 'error';
/** One thing to do about a toast, such as Undo. */
export type ToastAction = { label: string; run: () => void };
export type Toast = { id: number; kind: ToastKind; text: string; action?: ToastAction };

const LIFETIME: Record<ToastKind, number> = { info: 4000, success: 4000, warning: 6000, error: 8000 };
/** Time to notice and use an action. */
const ACTION_LIFETIME = 10000;
const MAX = 4;

let next = 1;
const timers = new Map<number, ReturnType<typeof setTimeout>>();

export const toasts = $state<{ list: Toast[] }>({ list: [] });

export function dismissToast(id: number) {
  clearTimeout(timers.get(id));
  timers.delete(id);
  toasts.list = toasts.list.filter((t) => t.id !== id);
}

export function showToast(text: string, kind: ToastKind = 'info', action?: ToastAction): number {
  if (!text) return 0;
  // An identical toast refreshes instead of stacking.
  const dupe = toasts.list.find((t) => t.text === text && t.kind === kind);
  if (dupe) dismissToast(dupe.id);
  const id = next++;
  toasts.list = [...toasts.list, { id, kind, text, action }].slice(-MAX);
  timers.set(
    id,
    setTimeout(() => dismissToast(id), action ? ACTION_LIFETIME : LIFETIME[kind])
  );
  return id;
}
