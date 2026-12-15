<script lang="ts">
  import type { SidebarPosition } from './lib/library/store.svelte';
  // Draggable / keyboard-operable splitter between the Browse sidebar and the collection. Beside the collection it
  // sets the sidebar's width in pixels; above or below it, the bar's height in whole rows.
  let {
    position,
    value = $bindable(),
    maximum = $bindable(),
    resizing = $bindable(),
    minimum,
    limit,
    unit = 1,
    step,
    key,
    text,
  }: {
    position: SidebarPosition;
    value: number;
    maximum: number;
    resizing: boolean;
    minimum: number;
    /** The most the shell has room for, at its current size. */
    limit: (shell: HTMLElement) => number;
    /** Pixels the edge moves per 1 of the value. */
    unit?: number;
    /** How much one arrow key press changes the value. */
    step: number;
    /** localStorage key the value is kept under. */
    key: string;
    /** The value in words, for screen readers. */
    text?: (value: number) => string;
  } = $props();

  const row = $derived(position === 'top' || position === 'bottom');
  // On the right and at the bottom the sidebar grows towards the start of the axis.
  const direction = $derived(position === 'right' || position === 'bottom' ? -1 : 1);
  const clamp = (next: number) => Math.round(Math.max(minimum, Math.min(maximum, next)));

  function persist() {
    try {
      localStorage.setItem(key, String(value));
    } catch {}
  }

  function resize(node: HTMLElement) {
    const shell = node.parentElement!;
    let pointer: number | null = null;
    let origin = 0;
    let initial = 0;
    const along = (event: PointerEvent) => (row ? event.clientY : event.clientX);
    const measure = () => {
      maximum = Math.max(minimum, limit(shell));
    };
    const observer = new ResizeObserver(measure);
    observer.observe(shell);
    measure();
    const finish = (event: PointerEvent) => {
      if (event.pointerId !== pointer) return;
      pointer = null;
      resizing = false;
      persist();
    };
    const down = (event: PointerEvent) => {
      if (event.button !== 0) return;
      event.preventDefault();
      pointer = event.pointerId;
      origin = along(event);
      initial = Math.min(value, maximum);
      node.setPointerCapture(pointer);
      resizing = true;
    };
    const move = (event: PointerEvent) => {
      if (event.pointerId !== pointer) return;
      const scale = shell.getBoundingClientRect().width / shell.clientWidth;
      value = clamp(initial + ((along(event) - origin) / scale / unit) * direction);
    };
    node.addEventListener('pointerdown', down);
    node.addEventListener('pointermove', move);
    node.addEventListener('pointerup', finish);
    node.addEventListener('lostpointercapture', finish);
    node.addEventListener('pointercancel', finish);
    return {
      destroy() {
        observer.disconnect();
        node.removeEventListener('pointerdown', down);
        node.removeEventListener('pointermove', move);
        node.removeEventListener('pointerup', finish);
        node.removeEventListener('lostpointercapture', finish);
        node.removeEventListener('pointercancel', finish);
        resizing = false;
      },
    };
  }

  function keyboard(event: KeyboardEvent) {
    const [back, forward] = row ? ['ArrowUp', 'ArrowDown'] : ['ArrowLeft', 'ArrowRight'];
    let next = Math.min(value, maximum);
    if (event.key === back) next -= step * direction;
    else if (event.key === forward) next += step * direction;
    else if (event.key === 'Home') next = minimum;
    else if (event.key === 'End') next = maximum;
    else return;
    event.preventDefault();
    value = clamp(next);
    persist();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (WAI-ARIA focusable window splitter with arrow-key resizing.) -->
<div
  use:resize
  class="sidebar-resizer"
  role="separator"
  tabindex="0"
  aria-label="Resize Browse sidebar"
  aria-orientation={row ? 'horizontal' : 'vertical'}
  aria-valuemin={minimum}
  aria-valuemax={maximum}
  aria-valuenow={Math.min(value, maximum)}
  aria-valuetext={text?.(Math.min(value, maximum))}
  onkeydown={keyboard}
></div>
