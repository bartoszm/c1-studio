import { test } from "node:test";
import assert from "node:assert/strict";
import { POOL_DEFAULT, STRIP_DEFAULT, clampPool, clampStrip, dragged, poolCols, storedPool, storedStrip } from "../src/lib/splitter";

test("the strip stays between its least and what leaves the map room", () => {
  assert.equal(clampStrip(10, 900), 80);
  assert.equal(clampStrip(500, 900), 500);
  assert.equal(clampStrip(850, 900), 620);
  assert.equal(clampStrip(Number.NaN, 900), STRIP_DEFAULT);
  // A pane too small for both: the least wins.
  assert.equal(clampStrip(300, 250), 80);
});

test("dragging up makes the strip taller, down shorter", () => {
  assert.equal(dragged(190, 600, 500, 900), 290);
  assert.equal(dragged(190, 600, 700, 900), 90);
  assert.equal(dragged(190, 600, 0, 900), 620);
});

test("a stored height is used only when it is one", () => {
  assert.equal(storedStrip("320"), 320);
  assert.equal(storedStrip("5"), STRIP_DEFAULT);
  assert.equal(storedStrip("junk"), STRIP_DEFAULT);
  assert.equal(storedStrip(null), STRIP_DEFAULT);
});

test("the pool stays between its least and what leaves the sequence room", () => {
  assert.equal(clampPool(10, 1400), 200);
  assert.equal(clampPool(500, 1400), 500);
  assert.equal(clampPool(1200, 1400), 900);
  assert.equal(clampPool(800, 1000), 640);
  assert.equal(clampPool(Number.NaN, 1400), POOL_DEFAULT);
  // A pane too small for both: the least wins.
  assert.equal(clampPool(400, 300), 200);
});

test("a stored pool width is used only when it is one", () => {
  assert.equal(storedPool("420"), 420);
  assert.equal(storedPool("5000"), 900);
  assert.equal(storedPool("50"), POOL_DEFAULT);
  assert.equal(storedPool("junk"), POOL_DEFAULT);
  assert.equal(storedPool(null), POOL_DEFAULT);
});

test("the pool shows one to five tiles per row", () => {
  assert.equal(poolCols("2"), 2);
  assert.equal(poolCols("0"), 1);
  assert.equal(poolCols("9"), 5);
  assert.equal(poolCols(""), 3);
  assert.equal(poolCols("junk"), 3);
  assert.equal(poolCols(null), 3);
});
