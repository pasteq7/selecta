// How the seek bars look and move. Style: the plain line (default), or the playing track's waveform
// (the plain line also skips analysing each track for its shape). Motion: linear glides between the
// player's position reports (default); step jumps to each one. Saved per machine, and followed by
// every window (the mini player too) when changed in another.
export type SeekStyle = 'wave' | 'line';
export type SeekMotion = 'linear' | 'step';
const KEY = 'selecta.seekStyle';
const MOTION_KEY = 'selecta.seekMotion';

function read(key: string) {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}
const loadStyle = (): SeekStyle => (read(KEY) === 'wave' ? 'wave' : 'line');
const loadMotion = (): SeekMotion => (read(MOTION_KEY) === 'step' ? 'step' : 'linear');

export const seekView = $state({ style: loadStyle(), motion: loadMotion() });

function save(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* storage unavailable: the choice lasts for this run */
  }
}
export function setSeekStyle(style: SeekStyle) {
  seekView.style = style;
  save(KEY, style);
}
export function setSeekMotion(motion: SeekMotion) {
  seekView.motion = motion;
  save(MOTION_KEY, motion);
}

if (typeof window !== 'undefined')
  window.addEventListener('storage', (event) => {
    if (event.key === KEY) seekView.style = loadStyle();
    else if (event.key === MOTION_KEY) seekView.motion = loadMotion();
  });
