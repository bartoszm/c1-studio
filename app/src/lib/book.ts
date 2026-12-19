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
/** The smallest a text frame is resized to, mm: a line of small words. */
export const MIN_TEXT_MM = 5;

/** A page's margins in fractions of the page, as seen on it: the left page has the outer
 *  margin on its left. As `Format::page_margins`. */
export function pageMargins(f: BookFormat, side: 0 | 1) {
  const { outer, inner, top, bottom } = f.margins;
  const [left, right] = side === 0 ? [outer, inner] : [inner, outer];
  return { left: left / f.width, right: right / f.width, top: top / f.height, bottom: bottom / f.height };
}

/** The lines a frame's edges snap to: the pages' edges and centres, the margins, and the
 *  edges of the other frames (`others`); and those its centre snaps to (`cxs`, `cys`): the
 *  pages' centres, the centres inside their margins, and the other frames' centres. */
export function snapLines(f: BookFormat, others: BookRect[]): { xs: number[]; ys: number[]; cxs: number[]; cys: number[] } {
  const xs = [0, 0.5, 1, 1.5, 2];
  const ys = [0, 0.5, 1];
  const cxs = [0.5, 1.5];
  const cys = [0.5];
  for (const side of [0, 1] as const) {
    const m = pageMargins(f, side);
    xs.push(side + m.left, side + 1 - m.right);
    ys.push(m.top, 1 - m.bottom);
    cxs.push(side + (m.left + 1 - m.right) / 2);
    if (side === 0) cys.push((m.top + 1 - m.bottom) / 2);
  }
  for (const r of others) {
    xs.push(r.x, r.x + r.w);
    ys.push(r.y, r.y + r.h);
    cxs.push(r.x + r.w / 2);
    cys.push(r.y + r.h / 2);
  }
  return { xs, ys, cxs, cys };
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

/** A guide drawn while snapped: a vertical line at x, or a horizontal one at y; or a gap
 *  between two frames as wide as another (`gap`: along which axis, from..to, at the other). */
export type Guide = { x: number } | { y: number } | { gap: "x" | "y"; from: number; to: number; at: number };

type Span = { v: number; d: number; guides: Guide[] };

/** One axis of a move: the start or the end edge snaps to a line, or the centre to a
 *  centre line, whichever is nearest; else the start goes to the grid. */
function snapSpan(start: number, size: number, lines: number[], centres: number[], tol: number, unit: number, axis: "x" | "y"): Span | { v: number; d: null; guides: Guide[] } {
  const line = (at: number): Guide => (axis === "x" ? { x: at } : { y: at });
  const a = nearest(start, lines, tol);
  const b = nearest(start + size, lines, tol);
  const c = nearest(start + size / 2, centres, tol);
  const best = [a && { v: a.at, d: a.d, guides: [line(a.at)] }, b && { v: b.at - size, d: b.d, guides: [line(b.at)] }, c && { v: c.at - size / 2, d: c.d, guides: [line(c.at)] }]
    .filter((s): s is Span => !!s)
    .sort((p, q) => p.d - q.d)[0];
  return best ?? { v: onGrid(start, unit), d: null, guides: [] };
}

/** Equal gaps along one axis: `r` (moved to `start`) between its neighbours on that axis
 *  (frames beside it, overlapping it across) with gaps alike, or one gap as wide as a gap
 *  between two other frames beside one another. */
function equalGap(start: number, r: BookRect, others: BookRect[], axis: "x" | "y", tol: number, least: number): Span | null {
  const [p, size, q, qs] = axis === "x" ? (["x", "w", "y", "h"] as const) : (["y", "h", "x", "w"] as const);
  const across = (o: BookRect) => o[q] < r[q] + r[qs] && r[q] < o[q] + o[qs];
  const row = others.filter(across);
  const end = start + r[size];
  const before = row.filter((o) => o[p] + o[size] <= start + tol).sort((m, n) => n[p] + n[size] - (m[p] + m[size]))[0];
  const after = row.filter((o) => o[p] >= end - tol).sort((m, n) => m[p] - n[p])[0];
  const at = r[q] + r[qs] / 2;
  const mark = (from: number, to: number): Guide => ({ gap: axis, from, to, at });
  const found: Span[] = [];
  if (before && after) {
    const v = (before[p] + before[size] + after[p] - r[size]) / 2;
    if (v - (before[p] + before[size]) > 0) found.push({ v, d: Math.abs(v - start), guides: [mark(before[p] + before[size], v), mark(v + r[size], after[p])] });
  }
  // The gaps between other frames side by side along this axis (next to one another, with
  // none between them), of `least` at least: frames butted together have none.
  const gaps: { g: number; from: number; to: number; at: number }[] = [];
  const between = (m: BookRect, n: BookRect) =>
    others.some((o) => o !== m && o !== n && o[p] >= m[p] + m[size] && o[p] + o[size] <= n[p] && o[q] < Math.min(m[q] + m[qs], n[q] + n[qs]) && Math.max(m[q], n[q]) < o[q] + o[qs]);
  for (const m of others)
    for (const n of others) {
      const g = n[p] - (m[p] + m[size]);
      const overlap = m[q] < n[q] + n[qs] && n[q] < m[q] + m[qs];
      if (m !== n && g >= least && overlap && !between(m, n)) gaps.push({ g, from: m[p] + m[size], to: n[p], at: Math.max(m[q], n[q]) + Math.min(m[q] + m[qs] - Math.max(m[q], n[q]), n[q] + n[qs] - Math.max(m[q], n[q])) / 2 });
    }
  for (const { g, from, to, at: gat } of gaps) {
    const other = { gap: axis, from, to, at: gat } as Guide;
    if (before) {
      const v = before[p] + before[size] + g;
      found.push({ v, d: Math.abs(v - start), guides: [mark(before[p] + before[size], v), other] });
    }
    if (after) {
      const v = after[p] - g - r[size];
      found.push({ v, d: Math.abs(v - start), guides: [mark(v + r[size], after[p]), other] });
    }
  }
  return found.filter((s) => s.d < tol).sort((m, n) => m.d - n.d)[0] ?? null;
}

/** One axis of a move, all its snaps: the nearest wins; equal gaps over the grid. */
function snapAxis(f: BookFormat, rect: BookRect, start: number, others: BookRect[], axis: "x" | "y", lines: ReturnType<typeof snapLines>) {
  const mm = axis === "x" ? f.width : f.height;
  const tol = SNAP_MM / mm;
  const size = axis === "x" ? rect.w : rect.h;
  const span = snapSpan(start, size, axis === "x" ? lines.xs : lines.ys, axis === "x" ? lines.cxs : lines.cys, tol, GRID_MM / mm, axis);
  const moving = axis === "x" ? { ...rect, x: start } : { ...rect, y: start };
  const gap = equalGap(start, moving, others, axis, tol, 0.5 / mm);
  if (gap && (span.d === null || gap.d < span.d)) return gap;
  return span;
}

/** `rect` moved by (dx, dy) (fractions of a page), snapped, and kept on the spread. */
export function moved(f: BookFormat, rect: BookRect, dx: number, dy: number, others: BookRect[]) {
  const lines = snapLines(f, others);
  // Across at the height it is dragged to; then down at the place across it snapped to.
  const x = snapAxis(f, { ...rect, y: rect.y + dy }, rect.x + dx, others, "x", lines);
  const y = snapAxis(f, { ...rect, x: x.v }, rect.y + dy, others, "y", lines);
  const guides: Guide[] = [...x.guides, ...y.guides];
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
 *  grid, and the frame stays `min` mm at least (`MIN_FRAME_MM`; a text, `MIN_TEXT_MM`). */
/** How far past the page's edges a frame can reach, in fractions of a page (as `within` in
 *  c1projects' book.rs). */
export const BLEED_KEPT = 0.02;

/** How far in from the trim a text should keep (mm): the cut may wander this much (as SAFE_MM in c1projects). */
export const SAFE_MM = 5;

/** Why a text's box `r` (spread fractions) is not safe from the cut: past its page's edge, or
 *  nearer to it than SAFE_MM; "" when it is. As `text_problems` in c1export-pdf says it. */
export function nearCut(r: BookRect, f: Pick<BookFormat, "width" | "height">): string {
  const side = r.x + r.w / 2 < 1 ? 0 : 1;
  const least = Math.min((r.x - side) * f.width, (side + 1 - r.x - r.w) * f.width, r.y * f.height, (1 - r.y - r.h) * f.height);
  if (least < -0.5) return "It reaches past the page's edge, where it is cut off";
  if (least < SAFE_MM - 0.5) return `It is ${Math.max(0, Math.round(least))} mm from the page's edge: keep texts ${SAFE_MM} mm in, the cut may wander`;
  return "";
}

export function resized(f: BookFormat, rect: BookRect, handle: Handle, dx: number, dy: number, others: BookRect[], min = MIN_FRAME_MM) {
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
  const minW = min / f.width;
  const minH = min / f.height;
  let [l, t, r, b] = [rect.x, rect.y, rect.x + rect.w, rect.y + rect.h];
  if (handle.includes("w")) l = Math.min(sx(l + dx), r - minW);
  if (handle.includes("e")) r = Math.max(sx(r + dx), l + minW);
  if (handle.includes("n")) t = Math.min(sy(t + dy), b - minH);
  if (handle.includes("s")) b = Math.max(sy(b + dy), t + minH);
  // A corner stops at the bleed's edge, as far as the book keeps a frame (else it would keep
  // the size and move the frame back in).
  [l, t, r, b] = [Math.max(l, -BLEED_KEPT), Math.max(t, -BLEED_KEPT), Math.min(r, 2 + BLEED_KEPT), Math.min(b, 1 + BLEED_KEPT)];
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
