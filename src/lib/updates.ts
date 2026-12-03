import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { showToast } from './toast.svelte';

/** Mirrors `updates::Status` in Rust. */
export type UpdateStatus = {
  current: string;
  /** Why this copy does not check for updates (local or test build). */
  unavailable: string | null;
  /** install: run the installer; portable: swap in the new files; notify: read-only portable folder, link to the releases page. */
  mode: 'install' | 'portable' | 'notify' | null;
  canOpenReleases: boolean;
  /** preparing: verified; unpacking (portable) and backing up the databases. */
  phase: 'idle' | 'checking' | 'upToDate' | 'available' | 'downloading' | 'preparing' | 'ready' | 'failed';
  version: string | null;
  /** Plain-text release notes; never rendered as HTML. */
  notes: string | null;
  date: string | null;
  downloaded: number;
  total: number | null;
  /** Unix seconds. */
  checkedAt: number | null;
  error: string | null;
  autoCheck: boolean;
  autoDownload: boolean;
  skipped: boolean;
  /** The version that last opened this profile, on the first start after an update. */
  updatedFrom: string | null;
};

export const UPDATE_EVENT = 'update-status';

export const updateStatus = () => invoke<UpdateStatus>('update_status');

export const updateAction = (kind: 'check' | 'download' | 'skip' | 'restart' | 'openReleases', data: object = {}) =>
  invoke<UpdateStatus>('update_action', { action: { kind, ...data } });

export const updatePrefs = (autoCheck: boolean, autoDownload: boolean) =>
  invoke<UpdateStatus>('update_action', { action: { kind: 'prefs', autoCheck, autoDownload } });

export function onUpdateStatus(handler: (status: UpdateStatus) => void): () => void {
  const off = listen<UpdateStatus>(UPDATE_EVENT, (e) => handler(e.payload)).catch(() => undefined);
  return () => void off.then((stop) => stop?.());
}

/** App-wide: one toast per version when an update is ready, or available to a read-only portable copy. */
export function announceUpdates(): () => void {
  let announced = '';
  void updateStatus()
    .then((s) => {
      if (s.updatedFrom) showToast(`Updated to Selecta ${s.current}. See what’s new in Settings › Updates.`, 'success');
    })
    .catch(() => undefined);
  return onUpdateStatus((s) => {
    if (!s.version || s.version === announced) return;
    if (s.mode !== 'notify' && s.phase === 'ready') {
      announced = s.version;
      showToast(`Selecta ${s.version} is ready. It installs when you quit, or restart from Settings › Updates.`);
    } else if (s.mode === 'notify' && s.phase === 'available' && !s.skipped) {
      announced = s.version;
      showToast(`Selecta ${s.version} is available. Get it from Settings › Updates.`);
    }
  });
}
