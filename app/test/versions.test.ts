import { test } from "node:test";
import assert from "node:assert/strict";
import type { ChangeEntry, DocView, HistoryView, Project, ProjectDoc, Section } from "../src/lib/api";
import { changeOf, changeSig, comparedAs, changeText, historyRows, keptPicks, latestOnly, marks, mergeHistory, otherVersion, pathMoved, promotable, promotePicks, stripFit, variantName, versionTree, whenText } from "../src/lib/versions";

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
    revisions: [0, 1, 2, 3, 4].map((rev) => ({ rev, parent: rev === 0 ? null : rev === 4 ? 1 : rev - 1, at: rev * 1000, label: `step ${rev}`, name: rev === 2 ? "kept" : null, ops: 1, on_path: rev <= 1 })),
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

/** Revisions `revs` of a line 0 ─ 1 ─ 2 …, each on the path up to `head`. */
const line = (revs: number[], head: number, redo: number[] = []): HistoryView => ({
  head: { rev: head, last: Math.max(...revs, head), redo },
  revisions: revs.map((rev) => ({ rev, parent: rev === 0 ? null : rev - 1, at: rev, label: `step ${rev}`, name: null, ops: 1, on_path: rev <= head })),
});

test("mergeHistory: a page read since over the run held, the path walked again from the head", () => {
  const held = line([7, 8, 9, 10], 10);
  // An edit: 11 on 10, and 10 read again (the next change could have joined it).
  const edited = mergeHistory(held, line([10, 11], 11), (r) => r > 9);
  assert.deepEqual(edited.revisions.map((r) => r.rev), [7, 8, 9, 10, 11]);
  assert.equal(edited.head.rev, 11);
  // Two undos: the page has only the newest again, the head at 9; 10 and 11 are off the path now.
  const undone = mergeHistory(edited, { ...line([11], 9, [10, 11]), revisions: [{ ...line([11], 9).revisions[0], on_path: false }] }, (r) => r > 10);
  assert.deepEqual(undone.revisions.map((r) => [r.rev, r.on_path]), [[7, true], [8, true], [9, true], [10, false], [11, false]]);
  assert.deepEqual(historyRows(undone).map((r) => r.state), ["undone", "undone", "head", "before", "before"]);
  // A name given: that revision alone, read again.
  const page = line([8], 9);
  page.revisions[0] = { ...page.revisions[0], name: "kept" };
  assert.equal(mergeHistory(undone, page, (r) => r === 8).revisions.find((r) => r.rev === 8)?.name, "kept");
  assert.equal(mergeHistory(null, page, () => true), page);
});

test("mergeHistory: the run held keeps no gap; a revision further off is not added", () => {
  const held = line([7, 8, 9, 10], 10);
  // An older revision named (listed by *named only*): not added, so the oldest held stays 7.
  const named = line([3], 10);
  named.revisions[0] = { ...named.revisions[0], name: "old" };
  const after = mergeHistory(held, named, (r) => r === 3);
  assert.deepEqual(after.revisions.map((r) => r.rev), [7, 8, 9, 10]);
  assert.deepEqual(after.revisions.map((r) => r.on_path), [true, true, true, true]);
  // The one just below it joins; older ones read (Show older) join below it.
  assert.deepEqual(mergeHistory(held, line([6], 10), (r) => r === 6).revisions.map((r) => r.rev), [6, 7, 8, 9, 10]);
  assert.deepEqual(mergeHistory(held, line([4, 5, 6], 10), (r) => r < 7).revisions.map((r) => r.rev), [4, 5, 6, 7, 8, 9, 10]);
  // A page newer than the run by a gap: its revisions past the gap are left out.
  assert.deepEqual(mergeHistory(held, line([11, 13], 13), (r) => r > 10).revisions.map((r) => r.rev), [7, 8, 9, 10, 11]);
  // Everything held covered: the page's own run, from its newest down.
  assert.deepEqual(mergeHistory(line([5], 5), line([5, 6], 6), (r) => r >= 5).revisions.map((r) => r.rev), [5, 6]);
});

