// Reordering a list by drag and drop, or by keys: where a drop lands and what the list
// becomes. Positions are insertion points: 0 is before the first item, `length` after the
// last. Used by the sidebar sections in Settings and the project storyboard.

export type Side = "before" | "after" | "onto";
type Rect = { left: number; top: number; width: number; height: number };

/**
 * Where a drop at (`x`, `y`) lands on an item laid out in `r`: before or after it by the
 * half the pointer is in, along `axis` (`y` for a list, `x` for tiles in a row). With
 * `onto`, the middle part of that width (0.4 = 40%) drops onto the item instead.
 */
export function dropSide(r: Rect, x: number, y: number, axis?: "x" | "y"): Exclude<Side, "onto">;
export function dropSide(r: Rect, x: number, y: number, axis: "x" | "y", onto: number): Side;
export function dropSide(r: Rect, x: number, y: number, axis: "x" | "y" = "y", onto = 0): Side {
  const f = axis === "x" ? (x - r.left) / (r.width || 1) : (y - r.top) / (r.height || 1);
  if (onto > 0 && f >= (1 - onto) / 2 && f <= (1 + onto) / 2) return "onto";
  // The exact middle is before, as the sidebar's list always had it.
  return f <= 0.5 ? "before" : "after";
}

/** An item's box, as `getBoundingClientRect` gives it (or relative to its list). */
export type Box = { left: number; top: number; right: number; bottom: number };

/**
 * Where a drop at (`x`, `y`) lands among items laid out in rows that wrap (tiles): beside
 * the nearest item of the row the pointer is in, or of the nearest row when it is between
 * rows, before it when the pointer is left of its middle, else after it. A pointer in the
 * gap between two items lands between them, not past the list's end. `i` indexes `boxes`;
 * null when there are none.
 */
export function nearestGap(boxes: readonly Box[], x: number, y: number): { i: number; side: "before" | "after" } | null {
  if (!boxes.length) return null;
  const away = (b: Box) => (y < b.top ? b.top - y : y > b.bottom ? y - b.bottom : 0);
  const least = Math.min(...boxes.map(away));
  const row = boxes
    .map((b, i) => ({ b, i }))
    .filter(({ b }) => away(b) <= least + 1)
    .sort((a, z) => a.b.left - z.b.left);
  for (const { b, i } of row) if (x < (b.left + b.right) / 2) return { i, side: "before" };
  return { i: row[row.length - 1].i, side: "after" };
}

/** Whether (`x`, `y`) is in the middle `zone` (0.22 = 22%) of the box's width, and inside
 *  the box: where holding a drag still stacks onto the item instead of beside it. */
export function inCentre(b: Box, x: number, y: number, zone: number): boolean {
  if (y < b.top || y > b.bottom || x < b.left || x > b.right) return false;
  const f = (x - b.left) / (b.right - b.left || 1);
  return Math.abs(f - 0.5) <= zone / 2;
}

/** The insertion point a drop beside the item at `i` stands for. */
export const insertionAt = (i: number, side: Exclude<Side, "onto">): number => (side === "after" ? i + 1 : i);

/** Whether moving the items at `from` to insertion point `to` leaves the list as it is:
 *  the point is inside or at either edge of one contiguous block of them. */
export function changesNothing(from: readonly number[], to: number): boolean {
  if (!from.length) return true;
  const s = [...from].sort((a, b) => a - b);
  for (let k = 1; k < s.length; k++) if (s[k] !== s[k - 1] + 1) return false;
  return to >= s[0] && to <= s[s.length - 1] + 1;
}

/**
 * The list with the items at positions `from` moved, in their list order, to insertion
 * point `to` (a point in the list as it was, before they were taken out).
 */
export function moveMany<T>(list: readonly T[], from: readonly number[], to: number): T[] {
  const take = new Set(from.filter((i) => i >= 0 && i < list.length));
  if (!take.size) return [...list];
  const moved = list.filter((_, i) => take.has(i));
  const rest = list.filter((_, i) => !take.has(i));
  // The point counts the items before it; those taken out no longer do.
  let at = Math.max(0, Math.min(list.length, to));
  for (const i of take) if (i < to) at--;
  rest.splice(Math.max(0, Math.min(rest.length, at)), 0, ...moved);
  return rest;
}

/** The list with the item at `from` moved one step (`-1` up or left, `1` down or right),
 *  or as it is at either end. The keyboard's way to do what a drag does. */
export function step<T>(list: readonly T[], from: number, dir: -1 | 1): T[] {
  const to = from + dir;
  if (from < 0 || from >= list.length || to < 0 || to >= list.length) return [...list];
  return moveMany(list, [from], dir > 0 ? to + 1 : to);
}
