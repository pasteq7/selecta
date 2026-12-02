import { invoke } from '@tauri-apps/api/core';

/** Sends one `discovery_action` command to the native side; `kind` names the action, `data` is its payload. */
export function discoveryAction<T = unknown>(kind: string, data: object = {}): Promise<T> {
  return invoke<T>('discovery_action', { action: { kind, ...data } });
}

export type Provider = 'gemini' | 'openai' | 'ollama';
export type ProviderConfig = {
  config: { provider: Provider; model: string; ollamaUrl: string };
  credentialPresent: boolean;
};

export type DiscoveryRecord = {
  id: string;
  candidate: {
    artist: string;
    title: string;
    kind: string;
    year: number | null;
    edition: string | null;
    genre: string;
    connections: { ownedKey: string; reason: string }[];
    keyTrack?: string | null;
    altArtist?: string | null;
    album?: string | null;
    reason?: string | null;
  };
  catalog: {
    id?: number | null;
    country?: string;
    status: string;
    detail: string;
    preview: string | null;
    url: string | null;
    provider: string | null;
    previewTitle: string | null;
    artwork: string | null;
    title: string | null;
    year: number | null;
    checkedAt: number;
    previewProvider?: string | null;
    previewMatch?: string | null;
    youtube?: string | null;
    album?: string | null;
  };
  scopeLabel: string;
  state: string;
};
export type ReleaseTrack = {
  key: string;
  title: string;
  artist: string;
  disc: number;
  number: number;
  preview: string | null;
};
export type ReleasePage = {
  releaseTitle?: string | null;
  tracks: ReleaseTrack[];
  total: number;
  truncated: boolean;
  provider: string;
};
export type DiscoveryJob = {
  id: number;
  kind: string;
  state: string;
  provider: 'gemini' | 'openai' | 'ollama';
  model: string;
  attempts: number;
  elapsedMs: number;
  cached: boolean;
  usage: {
    input: number | null;
    output: number | null;
    total: number | null;
    cached: number | null;
    reasoning: number | null;
  };
  error: string | null;
  detail: string;
  resultIds: string[];
  counts: unknown;
};
