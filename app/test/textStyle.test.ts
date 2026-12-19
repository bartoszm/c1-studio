import { test } from "node:test";
import assert from "node:assert/strict";
import type { FontFamily, Look, Looks, TextStyles } from "../src/lib/api";
import {
  Echoes, folioNumber, withFolioPlace, fontGroups, hasWeights, boxMoved, boxResized, canon, cqwOf, frameLook, largestFitting, ownOf, textOf, folioAlign, fontStack, isOwn, lookVars, parseSize, PT_PER_MM, styleOf, withBox, withCaption, withSkip, withStyle,
} from "../src/lib/textStyle";

const EMPTY: TextStyles = { title: { style: {} }, text: { style: {} }, caption: { style: {} }, added: { style: {} }, folio: {} };
const look = (over: Partial<Look> = {}): Look => ({ font: null, size: 10, pt: 10, colour: "#2a2622", align: "start", valign: "top", leading: 1.2, weight: 400, italic: false, tracking: 0, case: "as_typed", back: null, ...over });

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

test("a value that comes back as it was sent is the window's own; any other is from elsewhere", () => {
  const e = new Echoes();
  e.sent({ a: 1 });
  e.sent({ a: 2 });
  assert.equal(e.outside({ a: 1 }), false, "still on its way");
  assert.equal(e.outside({ a: 2 }), false, "back");
  assert.equal(e.outside({ a: 1 }), true, "Ctrl+Z after it settled");
  assert.equal(e.outside({ a: 3 }), true);
});

test("a frame's text is named by what it is, and found among the book's own", () => {
  assert.deepEqual(textOf("s", "f", { type: "caption", slot: "x" }, false), { type: "caption", slot: "x" });
  assert.deepEqual(textOf("s", "f", { type: "text", text: "" }, false), { type: "frame", spread: "s", frame: "f" });
  assert.equal(textOf("s", "f", { type: "slot", slot: "x" }, false), null, "a photo");
  assert.deepEqual(textOf("s", "f", { type: "slot", slot: "x" }, true), { type: "slot", slot: "x" });
  const own = { of: { slot: "x", type: "caption" as const }, style: { size: 9 } };
  assert.equal(ownOf([own], { type: "caption", slot: "x" }), own);
  assert.equal(ownOf([own], { type: "caption", slot: "y" }), null);
});

test("an Auto text has no size of its own in the window: it is measured", () => {
  const css = frameLook(look({ size: "auto", align: "justify", valign: "bottom" }), { width: 240 });
  assert.ok(!css.includes("font-size"));
  assert.match(css, /text-align:justify;align-items:flex-end/);
  assert.match(frameLook(look(), { width: 240 }, false), /font-size:/);
  assert.ok(!frameLook(look(), { width: 240 }, false).includes("align-items"));
});

test("weight, slant, letter spacing and capitals are set on the frame and as the spread's variables", () => {
  const bold = look({ weight: 700, italic: true, tracking: 50, case: "upper" });
  assert.match(frameLook(bold, { width: 240 }), /font-weight:700;font-style:italic;letter-spacing:0.05em;text-transform:uppercase;/);
  // One text set back to plain over a bold kind: plain written out, not left to the kind.
  assert.match(frameLook(look(), { width: 240 }), /font-weight:400;font-style:normal;letter-spacing:0em;text-transform:none;/);
  const looks = { title: bold, text: look(), caption: look(), added: look(), folio: look() };
  assert.match(lookVars(looks, { width: 240 }), /--title-weight:700;--title-style:italic;--title-ls:0.05em;--title-tt:uppercase/);
});

test("the largest size that fits is found to a thousandth, growing or shrinking", () => {
  assert.ok(Math.abs(largestFitting(0.1, 10, (v) => v <= 3.3) - 3.3) < 0.002);
  assert.equal(largestFitting(1, 10, () => true), 10);
  assert.equal(largestFitting(1, 10, () => false), 1);
});

test("the font list: this book's first, faces for books, then by kind, as searched", () => {
  const fam = (name: string, kind: FontFamily["kind"], weights = [400, 700]): FontFamily => ({ name, kind, weights, italic: true });
  const all = [fam("Arial", "sans"), fam("Bahnschrift", "sans", [300, 400, 700]), fam("Consolas", "mono"), fam("Georgia", "serif"), fam("Segoe Script", "script"), fam("Webdings", "other")];
  const groups = fontGroups(all, "", ["Consolas", "Consolas", "Gone Font"]);
  assert.deepEqual(groups.map((g) => g.title), ["In this book", "Suggested for books", "Serif", "Sans serif", "Script", "Monospace", "Symbols and other"]);
  assert.deepEqual(groups[0].families.map((f) => f.name), ["Consolas"], "once, and only fonts this machine has");
  assert.deepEqual(groups[1].families.map((f) => f.name), ["Georgia", "Bahnschrift"]);
  const found = fontGroups(all, "  gEo ", []);
  assert.deepEqual(found.map((g) => [g.title, g.families.map((f) => f.name)]), [["Suggested for books", ["Georgia"]], ["Serif", ["Georgia"]]]);
  assert.deepEqual(fontGroups(all, "zzz", []), []);
  assert.ok(hasWeights(all[1]) && !hasWeights(all[0]) && !hasWeights(undefined));
});

test("a box behind the words is the frame's background, and none when unset", () => {
  const f = { width: 240 };
  assert.ok(frameLook(look({ back: "#ffffffcc" }), f).includes("background:#ffffffcc;"));
  assert.ok(!frameLook(look(), f).includes("background"));
});

test("page numbers count on from the start set, and the defaults are left out as the book writes them", () => {
  const f = { show: true, not_on: [] };
  assert.equal(folioNumber(f, 5), 5);
  assert.equal(folioNumber({ ...f, start: 11 }, 1), 11);
  assert.equal(folioNumber({ ...f, start: 11 }, 3), 13);
  assert.deepEqual(withFolioPlace(f, 11, true), { show: true, not_on: [], start: 11, at: "top" });
  assert.deepEqual(withFolioPlace({ ...f, start: 11, at: "top" }, 1, false), { show: true, not_on: [] });
});
