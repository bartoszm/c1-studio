import { test } from "node:test";
import assert from "node:assert/strict";
import type { ProjectDoc, Section, SlotId } from "../src/lib/api";
import {
  BLANK, cycled, edgeSpeed, endOf, fills, fitSize, flatten, isMissing, movedText, movesNothing, nextUnused, otherUses, pagesOf, photoSlot, placeAt,
  placeBeside, positionOf, slotName, spreads, stackOp, stepPlace, tileSize, maxTile, unstackOp, usageOf, zoomKey, zoomStep, type Page, type Place,
} from "../src/lib/storyboard";

/** A document of chapters, each a list of photo keys; slot ids are the keys. */
function doc(...chapters: string[][]): ProjectDoc {
  const sections: Section[] = chapters.map((keys, s) => ({
    id: `s${s}`,
    title: s === 1 ? "Night" : "",
    note: "",
    slots: keys.map((k) => ({ id: k, kind: { type: "photo", stack: [k], chosen: k }, note: "" })),
  }));
  const pool = chapters.flat().map((k) => ({ photo: { key: k, name: `${k}.raf` }, note: "" }));
  return { schema: 1, pool, sequence: { sections } };
}

/** The backend's MoveSlots, as plain lists: an `after` among those moving stands for the
 *  nearest slot before it that stays. */
function moved(d: ProjectDoc, ids: SlotId[], place: Place): string[][] {
  const lists = d.sequence.sections.map((s) => s.slots.map((x) => x.id));
  const target = d.sequence.sections.findIndex((s) => s.id === place.section);
  let after = place.after;
  if (after !== null) {
    const list = lists[target];
    const at = list.indexOf(after);
    after = list.slice(0, at + 1).reverse().find((x) => !ids.includes(x)) ?? null;
  }
  const rest = lists.map((l) => l.filter((x) => !ids.includes(x)));
  const at = after === null ? 0 : rest[target].indexOf(after) + 1;
  rest[target].splice(at, 0, ...ids);
  return rest;
}

const d = doc(["a", "b", "c"], ["d", "e"]);

test("flatten: every slot with its chapter, its index there and its position", () => {
  const flat = flatten(d);
  assert.deepEqual(flat.map((p) => [p.slot.id, p.s, p.i, p.n]), [["a", 0, 0, 0], ["b", 0, 1, 1], ["c", 0, 2, 2], ["d", 1, 0, 3], ["e", 1, 1, 4]]);
});

test("placeBeside: before is after the one before, or the chapter's start", () => {
  const flat = flatten(d);
  assert.deepEqual(placeBeside(flat[1], "before"), { section: "s0", after: "a" });
  assert.deepEqual(placeBeside(flat[1], "after"), { section: "s0", after: "b" });
  assert.deepEqual(placeBeside(flat[3], "before"), { section: "s1", after: null });
  assert.deepEqual(endOf(d.sequence.sections[0], ["c"]), { section: "s0", after: "b" });
});

test("movesNothing: a drop at either edge of the block dragged, in its chapter", () => {
  assert.ok(movesNothing(d, ["b"], { section: "s0", after: "a" }));
  assert.ok(movesNothing(d, ["b"], { section: "s0", after: "b" }));
  assert.ok(movesNothing(d, ["a", "b"], { section: "s0", after: null }));
  assert.ok(!movesNothing(d, ["b"], { section: "s0", after: "c" }));
  assert.ok(!movesNothing(d, ["a", "c"], { section: "s0", after: "a" }), "two apart close up");
  // The end of one chapter and the start of the next are one point, but not one chapter.
  assert.ok(!movesNothing(d, ["c"], { section: "s1", after: null }));
});

test("stepPlace: one place along, crossing into the next chapter at its edge", () => {
  const step = (ids: string[], dir: -1 | 1) => {
    const place = stepPlace(d, ids, dir);
    return place && moved(d, ids, place);
  };
  assert.deepEqual(step(["b"], 1), [["a", "c", "b"], ["d", "e"]]);
  assert.deepEqual(step(["b"], -1), [["b", "a", "c"], ["d", "e"]]);
  assert.deepEqual(step(["c"], 1), [["a", "b"], ["c", "d", "e"]], "to the next chapter's start");
  assert.deepEqual(step(["d"], -1), [["a", "b", "c", "d"], ["e"]], "to the end of the one before");
  assert.deepEqual(step(["b", "c"], -1), [["b", "c", "a"], ["d", "e"]], "a block moves as one");
  assert.deepEqual(step(["a", "c"], 1), [["b"], ["a", "c", "d", "e"]], "two apart go together");
  assert.equal(stepPlace(d, ["a"], -1), null, "the start of the sequence");
  assert.equal(stepPlace(d, ["e"], 1), null, "the end");
});

