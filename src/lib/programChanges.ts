// Presentation invalidation only; subscribers re-read native validated settings.
const listeners = new Set<() => void>();
export function programsChanged() {
  for (const listener of listeners) listener();
}
export function subscribePrograms(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}
