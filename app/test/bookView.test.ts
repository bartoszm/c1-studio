import { test } from "node:test";
import assert from "node:assert/strict";
import type { BookFormat, BookPhoto, BookSpread, Edition, LaidFrame, LaidSpread, PageInfo, StoryChange } from "../src/lib/api";
import {
  CHAPTER_START, FORMAT_PRESETS, appliesToStory, changeText, nearOf, PAGE_TEMPLATES, aspectOf, captionSource, captionText, chapterName, chapterPageOn, chooseKey, cornerScale, cropOf,
  newBookChoice, newBookOf, pageCountText, pageFit, withPreset, cycledKey, formatProblem, formatText, frameAt, isPhoto, needsSharp, nudged, pagesText, removedChapterPages, sameCrop, sameFormat, sideOf, slotOf,
  stripWindow, takesPhoto, templateFrames, templateName, heavyCut, offeredLayouts, anchorsOf, chapterKeys, defaultLayoutName, droppedLayouts, droppedText,
  keysBetween, keysLeading, layoutEffect, layoutPages, leadOf, ownLayouts, pageCount, shiftedLayouts, shiftedText,
} from "../src/lib/bookView";

const F: BookFormat = { width: 240, height: 300, bleed: 3, margins: { outer: 15, inner: 20, top: 18, bottom: 26 } };
const close = (a: number, b: number, what = "") => assert.ok(Math.abs(a - b) < 1e-9, `${what}: ${a} != ${b}`);

const photo = (over: Partial<BookPhoto> = {}): BookPhoto => ({ key: "k", row: 1, state: "Ok", shown: [3000, 2000], caption: null, subject: null, ...over });
const frame = (over: Partial<LaidFrame> = {}): LaidFrame => ({
  id: "f",
  rect: { x: 0.1, y: 0.1, w: 0.5, h: 0.5 },
  content: { type: "slot", slot: "s1" },
  key: "k",
  crop: null,
  number: 1,
  ...over,
});

test("a page's templates sit within its margins, on its side", () => {
  for (const side of [0, 1] as const) {
    for (const t of PAGE_TEMPLATES) {
      for (const { rect } of templateFrames(t.id, side, F)) {
        assert.ok(rect.x >= side - 1e-9 && rect.x + rect.w <= side + 1 + 1e-9, `${t.id} on ${side}`);
        assert.ok(rect.y >= 0 && rect.y + rect.h <= 1 + 1e-9, t.id);
        assert.equal(sideOf(rect), side);
      }
    }
  }
  // The margin template is the page less its margins: the left page has the outer one on its left.
  const [m] = templateFrames("margin", 0, F);
  close(m.rect.x, 15 / 240, "x");
  close(m.rect.w, 1 - 35 / 240, "w");
  close(m.rect.y, 18 / 300, "y");
  close(templateFrames("margin", 1, F)[0].rect.x, 1 + 20 / 240, "right x");
});

test("templates hold as many frames as the backend says, the gap 5 mm", () => {
  const n = (t: Parameters<typeof templateFrames>[0]) => templateFrames(t, 0, F).length;
  assert.deepEqual(["blank", "full", "margin", "whole", "window", "two_tall", "two_wide", "three_wide", "four_column", "four", "text", "spread", "unknown"].map((t) => n(t as never)), [0, 1, 1, 1, 1, 2, 2, 3, 4, 4, 1, 1, 0]);
  // Whole photos are drawn 3:2, whatever the page.
  for (const t of ["whole", "three_wide", "four_column"] as const) {
    for (const { rect } of templateFrames(t, 0, F)) close((rect.w * F.width) / (rect.h * F.height), 1.5, t);
  }
  const [a, b] = templateFrames("two_tall", 0, F);
  close((b.rect.x - (a.rect.x + a.rect.w)) * F.width, 5, "gap");
  assert.ok(templateFrames("text", 1, F)[0].text);
  assert.deepEqual(templateFrames("spread", 1, F)[0].rect, { x: 0, y: 0, w: 2, h: 1 });
  assert.equal(templateName("two_wide"), "2 wide");
  assert.equal(templateName("spread"), "Spread");
});

