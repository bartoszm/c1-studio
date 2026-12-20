import { test } from "node:test";
import assert from "node:assert/strict";
import type { LaidWall, FrameType, LaidPrint, ShowFrame, WallsLayout } from "../src/lib/api";
import { arrangeHint, autoName, cm, copyOf, countOf, fitNote, frameCounts, frameMenu, frameProblem, frameText, frameUsed, kindOf, kindText, movedPrint, newFrame, newWall, parseCm, parseCm0, printList, printRows, reassignedPrints, sizeText, wallDims, withCount } from "../src/lib/walls";

test("inserting a wall reports only prints that changed walls, in display order", () => {
  const make = (id: string, ...numbers: number[]) =>
    ({ id, prints: numbers.map((number) => ({ slot: "s" + number, number })) }) as LaidWall;
  const before = [make("A", 1, 2, 3, 4, 5), make("B", 6, 7)];
  assert.deepEqual(reassignedPrints(before, [before[0], make("C", 6, 7, 8), make("B")]), [6, 7]);
  assert.deepEqual(reassignedPrints(before, [...before, make("C", 8)]), []);
  assert.deepEqual(reassignedPrints(before, [before[1], before[0]]), []);
});

const wall = { width_mm: 5000, height_mm: 3000 };
const base = { x: 1000, y: 1180, w: 740, h: 540 };

test("a dragged print snaps its centre to the centre line and the wall's middle", () => {
  const centreY = 3000 - 1450;
  // Its centre 8 mm under the line, and 6 mm left of the middle: both pulled in.
  const start = { ...base };
  const got = movedPrint(wall, base, start, 2500 - 370 - 1000 - 6, centreY - 270 - 1180 + 8, [], centreY, 15);
  assert.equal(got.rect.x + got.rect.w / 2, 2500);
  assert.equal(got.rect.y + got.rect.h / 2, centreY);
  assert.deepEqual(got.guides, [{ x: 2500 }, { y: centreY }]);
  assert.deepEqual(got.offset, [Math.round(got.rect.x - base.x), Math.round(got.rect.y - base.y)]);
});

test("the centre line wins over another print's line nearer still", () => {
  const centreY = 1550;
  // Its centre 60 mm under the line; its bottom 20 mm from another print's centre.
  const other = { x: 3000, y: 1590, w: 740, h: 540 };
  const start = { x: 1000, y: centreY + 60 - 270, w: 740, h: 540 };
  const got = movedPrint(wall, start, start, 0, 0, [other], centreY, 100);
  assert.equal(got.rect.y + got.rect.h / 2, centreY);
});

test("away from any line a print moves on a 1 cm grid from where its wall puts it", () => {
  const got = movedPrint(wall, base, base, 123, -47, [], 99999, 15);
  assert.deepEqual(got.offset, [120, -50]);
  assert.deepEqual(got.guides, []);
});

test("a print's edge snaps to another print's, and it stays on the wall", () => {
  const other = { x: 2000, y: 1180, w: 740, h: 540 };
  const got = movedPrint(wall, base, base, 2000 - 1000 - 740 - 80 + 5, 0, [other], 99999, 10);
  // Its right edge is 75 mm short of the other's left edge: no line within 10 mm, grid then.
  assert.equal(got.guides.length, 1); // the tops line up (y)
  const near = movedPrint(wall, base, base, 2000 - 1740 + 4, 0, [other], 99999, 10);
  assert.equal(near.rect.x + near.rect.w, 2000);
  const far = movedPrint(wall, base, base, -9000, 9000, [], 99999, 1);
  assert.equal(far.rect.x, -370);
  assert.equal(far.rect.y, 3000 - 270);
});

test("sizes are typed in cm and kept in mm", () => {
  assert.equal(parseCm("50"), 500);
  assert.equal(parseCm(" 42,5 "), 425);
  assert.equal(parseCm("0"), null);
  assert.equal(parseCm("ten"), null);
  assert.equal(cm(425), "42.5");
  assert.equal(sizeText({ type: "exact", w_mm: 400, h_mm: 900, turns: false }), "40 × 90 cm as given");
  assert.equal(sizeText({ type: "long_edge", long_mm: 500 }), "long edge 50 cm");
});

test("a frame says its size, mat, face and fit, and what is wrong with it", () => {
  const f = newFrame("f1", true);
  assert.equal(frameText(f), "50 × 70 cm, mat 5, face 2, fits");
  assert.equal(frameText({ ...f, outer: false }), "50 × 70 cm glass, mat 5, face 2, fits");
  assert.match(frameProblem({ ...f, size: { type: "exact", w_mm: 140, h_mm: 140, turns: true } }) ?? "", /face and the mat/);
  assert.equal(frameProblem({ ...f, outer: false, size: { type: "exact", w_mm: 140, h_mm: 140, turns: true } }), null);
  assert.equal(frameText({ ...f, mat_mm: 0, fit: "fill" }), "50 × 70 cm, no mat, face 2, fills (crops)");
  assert.equal(frameText({ ...f, size: { type: "long_edge", long_mm: 400 } }), "long edge 40 cm, mat 5, face 2");
  assert.equal(frameProblem(f), null);
  assert.match(frameProblem({ ...f, name: " " }) ?? "", /name/);
  assert.match(frameProblem({ ...f, size: { type: "exact", w_mm: 100, h_mm: 100, turns: true }, mat_mm: 50 }) ?? "", /no room/);
  assert.match(frameProblem({ ...f, size: { type: "long_edge", long_mm: 9000 } }) ?? "", /long edge/);
  assert.equal(fitNote({ fitted: false, crop: 0 }), "");
  assert.equal(fitNote({ fitted: true, crop: 0 }), "fitted");
  assert.equal(fitNote({ fitted: false, crop: 0.333 }), "cropped 33%");
});

