// Actual local-main-window IPC and DOM; opt-in isolated generated profile only.
import { invoke } from '@tauri-apps/api/core';
import { emptyFilter, type EqView, type Session } from './lib/types';
const delay = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
function require(value: unknown, label: string): asserts value {
  if (!value) throw new Error(label);
}
async function until(check: () => boolean | Promise<boolean>, label: string) {
  for (let i = 0; i < 200; i++) {
    if (await check()) return;
    await delay(50);
  }
  throw new Error(label);
}
const eq = () => invoke<EqView>('equalizer_action', { action: { kind: 'status' } });
const player = () => invoke<Session>('library_player');
function input(label: string, value: string) {
  const node = document.querySelector<HTMLInputElement>(`[aria-label="${label}"]`)!;
  require(node, label);
  node.value = value;
  node.dispatchEvent(new Event('input', { bubbles: true }));
}
function button(text: string) {
  const b = Array.from(document.querySelectorAll<HTMLButtonElement>('.equalizer button')).find(
    (b) => b.textContent?.trim() === text
  );
  require(b, text);
  return b;
}
async function press(text: string) {
  await until(() => !button(text).disabled, 'Enabled ' + text);
  button(text).click();
  await delay(0);
}
function select(value: string) {
  const node = document.querySelector<HTMLSelectElement>('[aria-label="Equalizer preset"]')!;
  node.value = value;
  node.dispatchEvent(new Event('change', { bubbles: true }));
}
export async function verifyEqualizer(restore: boolean) {
  const checks: string[] = [];
  const trigger = document.querySelector<HTMLButtonElement>('.eq-toggle')!;
  require(trigger &&
    trigger.previousElementSibling?.getAttribute('aria-label') === 'Next track', 'EQ immediately right of Next');
  const before = await player();
  require(!before.player.running, 'Modal can configure without starting an engine');
  trigger.click();
  await until(
    () => !!document.querySelector('.equalizer[open] [aria-label="31 Hz equalizer band"]'),
    'EQ modal loaded'
  );
  require(document.activeElement?.closest('.equalizer'), 'Dialog takes focus');
  require(document.querySelectorAll('.band-slider').length === 10, 'Ten precise bands');
  if (restore) {
    const state = await eq();
    require(state.settings.enabled &&
      state.settings.bands[5] === 2.5 &&
      state.presets.some((p) => p.name === 'Reference'), 'Own-app EQ and named presets restore');
    require(before.player.paused && !before.player.running, 'Restore stays paused without mpv');
    return {
      passed: true,
      checks: ['Enabled EQ, exact gain and personal preset restored; queue paused without engine'],
    };
  }
  require(!(await eq()).settings.enabled, 'Fresh EQ defaults off');
  document.querySelector<HTMLButtonElement>('[aria-label="Enable equalizer"]')!.click();
  input('1k Hz equalizer band', '6');
  input('2k Hz equalizer band', '6');
  await until(async () => {
    const s = await eq();
    return s.settings.enabled && s.settings.bands[5] === 6 && s.settings.bands[6] === 6;
  }, 'Coalesced changes reach native EQ');
  const curve = await eq();
  require(curve.peakDb > 6 && curve.effectivePreamp + curve.peakDb <= -0.99, 'Combined-curve automatic headroom');
  require(!(await player()).player.running, 'EQ editing leaves engine stopped');
  checks.push('Off default; coalesced exact adjustments without engine; combined-curve headroom');
  await press('Save preset');
  await until(() => !!document.querySelector('[aria-label="Preset name"]'), 'Save name form');
  input('Preset name', 'Reference');
  await press('Save');
  await until(async () => (await eq()).presets.some((p) => p.name === 'Reference'), 'Personal preset stored');
  await press('Reset');
  await until(async () => (await eq()).settings.bands.every((g) => g === 0), 'Reset to flat');
  select('saved:Reference');
  await until(async () => (await eq()).settings.bands[5] === 6, 'Recall personal curve');
  await press('Save preset');
  await until(() => !!document.querySelector('[aria-label="Preset name"]'), 'Duplicate name form');
  input('Preset name', 'reference');
  await press('Save');
  await until(() => !!document.querySelector('.eq-error'), 'Duplicate preset error');
  require((await eq()).presets.length === 1, 'Duplicate does not overwrite');
  await press('Cancel');
  input('1k Hz equalizer band', '2.5');
  await until(async () => (await eq()).settings.bands[5] === 2.5, 'Recover from duplicate error');
  const headroom = document.querySelector<HTMLInputElement>('[aria-label="Automatic EQ headroom"]')!;
  headroom.checked = false;
  headroom.dispatchEvent(new Event('change', { bubbles: true }));
  await until(() => !!document.querySelector('.warning'), 'Manual clipping warning');
  headroom.checked = true;
  headroom.dispatchEvent(new Event('change', { bubbles: true }));
  await until(async () => (await eq()).settings.autoHeadroom, 'Auto headroom restored');
  checks.push('Save/recall/reset; duplicate rejection and recovery; manual clipping warning');
  document.querySelector<HTMLButtonElement>('[aria-label="Close equalizer"]')!.click();
  await until(() => !document.querySelector('.equalizer'), 'Close EQ');
  require(document.activeElement === trigger, 'Close restores trigger focus');
  await invoke('play_library', {
    request: {
      requestId: 1,
      filter: emptyFilter(),
      view: 'tracks',
      sort: 'path',
      descending: false,
      offset: 0,
      limit: 50,
      revision: null,
    },
    shuffle: false,
    startId: null,
  });
  await until(async () => (await player()).player.running, 'Real mpv playing');
  const playing = await player();
  trigger.click();
  await until(() => !!document.querySelector('.equalizer[open] .band-slider'), 'EQ during playback');
  for (let i = 0; i < 18; i++) input('250 Hz equalizer band', String(i / 10));
  await until(async () => (await eq()).settings.bands[3] === 1.7, 'Rapid changes settle to final gain');
  const after = await player();
  require(after.player.pid === playing.player.pid &&
    after.selectionId === playing.selectionId &&
    !after.player.paused, 'EQ preserves engine, queue and playback');
  // Playback shortcuts cannot escape the modal.
  document.querySelector<HTMLButtonElement>('[aria-label="Enable equalizer"]')!.focus();
  window.dispatchEvent(new KeyboardEvent('keydown', { key: ' ', code: 'Space', bubbles: true, cancelable: true }));
  await delay(150);
  require(!(await player()).player.paused, 'Modal blocks transport Space shortcut');
  document.querySelector<HTMLButtonElement>('[aria-label="Enable equalizer"]')!.click();
  await until(async () => !(await eq()).settings.enabled, 'Bypass works');
  require((await eq()).settings.bands[5] === 2.5, 'Bypass preserves curve');
  document.querySelector<HTMLButtonElement>('[aria-label="Enable equalizer"]')!.click();
  await until(async () => (await eq()).settings.enabled, 'EQ enabled again');
  document
    .querySelector('.equalizer')!
    .dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
  await until(() => !document.querySelector('.equalizer'), 'Escape closes EQ');
  require(document.activeElement === trigger, 'Escape restores focus');
  await invoke('library_transport', { action: { kind: 'next' } });
  await invoke('library_transport', { action: { kind: 'pause' } });
  require((await player()).equalizerEnabled, 'Track change retains EQ');
  const beforeInvalid = JSON.stringify((await eq()).settings);
  let rejected = false;
  try {
    await invoke('equalizer_action', {
      action: { kind: 'apply', settings: { ...(await eq()).settings, bands: [99, 0, 0, 0, 0, 0, 0, 0, 0, 0] } },
    });
  } catch {
    rejected = true;
  }
  require(rejected &&
    JSON.stringify((await eq()).settings) === beforeInvalid, 'Native gain validation preserves previous settings');
  checks.push(
    'Rapid live edits preserve engine/queue; bypass retains curve; modal shortcuts and Escape/focus; Next preserves EQ; malformed native settings rejected'
  );
  trigger.click();
  await until(() => !!document.querySelector('.equalizer[open] .band-slider'), 'Final EQ for captures');
  await invoke('library_transport', { action: { kind: 'next' } });
  await invoke('library_transport', { action: { kind: 'next' } });
  await invoke('library_transport', { action: { kind: 'pause' } });
  await until(
    () => document.querySelectorAll('.band-slider:disabled').length === 3,
    '8 kHz source disables only bands at/above Nyquist'
  );
  await invoke('library_transport', { action: { kind: 'previous' } });
  await invoke('library_transport', { action: { kind: 'previous' } });
  await invoke('library_transport', { action: { kind: 'pause' } });
  await until(
    () => document.querySelectorAll('.band-slider:disabled').length === 0,
    'Returning to 44.1 kHz restores high bands'
  );
  checks.push('Open modal refreshes source rate; low-rate bands disable and restore without losing gains');
  return { passed: true, checks, state: await eq(), playback: await player() };
}