test("stepPlace: a block of two steps past one slot, not two", () => {
  const e = doc(["a", "b", "c", "d"]);
  const place = stepPlace(e, ["b", "c"], 1)!;
  assert.deepEqual(moved(e, ["b", "c"], place), [["a", "d", "b", "c"]]);
  const back = stepPlace(e, ["c", "d"], -1)!;
  assert.deepEqual(moved(e, ["c", "d"], back), [["a", "c", "d", "b"]]);
});

test("placeAt: the first slot moved lands at the position asked", () => {
  const at = (ids: string[], n: number) => moved(d, ids, placeAt(d, ids, n)!).flat();
  assert.deepEqual(at(["e"], 1), ["e", "a", "b", "c", "d"]);
  assert.deepEqual(at(["a"], 3), ["b", "c", "a", "d", "e"]);
  assert.deepEqual(at(["a", "b"], 2), ["c", "a", "b", "d", "e"]);
  assert.deepEqual(at(["a"], 99), ["b", "c", "d", "e", "a"], "past the end: the end");
});

test("tileSize: any kept size within the range, clamped to the board's biggest; the default otherwise", () => {
  assert.equal(tileSize("137"), 137);
  assert.equal(tileSize("37"), 37);
  assert.equal(tileSize("5"), 12);
  assert.equal(tileSize("999"), 999);
  assert.equal(tileSize("5000"), 1200);
  assert.equal(tileSize("999", 120, 600), 600);
  assert.equal(tileSize("88.6"), 89);
  assert.equal(tileSize(null), 120);
  assert.equal(tileSize(null, 120, 100), 100);
  assert.equal(tileSize(""), 120);
  assert.equal(tileSize("big"), 120);
});

test("maxTile: one tile (or one spread) fills the board's tighter side, within the cap", () => {
  // A wide board: the height decides; a tall one: the width.
  assert.equal(maxTile(1600, 700), 616);
  assert.equal(maxTile(500, 1400), 456);
  // In pairs a spread of two pages fills it.
  assert.equal(maxTile(1600, 700, true), 610);
  assert.equal(maxTile(1000, 900, true), 460);
  // A huge board stops at the cap, a tiny one at the floor; not laid out yet: the cap.
  assert.equal(maxTile(4000, 3000), 1200);
  assert.equal(maxTile(120, 90), 96);
  assert.equal(maxTile(0, 0), 1200);
  // Less drawn around it (the comparison's strip): more of the board for the tile.
  assert.equal(maxTile(1600, 300, false, { w: 4, h: 30 }), 270);
  assert.equal(maxTile(200, 300, false, { w: 4, h: 30 }), 196);
});

test("zoomKey: Ctrl+plus (or =), Ctrl+minus, Ctrl+0; nothing without Ctrl or with Alt", () => {
  assert.equal(zoomKey({ key: "=", ctrlKey: true }), 1);
  assert.equal(zoomKey({ key: "+", ctrlKey: true }), 1);
  assert.equal(zoomKey({ key: "-", metaKey: true }), -1);
  assert.equal(zoomKey({ key: "0", ctrlKey: true }), "fit");
  assert.equal(zoomKey({ key: "0" }), null);
  assert.equal(zoomKey({ key: "=", ctrlKey: true, altKey: true }), null);
  assert.equal(zoomKey({ key: "z", ctrlKey: true }), null);
});

test("positionOf: a whole number within the sequence; nothing typed moves nothing", () => {
  assert.equal(positionOf("3", 10), 3);
  assert.equal(positionOf(" 7 ", 10), 7);
  assert.equal(positionOf("40", 10), 10);
  assert.equal(positionOf("0", 10), 1);
  assert.equal(positionOf("", 10), null);
  assert.equal(positionOf("   ", 10), null);
  assert.equal(positionOf("2.5", 10), null);
  assert.equal(positionOf("-1", 10), null);
  assert.equal(positionOf("x", 10), null);
  assert.equal(positionOf("1", 0), null);
});

test("movedText: where it went, by the numbers seen before the move", () => {
  const before = doc(["a", "b", "c"], ["d", "e"]);
  assert.equal(movedText(before, doc(["b", "a", "c"], ["d", "e"]), ["a"]), "Moved 01 → after 02");
  assert.equal(movedText(before, doc(["b", "c", "d", "a"], ["e"]), ["a"]), "Moved 01 → after 04");
  assert.equal(movedText(before, doc(["a", "b"], ["c", "d", "e"]), ["c"]), "Moved 03 → start of “Night”");
  assert.equal(movedText(doc(["c", "a", "b"]), doc(["a", "b", "c"]), ["a", "b"]), "Moved 2 slots → start of chapter 1");
});

