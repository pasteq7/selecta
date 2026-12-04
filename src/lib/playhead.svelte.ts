// The seek bars' playhead. The player reports its position twice a second; between reports the
// shown position runs on a steady local clock, so the bar glides at a constant speed instead of
// stepping. Small differences from a report (one arriving a little late) are ignored; only a real
// jump (seek, pause, new track) resets the clock. The Step setting shows each report as it comes
// instead (Settings > Appearance). SeekBar.svelte draws the bar from it.
import { seekView } from './seekStyle.svelte';
import type { Player } from './types';

/** A report this far from the local clock is a real jump and is shown at once. */
const SNAP = 0.35;

export class Playhead {
  /** The position to show, in seconds. */
  value = $state(0);
  #base = 0;
  #at = 0;
  #playing = false;
  #duration = 0;
  #frame = 0;
  #last = '';

  /** Takes a report from the player; repeats of the last one are ignored. With `linear` off it
   *  shows each report as it comes, jumping from one to the next. */
  sync(position: number, playing: boolean, duration: number, linear = true) {
    const key = `${position}:${playing}:${duration}:${linear}`;
    if (key === this.#last) return;
    this.#last = key;
    const now = performance.now();
    if (!linear) {
      this.stop();
      // Not running the clock, so turning linear back on starts it from the next report.
      this.#playing = false;
      this.value = position;
      return;
    }
    const steady = playing && this.#playing && duration === this.#duration;
    if (!steady || Math.abs(this.#estimate(now) - position) >= SNAP) {
      this.#base = position;
      this.#at = now;
    }
    this.#playing = playing;
    this.#duration = duration;
    this.value = this.#estimate(now);
    if (playing) this.#frame ||= requestAnimationFrame(this.#loop);
    else this.stop();
  }
  stop() {
    cancelAnimationFrame(this.#frame);
    this.#frame = 0;
  }
  #estimate(now: number) {
    const next = this.#base + (this.#playing ? Math.max(0, now - this.#at) / 1000 : 0);
    return this.#duration > 0 ? Math.min(Math.max(0, next), this.#duration) : Math.max(0, next);
  }
  #loop = (now: number) => {
    this.#frame = 0;
    if (!this.#playing) return;
    this.value = this.#estimate(now);
    // At the end of the track it waits for the next report rather than spinning.
    if (this.#duration > 0 && this.value >= this.#duration) return;
    this.#frame = requestAnimationFrame(this.#loop);
  };
}

/** A playhead that follows `player` and the seek bar motion setting; call during component setup. */
export function playhead(player: () => Player | null | undefined): Playhead {
  const head = new Playhead();
  $effect(() => {
    const p = player();
    head.sync(p?.position ?? 0, !!p?.running && !p.paused, p?.duration ?? 0, seekView.motion !== 'step');
  });
  $effect(() => () => head.stop());
  return head;
}
