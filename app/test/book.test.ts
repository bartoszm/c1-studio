import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { BookFormat } from "../src/lib/api";
import { centred, clamped, fitZoom, isValid, panned, placement, ppi, scaled, visible } from "../src/lib/bookCrop";
import { moved, nearCut, nearest, pageMargins, resized, snapLines } from "../src/lib/book";

type Vector = {
  aspect: number;
  frame: [number, number];
  crop: { zoom: number; cx: number; cy: number };
  px: number;
  clamped: { zoom: number; cx: number; cy: number };
  placement: { w: number; h: number; left: number; top: number };
  visible: { dx: number; dy: number; width: number; height: number };
  ppi: number;
  fit: number;
};

const vectors: Vector[] = JSON.parse(
  readFileSync(new URL("../../crates/c1projects/crop_vectors.json", import.meta.url), "utf8"),
).vectors;

const close = (a: number, b: number, what: string) =>
  assert.ok(Math.abs(a - b) <= 1e-9 * Math.max(1, Math.abs(b)), `${what}: ${a} != ${b}`);

test("the crop math gives what the vectors Rust reads say", () => {
  assert.ok(vectors.length >= 40);
  vectors.forEach((v, n) => {
    const frame = v.frame[0] / v.frame[1];
    close(fitZoom(v.aspect, frame), v.fit, `${n} fit`);
    const c = clamped(v.crop, v.aspect, frame);
    close(c.zoom, v.clamped.zoom, `${n} zoom`);
    close(c.cx, v.clamped.cx, `${n} cx`);
    close(c.cy, v.clamped.cy, `${n} cy`);
    const p = placement(c, v.aspect, frame);
    for (const k of ["w", "h", "left", "top"] as const) close(p[k], v.placement[k], `${n} ${k}`);
    const seen = visible(c, v.aspect, frame);
    for (const k of ["dx", "dy", "width", "height"] as const) close(seen[k], v.visible[k], `${n} ${k}`);
    close(ppi(c, v.aspect, frame, v.px, v.frame[0]), v.ppi, `${n} ppi`);
    assert.ok(isValid(c), `${n}: a clamped crop is valid`);
  });
});

test("a crop starts on the subject, pans and scales within bounds", () => {
  const c = clamped(centred([0.8, 0.3]), 1.5, 0.8);
  assert.equal(c.zoom, 1);
  const p = placement(c, 1.5, 0.8);
  assert.ok(p.left <= 0 && p.left + p.w >= 1 && p.top <= 0 && p.top + p.h >= 1);
  assert.deepEqual(centred(null), { zoom: 1, cx: 0.5, cy: 0.5 });
  // Dragged far right: the photo's left edge stops at the frame's.
  const far = panned(c, 1.5, 0.8, 5, 0);
  assert.ok(Math.abs(placement(far, 1.5, 0.8).left) < 1e-12);
  assert.equal(scaled(c, 1.5, 0.8, 100).zoom, 4);
  assert.equal(scaled(c, 1.5, 0.8, 0.01).zoom, fitZoom(1.5, 0.8));
  assert.ok(!isValid({ zoom: 5, cx: 0.5, cy: 0.5 }));
});

const format: BookFormat = { width: 240, height: 300, bleed: 3, margins: { outer: 15, inner: 20, top: 18, bottom: 26 } };

test("the left page has its outer margin on the left", () => {
  assert.equal(pageMargins(format, 0).left, 15 / 240);
  assert.equal(pageMargins(format, 1).left, 20 / 240);
  const { xs, ys } = snapLines(format, [{ x: 0.3, y: 0.2, w: 0.4, h: 0.5 }]);
  assert.ok(xs.includes(1 + 20 / 240) && xs.includes(0.7) && ys.includes(0.7));
});

test("a frame moved snaps to a line near it, else to the grid", () => {
  const rect = { x: 0.2, y: 0.2, w: 0.5, h: 0.5 };
  // Its left edge 1 mm off the left margin: onto it, with a guide.
  const m = moved(format, rect, 15 / 240 - 0.2 + 1 / 240, 0, []);
  close(m.rect.x, 15 / 240, "x on the margin");
  assert.deepEqual(m.guides[0], { x: 15 / 240 });
  // Far from any line: to the 5 mm grid.
  const g = moved(format, rect, 0.013, 0.0, []);
  close((g.rect.x * 240) / 5, Math.round((g.rect.x * 240) / 5), "on the grid");
  // Its right edge near another frame's left edge.
  const other = { x: 1.2, y: 0.1, w: 0.5, h: 0.5 };
  const r = moved(format, rect, 1.2 - 0.7 - 0.5 / 240, 0, [other]);
  close(r.rect.x + r.rect.w, 1.2, "touching the other");
  // Kept on the spread.
  assert.equal(moved(format, rect, 5, 5, []).rect.x, 2.02 - 0.5);
  assert.equal(nearest(0.5, [0.1, 0.49, 0.52], 0.05)?.at, 0.49);
  assert.equal(nearest(0.5, [0.1], 0.05), null);
});

