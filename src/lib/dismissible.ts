// Native details disclosures retain normal keyboard semantics and dismiss like menus.
export function dismissible(node: HTMLDetailsElement) {
  function close() {
    node.open = false;
  }
  function pointer(event: PointerEvent) {
    if (node.open && event.target instanceof Node && !node.contains(event.target)) close();
  }
  function key(event: KeyboardEvent) {
    if (event.key === 'Escape' && node.open && !document.querySelector('dialog[open],.context-menu')) {
      event.preventDefault();
      event.stopImmediatePropagation();
      close();
      node.querySelector('summary')?.focus();
    }
  }
  function toggle() {
    if (node.open)
      document.querySelectorAll<HTMLDetailsElement>('details[data-menu]').forEach((other) => {
        if (other !== node) other.open = false;
      });
  }
  node.dataset.menu = '';
  document.addEventListener('pointerdown', pointer);
  document.addEventListener('keydown', key, true);
  node.addEventListener('toggle', toggle);
  return {
    destroy() {
      document.removeEventListener('pointerdown', pointer);
      document.removeEventListener('keydown', key, true);
      node.removeEventListener('toggle', toggle);
    },
  };
}
