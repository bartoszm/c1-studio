import { test } from "node:test";
import assert from "node:assert/strict";
import { EMPTY, moved, record, replay, type Kind, type Trail } from "../src/lib/trail";

test("record: a step each, or joined to the last; a new change leaves nothing to redo", () => {
  let t = record(EMPTY, "story");
  t = record(t, "book", true);
  t = record(t, "book");
  assert.deepEqual(t, { done: [["story", "book"], ["book"]], undone: [] });
  assert.deepEqual(record({ done: [], undone: [["book"]] }, "story").undone, []);
  // Nothing to join to: a step of its own.
  assert.deepEqual(record(EMPTY, "book", true).done, [["book"]]);
});

/** Runs a step against histories that can undo `can` changes, saying which ran. */
const runner = (can: number) => {
  const ran: Kind[] = [];
  return { ran, run: async (k: Kind) => (ran.length < can ? (ran.push(k), true) : false) };
};

test("undo: the step moves only as far as its changes were undone", async () => {
  const t: Trail = { done: [["book"], ["story", "book"]], undone: [] };
  const step = t.done[1];
  // Refused (an edit on its way): the trail stays as it was.
  let r = runner(0);
  assert.equal(await replay(step, true, r.run), 0);
  assert.deepEqual(moved(t, step, 0, true), t);
  // Both undone, the book's first.
  r = runner(2);
  assert.equal(await replay(step, true, r.run), 2);
  assert.deepEqual(r.ran, ["book", "story"]);
  assert.deepEqual(moved(t, step, 2, true), { done: [["book"]], undone: [["story", "book"]] });
  // The book's undone, the story's refused: the story's stays to undo.
  r = runner(1);
  assert.equal(await replay(step, true, r.run), 1);
  assert.deepEqual(moved(t, step, 1, true), { done: [["book"], ["story"]], undone: [["book"]] });
});

test("redo: in order, and only as far as it went", async () => {
  const t: Trail = { done: [], undone: [["story", "book"]] };
  const step = t.undone[0];
  const r = runner(1);
  assert.equal(await replay(step, false, r.run), 1);
  assert.deepEqual(r.ran, ["story"]);
  assert.deepEqual(moved(t, step, 1, false), { done: [["story"]], undone: [["book"]] });
  assert.deepEqual(moved(t, step, 2, false), { done: [["story", "book"]], undone: [] });
});

test("moved: a step no longer on the trail (cleared meanwhile) moves nothing", () => {
  const gone = ["book"] as const;
  assert.deepEqual(moved(EMPTY, gone, 1, true), EMPTY);
});
