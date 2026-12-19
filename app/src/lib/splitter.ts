// The height of the strip of photos under the map and the analysis, which the user drags.

export const STRIP_DEFAULT = 190;
export const STRIP_MIN = 80;
/** The map (or the charts) keeps at least this much. */
const ROOM_MIN = 280;

/** `px` kept between the least a strip can be and what leaves the map its room. */
export function clampStrip(px: number, pane: number): number {
  if (!Number.isFinite(px)) return STRIP_DEFAULT;
  const most = Math.max(STRIP_MIN, pane - ROOM_MIN);
  return Math.round(Math.min(most, Math.max(STRIP_MIN, px)));
}

/** The strip's height after dragging the handle from `startY` to `y` (up makes it taller). */
export const dragged = (start: number, startY: number, y: number, pane: number) =>
  clampStrip(start + (startY - y), pane);

/** A stored height back, or the default for anything that is not one. */
export function storedStrip(text: string | null): number {
  const n = Number(text);
  return text !== null && Number.isFinite(n) && n >= STRIP_MIN ? Math.round(n) : STRIP_DEFAULT;
}

// The pool docked beside a project's sequence: its width, which the user drags, and how many
// tiles it shows per row.

export const POOL_DEFAULT = 268;
export const POOL_MIN = 200;
const POOL_CAP = 900;
/** The sequence (or the book) keeps at least this much. */
const BOARD_MIN = 360;

/** `px` kept between the least a pool can be and what leaves the sequence its room. */
export function clampPool(px: number, pane: number): number {
  if (!Number.isFinite(px)) return POOL_DEFAULT;
  const most = Math.max(POOL_MIN, Math.min(POOL_CAP, pane - BOARD_MIN));
  return Math.round(Math.min(most, Math.max(POOL_MIN, px)));
}

/** A stored width back, or the default for anything that is not one. */
export function storedPool(text: string | null): number {
  const n = Number(text);
  return text !== null && Number.isFinite(n) && n >= POOL_MIN ? Math.min(POOL_CAP, Math.round(n)) : POOL_DEFAULT;
}

export const POOL_COLS_DEFAULT = 3;
/** More than this per row and the photos are too small to tell apart. */
export const POOL_COLS_MAX = 5;

/** A count of tiles per row (typed in, or stored) within 1..`POOL_COLS_MAX`; the default for
 *  anything that is not a number. */
export function poolCols(text: string | null): number {
  const n = text === null || text.trim() === "" ? NaN : Number(text);
  return Number.isFinite(n) ? Math.max(1, Math.min(POOL_COLS_MAX, Math.round(n))) : POOL_COLS_DEFAULT;
}
