import assert from "node:assert/strict";
import { test } from "node:test";
import { MAIN, changedPage, changedText, onPage, newCover, asShown, grown, stopAt, stopsOf, textsOf, withPage } from "../src/lib/cover";

test("the cover stands round the spreads, its inner pages on them where there is room", () => {
  assert.deepEqual(stopsOf(2, false, true, true), [{ spread: 0 }, { spread: 1 }]);
  assert.deepEqual(stopsOf(2, true, true, true), [{ cover: [null, "front"] }, { spread: 0 }, { spread: 1 }, { cover: ["back", null] }]);
  const own = stopsOf(1, true, false, false);
  assert.deepEqual(own.slice(1, -1), [{ cover: ["inside_front", null] }, { spread: 0 }, { cover: [null, "inside_back"] }]);
  assert.deepEqual(stopsOf(0, true, false, false)[1], { cover: ["inside_front", "inside_back"] });
});

test("the stop shown: a cover page's own, else the spread it is on", () => {
  const stops = stopsOf(2, true, true, false);
  assert.equal(stopAt(stops, "front", 1), 0);
  assert.equal(stopAt(stops, "inside_front", 0), 1);
  assert.equal(stopAt(stops, "inside_back", 1), 3);
  assert.equal(stopAt(stops, null, 1), 2);
  assert.equal(stopAt(stopsOf(0, false, false, false), null, -1), -1);
});

test("a change to one page leaves the others, and what is unset goes", () => {
  const cover = withPage(newCover(), "back", { layout: "full", photo: "k" });
  assert.deepEqual(cover.back, { layout: "full", photo: "k", style: {} });
  assert.deepEqual(withPage(cover, "back", { photo: undefined }).back, { layout: "full", style: {} });
  assert.deepEqual(cover.front, newCover().front);
});

test("a photo round the cover is the front's, changed from either side", () => {
  const around = changedPage(newCover(), "back", { layout: "around" });
  assert.equal(around.front.layout, "around");
  assert.equal(around.back.layout, "blank");
  const crop = { key: "k", crop: { zoom: 1, cx: 0.4, cy: 0.5 } };
  const with_ = changedPage(changedPage(around, "back", { photo: "k" }), "back", { crop });
  assert.deepEqual([with_.front.photo, with_.front.crop, with_.back.photo], ["k", crop, undefined]);
  assert.deepEqual([asShown(with_, "back").photo, asShown(with_, "back").layout], ["k", "around"]);
  const words = changedPage(with_, "back", { text: "x" });
  assert.deepEqual([words.back.text, words.front.text, words.front.photo], ["x", undefined, "k"]);
  assert.equal(changedPage(with_, "back", { photo: undefined }).front.photo, undefined);
  const ended = changedPage(with_, "back", { layout: "full" });
  assert.deepEqual([ended.front.layout, ended.back.layout, ended.front.photo], ["photo_title", "full", "k"]);
});

test("texts added to a page are changed and taken away one at a time", () => {
  const text = (t: string) => ({ text: t, at: { x: 0.25, y: 0.45, w: 0.5, h: 0.08 }, style: {} });
  const page = { ...newCover().back, more: [text("a"), text("b")] };
  assert.deepEqual(changedText(page, 1, { text: "c" }).more?.map((t) => t.text), ["a", "c"]);
  assert.deepEqual(changedText(page, 0, null).more?.map((t) => t.text), ["b"]);
  assert.deepEqual(changedText(page, MAIN, { text: "x" }), { text: "x" });
  const none = withPage({ ...newCover(), back: { ...page, more: [text("a")] } }, "back", { more: [] });
  assert.equal("more" in none.back, false);
  assert.deepEqual(onPage({ x: 1.8, y: -0.1, w: 0.5, h: 0.1 }, 1), { x: 0.5, y: 0, w: 0.5, h: 0.1 });
});

test("a box grown for longer words stays where its words stand, on its page", () => {
  const near = (r: object, w: number[]) => Object.values(r).forEach((v, i) => assert.ok(Math.abs(v - w[i]) < 1e-9, `${Object.values(r)} is not ${w}`));
  const box = { x: 1.4, y: 0.4, w: 0.2, h: 0.1 };
  near(grown(box, 0.5, 0.2, { align: "start", valign: "top" }, 1), [1.4, 0.4, 0.5, 0.2]);
  near(grown(box, 0.5, 0.2, { align: "centre", valign: "middle" }, 1), [1.25, 0.35, 0.5, 0.2]);
  near(grown(box, 0.3, 0.2, { align: "end", valign: "bottom" }, 1), [1.3, 0.3, 0.3, 0.2]);
  near(grown({ ...box, x: 1.7 }, 0.6, 0.1, { align: "start", valign: "top" }, 1), [1.4, 0.4, 0.6, 0.1]);
});

test("the texts of a cover page in turn: its words, then those added", () => {
  const laid = (text: unknown, more: number) => ({ text, more: Array(more).fill({}) }) as unknown as Parameters<typeof textsOf>[0];
  assert.deepEqual(textsOf(laid({}, 2)), [MAIN, 0, 1]);
  assert.deepEqual(textsOf(laid(null, 1)), [0]);
});
