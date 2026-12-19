import { test } from "node:test";
import assert from "node:assert/strict";
import type { Look, Looks, TextStyles } from "../src/lib/api";
import {
  boxMoved, boxResized, canon, cqwOf, folioAlign, fontStack, isOwn, lookVars, parseSize, PT_PER_MM, styleOf, withBox, withCaption, withSkip, withStyle,
} from "../src/lib/textStyle";

const EMPTY: TextStyles = { title: { style: {} }, text: { style: {} }, caption: { style: {} }, added: { style: {} }, folio: {} };
const look = (over: Partial<Look> = {}): Look => ({ font: null, size: 10, pt: 10, colour: "#2a2622", align: "start", valign: "top", leading: 1.2, ...over });

test("a size in points is hundredths of the spread's width as the window draws it", () => {
  // 3.1 cqw of a 480 mm spread is 14.88 mm.
  const pt = 14.88 * PT_PER_MM;
  assert.ok(Math.abs(cqwOf(pt, { width: 240 }) - 3.1) < 1e-9);
});

test("each kind's look is a set of CSS variables, the font quoted and safe", () => {
  const looks: Looks = { title: look({ align: "centre", valign: "middle" }), text: look(), caption: look({ font: 'Bad"}Font' }), added: look(), folio: look() };
  const css = lookVars(looks, { width: 240 });
  assert.match(css, /--title-align:center;--title-v:center/);
  assert.match(css, /--caption-font:"BadFont", Georgia/);
  assert.ok(!css.includes("}"));
  assert.equal(fontStack(null).startsWith("Georgia"), true);
});

test("a page number's start is the page's outer edge and its end the inner", () => {
  assert.equal(folioAlign("start", 0), "left");
  assert.equal(folioAlign("start", 1), "right");
  assert.equal(folioAlign("end", 0), "right");
  assert.equal(folioAlign("end", 1), "left");
  assert.equal(folioAlign("centre", 1), "center");
});

test("a style patched keeps the rest, and a value taken away is the book window's again", () => {
  let s = withStyle(EMPTY, "caption", { font: "Inter", size: 8 });
  s = withStyle(s, "caption", { size: undefined });
  assert.deepEqual(styleOf(s, "caption"), { font: "Inter" });
  assert.ok(isOwn(s, "caption"));
  assert.ok(!isOwn(s, "title"));
  s = withStyle(s, "folio", { align: "centre" });
  assert.deepEqual(s.folio, { align: "centre" });
  s = withBox(s, "title", { x: 0, y: 0, w: 1, h: 0.2 });
  assert.ok(isOwn(s, "title"));
  assert.equal(withBox(s, "title", null).title.frame, undefined);
  assert.ok(isOwn(withCaption(EMPTY, { height: 0.06 }), "caption"));
  assert.deepEqual(withCaption(withCaption(EMPTY, { height: 0.06 }), { height: undefined }).caption, { style: {} });
});

test("the size field reads points, nothing for the window's size, and refuses the rest", () => {
  assert.equal(parseSize("9"), 9);
  assert.equal(parseSize(" 10,55 pt"), 10.6);
  assert.equal(parseSize(""), undefined);
  assert.equal(parseSize("1"), null);
  assert.equal(parseSize("big"), null);
});

test("page number rules turn on and off", () => {
  const f = withSkip({ show: true, not_on: ["blank"] }, "title_page", true);
  assert.deepEqual(f.not_on, ["title_page", "blank"], "in the book's order");
  assert.deepEqual(withSkip(f, "blank", false).not_on, ["title_page"]);
});

test("a default box snaps to the margin box's edges and middle and stays inside it", () => {
  const r = { x: 0.1, y: 0.1, w: 0.5, h: 0.2 };
  assert.deepEqual(boxMoved(r, -0.09, 0), { ...r, x: 0 });
  // Its middle on the middle.
  assert.ok(Math.abs(boxMoved(r, 0.16, 0).x - 0.25) < 1e-9);
  assert.equal(boxMoved(r, 2, 2).x, 0.5);
  assert.equal(boxMoved(r, 2, 2).y, 0.8);
  assert.equal(boxResized(r, 0.39, 0).w, 0.9);
  assert.ok(Math.abs(boxResized(r, 0.385, 0).w - 0.9) < 1e-9, "to the right edge");
  assert.equal(boxResized(r, -1, -1).w, 0.05);
});

test("the same styles read the same whichever order their keys were set in", () => {
  assert.equal(canon({ b: 1, a: { d: [1, { y: 2, x: 1 }], c: "s" } }), canon({ a: { c: "s", d: [1, { x: 1, y: 2 }] }, b: 1 }));
  assert.equal(canon({ a: undefined, b: 2 }), canon({ b: 2 }));
  assert.notEqual(canon({ a: 1 }), canon({ a: 2 }));
});