test("comparedAs: a pick only from the comparison of A and B as they are now", () => {
  const at = (version: string, rev: number) => ({ version, rev }) as DocView;
  const cmp = { a: at("a", 7), b: at("b", 7) };
  assert.equal(comparedAs(cmp, "a", 7, "b"), true);
  assert.equal(comparedAs(cmp, "a", 7, "c"), false, "another B chosen, the same revisions");
  assert.equal(comparedAs(cmp, "b", 7, "a"), false, "swapped");
  assert.equal(comparedAs(cmp, "a", 8, "b"), false, "A edited since");
  assert.equal(comparedAs(null, "a", 7, "b"), false);
});

test("pathMoved: the head moved off its path, not onto a new revision on top", () => {
  assert.equal(pathMoved(10, line([10, 11], 11)), false, "an edit on top");
  assert.equal(pathMoved(10, line([10], 10)), false, "an edit joined to the head");
  assert.equal(pathMoved(10, line([11], 9)), true, "an undo");
  // Restored onto the newest revision, 12, on another branch (made on 8).
  const across = line([12], 12);
  across.revisions[0] = { ...across.revisions[0], parent: 8 };
  assert.equal(pathMoved(10, across), true, "onto another branch");
});

test("changeSig and keptPicks: a tick stays only on the change as it was seen", () => {
  const a = doc(["a+x+y", "b"]);
  const b = doc(["a+x+y", "b"]);
  b.sequence.sections[0].slots[0].kind = { type: "photo", stack: ["a", "x", "y"], chosen: "x" };
  const change: ChangeEntry = { key: "chosen:a", kind: "chosen", a: "a", b: "a" };
  const seen = { a: view(a), b: view(b), heads: [1, 1] as [number, number], matching: "ids" as const, changes: [change] };
  const picked = new Map([["chosen:a", changeSig(change, seen)]]);
  assert.deepEqual([...keptPicks(picked, seen).keys()], ["chosen:a"], "the same comparison again");
  // B shows y now: the same key, another change.
  const b2 = structuredClone(b);
  b2.sequence.sections[0].slots[0].kind = { type: "photo", stack: ["a", "x", "y"], chosen: "y" };
  assert.deepEqual([...keptPicks(picked, { ...seen, b: view(b2) }).keys()], [], "unticked");
  // Gone from the comparison: unticked too.
  assert.deepEqual([...keptPicks(picked, { ...seen, changes: [] }).keys()], []);
  // An added slot placed elsewhere since is another change.
  const added: ChangeEntry = { key: "added:x", kind: "added", b: "x", section: "s0", after: "a" };
  assert.notEqual(changeSig(added, seen), changeSig({ ...added, after: null }, seen));
});

test("latestOnly: an answer coming after a later ask, or after drop, is dropped", async () => {
  const waiting: ((v: string) => void)[] = [];
  const ask = (v: string) => new Promise<string>((done) => waiting.push(() => done(v)));
  const looking = latestOnly(ask);
  const five = looking.run("5");
  const three = looking.run("3");
  waiting[1]("3");
  waiting[0]("5");
  assert.equal(await three, "3");
  assert.equal(await five, null, "5 answered last but was asked first");
  const again = looking.run("2");
  looking.drop();
  waiting[2]("2");
  assert.equal(await again, null, "Esc while it was on its way");
});

test("stripFit: the size at which a strip fits across, within the smallest and the biggest", () => {
  const o = { gap: 4, mark: 10, min: 32, max: 300 };
  // Ten tiles, nine gaps and a chapter's mark (and its gap) fill 1000 px exactly.
  assert.equal(stripFit(10, 1, 1000, o), 95);
  assert.equal(10 * 95 + 9 * 4 + (10 + 4), 1000);
  // Too many to fit: the smallest that still shows a mark; few: the biggest.
  assert.equal(stripFit(100, 0, 1000, o), 32);
  assert.equal(stripFit(2, 0, 1000, o), 300);
  assert.equal(stripFit(0, 0, 1000, o), 300);
});