test("usage: shown wins over alternate; the other versions by name", () => {
  const e = doc(["a", "b"]);
  e.sequence.sections[0].slots[0].kind = { type: "photo", stack: ["a", "x"], chosen: "a" };
  e.sequence.sections[0].slots[1].kind = { type: "photo", stack: ["b", "a"], chosen: "b" };
  e.pool.push({ photo: { key: "x", name: "x.raf" }, note: "" }, { photo: { key: "y", name: "y.raf" }, note: "" });
  const u = usageOf(e);
  assert.equal(u.get("a"), "chosen");
  assert.equal(u.get("x"), "alternate");
  assert.equal(u.get("y"), undefined);
  assert.equal(nextUnused(e), "y");
  const names = new Map([["v1", "One"], ["v2", "Two"], ["v3", "Three"]]);
  const others = otherUses([{ key: "a", uses: [["v1", "chosen"], ["v3", "alternate"]] }, { key: "y", uses: [["v1", "chosen"]] }], "v1", names);
  assert.deepEqual([...others], [["a", ["Three"]]]);
});

// Items named by chapter letter and number: "a1" is the first slot of chapter a.
const ch = (x: string) => x[0];
const N = BLANK;

test("spreads: the first page on the right (a blank left page before it) or on the left", () => {
  assert.deepEqual(spreads([1, 2, 3]), [[N, 1], [2, 3]]);
  assert.deepEqual(spreads([1, 2]), [[N, 1], [2, null]]);
  assert.deepEqual(spreads([1, 2, 3], { firstLeft: true }), [[1, 2], [3, null]]);
  assert.deepEqual(spreads([1, 2], { firstLeft: true }), [[1, 2]]);
  // An empty sequence has no spreads, either way.
  assert.deepEqual(spreads([]), []);
  assert.deepEqual(spreads([], { firstLeft: true, chapterOf: ch }), []);
  assert.equal(pagesOf(0, true), "p. 1");
  assert.equal(pagesOf(2, true), "pp. 4–5");
  assert.equal(pagesOf(2, false), "p. 4");
  assert.equal(pagesOf(0, true, true), "pp. 1–2");
  assert.equal(pagesOf(2, false, true), "p. 5");
});

test("spreads: chapters on new spreads, first page on the right", () => {
  const o = { chapterOf: ch };
  // Odd then even: a fills p. 1–3, b starts on the left of the next spread.
  assert.deepEqual(spreads(["a1", "a2", "a3", "b1", "b2"], o), [[N, "a1"], ["a2", "a3"], ["b1", "b2"]]);
  // Even then odd: a ends on a left page, its facing page blank.
  assert.deepEqual(spreads(["a1", "a2", "b1", "b2", "b3"], o), [[N, "a1"], ["a2", N], ["b1", "b2"], ["b3", null]]);
  // A one-slot chapter between two others; the last chapter's end left open.
  assert.deepEqual(spreads(["a1", "b1", "c1", "c2"], o), [[N, "a1"], ["b1", N], ["c1", "c2"]]);
  assert.deepEqual(spreads(["a1"], o), [[N, "a1"]]);
});

test("spreads: chapters on new spreads, first page on the left", () => {
  const o = { chapterOf: ch, firstLeft: true };
  // Odd then even: a ends on p. 3 (left), its facing page blank.
  assert.deepEqual(spreads(["a1", "a2", "a3", "b1", "b2"], o), [["a1", "a2"], ["a3", N], ["b1", "b2"]]);
  // Even then odd: a fills its spread, b starts on the next.
  assert.deepEqual(spreads(["a1", "a2", "b1", "b2", "b3"], o), [["a1", "a2"], ["b1", "b2"], ["b3", null]]);
  assert.deepEqual(spreads(["a1", "b1", "c1", "c2"], o), [["a1", N], ["b1", N], ["c1", "c2"]]);
  assert.deepEqual(spreads(["a1"], o), [["a1", null]]);
});

test("spreads: chapters run on, either first page", () => {
  assert.deepEqual(spreads(["a1", "a2", "b1", "b2", "b3"]), [[N, "a1"], ["a2", "b1"], ["b2", "b3"]]);
  assert.deepEqual(spreads(["a1", "b1", "c1", "c2"]), [[N, "a1"], ["b1", "c1"], ["c2", null]]);
  assert.deepEqual(spreads(["a1", "a2", "b1", "b2", "b3"], { firstLeft: true }), [["a1", "a2"], ["b1", "b2"], ["b3", null]]);
  assert.deepEqual(spreads(["a1", "b1", "c1"], { firstLeft: true }), [["a1", "b1"], ["c1", null]]);
});

