// Theater's remembered choices (background effect and its knobs, artwork blur, spectrum and controls, queue style),
// kept in localStorage.

// Background effect and its tweaks, remembered between sessions; each effect keeps its own settings.
export const EFFECTS = [
  { id: 'none', label: 'None' },
  { id: 'smoke', label: 'Smoke' },
  { id: 'water', label: 'Water' },
  { id: 'aurora', label: 'Aurora' },
  { id: 'glow', label: 'Soft glow' },
  { id: 'stars', label: 'Starfield' },
] as const;
export type EffectId = (typeof EFFECTS)[number]['id'];
export type Tune = { speed: number; intensity: number; reactivity: number; scale: number };
const BASE_TUNE: Tune = { speed: 1, intensity: 1, reactivity: 1, scale: 1 };
// Smoke reads best slower and larger than the shader's raw values.
export const defaultTune = (id: string): Tune =>
  id === 'smoke' ? { ...BASE_TUNE, speed: 0.6, scale: 1.5 } : { ...BASE_TUNE };
export const KNOBS = [
  { key: 'speed', label: 'Speed', min: 0.2, max: 2.5 },
  { key: 'intensity', label: 'Brightness', min: 0.3, max: 1.8 },
  { key: 'reactivity', label: 'Music response', min: 0, max: 2 },
  { key: 'scale', label: 'Size', min: 0.5, max: 2 },
] as const;
export function loadFx(): { effect: EffectId; tunes: Record<string, Tune> } {
  try {
    const saved = JSON.parse(localStorage.getItem('selecta.theaterFx2') ?? '{}');
    const effect = EFFECTS.some((e) => e.id === saved.effect) ? (saved.effect as EffectId) : 'smoke';
    const tunes: Record<string, Tune> = {};
    for (const e of EFFECTS) {
      const t = defaultTune(e.id);
      for (const k of KNOBS) {
        const v = Number(saved.tunes?.[e.id]?.[k.key]);
        if (Number.isFinite(v)) t[k.key] = Math.min(k.max, Math.max(k.min, v));
      }
      tunes[e.id] = t;
    }
    return { effect, tunes };
  } catch {
    return { effect: 'smoke', tunes: Object.fromEntries(EFFECTS.map((e) => [e.id, defaultTune(e.id)])) };
  }
}

// Blur of the artwork behind the effect (px before the 16x upscale); 0 is the sharp cover. Remembered between sessions.
export const BLUR_MAX = 8;
export function loadBlur(): number {
  try {
    // Checked by type: nothing saved reads as null, and Number(null) would be 0, a valid blur.
    const v: unknown = JSON.parse(localStorage.getItem('selecta.theaterBlur2') ?? 'null');
    return typeof v === 'number' ? Math.min(BLUR_MAX, Math.max(0, v)) : 1.2;
  } catch {
    return 1.2;
  }
}

// Whether the spectrum shows while the controls are hidden, and whether the controls hide at all.
export const CONTROLS = [
  { id: 'auto', label: 'Hide when idle' },
  { id: 'always', label: 'Always shown' },
] as const;
export type ControlsMode = (typeof CONTROLS)[number]['id'];
// How the spectrum is drawn: bars mirrored around a centre line, bars rising from the bottom, or one smooth wave.
export const SPECTRUM_STYLES = [
  { id: 'mirror', label: 'Mirrored' },
  { id: 'rise', label: 'From bottom' },
  { id: 'wave', label: 'Wave' },
] as const;
export type SpectrumStyle = (typeof SPECTRUM_STYLES)[number]['id'];
// Sizes are factors: the cover of the largest size that fits, the text and spectrum of their usual size.
export const SIZES = [
  { key: 'cover', label: 'Cover size', min: 0.4, max: 1 },
  { key: 'text', label: 'Text size', min: 0.8, max: 1.8 },
] as const;
export const SPECTRUM_HEIGHT = { key: 'spectrumHeight', label: 'Height', min: 0.5, max: 2 } as const;
export type View = {
  spectrum: boolean;
  spectrumStyle: SpectrumStyle;
  controls: ControlsMode;
  cover: number;
  text: number;
  spectrumHeight: number;
};
const DEFAULT_VIEW: View = {
  spectrum: true,
  spectrumStyle: 'mirror',
  controls: 'auto',
  cover: 1,
  text: 1,
  spectrumHeight: 1,
};
export function loadView(): View {
  try {
    const saved = JSON.parse(localStorage.getItem('selecta.theaterView') ?? '{}');
    const view: View = {
      ...DEFAULT_VIEW,
      spectrum: saved.spectrum !== false,
      controls: CONTROLS.some((c) => c.id === saved.controls) ? saved.controls : 'auto',
      spectrumStyle: SPECTRUM_STYLES.some((s) => s.id === saved.spectrumStyle) ? saved.spectrumStyle : 'mirror',
    };
    for (const s of [...SIZES, SPECTRUM_HEIGHT]) {
      const v = Number(saved[s.key]);
      if (Number.isFinite(v)) view[s.key] = Math.min(s.max, Math.max(s.min, v));
    }
    return view;
  } catch {
    return { ...DEFAULT_VIEW };
  }
}

// How the queue is offered. Remembered between sessions; an old saved 'off' falls back to On demand.
export const QUEUES = [
  { id: 'drawer', label: 'On demand' },
  { id: 'docked', label: 'Always shown' },
] as const;
export type QueueMode = (typeof QUEUES)[number]['id'];
export function loadQueueMode(): QueueMode {
  try {
    const saved = JSON.parse(localStorage.getItem('selecta.theaterLayout') ?? '{}');
    return QUEUES.some((q) => q.id === saved.queueMode) ? saved.queueMode : 'drawer';
  } catch {
    return 'drawer';
  }
}
