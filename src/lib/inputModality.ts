// Chromium draws a :focus-visible ring on the last clicked control as soon as any key is pressed
// (Space to play, a shortcut, Alt+Tab back), so rings popped up on random buttons. Track how the
// user is actually moving around: a pointer press hides rings, a navigation key brings them back.
// base.css reads `data-input` on <html>.
const NAVIGATION = new Set(['Tab', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Home', 'End']);

export function trackInputModality(root: HTMLElement = document.documentElement) {
  const set = (mode: 'pointer' | 'keyboard') => {
    if (root.dataset.input !== mode) root.dataset.input = mode;
  };
  // Start quiet: focus restored at launch should not ring until the keyboard is used.
  set('pointer');
  window.addEventListener('pointerdown', () => set('pointer'), true);
  window.addEventListener(
    'keydown',
    (e) => {
      if (NAVIGATION.has(e.key) && !e.altKey && !e.ctrlKey && !e.metaKey) set('keyboard');
    },
    true
  );
}
