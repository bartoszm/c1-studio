// A Svelte action that keeps a menu in the window.

import { fitMenu } from "./menu";

/** Puts a menu at `at` (the click), moved as far left or up as it needs to stay in the
 *  window, again whenever it changes size (a finder opening in it). */
export function fitted(node: HTMLElement, at: { x: number; y: number }) {
  const place = () => {
    const { width, height } = node.getBoundingClientRect();
    const { left, top } = fitMenu(at, { width, height }, { width: window.innerWidth, height: window.innerHeight });
    node.style.left = `${left}px`;
    node.style.top = `${top}px`;
  };
  place();
  const watch = new ResizeObserver(place);
  watch.observe(node);
  return {
    update(next: { x: number; y: number }) {
      at = next;
      place();
    },
    destroy: () => watch.disconnect(),
  };
}
