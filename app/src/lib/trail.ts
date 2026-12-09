// A book tab's own Ctrl+Z and Ctrl+Y: the changes made from the tab, each the story's, the
// book's, or both at once (a strip drop that moved slots in the story and dropped the
// book's own moves of them). A step moves between `done` and `undone` only as far as its
// changes were really undone or redone: an undo refused (another change on its way, nothing
// left) leaves the trail as it was, so it never drifts from the histories it walks.

export type Kind = "story" | "book";
export type Step = readonly Kind[];
export type Trail = { done: readonly Step[]; undone: readonly Step[] };

export const EMPTY: Trail = { done: [], undone: [] };
/** Steps kept: older ones are left to the histories themselves. */
const KEPT = 100;

/** A change made from the tab: a step of its own, or (`join`) part of the last one. Nothing
 *  is left to redo after it. */
export function record(t: Trail, kind: Kind, join = false): Trail {
  const last = t.done.at(-1);
  if (join && last) return { done: [...t.done.slice(0, -1), [...last, kind]], undone: [] };
  return { done: [...t.done, [kind]].slice(-KEPT), undone: [] };
}

/** Undoes (`back`) or redoes `step`: `run` on its changes, the last first when undoing, up to
 *  the first that does nothing. How many it did. */
export async function replay(step: Step, back: boolean, run: (kind: Kind) => Promise<boolean>): Promise<number> {
  let n = 0;
  for (const kind of back ? [...step].reverse() : step) {
    if (!(await run(kind))) break;
    n++;
  }
  return n;
}

/** The trail after `n` changes of `step` were undone (`back`) or redone: those go over to
 *  the other side, the rest stay where the step was. A step no longer there (the trail was
 *  cleared meanwhile) moves nothing. */
export function moved(t: Trail, step: Step, n: number, back: boolean): Trail {
  const from = back ? t.done : t.undone;
  const at = from.lastIndexOf(step);
  if (n <= 0 || at < 0) return t;
  // Undone: the last `n` changes; redone: the first `n`.
  const going = back ? step.slice(step.length - n) : step.slice(0, n);
  const staying = back ? step.slice(0, step.length - n) : step.slice(n);
  const left = [...from.slice(0, at), ...(staying.length ? [staying] : []), ...from.slice(at + 1)];
  return back ? { done: left, undone: [...t.undone, going] } : { done: [...t.done, going], undone: left };
}