test("a format is checked as the backend checks it", () => {
  assert.equal(formatProblem(F), null);
  for (const p of FORMAT_PRESETS) assert.equal(formatProblem({ ...F, width: p.width, height: p.height }), null, p.name);
  assert.match(formatProblem({ ...F, width: 40 })!, /50 to 1000/);
  assert.match(formatProblem({ ...F, bleed: 30 })!, /bleed/);
  assert.match(formatProblem({ ...F, bleed: -1 })!, /below 0/);
  assert.match(formatProblem({ ...F, bleed: Number.NaN })!, /below 0/);
  assert.match(formatProblem({ ...F, margins: { ...F.margins, outer: 100, inner: 100 } })!, /margins/);
  assert.ok(sameFormat(F, structuredClone(F)));
  assert.ok(!sameFormat(F, { ...F, margins: { ...F.margins, top: 19 } }));
  assert.equal(formatText(F), "24 × 30 cm");
  assert.equal(formatText({ ...F, width: 210, height: 297 }), "21 × 29.7 cm");
});

test("pages in words", () => {
  assert.equal(pagesText({ pages: [2, 3] }), "pp. 2–3");
  assert.equal(pagesText({ pages: [null, 1] }), "p. 1");
  assert.equal(pagesText({ pages: [null, null] }), "");
});

test("what a frame holds", () => {
  assert.ok(isPhoto(frame()));
  assert.ok(!isPhoto(frame({ key: null })));
  assert.ok(takesPhoto(frame({ content: { type: "empty" }, key: null })));
  assert.ok(!takesPhoto(frame({ content: { type: "caption", slot: "s1" } })));
  assert.equal(slotOf(frame({ content: { type: "caption", slot: "s2" } })), "s2");
  assert.equal(slotOf(frame({ content: { type: "text", text: "x" } })), null);
});

test("a crop is centred on the subject until set, and kept in bounds", () => {
  assert.equal(aspectOf(undefined), 1.5);
  assert.equal(aspectOf(photo({ shown: [2000, 3000] })), 2000 / 3000);
  // A landscape photo in a square frame: the subject at the left edge is as far left as it goes.
  const c = cropOf(frame(), photo({ subject: [0, 0.5] }), 1);
  close(c.zoom, 1);
  close(c.cx, 1 / 3, "cx");
  close(c.cy, 0.5, "cy");
  const set = cropOf(frame({ crop: { zoom: 2, cx: 0.5, cy: 0.5 } }), photo(), 1);
  assert.ok(sameCrop(set, { zoom: 2, cx: 0.5, cy: 0.5 }));
  assert.ok(!sameCrop(set, { zoom: 2.01, cx: 0.5, cy: 0.5 }));
});

test("the keyboard nudges a frame by millimetres, kept on the spread", () => {
  const r = { x: 0.5, y: 0.5, w: 0.2, h: 0.2 };
  const n = nudged(F, r, 1, -5);
  close(n.x, 0.5 + 1 / 240);
  close(n.y, 0.5 - 5 / 300);
  assert.equal(n.w, 0.2);
  assert.equal(nudged(F, { ...r, x: -0.02 }, -5, 0).x, -0.02);
  close(nudged(F, { ...r, x: 1.8 }, 50, 0).x, 2.02 - 0.2);
});

test("alternates cycle round the stack; the version's own sends none", () => {
  assert.equal(cycledKey(["a"], "a", 1), null);
  assert.equal(cycledKey(["a", "b", "c"], "a", 1), "b");
  assert.equal(cycledKey(["a", "b", "c"], "a", -1), "c");
  assert.equal(cycledKey(["a", "b", "c"], "c", 1), "a");
  assert.equal(chooseKey("a", "a"), null);
  assert.equal(chooseKey("b", "a"), "b");
});

test("a caption's source: the book's own, the catalog's, or none", () => {
  const e = { captions: { s1: "Mine" } };
  assert.equal(captionSource(e, "s1", photo({ caption: "C1" })), "own");
  assert.equal(captionText(e, "s1", photo({ caption: "C1" })), "Mine");
  assert.equal(captionSource(e, "s2", photo({ caption: "C1" })), "c1");
  assert.equal(captionText(e, "s2", photo({ caption: "C1" })), "C1");
  assert.equal(captionSource(e, "s2", photo()), "none");
  assert.equal(captionText(e, "s2", undefined), "");
  // An empty caption of the book's own is its own still: it hides the catalog's.
  assert.equal(captionSource({ captions: { s1: "" } }, "s1", photo({ caption: "C1" })), "own");
  // Only those typed here: Capture One's words are not shown.
  assert.equal(captionText(e, "s2", photo({ caption: "C1" }), "typed"), "");
  assert.equal(captionSource(e, "s2", photo({ caption: "C1" }), "typed"), "none");
  assert.equal(captionText(e, "s1", photo({ caption: "C1" }), "typed"), "Mine");
});