test("spreads: an empty chapter has no pages, the first one included", () => {
  const show = (pages: [Page<{ s: number }>, Page<{ s: number }>][]) => pages.map((sp) => sp.map((p) => (p === N ? "blank" : (p?.s ?? null))));
  // Chapter 0 is empty: the sequence starts with chapter 1, on the first page.
  const placed = [{ s: 1 }, { s: 1 }, { s: 3 }];
  assert.deepEqual(show(spreads(placed, { chapterOf: (p) => p.s })), [["blank", 1], [1, "blank"], [3, null]]);
  assert.deepEqual(show(spreads(placed, { chapterOf: (p) => p.s, firstLeft: true })), [[1, 1], [3, null]]);
});

test("stacks: S onto the first photo picked, unstack and the keys that cycle", () => {
  const e = doc(["a", "b", "c"]);
  e.sequence.sections[0].slots.splice(1, 0, { id: "t", kind: { type: "text", text: "Title\nmore" }, note: "" });
  assert.deepEqual(stackOp(e, ["c", "t", "a"]), { op: "stack", into: "a", from: ["c"] });
  assert.equal(stackOp(e, ["a", "t"]), null, "one photo is no stack");
  const slot = { id: "s", kind: { type: "photo" as const, stack: ["a", "b", "c"], chosen: "a" }, note: "" };
  assert.equal(cycled(slot, 1), "b");
  assert.equal(cycled(slot, -1), "c");
  assert.equal(cycled(photoSlot("a"), 1), null);
  const split = unstackOp(slot)!;
  assert.equal(split.new.length, 2);
  assert.equal(new Set(split.new).size, 2);
  assert.equal(slotName(e.sequence.sections[0].slots[1], (k) => k), "Title");
  assert.equal(slotName({ id: "p", kind: { type: "placeholder", kind: "blank_page", label: "" }, note: "" }, (k) => k), "Blank page (old)");
  assert.equal(slotName({ id: "w", kind: { type: "placeholder", kind: "wanted", label: "" }, note: "" }, (k) => k), "Missing photo");
});

test("a missing photo is filled by photos of the pool dropped on it, nothing else", () => {
  const missing = { id: "m", kind: { type: "placeholder" as const, kind: "wanted" as const, label: "the harbour at dawn" }, note: "" };
  const old = { id: "b", kind: { type: "placeholder" as const, kind: "blank_page" as const, label: "" }, note: "" };
  assert.ok(isMissing(missing));
  assert.ok(!isMissing(old));
  assert.ok(!isMissing(photoSlot("a")));
  assert.ok(fills({ type: "photos", keys: ["a"] }, missing));
  assert.ok(!fills({ type: "photos", keys: [] }, missing));
  assert.ok(!fills({ type: "slots", ids: ["x"] }, missing));
  assert.ok(!fills({ type: "photos", keys: ["a"] }, old));
  assert.ok(!fills({ type: "photos", keys: ["a"] }, undefined));
});

test("fitSize: every slot on screen, chapters starting rows of their own", () => {
  const s = fitSize([500], 1200, 700);
  const cols = Math.floor((1200 + 8) / (s + 8));
  const rowH = s + (s < 56 ? 0 : 18) + 8;
  assert.ok(Math.ceil(501 / cols) * rowH + 34 <= 700, `size ${s}`);
  assert.ok(fitSize([500], 1200, 700) >= 12 && fitSize([5], 1200, 700, { max: 240 }) === 240);
  // A few slots grow past the old 240 px, up to the most given.
  assert.ok(fitSize([5], 1200, 700) > 240 && fitSize([1], 1200, 700, { max: 500 }) === 500);
  assert.ok(fitSize([100, 100, 100], 1200, 700) <= fitSize([300], 1200, 700));
});

test("edgeSpeed: faster nearer an edge, none in the middle", () => {
  assert.equal(edgeSpeed(500, 0, 1000), 0);
  assert.ok(edgeSpeed(2, 0, 1000) < edgeSpeed(40, 0, 1000) && edgeSpeed(40, 0, 1000) < 0);
  assert.ok(edgeSpeed(998, 0, 1000) > edgeSpeed(960, 0, 1000) && edgeSpeed(960, 0, 1000) > 0);
});

test("zoomStep: ×1.15 bigger or smaller, at least 2 px, within the range", () => {
  assert.equal(zoomStep(120, 1), 138);
  assert.equal(zoomStep(120, -1), 104);
  assert.equal(zoomStep(16, -1), 14);
  assert.equal(zoomStep(13, -1), 12);
  assert.equal(zoomStep(12, -1), 12);
  assert.equal(zoomStep(230, 1, 240), 240);
  assert.equal(zoomStep(1000, 1), 1150);
  assert.equal(zoomStep(1150, 1), 1200);
  assert.equal(zoomStep(13, 1), 15);
  // From 120 to the cap in a dozen steps, not dozens.
  let s = 120, n = 0;
  while (s < 1200) [s, n] = [zoomStep(s, 1), n + 1];
  assert.ok(n <= 17, `${n} steps`);
  assert.equal(zoomStep(240, 1, 240), 240);
});
