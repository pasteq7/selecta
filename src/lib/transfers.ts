export type RunDestination = { rootId: number; destination: string; label: string };
/** A top-level folder of a music root. `genre` is set when the library's tags make it a genre
 * folder (Music/Genre/…); artist folders (Music/Artist/…) have none. */
export type TopFolder = RunDestination & { genre: string | null };
export type RunOrigin = {
  recordId: string;
  release: string;
  artist: string;
  scopeLabel: string;
  providerLabel: string;
  destination: RunDestination;
};
export type TransferSource = { path: string; label: string; zip: boolean };
export type TransferReview = {
  id: number;
  sources: TransferSource[];
  fromRun: number | null;
  /** A program run's working folder, while what the run created there can still be deleted. */
  workingFolder: string | null;
};
export type TransferJob = {
  id: number;
  kind: string;
  label: string;
  state: string;
  phase: string;
  progress: number;
  total: number;
  error: string | null;
  stage: string | null;
  publicationStage: string | null;
  planned: string[];
  published: string[];
  warnings: string[];
  exitCode: number | null;
  outputCount: number;
  autoOpen: boolean;
  rootId: number | null;
  origin: RunOrigin | null;
  startedAt: number | null;
  retryable: boolean;
  /** The release's track count, when Discover sent it and the catalog listing is known. */
  expectedTracks: number | null;
  /** The link a program run was given. */
  url: string | null;
  /** The release a program run fetches, when Discover or an album-link lookup knows it. */
  artist: string | null;
  album: string | null;
};
export type Program = {
  id: number;
  label: string;
  executable: string;
  arguments: string[];
  commandLine: string;
  workingDirectory: string | null;
  rootId: number | null;
  autoOpen: boolean;
};
export type TransferStatus = {
  jobs: TransferJob[];
  programs: Program[];
  review: TransferReview | null;
  chain: number | null;
  revision: number;
  reviewError: string | null;
};
/** What Start fresh deletes from a program run's working folder; see `transfer::programs::FreshPlan`. */
export type FreshPlan = {
  folder: string;
  files: number;
  folders: number;
  bytes: number;
  /** New folders (ending in `/`) and loose new files. */
  paths: string[];
  more: number;
};
export type TransferTab = 'imports' | 'activity' | 'ai';
/** A file a program run created in its working folder; see `transfer::watch`. */
export type WatchedFile = {
  name: string;
  folder: string;
  bytes: number;
  modified: number;
  status: 'complete' | 'writing' | 'partial' | 'other';
};
export type FolderWatch = {
  folder: string | null;
  live: boolean;
  files: WatchedFile[];
  complete: number;
  truncated: boolean;
};
export type ImportDraft = {
  id: number;
  root: string;
  destination: string;
  /** The genre written into imported tracks; empty leaves genre tags as they are. */
  genre: string;
  /** Replace genres the files already have, not only fill in missing ones. */
  replaceGenre: boolean;
  clean: boolean;
  remove: boolean;
};
/** The review options last chosen, kept between imports. Deleting sources is remembered apart for
 * program output and for folders picked by hand, since those are different decisions. */
type ImportChoices = { replaceGenre: boolean; clean: boolean; remove: boolean; removeProgram: boolean };
const choicesKey = 'selecta.importOptions';
function importChoices(): ImportChoices {
  const fallback = { replaceGenre: true, clean: true, remove: false, removeProgram: false };
  try {
    const saved = JSON.parse(localStorage.getItem(choicesKey) ?? '{}');
    return Object.fromEntries(
      Object.entries(fallback).map(([key, value]) => [key, typeof saved[key] === 'boolean' ? saved[key] : value])
    ) as ImportChoices;
  } catch {
    return fallback;
  }
}
/** Option toggles for a new review: the last ones chosen. */
export function rememberedOptions(fromRun: boolean) {
  const saved = importChoices();
  return {
    genre: '',
    replaceGenre: saved.replaceGenre,
    clean: saved.clean,
    remove: fromRun ? saved.removeProgram : saved.remove,
  };
}
export function rememberOptions(draft: ImportDraft, fromRun: boolean) {
  const saved = importChoices();
  localStorage.setItem(
    choicesKey,
    JSON.stringify({
      ...saved,
      replaceGenre: draft.replaceGenre,
      clean: draft.clean,
      [fromRun ? 'removeProgram' : 'remove']: draft.remove,
    })
  );
}
export function rootCaption(root: import('./types').Root) {
  return `${root.label} · ${root.path}`;
}
export function destinationCaption(target: RunDestination, roots: import('./types').Root[]) {
  const root = roots.find((r) => r.id === target.rootId);
  return root && roots.filter((r) => r.label.toLowerCase() === root.label.toLowerCase()).length > 1
    ? `${target.label} · ${root.path}`
    : target.label;
}
export function jobTitle(job: TransferJob) {
  return job.origin?.release ?? job.album ?? job.label;
}
/** A link's site, short enough to sit in a byline: `music.amazon.com`, not the whole address. */
export function linkSite(url: string) {
  try {
    return new URL(url).hostname.replace(/^www\./, '');
  } catch {
    return url;
  }
}
export function jobState(job: TransferJob) {
  return (
    (
      {
        awaitingReview: 'Ready to import',
        importing: 'Importing',
        queued: 'Queued',
        running: 'Running',
        complete: 'Complete',
        failed: 'Failed',
        cancelled: 'Stopped',
        interrupted: 'Interrupted',
        removed: 'Removed',
      } as Record<string, string>
    )[job.state] ?? job.state
  );
}
export function fileSize(bytes: number) {
  if (bytes < 1024) return `${bytes} B`;
  const units = ['KB', 'MB', 'GB', 'TB'];
  let value = bytes / 1024,
    unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  return `${value < 10 ? value.toFixed(1) : Math.round(value)} ${units[unit]}`;
}
/** Tone of a job's status dot: live work, needs attention, done well, or went wrong. */
export function jobTone(job: TransferJob) {
  if (['running', 'importing', 'removing'].includes(job.state)) return 'live';
  if (job.state === 'awaitingReview') return 'ready';
  if (job.state === 'queued') return 'queued';
  if (job.state === 'complete') return 'done';
  if (['failed', 'interrupted'].includes(job.state)) return 'failed';
  return 'idle';
}
/**
 * A program's log line without the machine noise in front of it: timestamps, log levels and
 * logger targets ("2026-12-04T21:39:36Z INFO album{1}:track{4}: lucida::downloaders: Fixing tags"
 * becomes "Fixing tags" style text), so the overview reads as a sentence.
 */
export function tidyLogLine(line: string) {
  return line
    .replace(/^\[stderr\]\s*/, '')
    .replace(/^\[?\d{4}-\d\d-\d\d[T ][\d:.,]+(?:Z|[+-]\d\d:?\d\d)?\]?\s*/, '')
    .replace(/^\[?(?:TRACE|DEBUG|INFO|WARN|WARNING|ERROR)\]?:?\s+/i, '')
    .replace(/^(?:[\w.-]+(?:\{[^}]*\})?:)+\s+/, '')
    .replace(/^\w+(?:::\w+)+:\s+/, '')
    .trim();
}
/** The newest non-empty line of a program's log, tidied; empty when there is none yet. */
export function lastLogLine(log: string) {
  return tidyLogLine(
    log
      .split(/\r?\n|\r/)
      .map((l) => l.trim())
      .filter(Boolean)
      .at(-1) ?? ''
  );
}
