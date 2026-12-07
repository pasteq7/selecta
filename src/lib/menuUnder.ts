/**
 * Opens the app's menu for a clickable name (an element with data-side, such as an artist) just under it,
 * the same menu its right-click shows. Works from a mouse click or Enter / Space.
 */
export function menuUnder(e: MouseEvent & { currentTarget: EventTarget & HTMLElement }) {
  const b = e.currentTarget.getBoundingClientRect();
  e.currentTarget.dispatchEvent(
    new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: b.left, clientY: b.bottom + 4 })
  );
}
