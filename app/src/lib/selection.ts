// Picking items in an ordered list by click: one, Ctrl to add or remove, Shift for a
// range from the last click. Used by the photo grid and the project storyboard.

/** How a click picks: `add` (Ctrl) keeps what is picked, `range` (Shift) takes everything
 *  from the anchor to the click. */
export type PickHow = { add: boolean; range: boolean };

/** The positions from `anchor` to `i`, lowest first, both included. */
export function rangeOf(anchor: number, i: number): [number, number] {
  return anchor < i ? [anchor, i] : [i, anchor];
}

/**
 * Picks the item at position `i` into `picked` and returns the new anchor.
 * - A range (with an anchor) adds every item from the anchor to `i`; without `add` it
 *   replaces what was picked. The anchor stays, so the next Shift-click starts there too.
 * - `add` alone toggles the item. With nothing picked yet, `focus` (the item shown
 *   focused) is picked first, so Ctrl-click on a second item picks both.
 * - A plain click picks the item alone.
 * `at` gives the item at a position; positions it has nothing for are skipped.
 */
export function pickAt<T>(picked: Set<T>, anchor: number | null, i: number, at: (k: number) => T | undefined, how?: PickHow, focus?: T): number | null {
  const item = at(i);
  if (how?.range && anchor !== null) {
    const [lo, hi] = rangeOf(anchor, i);
    if (!how.add) picked.clear();
    for (let k = lo; k <= hi; k++) {
      const x = at(k);
      if (x !== undefined) picked.add(x);
    }
    return anchor;
  }
  if (how?.add && item !== undefined) {
    if (picked.size === 0 && focus !== undefined) picked.add(focus);
    if (picked.has(item)) picked.delete(item);
    else picked.add(item);
    return i;
  }
  picked.clear();
  if (item !== undefined) picked.add(item);
  return i;
}

/** The picked items in list order (a drag carries them so, whatever order they were
 *  clicked in). */
export function inOrder<T>(list: readonly T[], picked: ReadonlySet<T>): T[] {
  return list.filter((x) => picked.has(x));
}
