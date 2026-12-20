import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

/** Events Rust pushes to visible windows (see `src-tauri/src/push.rs`). */
export const PLAYER_STATUS = 'player-status';
export const LIBRARY_CHANGED = 'library-changed';
export const TRANSFERS_CHANGED = 'transfers-changed';
export const DEVICES_CHANGED = 'devices-changed';
export const PLAYLISTS_HELD = 'playlists-held';
export const PLAYLISTS_DROPPED = 'playlists-dropped';

/** Tells Rust whether this window is visible, now and on every change; Rust pushes nothing while hidden. */
export function watchVisibility(): () => void {
  const send = () => void invoke('ui_watch', { visible: !document.hidden }).catch(() => undefined);
  send();
  document.addEventListener('visibilitychange', send);
  return () => document.removeEventListener('visibilitychange', send);
}

/** Calls `handler` for each push of `event`; returns a synchronous unsubscribe. */
export function onPush<T>(event: string, handler: (payload: T) => void): () => void {
  let off: (() => void) | undefined;
  let stopped = false;
  void listen<T>(event, (e) => handler(e.payload))
    .then((unlisten) => (stopped ? unlisten() : (off = unlisten)))
    .catch(() => undefined);
  return () => {
    stopped = true;
    off?.();
  };
}
