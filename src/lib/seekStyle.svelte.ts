// How the player bar's seek bar looks: the plain line (default), or the playing track's waveform.
// Saved per machine; the plain line also skips analysing each track for its shape.
export type SeekStyle = 'wave' | 'line';
const KEY = 'selecta.seekStyle';

function load(): SeekStyle {
  try {
    return localStorage.getItem(KEY) === 'wave' ? 'wave' : 'line';
  } catch {
    return 'line';
  }
}

export const seekView = $state({ style: load() });

export function setSeekStyle(style: SeekStyle) {
  seekView.style = style;
  try {
    localStorage.setItem(KEY, style);
  } catch {
    /* storage unavailable: the choice lasts for this run */
  }
}
