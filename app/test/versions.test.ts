import { test } from "node:test";
import assert from "node:assert/strict";
import type { ChangeEntry, DocView, HistoryView, Project, ProjectDoc, Section } from "../src/lib/api";
import { changeOf, changeText, historyRows, marks, otherVersion, promotable, promotePicks, variantName, versionTree, whenText } from "../src/lib/versions";

const version = (id: string, name: string, from: [string, number] | null = null) => ({
  id,
  meta: { name, status: "draft" as const, note: "", from, receives_pool_updates: true },
});
const project = (...versions: ReturnType<typeof version>[]): Project => ({
  schema: 1,
  id: "p",
  meta: { name: "Coast", note: "", pool_scope: "all" },
  created: 0,
  modified: 0,
  versions,
  current: versions[0].id,
});

test("versionTree: each version under the one it was made from", () => {
  const p = project(version("a", "Version 1"), version("b", "Short", ["a", 4]), version("c", "Shorter", ["b", 2]), version("d", "Other", ["a", 7]), version("e", "Orphan", ["gone", 3]));
  const rows = versionTree(p);
  assert.deepEqual(rows.map((r) => [r.id, r.depth]), [["a", 0], ["b", 1], ["c", 2], ["d", 1], ["e", 0]]);
  assert.equal(rows[0].origin, "first version");
  assert.equal(rows[1].origin, "from “Version 1”, revision 4");
  assert.equal(rows[4].origin, "from a version deleted, revision 3");
});

test("variantName and otherVersion", () => {
  const p = project(version("a", "Version 1"), version("b", "Version 1 (alternates)", ["a", 2]), version("c", "Other"));
  assert.equal(variantName(p, "Version 1", "alternates"), "Version 1 (alternates 2)");
  assert.equal(variantName(p, "Other", "alternates"), "Other (alternates)");
  assert.equal(otherVersion(p, "b"), "a", "the one it was made from");
  assert.equal(otherVersion(p, "a"), "b", "else the one made from it last");
  assert.equal(otherVersion(p, "c"), "a", "else the first other");
  assert.equal(otherVersion(project(version("a", "Only")), "a"), null);
});

test("historyRows: newest first, each placed against the head", () => {
  // 0 ─ 1 ─ 2 ─ 3, and 4 made on 1 after undoing 2 and 3; then undo to 1 (4 to redo).
  const history: HistoryView = {
    head: { rev: 1, last: 4, redo: [4] },
    revisions: [0, 1, 2, 3, 4].map((rev) => ({ rev, parent: rev === 0 ? null : rev === 4 ? 1 : rev - 1, at: rev * 1000, label: `step ${rev}`, name: rev === 2 ? "kept" : null, ops: 1 })),
  };
  const rows = historyRows(history);
  assert.deepEqual(rows.map((r) => [r.rev, r.state]), [[4, "undone"], [3, "branch"], [2, "branch"], [1, "head"], [0, "before"]]);
  assert.equal(rows.at(-1)!.label, "Made");
  assert.deepEqual(historyRows(history, true).map((r) => r.rev), [2]);
});

test("whenText: today by the time, then the day", () => {
  const now = new Date(2026, 11, 6, 15, 0).getTime();
  assert.equal(whenText(new Date(2026, 11, 6, 9, 5).getTime(), now), "09:05");
  assert.equal(whenText(new Date(2026, 11, 5, 23, 59).getTime(), now), "Yesterday 23:59");
  assert.equal(whenText(new Date(2026, 10, 3, 8, 0).getTime(), now), "3 Nov 08:00");
  assert.equal(whenText(new Date(2025, 0, 2, 8, 0).getTime(), now), "2 Jan 2025");
});

/** A document of chapters, each a list of slots: a key, or keys with `+` for a stack (the
 *  first shown); slot ids are the first keys. */
function doc(...chapters: string[][]): ProjectDoc {
  const sections: Section[] = chapters.map((slots, s) => ({
    id: `s${s}`,
    title: s === 1 ? "Night" : "",
    note: "",
    slots: slots.map((k) => {
      const stack = k.split("+");
      return { id: stack[0], kind: { type: "photo" as const, stack, chosen: stack[0] }, note: "" };
    }),
  }));
  const pool = chapters.flat().flatMap((k) => k.split("+")).map((k) => ({ photo: { key: k, name: `${k}.raf` }, note: "" }));
  return { schema: 1, pool, sequence: { sections } };
}
const view = (d: ProjectDoc): DocView => ({ project: "p", version: "v", rev: 0, doc: d, read_only: null, can_undo: false, can_redo: false });

test("promotable and promotePicks: the slots with alternates, and the picks that change them", () => {
  const d = doc(["a+b", "c"], ["d+e+f"]);
  assert.deepEqual(promotable(d).map((p) => p.slot.id), ["a", "d"]);
  const picks = new Map([["a", "a"], ["d", "f"], ["c", "x"]]);
  assert.deepEqual(promotePicks(d, picks), [{ slot: "d", key: "f" }], "a unchanged, c has none");
  assert.deepEqual(promotePicks(d, new Map([["d", "zzz"]])), [], "not in its stack");
});

test("marks: each strip's slots by what changed, a move over a change", () => {
  const changes: ChangeEntry[] = [
    { key: "added:x", kind: "added", b: "x", section: "s0", after: "a" },
    { key: "removed:b", kind: "removed", a: "b" },
    { key: "moved:c", kind: "moved", a: "c", b: "c", section: "s0", after: null },
    { key: "note:c", kind: "note", a: "c", b: "c" },
    { key: "chosen:d", kind: "chosen", a: "d", b: "d" },
    { key: "section_renamed:s0", kind: "section_renamed", a: "s0", b: "s0" },
  ];
  const m = marks(changes);
  assert.deepEqual([...m.a], [["b", "rem"], ["c", "mov"], ["d", "chg"]]);
  assert.deepEqual([...m.b], [["x", "add"], ["c", "mov"], ["d", "chg"]]);
  assert.equal(changeOf(changes, "a", "c")?.key, "moved:c");
  assert.equal(changeOf(changes, "b", "x")?.key, "added:x");
  assert.equal(changeOf(changes, "a", "x"), undefined);
});

test("changeText: each change in words, with positions in A", () => {
  const a = doc(["a", "b", "c"], ["d"]);
  const b = doc(["c", "a", "x"], ["d+y"]);
  b.sequence.sections[1].title = "Night, later";
  b.sequence.sections[1].slots[0].kind = { type: "photo", stack: ["d", "y"], chosen: "y" };
  const cmp = { a: view(a), b: view(b) };
  const name = (k: string) => `${k}.raf`;
  const text = (c: ChangeEntry) => changeText(c, cmp, name);
  assert.equal(text({ key: "", kind: "added", b: "x", section: "s0", after: "a" }), "“x.raf” after 01 “a.raf”");
  assert.equal(text({ key: "", kind: "moved", a: "c", b: "c", section: "s0", after: null }), "03 “c.raf” → at the start of “Chapter 1”");
  assert.equal(text({ key: "", kind: "removed", a: "b" }), "02 “b.raf”");
  assert.equal(text({ key: "", kind: "alternates", a: "d", b: "d" }), "04 “d.raf”: 1 → 2 photos, showing “y.raf”");
  assert.equal(text({ key: "", kind: "section_renamed", a: "s1", b: "s1" }), "“Night” → “Night, later”");
  assert.equal(text({ key: "", kind: "section_added", b: "s1", after: "s0" }), "“Night, later”, after “Chapter 1”");
});
