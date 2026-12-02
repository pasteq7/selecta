export type RunDestination = { rootId: number; destination: string; label: string };
export type RunOrigin = {
  recordId: string;
  release: string;
  artist: string;
  scopeLabel: string;
  providerLabel: string;
  destination: RunDestination;
};
export type TransferSource = { path: string; label: string; zip: boolean };
export type TransferReview = { id: number; sources: TransferSource[]; fromRun: number | null };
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
export type TransferTab = 'imports' | 'programs' | 'activity' | 'ai';
export type ImportDraft = {
  id: number;
  root: string;
  destination: string;
  genre: boolean;
  clean: boolean;
  remove: boolean;
};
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
  return job.origin?.release ?? job.label;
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
