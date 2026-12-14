import { invoke } from '@tauri-apps/api/core';

export type StoragePartId = 'library' | 'covers' | 'cache' | 'backups' | 'other';

/** Mirrors `storage::Status` in Rust. Sizes are bytes. */
export type StorageStatus = {
  path: string;
  layout: 'installed' | 'portable' | 'custom';
  total: number;
  /** Space left on the profile's drive. */
  free: number | null;
  /** Largest first. */
  parts: { id: StoragePartId; bytes: number }[];
  /** What compacting the library database would give back. */
  reclaimable: number;
  cacheLimit: number;
  limits: number[];
  /** The web cache is cleared the next time Selecta starts. */
  webCachePending: boolean;
  /** The music files the library indexes, which live outside the profile; null if unknown. */
  music: { bytes: number; files: number; folders: number } | null;
};

export type StorageAction =
  | { kind: 'open' }
  | { kind: 'clearCache' }
  | { kind: 'compact' }
  | { kind: 'removeBackups' }
  | { kind: 'limit'; bytes: number }
  | { kind: 'reset'; scope: 'settings' | 'everything' };

const LAST = 'selecta.storageLast';

/** The figures from the last visit, shown at once while fresh ones are measured. */
export function lastStorageStatus(): StorageStatus | null {
  try {
    const saved = JSON.parse(localStorage.getItem(LAST) ?? 'null') as StorageStatus | null;
    return saved && Array.isArray(saved.parts) ? { ...saved, music: saved.music ?? null } : null;
  } catch {
    return null;
  }
}

function remember(status: StorageStatus): StorageStatus {
  try {
    localStorage.setItem(LAST, JSON.stringify(status));
  } catch {
    // Only a head start for the next visit.
  }
  return status;
}

export const storageStatus = () => invoke<StorageStatus>('storage_status').then(remember);

export const storageAction = (action: StorageAction) =>
  invoke<StorageStatus>('storage_action', { action }).then(remember);

/** "820 KB", "4.2 MB", "68 MB", "1.3 GB". */
export function formatBytes(bytes: number): string {
  const units = ['bytes', 'KB', 'MB', 'GB', 'TB'];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  if (unit === 0) return `${value} ${value === 1 ? 'byte' : 'bytes'}`;
  const digits = value < 10 && unit >= 2 ? 1 : 0;
  return `${value.toLocaleString(undefined, { maximumFractionDigits: digits })} ${units[unit]}`;
}
