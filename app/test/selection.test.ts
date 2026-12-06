import { test } from "node:test";
import assert from "node:assert/strict";
import { inOrder, pickAt, rangeOf } from "../src/lib/selection";

const rows = [10, 11, 12, 13, 14];
const at = (k: number) => rows[k];

test("a click picks the item alone and anchors there", () => {
  const s = new Set([11, 12]);
  assert.equal(pickAt(s, 0, 3, at), 3);
  assert.deepEqual([...s], [13]);
});

test("Ctrl toggles, and picks the focused item first when nothing is picked", () => {
  const s = new Set<number>();
  assert.equal(pickAt(s, null, 2, at, { add: true, range: false }, 10), 2);
  assert.deepEqual([...s].sort(), [10, 12]);
  pickAt(s, 2, 2, at, { add: true, range: false }, 10);
  assert.deepEqual([...s], [10]);
});

test("Shift picks the range from the anchor, which stays", () => {
  const s = new Set([10]);
  assert.equal(pickAt(s, 3, 1, at, { add: false, range: true }), 3);
  assert.deepEqual([...s].sort(), [11, 12, 13]);
  // Ctrl+Shift adds the range to what is picked.
  const t = new Set([10]);
  pickAt(t, 3, 4, at, { add: true, range: true });
  assert.deepEqual([...t].sort(), [10, 13, 14]);
});

test("Shift with no anchor is a plain click; positions with nothing are skipped", () => {
  const s = new Set([10]);
  assert.equal(pickAt(s, null, 1, at, { add: false, range: true }), 1);
  assert.deepEqual([...s], [11]);
  const u = new Set<number>();
  pickAt(u, 3, 9, at, { add: false, range: true });
  assert.deepEqual([...u].sort(), [13, 14]);
  const v = new Set([10]);
  assert.equal(pickAt(v, 0, 9, at), 9);
  assert.deepEqual([...v], []);
});

test("rangeOf and inOrder", () => {
  assert.deepEqual(rangeOf(5, 2), [2, 5]);
  assert.deepEqual(rangeOf(2, 5), [2, 5]);
  assert.deepEqual(inOrder(["a", "b", "c", "d"], new Set(["d", "b"])), ["b", "d"]);
});
