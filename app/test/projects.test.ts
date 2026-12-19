import { test } from "node:test";
import assert from "node:assert/strict";
import type { PoolOutcome, Project } from "../src/lib/api";
import { conflicted, copyName, outcomeText, poolCols, poolStep, reached, reachedCount, scopeText, stateText, statusLabel, versionNames } from "../src/lib/projects";

const version = (id: string, name: string, receives = true) => ({
  id,
  meta: { name, status: "draft" as const, note: "", from: null, receives_pool_updates: receives },
});
const project: Project = {
  schema: 1,
  id: "p",
  meta: { name: "Coast", note: "", pool_scope: "all" },
  created: 0,
  modified: 0,
  versions: [version("a", "Version 1"), version("b", "Short"), version("c", "Kept", false)],
  current: "a",
};

test("reached: all is every version taking pool updates; some, those named", () => {
  assert.deepEqual(reached(project, "a", "this"), []);
  assert.deepEqual(reached(project, "a", "all"), ["b"]);
  assert.deepEqual(reached(project, "b", "all"), ["a"]);
  assert.deepEqual(reached(project, "a", { some: ["c"] }), ["c"], "named, it takes them anyway");
  assert.equal(scopeText(project, "a", "this"), "this version only");
  assert.equal(scopeText(project, "a", "all"), "all 2 versions taking pool updates");
  assert.equal(scopeText(project, "a", { some: ["b", "c"] }), "this version and Short, Kept");
});

test("copyName: the next free copy", () => {
  assert.equal(copyName(project, "Version 1"), "Version 1 (copy)");
  const more = { ...project, versions: [...project.versions, version("d", "Version 1 (copy)")] };
  assert.equal(copyName(more, "Version 1"), "Version 1 (copy 2)");
});

test("outcomeText: where photos were kept and where nothing went", () => {
  const names = versionNames(project);
  const o = (version: string, kept: string[] = [], extra: Partial<PoolOutcome> = {}): PoolOutcome => ({ version, changed: !kept.length, kept, conflicts: [], error: null, ...extra });
  assert.equal(outcomeText([o("a"), o("b")], names), "");
  assert.equal(outcomeText([o("a", ["x"]), o("b"), o("c", ["x"])], names), "The photo was kept in Version 1 and Kept, where their sequences use it");
  assert.equal(outcomeText([o("a", ["x", "y"])], names), "2 photos were kept in Version 1, where its sequence uses them");
  assert.match(outcomeText([o("a"), o("b", [], { error: "newer", changed: false })], names), /Short was left as it was: newer/);
  assert.deepEqual(conflicted([o("a"), o("b", [], { conflicts: ["x"] })]), ["b"]);
  assert.equal(reachedCount([o("a"), o("b"), o("c", ["x"])]), 1);
});

test("labels", () => {
  assert.equal(statusLabel("review"), "For review");
  assert.equal(statusLabel("unknown"), "Unknown status");
  assert.equal(stateText("Ok"), null);
  assert.match(stateText("Missing")!, /no longer in the library/);
});

test("the pool shows one to five photos per row", () => {
  assert.equal(poolCols("2"), 2);
  assert.equal(poolCols("0"), 1);
  assert.equal(poolCols("9"), 5);
  assert.equal(poolCols(""), 3);
  assert.equal(poolCols("junk"), 3);
  assert.equal(poolCols(null), 3);
});

test("the arrows move by a photo or by a row, and stop at the pool's ends", () => {
  // 14 photos, 3 per row: the last row holds 12 and 13.
  assert.equal(poolStep(-1, 3, 3, 14), 0);
  assert.equal(poolStep(4, 1, 3, 14), 5);
  assert.equal(poolStep(2, 1, 3, 14), 3);
  assert.equal(poolStep(13, 1, 3, 14), 13);
  assert.equal(poolStep(0, -1, 3, 14), 0);
  assert.equal(poolStep(4, 3, 3, 14), 7);
  assert.equal(poolStep(4, -3, 3, 14), 1);
  assert.equal(poolStep(1, -3, 3, 14), 1);
  // Nothing below 11, but a row is: its end.
  assert.equal(poolStep(11, 3, 3, 14), 13);
  assert.equal(poolStep(10, 3, 3, 14), 13);
  assert.equal(poolStep(12, 3, 3, 14), 12);
});