test("the print list has a line for each print hung, and the frames counted", () => {
  const print = (n: number, key: string | null, glass: [number, number]): LaidPrint => ({
    slot: `s${n}`,
    key,
    number: n,
    base: { x: 0, y: 0, w: 0, h: 0 },
    offset: [0, 0],
    frame: { x: 0, y: 0, w: glass[0] + 40, h: glass[1] + 40 },
    opening: { x: 0, y: 0, w: glass[0] - 100, h: glass[1] - 100 },
    glass,
    frame_id: n === 3 ? "small" : "show",
    own_frame: n === 3,
    own: n === 1 ? ["mat"] : [],
    fitted: n === 2,
    crop: 0,
    shape_known: true,
    off_wall: false,
    too_small: false,
  });
  const laid = {
    hang: {} as WallsLayout["hang"],
    walls: [
      { id: "w1", name: "North", width_mm: 5000, height_mm: 3000, arrange: {} as never, pinned: false, review: [], prints: [print(1, "a", [700, 500]), print(2, null, [500, 700])], over_w: 0, over_h: 0 },
      { id: "w2", name: "East", width_mm: 5000, height_mm: 3000, arrange: {} as never, pinned: false, review: [], prints: [print(3, "b", [300, 400])], over_w: 0, over_h: 0 },
    ],
    unplaced: [],
  } satisfies WallsLayout;
  const frameName = (id: string) => (id === "show" ? "50×70, mat 5" : "30×40");
  const lines = printList(printRows(laid, (k) => `${k}.raf`, frameName)).split("\n");
  assert.equal(lines.length, 4);
  assert.deepEqual(lines[1].split("\t"), ["North", "1", "a.raf", "50×70, mat 5 (own mat)", "74 × 54", "70 × 50", "60 × 40", ""]);
  assert.equal(lines[2].split("\t")[2], "(wanted)");
  assert.equal(lines[2].split("\t")[7], "fitted");
  assert.equal(lines[3].split("\t")[3], "30×40");
  // A name keeps to its cell, and is never a formula.
  const odd = printList(printRows(laid, () => "=HYPERLINK(1)\tx\ny", frameName)).split("\n");
  assert.equal(odd.length, 4);
  assert.equal(odd[1].split("\t")[2], "'=HYPERLINK(1) x y");
  assert.deepEqual(frameCounts(laid), ["2 × 54 × 74 cm", "1 × 34 × 44 cm"]);
});

test("every arrangement has words and a hint; even gaps says the columns do not line up", () => {
  for (const k of [{ type: "row" }, { type: "rows", n: 2 }, { type: "grid", cols: 3 }, { type: "even", cols: 3 }, { type: "symmetric" }] as const) {
    assert.ok(kindText(k) && arrangeHint(k), k.type);
  }
  assert.equal(kindText({ type: "even", cols: 4 }), "Even gaps, 4 across");
  assert.match(arrangeHint({ type: "even", cols: 4 }), /exactly a gap/);
  assert.match(arrangeHint({ type: "grid", cols: 4 }), /size of the largest/);
  assert.equal(arrangeHint({ type: "unknown" }), "");
});

test("a library frame is copied into the show once, and a size may be 0 where it means none", () => {
  const f = newFrame("lib", true);
  const { id, add } = copyOf(f, [], "new");
  assert.equal(id, "new");
  assert.deepEqual(add, [{ action: "add_frame", frame: { frame: { ...f, id: "new" }, from: "lib" } }]);
  assert.deepEqual(copyOf(f, [{ frame: { ...f, id: "kept" }, from: "lib" }], "new"), { id: "kept", add: [] });
  assert.deepEqual([parseCm0(" 0 "), parseCm0("2,5"), parseCm0("-1"), parseCm("0")], [0, 25, null, null]);
});

test("a frame's name follows what it is", () => {
  assert.equal(autoName({ size: { type: "exact", w_mm: 400, h_mm: 500, turns: true }, mat_mm: 30, outer: true }), "40×50, mat 3");
  assert.equal(autoName({ size: { type: "long_edge", long_mm: 400 }, mat_mm: 0, outer: true }), "Long edge 40, no mat");
  assert.equal(autoName({ size: { type: "exact", w_mm: 400, h_mm: 900, turns: false }, mat_mm: 50, outer: true }), "40×90 as given, mat 5");
  assert.equal(autoName({ size: { type: "exact", w_mm: 500, h_mm: 700, turns: true }, mat_mm: 50, outer: false }), "50×70 glass, mat 5");
});

