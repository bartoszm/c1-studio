import { test } from "node:test";
import assert from "node:assert/strict";
import { changesNothing, dropSide, inCentre, insertionAt, moveMany, nearestGap, step } from "../src/lib/reorder";

const r = { left: 100, top: 10, width: 100, height: 40 };

// Two rows of tiles 100 wide with gaps of 10: 0 1 2 / 3 4.
const tiles = [0, 1, 2, 3, 4].map((i) => {
  const left = (i % 3) * 110;
  const top = Math.floor(i / 3) * 130;
  return { left, top, right: left + 100, bottom: top + 120 };
});

test("nearestGap: the gap between two tiles lands between them, not at the end", () => {
  // In the gap between 1 and 2 (x 210..220), on their row.
  assert.deepEqual(nearestGap(tiles, 215, 60), { i: 2, side: "before" });
  // On tile 2's left edge, and on its right half.
  assert.deepEqual(nearestGap(tiles, 222, 60), { i: 2, side: "before" });
  assert.deepEqual(nearestGap(tiles, 300, 60), { i: 2, side: "after" });
  // Right of the last tile of a row, and past the last tile of all.
  assert.deepEqual(nearestGap(tiles, 400, 60), { i: 2, side: "after" });
  assert.deepEqual(nearestGap(tiles, 300, 190), { i: 4, side: "after" });
  // Between the rows (y 120..130): the nearer row.
  assert.deepEqual(nearestGap(tiles, 5, 124), { i: 0, side: "before" });
  assert.deepEqual(nearestGap(tiles, 5, 127), { i: 3, side: "before" });
  assert.equal(nearestGap([], 0, 0), null);
});

test("inCentre: only the narrow middle of the tile, inside it", () => {
  const b = tiles[0];
  assert.ok(inCentre(b, 50, 60, 0.22));
  assert.ok(inCentre(b, 60, 60, 0.22));
  assert.ok(!inCentre(b, 62, 60, 0.22));
  assert.ok(!inCentre(b, 35, 60, 0.22));
  assert.ok(!inCentre(b, 50, 125, 0.22));
});

test("dropSide: the half the pointer is in, along the axis", () => {
  assert.equal(dropSide(r, 0, 20), "before");
  assert.equal(dropSide(r, 0, 35), "after");
  assert.equal(dropSide(r, 120, 0, "x"), "before");
  assert.equal(dropSide(r, 180, 0, "x"), "after");
});

test("dropSide: the middle part drops onto the item when asked", () => {
  assert.equal(dropSide(r, 150, 0, "x", 0.4), "onto");
  assert.equal(dropSide(r, 125, 0, "x", 0.4), "before");
  assert.equal(dropSide(r, 175, 0, "x", 0.4), "after");
  assert.equal(dropSide(r, 150, 0, "x"), "before");
  assert.equal(dropSide(r, 151, 0, "x"), "after");
});

test("insertionAt", () => {
  assert.equal(insertionAt(3, "before"), 3);
  assert.equal(insertionAt(3, "after"), 4);
});

test("moveMany: one item, to any insertion point", () => {
  const l = ["a", "b", "c", "d"];
  assert.deepEqual(moveMany(l, [0], 3), ["b", "c", "a", "d"]);
  assert.deepEqual(moveMany(l, [0], 4), ["b", "c", "d", "a"]);
  assert.deepEqual(moveMany(l, [3], 0), ["d", "a", "b", "c"]);
  assert.deepEqual(moveMany(l, [1], 1), l);
  assert.deepEqual(moveMany(l, [1], 2), l);
  assert.deepEqual(moveMany(l, [1], 99), ["a", "c", "d", "b"]);
  assert.deepEqual(moveMany(l, [9], 0), l);
});

test("moveMany: several items keep their list order, whatever order they come in", () => {
  const l = ["a", "b", "c", "d", "e"];
  assert.deepEqual(moveMany(l, [3, 0], 2), ["b", "a", "d", "c", "e"]);
  assert.deepEqual(moveMany(l, [1, 3], 5), ["a", "c", "e", "b", "d"]);
  assert.deepEqual(moveMany(l, [4, 2], 0), ["c", "e", "a", "b", "d"]);
});

test("moveMany never loses or repeats an item, over many random moves", () => {
  let l = Array.from({ length: 40 }, (_, i) => i);
  let seed = 7;
  const rnd = (n: number) => ((seed = (seed * 1103515245 + 12345) % 2147483648) % n);
  for (let k = 0; k < 5000; k++) {
    const from = [...new Set(Array.from({ length: 1 + rnd(4) }, () => rnd(l.length)))];
    l = moveMany(l, from, rnd(l.length + 1));
  }
  assert.deepEqual([...l].sort((a, b) => a - b), Array.from({ length: 40 }, (_, i) => i));
});

test("changesNothing: a drop inside or at the edge of the moved block", () => {
  assert.ok(changesNothing([2], 2));
  assert.ok(changesNothing([2], 3));
  assert.ok(!changesNothing([2], 4));
  assert.ok(changesNothing([2, 3], 3));
  assert.ok(!changesNothing([1, 3], 2));
  assert.ok(changesNothing([], 5));
});

test("step: one place up or down, nothing at the ends", () => {
  assert.deepEqual(step(["a", "b", "c"], 0, 1), ["b", "a", "c"]);
  assert.deepEqual(step(["a", "b", "c"], 2, -1), ["a", "c", "b"]);
  assert.deepEqual(step(["a", "b", "c"], 0, -1), ["a", "b", "c"]);
  assert.deepEqual(step(["a", "b", "c"], 2, 1), ["a", "b", "c"]);
});
