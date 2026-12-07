// A book's spreads as the window edits them: where frames snap when moved or resized
// (the margins, the page centres, other frames, else a 5 mm grid), as in the prototype.
// Rects are in fractions of a page: x 0..2 across both pages, y 0..1 down.

import type { BookFormat, BookRect } from "./api";

/** The grid frames snap to where no line is near, mm. */
export const GRID_MM = 5;
/** How near a line pulls a frame's edge, mm. */
export const SNAP_MM = 2.5;
/** The smallest a frame is resized to, mm (the backend keeps 5 mm at least). */
export const MIN_FRAME_MM = 15;

/** A page's margins in fractions of the page, as seen on it: the left page has the outer
 *  margin on its left. As `Format::page_margins`. */
export function pageMargins(f: BookFormat, side: 0 | 1) {
  const { outer, inner, top, bottom } = f.margins;
  const [left, right] = side === 0 ? [outer, inner] : [inner, outer];
  return { left: left / f.width, right: right / f.width, top: top / f.height, bottom: bottom / f.height };
}

/** The lines a frame's edges snap to: the pages' edges and centres, the margins, and the
 *  edges of the other frames (`others`). */
export function snapLines(f: BookFormat, others: BookRect[]): { xs: number[]; ys: number[] } {
  const xs = [0, 0.5, 1, 1.5, 2];
  const ys = [0, 0.5, 1];
  for (const side of [0, 1] as const) {
    const m = pageMargins(f, side);
    xs.push(side + m.left, side + 1 - m.right);
    ys.push(m.top, 1 - m.bottom);
  }
  for (const r of others) {
    xs.push(r.x, r.x + r.w);
    ys.push(r.y, r.y + r.h);
  }
  return { xs, ys };
}

/** The line of `lines` nearest `v` within `tol`, and how far it is. */
export function nearest(v: number, lines: number[], tol: number): { at: number; d: number } | null {
  let best: { at: number; d: number } | null = null;
  for (const at of lines) {
    const d = Math.abs(at - v);
    if (d < tol && (!best || d < best.d)) best = { at, d };
  }
  return best;
}

const onGrid = (v: number, unit: number) => Math.round(v / unit) * unit;

/** A guide drawn while snapped: a vertical line at x, or a horizontal one at y. */
export type Guide = { x: number } | { y: number };

/** One axis of a move: the start or the end edge snaps, whichever is nearer a line; else
 *  the start goes to the grid. */
function snapSpan(start: number, size: number, lines: number[], tol: number, unit: number) {
  const a = nearest(start, lines, tol);
  const b = nearest(start + size, lines, tol);
  if (a && (!b || a.d <= b.d)) return { v: a.at, line: a.at };
  if (b) return { v: b.at - size, line: b.at };
  return { v: onGrid(start, unit), line: null };
}

/** `rect` moved by (dx, dy) (fractions of a page), snapped, and kept on the spread. */
export function moved(f: BookFormat, rect: BookRect, dx: number, dy: number, others: BookRect[]) {
  const lines = snapLines(f, others);
  const guides: Guide[] = [];
  const x = snapSpan(rect.x + dx, rect.w, lines.xs, SNAP_MM / f.width, GRID_MM / f.width);
  const y = snapSpan(rect.y + dy, rect.h, lines.ys, SNAP_MM / f.height, GRID_MM / f.height);
  if (x.line !== null) guides.push({ x: x.line });
  if (y.line !== null) guides.push({ y: y.line });
  const out = {
    x: Math.max(-0.02, Math.min(2.02 - rect.w, x.v)),
    y: Math.max(-0.02, Math.min(1.02 - rect.h, y.v)),
    w: rect.w,
    h: rect.h,
  };
  return { rect: out, guides };
}

/** Which edges a resize handle moves: n, s, e, w, or a corner (ne, nw, se, sw). */
export type Handle = "n" | "s" | "e" | "w" | "ne" | "nw" | "se" | "sw";

/** `rect` resized by dragging `handle` by (dx, dy): each edge moved snaps to a line or the
 *  grid, and the frame stays `MIN_FRAME_MM` at least. */
export function resized(f: BookFormat, rect: BookRect, handle: Handle, dx: number, dy: number, others: BookRect[]) {
  const lines = snapLines(f, others);
  const guides: Guide[] = [];
  const sx = (v: number) => {
    const s = nearest(v, lines.xs, SNAP_MM / f.width);
    if (s) guides.push({ x: s.at });
    return s ? s.at : onGrid(v, GRID_MM / f.width);
  };
  const sy = (v: number) => {
    const s = nearest(v, lines.ys, SNAP_MM / f.height);
    if (s) guides.push({ y: s.at });
    return s ? s.at : onGrid(v, GRID_MM / f.height);
  };
  const minW = MIN_FRAME_MM / f.width;
  const minH = MIN_FRAME_MM / f.height;
  let [l, t, r, b] = [rect.x, rect.y, rect.x + rect.w, rect.y + rect.h];
  if (handle.includes("w")) l = Math.min(sx(l + dx), r - minW);
  if (handle.includes("e")) r = Math.max(sx(r + dx), l + minW);
  if (handle.includes("n")) t = Math.min(sy(t + dy), b - minH);
  if (handle.includes("s")) b = Math.max(sy(b + dy), t + minH);
  return { rect: { x: l, y: t, w: r - l, h: b - t }, guides };
}

/** A frame's size in mm. */
export const frameMm = (f: BookFormat, r: BookRect) => ({ w: r.w * f.width, h: r.h * f.height });

/** A frame's shape: width / height, as the crop math takes it. */
export const frameShape = (f: BookFormat, r: BookRect) => (r.w * f.width) / (r.h * f.height);

/** Why a pinned spread wants looking at, in words. */
export function reviewText(why: "marked" | "missing" | "moved"): string {
  switch (why) {
    case "marked":
      return "the format changed since it was arranged";
    case "missing":
      return "a photo on it is no longer in the sequence";
    case "moved":
      return "its photos are no longer together in the sequence";
  }
}

/** Below this many pixels per inch a photo prints soft. */
export const SOFT_PPI = 200;