test("a frame resized snaps its edges and keeps its least size", () => {
  const rect = { x: 0.2, y: 0.2, w: 0.5, h: 0.5 };
  const r = resized(format, rect, "se", 0.5 - 0.7 + 1 - 20 / 240 - 0.5 + 0.001, 0, []);
  assert.ok(r.rect.w > 0);
  const small = resized(format, rect, "e", -1, 0, []);
  close(small.rect.w, 15 / 240, "15 mm at least");
  const up = resized(format, rect, "n", 0, 1, []);
  close(up.rect.h, 15 / 300, "15 mm at least");
  close(up.rect.y + up.rect.h, 0.7, "the bottom edge stays");
});

test("a frame's centre snaps to a page's centre and to another frame's", () => {
  const rect = { x: 0.1, y: 0.1, w: 0.3, h: 0.2 };
  // Its centre 1 mm right of the left page's centre (0.5).
  const m = moved(format, rect, 0.5 - 0.25 + 1 / 240, 0, []);
  close(m.rect.x + m.rect.w / 2, 0.5, "centred on the page");
  assert.ok(m.guides.some((g) => "x" in g && Math.abs(g.x - 0.5) < 1e-9));
  const other = { x: 1.2, y: 0.6, w: 0.4, h: 0.3 };
  const c = moved(format, rect, 1.4 - 0.25 - 1 / 240, 0, [other]);
  close(c.rect.x + c.rect.w / 2, 1.4, "centred under the other frame");
});

test("a frame between two others snaps to equal gaps, or to a gap as wide as another", () => {
  const a = { x: 1.1, y: 0.3, w: 0.2, h: 0.2 };
  const b = { x: 1.6, y: 0.3, w: 0.2, h: 0.2 };
  const rect = { x: 0.2, y: 0.32, w: 0.08, h: 0.1 };
  const to = (x: number, others: typeof a[]) => moved(format, rect, x - rect.x, 0, others);
  // Between them (a ends at 1.3, b starts at 1.6): equal gaps put it at 1.41; 1 mm off.
  const m = to(1.41 + 1 / 240, [a, b]);
  close(m.rect.x, 1.41, "equal gaps");
  assert.equal(m.guides.filter((g) => "gap" in g).length, 2);
  // Right of c, as far from it as c is from a (0.2).
  const c = { x: 1.5, y: 0.3, w: 0.1, h: 0.2 };
  const n = to(1.8 + 1 / 240, [a, c]);
  close(n.rect.x, 1.8, "the same gap");
  assert.ok(n.guides.some((g) => "gap" in g && Math.abs(g.from - 1.3) < 1e-9 && Math.abs(g.to - 1.5) < 1e-9), "the gap it matches is marked");
});

test("a text frame is resized down to 5 mm", () => {
  const rect = { x: 0.2, y: 0.2, w: 0.5, h: 0.5 };
  close(resized(format, rect, "e", -1, 0, [], 5).rect.w, 5 / 240, "5 mm");
});

test("a corner dragged past the page stops at the bleed's edge and the frame stays where it was", () => {
  const caption = { x: 0.06, y: 0.93, w: 0.5, h: 0.04 };
  const r = resized(format, caption, "se", 0.1, 0.5, [], 5).rect;
  close(r.y, 0.93, "its top stays");
  close(r.y + r.h, 1.02, "its bottom at the bleed's edge");
  const l = resized(format, caption, "nw", -1, -2, [], 5).rect;
  close(l.x, -0.02, "its left at the bleed's edge");
  close(l.y, -0.02, "its top at the bleed's edge");
});

test("equal gaps: none between frames butted together, and only along the row it is dragged to", () => {
  const a = { x: 1.1, y: 0.3, w: 0.2, h: 0.2 };
  const b = { x: 1.3, y: 0.3, w: 0.2, h: 0.2 }; // butted to a
  const rect = { x: 0.2, y: 0.32, w: 0.08, h: 0.1 };
  const m = moved(format, rect, 1.6 - 0.2, 0, [a, b]);
  assert.ok(!m.guides.some((g) => "gap" in g && g.to - g.from < 1e-6), "no gap of nothing");
  // Two frames 0.3 apart; dragged diagonally well below their row: no equal gap across.
  const c = { x: 1.1, y: 0.1, w: 0.1, h: 0.1 };
  const d = { x: 1.5, y: 0.1, w: 0.1, h: 0.1 };
  const n = moved(format, { x: 1.31, y: 0.12, w: 0.08, h: 0.06 }, 0.0, 0.6, [c, d]);
  assert.ok(!n.guides.some((g) => "gap" in g && g.gap === "x"), "not the row it left");
});

test("a text nearer the cut than 5 mm is named, and one past the edge more so", () => {
  const f = { width: 200, height: 250 };
  // 20 mm in from every edge of the right page: safe.
  assert.equal(nearCut({ x: 1.1, y: 0.08, w: 0.8, h: 0.5 }, f), "");
  // 2 mm from the left page's outer edge.
  assert.match(nearCut({ x: 0.01, y: 0.2, w: 0.5, h: 0.1 }, f), /2 mm from the page's edge/);
  // Its bottom 2.5 mm past the trim.
  assert.match(nearCut({ x: 1.1, y: 0.9, w: 0.5, h: 0.11 }, f), /past the page's edge/);
});
