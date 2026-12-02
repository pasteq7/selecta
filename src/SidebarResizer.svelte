<script lang="ts">
  // Draggable / keyboard-operable splitter between the Browse sidebar and the collection.
  let {
    width = $bindable(),
    maximum = $bindable(),
    resizing = $bindable(),
  }: { width: number; maximum: number; resizing: boolean } = $props();

  const minimum = 160;

  function persist() {
    try {
      localStorage.setItem('selecta.sidebarWidth', String(width));
    } catch {}
  }

  function resize(node: HTMLElement) {
    const shell = node.parentElement!;
    let pointer: number | null = null;
    let origin = 0;
    let initial = 0;
    const measure = () => {
      maximum = Math.max(minimum, Math.min(440, shell.clientWidth - 280));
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
      origin = event.clientX;
      initial = Math.min(width, maximum);
      node.setPointerCapture(pointer);
      resizing = true;
    };
    const move = (event: PointerEvent) => {
      if (event.pointerId !== pointer) return;
      const scale = shell.getBoundingClientRect().width / shell.clientWidth;
      width = Math.round(Math.max(minimum, Math.min(maximum, initial + (event.clientX - origin) / scale)));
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
    let value = width;
    if (event.key === 'ArrowLeft') value -= 10;
    else if (event.key === 'ArrowRight') value += 10;
    else if (event.key === 'Home') value = minimum;
    else if (event.key === 'End') value = maximum;
    else return;
    event.preventDefault();
    width = Math.max(minimum, Math.min(maximum, value));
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
  aria-orientation="vertical"
  aria-valuemin={minimum}
  aria-valuemax={maximum}
  aria-valuenow={Math.min(width, maximum)}
  onkeydown={keyboard}
></div>
