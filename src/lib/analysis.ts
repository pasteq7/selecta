import { invoke } from '@tauri-apps/api/core';

// Background work over the whole library, as Settings shows it: mood and loudness in Library, popularity in Extras.
export type Analysis = {
  total: number;
  analyzed: number;
  failed: number;
  pending: number;
  paused: boolean;
  active: boolean;
  listening: boolean;
  loudness: {
    total: number;
    measured: number;
    tagged: number;
    failed: number;
    pending: number;
    paused: boolean;
    active: boolean;
  };
  popularity: {
    enabled: boolean;
    total: number;
    pending: number;
    missing: number;
    paused: boolean;
    active: boolean;
  };
};

/** One kind of analysis as an `AnalysisStage` card. */
export type Stage = {
  label: string;
  about: string;
  note: string;
  done: number;
  total: number;
  /** What is counted, when it isn't tracks. */
  unit?: string;
  paused: boolean;
  toggle: (paused: boolean) => void;
  state: 'done' | 'working' | 'queued' | 'paused' | 'waiting';
};

export const readAnalysis = () => invoke<Analysis>('collection_action', { action: { kind: 'analysis' } });
export const pauseAnalysis = (kind: 'analysisPaused' | 'loudnessPaused' | 'popularityPaused', paused: boolean) =>
  invoke<Analysis>('collection_action', { action: { kind, paused } });

/** Calls `read` now and every few seconds while the window is visible. Returns a stop function. */
export function watchAnalysis(read: () => Promise<void>): () => void {
  void read();
  const timer = setInterval(() => !document.hidden && void read(), 4000);
  return () => clearInterval(timer);
}
