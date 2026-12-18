import { invoke } from '@tauri-apps/api/core';
import type { Score } from './popularity.svelte';

/** Sends one `discovery_action` command to the native side; `kind` names the action, `data` is its payload. */
export function discoveryAction<T = unknown>(kind: string, data: object = {}): Promise<T> {
  return invoke<T>('discovery_action', { action: { kind, ...data } });
}

/** Every AI provider, in the order settings lists them. Local ones run at a loopback origin with no key. */
export const PROVIDERS = [
  { id: 'gemini', label: 'Gemini' },
  { id: 'openai', label: 'OpenAI' },
  { id: 'anthropic', label: 'Anthropic' },
  { id: 'openrouter', label: 'OpenRouter' },
  { id: 'mistral', label: 'Mistral' },
  { id: 'groq', label: 'Groq' },
  { id: 'deepseek', label: 'DeepSeek' },
  { id: 'xai', label: 'xAI' },
  { id: 'ollama', label: 'Ollama', local: 'http://127.0.0.1:11434' },
  { id: 'lmstudio', label: 'LM Studio', local: 'http://127.0.0.1:1234' },
] as const satisfies readonly { id: string; label: string; local?: string }[];
export type Provider = (typeof PROVIDERS)[number]['id'];
const info = (p: string): { label: string; local?: string } | undefined => PROVIDERS.find((x) => x.id === p);
/** The provider's display name. */
export const providerName = (p: string) => info(p)?.label ?? p;
/** True when the provider runs on this computer and needs no API key. */
export const isLocal = (p: string) => !!info(p)?.local;
/** The loopback origin a local provider listens on by default. */
export const defaultUrl = (p: string) => info(p)?.local ?? 'http://127.0.0.1:11434';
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
    previewChoice?: string | null;
  };
  scopeLabel: string;
  state: string;
};
/** One preview source for a release; only `ready` sources have a clip to play. */
export type PreviewOption = {
  id: 'deezer' | 'apple' | 'bandcamp' | 'youtube';
  label: string;
  state: 'ready' | 'missing' | 'off' | 'error';
  detail: string;
  title: string | null;
  current: boolean;
};
/** One store link for a release: an exact release page, or a store search when none is known. */
export type StoreLink = { id: string; label: string; url: string; exact: boolean; detail: string };
export type ReleaseTrack = {
  key: string;
  title: string;
  artist: string;
  disc: number;
  number: number;
  preview: string | null;
  /** Where the track stands on its release on Deezer; only while Show popular tracks is on. */
  popularity?: Score;
};
export type ReleasePage = {
  releaseTitle?: string | null;
  tracks: ReleaseTrack[];
  total: number;
  truncated: boolean;
  provider: string;
  /** Some track of the release has a popularity score. */
  popular: boolean;
};
export type DiscoveryJob = {
  id: number;
  kind: string;
  state: string;
  provider: Provider;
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
  /** Catalog jobs: the find being looked up now, where (Deezer, Bandcamp…), and finds waiting for the slower search. */
  current?: string | null;
  source?: string;
  deeper?: string[];
};
