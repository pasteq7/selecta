import { discoveryAction as act } from './discovery';
import { showToast } from './toast.svelte';
import { message } from './types';

// yt-dlp, which Discover's YouTube fallback uses. Settings > Extras and Discover's options both change it from here, so
// an install or update keeps its progress and its result when you leave the page it was started on.
export type YtDlpStatus = {
  installed: boolean;
  version: string | null;
  winget: boolean;
  path: string | null;
  canInstall: boolean;
};
export type YtDlpChange = 'install' | 'update' | 'uninstall';

export const ytdlp = $state({
  status: null as YtDlpStatus | null,
  change: null as YtDlpChange | null,
  /** What winget is downloading, once it says so: FFmpeg and Deno come along with yt-dlp. */
  step: null as string | null,
  seconds: 0,
  updateAvailable: false,
  note: '',
  error: '',
  /** The Settings row is on screen. When it isn't, the result is a toast. */
  shown: false,
});

const DOING: Record<YtDlpChange, string> = { install: 'Installing', update: 'Updating', uninstall: 'Uninstalling' };
/** "Updating yt-dlp · getting FFmpeg", or nothing while no change runs. */
export const ytDlpProgress = () =>
  ytdlp.change ? `${DOING[ytdlp.change]} yt-dlp${ytdlp.step ? ` · getting ${ytdlp.step}` : '…'}` : '';
export const ytDlpElapsed = () => `${Math.floor(ytdlp.seconds / 60)}:${String(ytdlp.seconds % 60).padStart(2, '0')}`;

let check = 0;
async function checkForUpdate() {
  const request = ++check;
  ytdlp.updateAvailable = false;
  if (!ytdlp.status?.installed) return;
  const available = await act<boolean>('ytDlpUpdateAvailable').catch(() => false);
  if (request === check && !ytdlp.change) ytdlp.updateAvailable = available;
}

/** Reads where yt-dlp stands. A running change reports for itself when it ends. */
export async function readYtDlp() {
  if (ytdlp.change) return;
  try {
    const status = await act<YtDlpStatus>('ytDlpStatus');
    if (ytdlp.change) return;
    ytdlp.status = status;
    void checkForUpdate();
  } catch (e) {
    ytdlp.error = message(e);
  }
}

let running: Promise<YtDlpStatus> | null = null;
/** Installs, updates or uninstalls; joins the change already running, if any. Rejects with the reason it failed. */
export function changeYtDlp(kind: YtDlpChange): Promise<YtDlpStatus> {
  return (running ??= run(kind).finally(() => (running = null)));
}

async function run(kind: YtDlpChange): Promise<YtDlpStatus> {
  ++check;
  Object.assign(ytdlp, { change: kind, step: null, seconds: 0, updateAvailable: false, note: '', error: '' });
  const began = Date.now();
  const timer = setInterval(() => {
    ytdlp.seconds = Math.floor((Date.now() - began) / 1000);
    act<string | null>('ytDlpStep')
      .then((step) => {
        if (ytdlp.change) ytdlp.step = step;
      })
      .catch(() => {});
  }, 1000);
  try {
    let status: YtDlpStatus;
    if (kind === 'update') {
      const result = await act<{ status: YtDlpStatus; updated: boolean }>('updateYtDlp');
      status = result.status;
      ytdlp.note = result.updated
        ? `yt-dlp is updated to ${status.version}.`
        : status.version
          ? 'yt-dlp is already up to date.'
          : 'The update finished.';
    } else {
      status = await act<YtDlpStatus>(kind === 'install' ? 'installYtDlp' : 'uninstallYtDlp');
      ytdlp.note = kind === 'install' ? 'yt-dlp is installed.' : 'yt-dlp is uninstalled.';
    }
    ytdlp.status = status;
    if (!ytdlp.shown) showToast(ytdlp.note, 'success');
    return status;
  } catch (e) {
    ytdlp.error = message(e);
    if (!ytdlp.shown) showToast(ytdlp.error.split('\n')[0], 'error');
    throw e;
  } finally {
    clearInterval(timer);
    ytdlp.change = null;
    ytdlp.step = null;
    // After a failure, what is installed may still have changed.
    if (ytdlp.error) void readYtDlp();
    else void checkForUpdate();
  }
}