test("the strip draws what is on screen and a few more", () => {
  assert.deepEqual(stripWindow(0, 600, 142, 500, 2), [0, 7]);
  assert.deepEqual(stripWindow(1420, 600, 142, 500, 2), [8, 17]);
  assert.deepEqual(stripWindow(1e6, 600, 142, 10, 2), [10, 10]);
  assert.deepEqual(stripWindow(0, 0, 142, 3), [0, 3]);
  assert.deepEqual(stripWindow(0, 600, 142, 0), [0, 0]);
});

test("the preview only for photos drawn big", () => {
  assert.ok(!needsSharp(300, 1));
  assert.ok(needsSharp(300, 2));
  assert.ok(needsSharp(600, 1));
});

test("a corner scales by the ratio of its distances from the centre", () => {
  close(cornerScale(0, 0, 10, 0, 20, 0), 2);
  close(cornerScale(0, 0, 10, 0, 0, 5), 0.5);
  assert.equal(cornerScale(0, 0, 0.2, 0, 50, 0), 1);
});

test("the frame under a point: the topmost one that counts", () => {
  const frames = [
    { id: "a", rect: { x: 0, y: 0, w: 1, h: 1 } },
    { id: "b", rect: { x: 0.5, y: 0.5, w: 0.3, h: 0.3 } },
  ];
  assert.equal(frameAt(frames, 0.6, 0.6)?.id, "b");
  assert.equal(frameAt(frames, 0.6, 0.6, (f) => f.id !== "b")?.id, "a");
  assert.equal(frameAt(frames, 1.5, 0.5), null);
});

test("a chapter with no title is a part, numbered from 1", () => {
  assert.equal(chapterName("Night", 0), "Night");
  assert.equal(chapterName("", 0), "Part 1");
  assert.equal(chapterName("  ", 2), "Part 3");
  assert.deepEqual(
    CHAPTER_START.map((m) => m.name),
    ["Continue", "Title page", "Title spread"],
  );
});

const title = (section: string, x: number): LaidFrame => frame({ id: `t-${section}`, rect: { x, y: 0.36, w: 0.8, h: 0.16 }, content: { type: "section", section }, key: null, number: null });
const noPage: PageInfo = { slots: [], insert: null, chapter: null, auto: false, breaks: [], key: null, own: false, lead: null };
const laid = (frames: LaidFrame[]): LaidSpread => ({
  id: "s",
  template: ["text", "full"],
  pinned: false,
  review: [],
  cover: false,
  pages: [1, 2],
  after: null,
  slots: [],
  inserts: [],
  sides: [noPage, noPage],
  frames,
});
const kept = (over: Partial<BookSpread>): BookSpread => ({ id: "p", template: ["blank", "full"], review: false, after: null, slots: [], frames: [], opens: null, ...over });
const edition = (over: { untitled?: string[]; spreads?: BookSpread[] }): Pick<Edition, "layout"> => ({
  layout: {
    type: "book",
    format: F,
    rhythm: [],
    spreads: over.spreads ?? [],
    chapter_pages: "title_and_photo",
    untitled: over.untitled ?? [],
  },
});

test("a chapter page is the page its title's frame is on", () => {
  const s = laid([frame(), title("c2", 0.1)]);
  assert.equal(chapterPageOn(s, 0), "c2");
  assert.equal(chapterPageOn(s, 1), null);
  assert.equal(chapterPageOn(laid([title("c3", 1.1)]), 1), "c3");
});

