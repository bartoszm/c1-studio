import { test } from "node:test";
import assert from "node:assert/strict";
import type { Edition, ProjectDoc, Section, SlotId, StoryChange } from "../src/lib/api";
import { insertGlyph, marksOf, stripDrop, stripGroups, stripStep, type Ordered } from "../src/lib/strip";

/** A story of chapters, each a list of photo keys; slot ids are the keys. `?x` is a missing
 *  photo. */
function doc(...chapters: string[][]): ProjectDoc {
  const sections: Section[] = chapters.map((keys, s) => ({
    id: `s${s}`,
    title: s === 1 ? "Night" : "",
    note: "",
    slots: keys.map((k) =>
      k.startsWith("?")
        ? { id: k, kind: { type: "placeholder", kind: "wanted", label: "" }, note: "" }
        : { id: k, kind: { type: "photo", stack: [k], chosen: k }, note: "" },
    ),
  }));
  return { schema: 1, pool: [], sequence: { sections } };
}

const d = doc(["a", "b", "c"], ["d", "?e"], []);
/** The story's order, as the layout gives it for a book with no moves. */
const order: Ordered[] = [["a", 0], ["b", 0], ["c", 0], ["d", 1], ["?e", 1]];
const name = (id: SlotId) => `“${id}”`;

test("stripGroups: every chapter, with its slots in the book's order", () => {
  const moved: Ordered[] = [["b", 0], ["a", 0], ["d", 0], ["c", 0], ["?e", 1]];
  const g = stripGroups(d, moved);
  assert.deepEqual(g.map((x) => [x.section.id, x.slots]), [["s0", ["b", "a", "d", "c"]], ["s1", ["?e"]], ["s2", []]]);
});

test("a plain drag moves in the story, an Alt drag in this book only", () => {
  const plain = stripDrop(d, order, { type: "slots", ids: ["a"] }, { at: "tile", id: "c", side: "after" }, false, name);
  assert.equal(plain?.do, "story-move");
  assert.ok(plain && plain.do === "story-move");
  assert.deepEqual(plain.place, { section: "s0", after: "c" });
  assert.match(plain.hint, /Shared Story and following layouts/);
  assert.equal(plain.local, false);
  const alt = stripDrop(d, order, { type: "slots", ids: ["a"] }, { at: "tile", id: "c", side: "after" }, true, name);
  assert.ok(alt && alt.do === "local-move");
  assert.deepEqual([alt.anchor, alt.place], ["c", "after"]);
  assert.match(alt.hint, /this book only/);
  assert.equal(alt.local, true);
  // Beside itself, or where it is: nothing.
  assert.equal(stripDrop(d, order, { type: "slots", ids: ["a"] }, { at: "tile", id: "a", side: "after" }, true, name), null);
  assert.equal(stripDrop(d, order, { type: "slots", ids: ["b"] }, { at: "tile", id: "a", side: "after" }, false, name), null);
});

test("a chapter's label is its start, its end the end; a local move needs a slot there", () => {
  const start = stripDrop(d, order, { type: "slots", ids: ["c"] }, { at: "start", section: "s1" }, false, name);
  assert.ok(start && start.do === "story-move");
  assert.deepEqual(start.place, { section: "s1", after: null });
  assert.match(start.hint, /start of “Night”/);
  const local = stripDrop(d, order, { type: "slots", ids: ["c"] }, { at: "start", section: "s1" }, true, name);
  assert.ok(local && local.do === "local-move");
  assert.deepEqual([local.anchor, local.place], ["d", "before"]);
  const end = stripDrop(d, order, { type: "slots", ids: ["a"] }, { at: "end", section: "s1" }, true, name);
  assert.ok(end && end.do === "local-move");
  assert.deepEqual([end.anchor, end.place], ["?e", "after"]);
  // An empty chapter takes a story move, not a local one (nothing to go next to).
  const empty = stripDrop(d, order, { type: "slots", ids: ["a"] }, { at: "end", section: "s2" }, false, name);
  assert.ok(empty && empty.do === "story-move");
  assert.deepEqual(empty.place, { section: "s2", after: null });
  assert.equal(stripDrop(d, order, { type: "slots", ids: ["a"] }, { at: "end", section: "s2" }, true, name), null);
});

