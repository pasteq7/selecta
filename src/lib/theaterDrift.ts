// Theater's backdrop drifts very slowly, so it is never a frozen picture. It moves a fraction of a pixel per second, so
// it is stepped together with the background effect's frames instead of running as a CSS animation: that would make
// the whole window, blurs included, redraw at the screen's full refresh rate.

/** Seconds from one end of the drift to the other; it then comes back the same way. */
const LENGTH = 240;
// Offset in px, scale and rotation in degrees at the start, the middle and the end.
const POSES = [
  [0, 0, 1, 0],
  [25, -15, 1.0375, 1.5],
  [-15, 12, 1.01875, -1],
];

/** CSS transform of the backdrop after `seconds` of drifting. */
export function driftAt(seconds: number): string {
  const lap = (seconds / LENGTH) % 2,
    at = (lap > 1 ? 2 - lap : lap) * (POSES.length - 1),
    i = Math.min(POSES.length - 2, Math.floor(at)),
    k = 0.5 - 0.5 * Math.cos((at - i) * Math.PI);
  const [x, y, scale, turn] = POSES[i].map((from, j) => from + (POSES[i + 1][j] - from) * k);
  return `translate(${x.toFixed(3)}px, ${y.toFixed(3)}px) scale(${scale.toFixed(6)}) rotate(${turn.toFixed(4)}deg)`;
}