test("chapter pages out of a book: taken out, or gone with another template, in the sequence's order", () => {
  const sections = [
    { id: "c1", title: "One" },
    { id: "c2", title: "Two" },
    { id: "c3", title: "" },
    { id: "c4", title: "Four" },
  ];
  // Taken out, in the sequence's order whatever the order kept.
  assert.deepEqual(removedChapterPages(edition({ untitled: ["c4", "c2"] }), [], sections, "title_spread"), ["c2", "c4"]);
  // A pinned spread that opened "Four" and shows its title nowhere: out too.
  const gone = edition({ spreads: [kept({ opens: "c4" })] });
  assert.deepEqual(removedChapterPages(gone, [laid([title("c1", 0.1)])], sections, "title_page"), ["c4"]);
  // Its title shown (on it, or before it once restored): not out.
  assert.deepEqual(removedChapterPages(gone, [laid([title("c4", 0.1)])], sections, "title_page"), []);
  // An untitled chapter has no page to lose with a template.
  assert.deepEqual(removedChapterPages(edition({ spreads: [kept({ opens: "c3" })] }), [], sections, "title_spread"), []);
  // A chapter no longer in the version is not listed.
  assert.deepEqual(removedChapterPages(edition({ untitled: ["gone"] }), [], sections, "title_spread"), []);
  // No chapter pages at all: nothing to restore one by one.
  assert.deepEqual(removedChapterPages(edition({ untitled: ["c2"] }), [], sections, "continue"), []);
  assert.deepEqual(removedChapterPages({ layout: { type: "unknown" } }, [], sections, "title_spread"), []);
});

test("a page's own pages go next to its slots, else the page itself, else its chapter's title", () => {
  const page = (over: Partial<PageInfo>): PageInfo => ({ slots: [], insert: null, chapter: null, auto: false, breaks: [], key: null, own: false, lead: null, ...over });
  assert.deepEqual(nearOf(page({ slots: ["a", "b"] }), "before"), { type: "slot", slot: "a" });
  assert.deepEqual(nearOf(page({ slots: ["a", "b"] }), "after"), { type: "slot", slot: "b" });
  assert.deepEqual(nearOf(page({ insert: "i" }), "after"), { type: "insert", insert: "i" });
  assert.deepEqual(nearOf(page({ chapter: "c" }), "before"), { type: "chapter", section: "c" });
  assert.equal(nearOf(page({ auto: true }), "before"), null);
});

test("a book's changes against its story, in words; only moves and slots left out go to the story", () => {
  const slot = (id: string) => id.toUpperCase();
  const chapter = (id: string) => `Chapter ${id}`;
  const moved: StoryChange = { type: "moved", slot: "a", anchor: "b", place: "after" };
  const out: StoryChange = { type: "left_out", slot: "c" };
  const blank: StoryChange = { type: "insert", insert: "i", kind: "blank", anchor: "d", place: "before" };
  const brk: StoryChange = { type: "insert", insert: "j", kind: "break", anchor: "d", place: "after" };
  const page: StoryChange = { type: "chapter_page", section: "x" };
  assert.deepEqual(
    [moved, out, blank, brk, page].map((c) => changeText(c, slot, chapter)),
    ["A moved after B", "C left out", "Blank page before D", "Break after D", "Chapter page of “Chapter x” removed"],
  );
  assert.deepEqual([moved, out, blank, brk, page].map(appliesToStory), [true, true, false, false, false]);
});

// Page layouts.
const pg = (key: number | null, slots: string[], over: Partial<PageInfo> = {}): PageInfo => ({ ...noPage, key, slots, lead: slots[0] ?? null, ...over });
const sp = (l: PageInfo, r: PageInfo, template: LaidSpread["template"] = ["margin", "margin"], over: Partial<LaidSpread> = {}): LaidSpread => ({
  ...laid([]),
  template,
  sides: [l, r],
  slots: [...l.slots, ...r.slots],
  ...over,
});

test("the pages that take a layout, in order; one across a spread counts once", () => {
  const book = [
    sp(noPage, pg(1, ["a"]), ["blank", "margin"], { cover: true }),
    sp(pg(2, ["b"]), pg(3, ["c", "d"]), ["margin", "two_tall"]),
    sp(pg(4, ["e"]), pg(4, ["e"]), ["spread", "spread"]),
    sp(pg(null, ["f"]), pg(null, ["g"]), ["full", "full"], { pinned: true }),
    sp(pg(6, [], { lead: "h" }), pg(7, ["h"]), ["text", "margin"]),
  ];
  const pages = layoutPages(book);
  assert.deepEqual(pages.map((p) => [p.key, p.template]), [[1, "margin"], [2, "margin"], [3, "two_tall"], [4, "spread"], [6, "text"], [7, "margin"]]);
  assert.equal(pageCount(book), 9);
  // Shift+click: a range either way round, across spreads; the pinned spread is passed over.
  assert.deepEqual(keysBetween(pages, 7, 3), [3, 4, 6, 7]);
  assert.deepEqual(keysBetween(pages, 99, 3), [3], "from a page gone: just the one");
  assert.deepEqual(keysBetween(pages, 1, 99), []);
  // A chapter's pages: by the photo each starts with (a text page: the one it pushed on).
  const chapter = new Map([["a", "x"], ["b", "x"], ["c", "y"], ["e", "y"], ["h", "y"]]);
  assert.deepEqual(chapterKeys(pages, "y", (s) => chapter.get(s)), [3, 4, 6, 7]);
  // The pick follows its photos: a page with none by the one it pushed on.
  const anchors = anchorsOf(pages, [3, 6]);
  assert.deepEqual([...anchors].sort(), ["c", "d", "h"]);
  assert.deepEqual(keysLeading(pages, anchors), [3, 6], "the first page for each photo");
  assert.equal(leadOf(pg(6, [], { lead: "h" })), "h");
});