test("exhibition moves describe the correct scope and do not refer to a book", () => {
  const slots = { type: "slots" as const, ids: ["a"] };
  const target = { at: "tile" as const, id: "c", side: "after" as const };
  const local = stripDrop(d, order, slots, target, true, name, true);
  assert.equal(local?.do, "local-move");
  assert.match(local!.hint, /this exhibition only/);
  const shared = stripDrop(d, order, slots, target, false, name, true);
  assert.equal(shared?.do, "story-move");
  assert.match(shared!.hint, /Shared Story/);
  assert.doesNotMatch(shared!.hint, /book/);
});

test("on the pool: out of the story, or (Alt) left out of this book", () => {
  assert.equal(stripDrop(d, order, { type: "slots", ids: ["a", "b"] }, { at: "pool" }, false, name)?.do, "remove");
  const out = stripDrop(d, order, { type: "slots", ids: ["a"] }, { at: "pool" }, true, name);
  assert.equal(out?.do, "leave-out");
  assert.equal(out?.local, true);
  assert.equal(stripDrop(d, order, { type: "photos", keys: ["x"] }, { at: "pool" }, false, name), null);
});

test("photos of the pool join the story, or fill a missing photo", () => {
  const fill = stripDrop(d, order, { type: "photos", keys: ["x", "y"] }, { at: "onto", id: "?e" }, false, name);
  assert.ok(fill && fill.do === "fill");
  assert.deepEqual([fill.id, fill.keys], ["?e", ["x", "y"]]);
  const add = stripDrop(d, order, { type: "photos", keys: ["x"] }, { at: "tile", id: "b", side: "before" }, true, name);
  assert.ok(add && add.do === "story-add");
  assert.deepEqual(add.place, { section: "s0", after: "a" });
  assert.equal(add.local, false, "Alt makes no difference: adding is the story's");
  // Onto a photo: beside it.
  const beside = stripDrop(d, order, { type: "rows", rows: [3] }, { at: "onto", id: "b" }, false, name);
  assert.ok(beside && beside.do === "story-add");
  assert.deepEqual(beside.place, { section: "s0", after: "b" });
});

test("stripStep: next to the neighbour in the book's order, skipping those moving", () => {
  const ids = order.map(([id]) => id);
  assert.deepEqual(stripStep(ids, ["b"], -1), { anchor: "a", place: "before" });
  assert.deepEqual(stripStep(ids, ["b"], 1), { anchor: "c", place: "after" });
  assert.deepEqual(stripStep(ids, ["b", "c"], 1), { anchor: "d", place: "after" });
  assert.equal(stripStep(ids, ["a"], -1), null);
  assert.equal(stripStep(ids, ["?e"], 1), null);
});

test("marksOf: left out, own order and the book's pages, from the changes", () => {
  const edition = {
    layout: {
      type: "book",
      inserts: [
        { id: "i1", kind: "blank", anchor: "b", place: "after", text: "" },
        { id: "i2", kind: "break", anchor: "d", place: "before", text: "" },
        { id: "i3", kind: "text", anchor: "gone", place: "after", text: "" },
      ],
    },
  } as unknown as Edition;
  const changes: StoryChange[] = [
    { type: "moved", slot: "c", anchor: "a", place: "before" },
    { type: "left_out", slot: "b" },
    { type: "insert", insert: "i1", kind: "blank", anchor: "b", place: "after" },
    { type: "insert", insert: "i2", kind: "break", anchor: "d", place: "before" },
  ];
  const m = marksOf(edition, changes);
  assert.deepEqual([...m.out], ["b"]);
  assert.deepEqual(m.moved.get("c"), { anchor: "a", place: "before" });
  assert.deepEqual(m.after.get("b")?.map((i) => i.id), ["i1"]);
  assert.deepEqual(m.before.get("d")?.map(insertGlyph), ["⤓"]);
  assert.equal(m.after.get("gone"), undefined, "a page whose anchor the story lost is not shown");
});
