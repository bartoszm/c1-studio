// A Svelte action: zoom and pan of a photo in one pane, as Compare does it. The wheel zooms
// about the pointer, a drag pans, a double-click goes to 1:1 about the point and back, a
// click without moving is passed on. Views are in fractions of the pane (see compare.ts),
// so they hold through any change of its size. The book's and the walls' frames crop with it.

import { DRAG_SLOP, FIT, dragPan, oneToOne, wheelZoom, zoomAt, type View } from "./compare";

export type PanZoom = {
  /** The view now. */
  view: () => View;
  /** A new view; called at most once a frame. */
  set: (v: View) => void;
  /** The photo's size in pixels, for 1:1 on a double-click (2× without it). */
  natural?: () => [number, number] | undefined;
  /** A press let go without moving. */
  onclick?: (e: PointerEvent) => void;
};

export function panzoom(node: HTMLElement, opts: PanZoom) {
  let live = opts.view();
  let frame = 0;
  // The owner's view, unless a newer one is still waiting for the next frame to reach it.
  const now = () => (frame ? live : opts.view());
  const set = (v: View) => {
    live = v;
    frame ||= requestAnimationFrame(() => {
      frame = 0;
      opts.set(live);
    });
  };
  const wheel = (e: WheelEvent) => {
    if (!e.deltaY) return;
    e.preventDefault();
    set(wheelZoom(now(), e.deltaY, e.clientX, e.clientY, node.getBoundingClientRect()));
  };
  let drag: { id: number; x: number; y: number; moved: boolean; r: DOMRect } | null = null;
  const down = (e: PointerEvent) => {
    if (drag || e.button !== 0) return;
    node.setPointerCapture(e.pointerId);
    live = now();
    drag = { id: e.pointerId, x: e.clientX, y: e.clientY, moved: false, r: node.getBoundingClientRect() };
  };
  const move = (e: PointerEvent) => {
    if (!drag || e.pointerId !== drag.id) return;
    const dx = e.clientX - drag.x;
    const dy = e.clientY - drag.y;
    if (!drag.moved && Math.hypot(dx, dy) < DRAG_SLOP) return;
    drag.moved = true;
    drag.x = e.clientX;
    drag.y = e.clientY;
    set(dragPan(live, dx, dy, drag.r));
  };
  const up = (e: PointerEvent) => {
    if (!drag || e.pointerId !== drag.id) return;
    const was = drag;
    drag = null;
    if (!was.moved) opts.onclick?.(e);
  };
  const cancel = (e: PointerEvent) => {
    if (drag?.id === e.pointerId) drag = null;
  };
  const dbl = (e: MouseEvent) => {
    live = now();
    if (live.s > 1) return set(FIT);
    const r = node.getBoundingClientRect();
    const [nw, nh] = opts.natural?.() ?? [0, 0];
    const s = oneToOne(nw, nh, r.width, r.height, window.devicePixelRatio || 1);
    set(zoomAt(live, s, (e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height, 1, 1));
  };
  node.addEventListener("wheel", wheel, { passive: false });
  node.addEventListener("pointerdown", down);
  node.addEventListener("pointermove", move);
  node.addEventListener("pointerup", up);
  node.addEventListener("pointercancel", cancel);
  node.addEventListener("dblclick", dbl);
  return {
    update(next: PanZoom) {
      opts = next;
    },
    destroy() {
      cancelAnimationFrame(frame);
      node.removeEventListener("wheel", wheel);
      node.removeEventListener("pointerdown", down);
      node.removeEventListener("pointermove", move);
      node.removeEventListener("pointerup", up);
      node.removeEventListener("pointercancel", cancel);
      node.removeEventListener("dblclick", dbl);
    },
  };
}
