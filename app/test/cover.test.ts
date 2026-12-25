import assert from "node:assert/strict";
import { test } from "node:test";
import { newCover, stopAt, stopsOf, withPage } from "../src/lib/cover";

test("the cover stands round the spreads, its inner pages on them where there is room", () => {
  assert.deepEqual(stopsOf(2, false, true, true), [{ spread: 0 }, { spread: 1 }]);
  assert.deepEqual(stopsOf(2, true, true, true), [{ cover: [null, "front"] }, { spread: 0 }, { spread: 1 }, { cover: ["back", null] }]);
  const own = stopsOf(1, true, false, false);
  assert.deepEqual(own.slice(1, -1), [{ cover: ["inside_front", null] }, { spread: 0 }, { cover: [null, "inside_back"] }]);
  assert.deepEqual(stopsOf(0, true, false, false)[1], { cover: ["inside_front", "inside_back"] });
});

test("the stop shown: a cover page's own, else the spread it is on", () => {
  const stops = stopsOf(2, true, true, false);
  assert.equal(stopAt(stops, "front", 1), 0);
  assert.equal(stopAt(stops, "inside_front", 0), 1);
  assert.equal(stopAt(stops, "inside_back", 1), 3);
  assert.equal(stopAt(stops, null, 1), 2);
  assert.equal(stopAt(stopsOf(0, false, false, false), null, -1), -1);
});

test("a change to one page leaves the others, and what is unset goes", () => {
  const cover = withPage(newCover(), "back", { layout: "full", photo: "k" });
  assert.deepEqual(cover.back, { layout: "full", photo: "k", style: {} });
  assert.deepEqual(withPage(cover, "back", { photo: undefined }).back, { layout: "full", style: {} });
  assert.deepEqual(cover.front, newCover().front);
});