test("what a layout did, in words: photos pulled in, moved on, pages gained or lost", () => {
  const before = layoutPages([sp(pg(2, ["a"]), pg(3, ["b"])), sp(pg(4, ["c"]), pg(5, ["d"]))]);
  // p.2 takes 4 grid: b, c, d join it; the book loses two pages.
  const after = layoutPages([sp(pg(2, ["a", "b", "c", "d"]), pg(null, [], { auto: true }), ["four", "blank"])]);
  assert.equal(layoutEffect(before, after, [2], 4, 2), "3 photos pulled in; 2 pages fewer");
  // p.3 takes Text: b moves on.
  const text = layoutPages([sp(pg(2, ["a"]), pg(3, [], { lead: "b" }), ["margin", "text"]), sp(pg(4, ["b"]), pg(5, ["c"])), sp(pg(6, ["d"]), noPage)]);
  assert.equal(layoutEffect(before, text, [3], 4, 6), "1 photo moved on; 2 pages more");
  assert.equal(layoutEffect(before, before, [3], 4, 4), "");
});

test("own layouts a change dropped by itself, not those it named or a pinned spread took", () => {
  const e = { layout: { ...edition({}).layout, pages: { "3": { template: "window", text: "" }, "12": { template: "four", text: "" }, x: { template: "full", text: "" } } } } as Pick<Edition, "layout">;
  assert.deepEqual([...ownLayouts(e)], [[3, "window"], [12, "four"]]);
  assert.deepEqual(droppedLayouts([3, 5, 7, 12], [12], [5], [7]), [3]);
  assert.equal(droppedText([3]), "the own layout of p.3 was dropped: no photo page there now");
  assert.equal(droppedText([3, 9]), "the own layouts of pp.3, 9 were dropped: no photo pages there now");
  assert.equal(changeText({ type: "page_layout", page: 7, template: "four" }, String, String), "Layout of p.7: 4 grid");
  assert.equal(appliesToStory({ type: "page_layout", page: 7, template: "four" }), false);
  assert.equal(changeText({ type: "slot_layout", slot: "s9", template: "four" }, (id) => `photo ${id}`, String), "Layout of the page of photo s9: 4 grid");
  assert.equal(appliesToStory({ type: "slot_layout", slot: "s9", template: "four" }), false);
  assert.equal(defaultLayoutName("varied_by_shape"), "Varied");
  assert.equal(defaultLayoutName("varied"), "Varied (classic)");
});

test("the older Default layouts are offered only to a book that has them", () => {
  const ids = (now: Parameters<typeof offeredLayouts>[0]) => offeredLayouts(now).map((d) => d.id);
  const now = ["whole", "margin", "full", "window", "varied_by_shape"];
  assert.deepEqual(ids("whole"), now);
  assert.deepEqual(ids("varied"), [...now, "varied"]);
  assert.deepEqual(ids("rhythm"), [...now, "rhythm"]);
});

test("a photo cut by more than a quarter is marked, unless its crop was set by hand", () => {
  const photo = (w: number, h: number) => ({ shown: [w, h] }) as unknown as Parameters<typeof heavyCut>[1];
  const auto = { crop: null };
  assert.equal(heavyCut(auto, photo(6000, 4000), 0.8), 47, "a landscape photo filling an upright page");
  assert.equal(heavyCut(auto, photo(4000, 6000), 1.5), 56);
  assert.equal(heavyCut(auto, photo(3000, 4000), 1), null, "a quarter is not marked");
  assert.equal(heavyCut(auto, photo(6000, 4000), 1.5), null);
  assert.equal(heavyCut({ crop: { zoom: 1, cx: 0.3, cy: 0.5 } }, photo(6000, 4000), 0.8), null);
  assert.equal(heavyCut(auto, undefined, 0.5), null, "its size not known yet");
});