test("a wall's measurements: its size, the hang's rules, and the picked print's distances", () => {
  const hang = { centre_mm: 1450, frame: "f", side_mm: 300, top_mm: 300, floor_mm: 500, chapter_start: "new_wall" } as const;
  const wall = { width_mm: 5000, height_mm: 3000 };
  const bare = wallDims(wall, hang, null, [], 100);
  const by = (label: RegExp, ds = bare) => ds.find((d) => label.test(d.label));
  const centre = by(/^centre/)!;
  assert.equal(centre.label, "centre 145 cm");
  assert.deepEqual([centre.y1, centre.y2], [3000, 1550]);
  assert.deepEqual([by(/^5000|^500 cm/)?.label, bare[1].label], ["500 cm", "300 cm"]);
  assert.equal(bare.filter((d) => d.kind === "rule").map((d) => d.label).join(" | "), "centre 145 cm | clear 30 cm | clear 50 cm | clear 30 cm");
  // A print 70 × 50 at x 1000, its bottom 120 cm above the floor; another 8 cm right of it.
  const pick = { x: 1000, y: 1300, w: 700, h: 500 };
  const next = { x: 1780, y: 1350, w: 400, h: 400 };
  const ds = wallDims(wall, hang, pick, [next], 100).filter((d) => d.kind === "print");
  const labels = ds.map((d) => d.label);
  assert.ok(labels.includes("70 cm") && labels.includes("50 cm"), labels.join());
  assert.ok(labels.includes("top 170 cm") && labels.includes("floor 120 cm"), labels.join());
  assert.ok(labels.includes("100 cm"), "from the wall's left edge");
  assert.ok(labels.includes("8 cm"), "the gap to the next print");
});

test("a Frame menu has the frame used last first, and only the library's the show has no copy of", () => {
  const f = (id: string): FrameType => newFrame(id, true, id);
  const show: ShowFrame[] = [{ frame: f("a"), from: null }, { frame: f("b"), from: "lib1" }, { frame: f("c"), from: null }];
  const library = [f("lib1"), f("lib2")];
  const ids = (m: ReturnType<typeof frameMenu>) => [m.show.map((x) => x.frame.id), m.library.map((x) => x.id)];
  assert.deepEqual(ids(frameMenu(show, library, "c")), [["c", "a", "b"], ["lib2"]]);
  // None used yet, or one that has left the show: as the show has them.
  assert.deepEqual(ids(frameMenu(show, library, undefined)), [["a", "b", "c"], ["lib2"]]);
  assert.deepEqual(ids(frameMenu(show, [], "gone")), [["a", "b", "c"], []]);
});

test("the frame prints were given, however they were given it", () => {
  const frame = newFrame("new", true);
  assert.equal(frameUsed([{ action: "set_print_frame", slots: ["s"], frame: "x" }], "show"), "x");
  assert.equal(frameUsed([{ action: "set_print_frame", slots: ["s"], frame: null }], "show"), "show");
  assert.equal(frameUsed([{ action: "save_as_frame", slots: ["s"], frame: { frame, from: null } }], "show"), "new");
  assert.equal(frameUsed([{ action: "add_frame", frame: { frame, from: null } }], "show"), undefined);
});

test("a wall's layout keeps its count where the next one counts the same", () => {
  assert.deepEqual(kindOf("even", { type: "grid", cols: 5 }), { type: "even", cols: 5 });
  assert.deepEqual(kindOf("grid", { type: "rows", n: 4 }), { type: "grid", cols: 3 });
  assert.deepEqual(kindOf("rows", { type: "row" }), { type: "rows", n: 2 });
  assert.deepEqual(withCount({ type: "rows", n: 2 }, 40), { type: "rows", n: 10 });
  assert.deepEqual(withCount({ type: "even", cols: 3 }, 0), { type: "even", cols: 1 });
  assert.deepEqual(withCount({ type: "even", cols: 3 }, NaN), { type: "even", cols: 3 });
  assert.equal(countOf({ type: "symmetric" }), null);
});

test("new walls are as the settings have them, anything unreadable as walls start", () => {
  const start = { width_mm: 5000, height_mm: 3000, arrange: { kind: { type: "row" }, align: "centre", gap_mm: 80 } };
  for (const bad of [undefined, null, "x", {}, { width_mm: "400", height_mm: 5, arrange: { kind: { type: "spiral" }, align: 3, gap_mm: -1 } }]) assert.deepEqual(newWall(bad), start);
  const kept = { width_mm: 4000, height_mm: 2800, arrange: { kind: { type: "even", cols: 4 }, align: "top", gap_mm: 0 } };
  assert.deepEqual(newWall(kept), kept);
  assert.deepEqual(newWall({ ...kept, arrange: { kind: { type: "rows", n: 99 } } }).arrange.kind, { type: "rows", n: 10 });
});