test("own layouts of no photo, kept by their page numbers, that a change left on other photos", () => {
  // p.3 takes 2 tall: b and c on it; p.6's own text page pushed e on before, f now. A photo
  // page's own layout (p.4 before, p.5 after) is kept by its photo: it never shifts.
  const before = layoutPages([sp(pg(2, ["a"]), pg(3, ["b"])), sp(pg(4, ["c"], { own: true }), pg(5, ["d"])), sp(pg(6, [], { own: true, lead: "e" }), pg(7, ["e"]))]);
  const after = layoutPages([sp(pg(2, ["a"]), pg(3, ["b", "c"], { own: true }), ["margin", "two_tall"]), sp(pg(4, ["d"]), pg(5, ["e"], { own: true })), sp(pg(6, [], { own: true, lead: "f" }), pg(7, ["f"]))]);
  assert.deepEqual(shiftedLayouts(before, after, [3]), [6]);
  assert.deepEqual(shiftedLayouts(before, before, []), []);
  assert.equal(shiftedText([6]), "the own layout of p.6 stays on its page, now with another photo");
  assert.equal(shiftedText([6, 9]), "the own layouts of pp.6, 9 stay on their pages, now with other photos");
});

test("a preset brings its margins, unless they were set by hand", () => {
  const a5 = FORMAT_PRESETS.find((p) => p.name === "A5")!;
  const small = withPreset(F, a5);
  assert.deepEqual([small.width, small.height, small.margins], [148, 210, a5.margins]);
  assert.equal(formatProblem(small), null);
  assert.deepEqual(withPreset(small, FORMAT_PRESETS.find((p) => p.name === "A4 portrait")!).margins, { outer: 15, inner: 20, top: 18, bottom: 26 });
  const own = { outer: 7, inner: 9, top: 8, bottom: 9 };
  assert.deepEqual(withPreset({ ...F, margins: own }, a5).margins, own);
});

test("a new book: the kept choice, or a photo book at first", () => {
  const first = newBookChoice(null);
  assert.deepEqual(newBookOf(first), { format: { width: 240, height: 300, bleed: 3, margins: { outer: 15, inner: 20, top: 18, bottom: 26 } }, fastening: "glued", cover: false });
  const zine = newBookOf({ ...first, kind: "zine" });
  assert.deepEqual([zine.format.width, zine.format.height, zine.fastening, zine.cover], [148, 210, "stapled", true]);
  const kept = { kind: "zine", zine: { size: "B5 (JIS)", fastening: "glued", cover: false }, book: { size: "30×30 square", fastening: "glued", cover: true } };
  assert.deepEqual(newBookChoice(JSON.parse(JSON.stringify(kept))), kept);
  assert.deepEqual(newBookChoice({ kind: "scroll", zine: { size: "A4 portrait", fastening: "sewn" }, book: 3 }), first);
});

test("the pages a binding lacks, or has too many of", () => {
  assert.deepEqual(pageFit(35, "right", "stapled"), { lead: 0, more: 1, over: 3, sheets: 9 });
  assert.deepEqual(pageFit(36, "right", "stapled"), { lead: 0, more: 0, over: 0, sheets: 9 });
  assert.deepEqual(pageFit(35, "left", "stapled"), { lead: 1, more: 0, over: 0, sheets: 9 });
  assert.deepEqual(pageFit(35, "right", "glued"), { lead: 0, more: 1, over: 1, sheets: 18 });
  assert.equal(pageFit(0, "left", "stapled").more, 0);
  assert.equal(pageCountText(35, pageFit(35, "right", "stapled"), "stapled"), "35 pages · 1 more for a stapled booklet");
  assert.equal(pageCountText(36, pageFit(36, "right", "stapled"), "stapled"), "36 pages · 9 sheets ✓");
  assert.equal(pageCountText(36, pageFit(36, "right", "glued"), "glued"), "36 pages");
  assert.equal(pageCountText(1, null, null), "1 page");
});
