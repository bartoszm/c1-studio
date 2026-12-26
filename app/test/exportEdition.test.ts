import { test } from "node:test";
import assert from "node:assert/strict";
import type { ExportPlan, ExportProblem, PrintRun } from "../src/lib/api";
import { DEFAULT_CHOICE, blanksOf, NO_SHARING, cellsOf, choiceFrom, foldingSteps, lineText, pagesText, placeText, planText, presetOf, printText, problemLines, runText, sharingFrom, sharingKept, sharingOf, sizeText } from "../src/lib/exportEdition";

const plan: ExportPlan = {
  name: "Zine",
  format: { width: 148, height: 210, bleed: 3, margins: { outer: 10, inner: 12, top: 12, bottom: 16 } },
  pages: 36,
  has_cover: false,
  sheets: 19,
  size: { w: 296, h: 210 },
  photos: 40,
  problems: [],
  run: null,
  preview: null,
  finals: null,
  bytes: null,
  pictures: [],
};
const run: PrintRun = { paper: "a4", papers: 9, flip: "short", scale: 0.952, blanks_first: 0, blanks_before_last: 0, blanks_last: 0, folded: 9, cover: null, spare_half: false, marks: null, creep: 0 };

test("a plan says the file's pages, or the paper it takes", () => {
  assert.equal(planText(plan), "36 pages, 40 photos: a PDF of 19 pages, 296 × 210 mm");
  assert.equal(planText({ ...plan, pages: 1, photos: 1, sheets: 1 }), "1 page, 1 photo: a PDF of 1 page, 296 × 210 mm");
  assert.equal(planText({ ...plan, run }), "36 pages, 40 photos: 9 sheets of A4");
  assert.equal(planText({ ...plan, run: { ...run, paper: "sra3", papers: 8, cover: "short" } }), "36 pages, 40 photos: 8 sheets of SRA3, and 1 for the cover");
});

test("what was chosen is read back, and anything else is the default", () => {
  const chosen = { ...DEFAULT_CHOICE, goal: "home", home: "booklet_four", place: "copyshop", steps: false, details: true, blanks: "front",
    places: { home: { paper: "letter", clearEdge: false, coverApart: true, marks: true, creep: 90 }, copyshop: { paper: "a3", clearEdge: true, coverApart: false, marks: false, creep: null } } } as const;
  assert.deepEqual(choiceFrom(JSON.parse(JSON.stringify(chosen))), chosen);
  assert.deepEqual(choiceFrom({ goal: "walls", home: "spreads", clearEdge: "no", place: "moon", places: { home: { paper: "a5", creep: 80, marks: "yes" }, copyshop: 3 }, blanks: "middle" }), DEFAULT_CHOICE);
  assert.deepEqual(choiceFrom(null), DEFAULT_CHOICE);
  // Kept before there were places: what was chosen for the printer at home stays its.
  const old = choiceFrom({ goal: "home", home: "booklet", clearEdge: false });
  assert.deepEqual([old.place, old.places.home.clearEdge, old.places.home.paper], ["home", false, "a4"]);
  assert.deepEqual(old.places.copyshop, DEFAULT_CHOICE.places.copyshop);
});

test("where it is printed sets the paper, its edge and the cover", () => {
  const at = (place: "home" | "copyshop", home: "one_up" | "booklet" = "booklet") => {
    const p = presetOf({ ...DEFAULT_CHOICE, goal: "home", home, place });
    return [p.paper, p.clear_edge, p.cover_apart, p.marks, p.creep];
  };
  assert.deepEqual(at("home"), ["a4", true, false, false, null]);
  assert.deepEqual(at("copyshop"), ["sra3", false, true, true, 120]);
  assert.deepEqual(at("copyshop", "one_up"), ["sra3", false, false, true, null], "only a booklet has its cover apart and is folded");
  const shop = presetOf({ ...DEFAULT_CHOICE, goal: "shop", place: "copyshop" });
  assert.deepEqual([shop.paper, shop.clear_edge, shop.cover_apart, shop.marks, shop.creep], ["a4", true, false, false, null]);
  assert.equal(placeText(DEFAULT_CHOICE.places.copyshop, true, true), "SRA3, full size, cut marks, 120 g/m², cover in its own file");
  assert.equal(placeText(DEFAULT_CHOICE.places.home, false, true), "A4, 5 mm left at the edge");
});

test("only what the goal offers counts", () => {
  const tight = { ...DEFAULT_CHOICE.places.home, clearEdge: false };
  const all = { ...DEFAULT_CHOICE, bleed: true, places: { ...DEFAULT_CHOICE.places, home: tight } };
  const screen = presetOf({ ...all, goal: "screen", screen: "singles" });
  assert.deepEqual([screen.layout, screen.bleed, screen.clear_edge], ["singles", false, true]);
  const home = presetOf({ ...all, goal: "home", home: "booklet_four" });
  assert.deepEqual([home.layout, home.bleed, home.clear_edge], ["booklet_four", false, false]);
  const shop = presetOf({ ...all, goal: "shop", screen: "spreads" });
  assert.deepEqual([shop.layout, shop.bleed], ["singles", true]);
});

test("online is a zine of the book's spreads, written as chosen", () => {
  const zine = presetOf({ ...DEFAULT_CHOICE, goal: "online", form: "one_file", screen: "singles", bleed: true });
  assert.deepEqual([zine.format, zine.form, zine.layout, zine.bleed], ["zine", "one_file", "spreads", false]);
  assert.equal(presetOf({ ...DEFAULT_CHOICE, goal: "screen" }).format, "pdf");
  assert.equal(choiceFrom({ goal: "online", form: "zip" }).form, "folder");
  assert.equal(planText({ ...plan, sheets: 19, bytes: 9_400_000 }), "36 pages, 40 photos: an online zine of 19 spreads, about 9.4 MB");
});

test("sharing keeps the book's own words for the book, and the author and rights for all", () => {
  const s = { title: "Halloween", description: "", author: "Ann", rights: "© Ann", address: "https://a.b/z/", picture: "k1" };
  const { book, all } = sharingKept(s);
  assert.deepEqual(book, { title: "Halloween", address: "https://a.b/z/", picture: "k1" });
  assert.deepEqual(all, { author: "Ann", rights: "© Ann" });
  assert.deepEqual(sharingFrom(JSON.parse(JSON.stringify(book)), JSON.parse(JSON.stringify(all))), s);
  // Another book: only the author and rights come along.
  assert.deepEqual(sharingFrom(null, all), { ...NO_SHARING, author: "Ann", rights: "© Ann" });
  assert.deepEqual(sharingFrom({ title: 3, picture: "" }, "x"), NO_SHARING);
  assert.equal(sharingOf({ ...NO_SHARING, title: "  " }, "Book").title, "Book");
  assert.equal(sharingOf({ ...s, rights: " © Ann " }, "Book").rights, "© Ann");
});

test("how to print says the edge to flip on, the size and the blanks", () => {
  assert.equal(printText(run), "Print on both sides, flip on the short edge, at actual size (100%).");
  assert.equal(runText(run), "Pages at 95% of the book's size.");
  assert.equal(runText({ ...run, blanks_first: 1, blanks_last: 1 }), "Pages at 95% of the book's size. A blank page comes first, so that facing pages stay facing. 1 blank page added after the last page, to fold.");
});

test("blank pages go where asked, and it is said", () => {
  const at = (blanks_first: number, blanks_before_last: number, blanks_last: number) => blanksOf({ ...run, blanks_first, blanks_before_last, blanks_last });
  assert.deepEqual(at(0, 0, 3), { count: 3, at: "end" });
  assert.deepEqual(at(1, 0, 0), { count: 0, at: "end" }, "the one that keeps facing pages facing stays");
  assert.deepEqual(at(3, 0, 0), { count: 2, at: "front" });
  assert.deepEqual(at(0, 2, 0), { count: 2, at: "last" });
  assert.ok(runText({ ...run, blanks_first: 2, blanks_last: 1 }).endsWith("2 blank pages added before the first page. 1 blank page added after the last page, to fold."));
  assert.ok(runText({ ...run, blanks_before_last: 1 }).endsWith("1 blank page added before the last page, to fold."));
  assert.ok(runText({ ...run, creep: 1.152 }).endsWith("Inner pages move up to 1.2 mm to the fold."));
  const single = { ...DEFAULT_CHOICE, goal: "home", blanks: "front" } as const;
  assert.equal(presetOf({ ...single, home: "booklet" }).blanks, "front");
  assert.equal(presetOf({ ...single, home: "one_up" }).blanks, "end");
});

test("the steps after printing are the layout's", () => {
  const ids = (layout: Parameters<typeof foldingSteps>[0]) => foldingSteps(layout, run).map((s) => s.id);
  assert.deepEqual(ids("one_up"), ["print", "bind"]);
  assert.deepEqual(ids("booklet"), ["print", "fold", "staple"]);
  assert.deepEqual(ids("booklet_four"), ["print", "cut", "stack", "fold", "staple"]);
  const apart = { ...run, cover: "short" as const };
  assert.deepEqual(foldingSteps("booklet", apart).map((s) => s.id), ["print", "cover", "wrap", "fold", "staple"]);
  assert.deepEqual(foldingSteps("booklet_four", apart).map((s) => s.id), ["print", "cover", "cut", "stack", "wrap", "fold", "staple"]);
  assert.deepEqual(foldingSteps("booklet", { ...run, marks: true }).map((s) => s.id), ["print", "fold", "staple", "trim"]);
  assert.deepEqual(foldingSteps("one_up", { ...run, marks: true }).map((s) => s.id), ["print", "trim", "bind"]);
  assert.deepEqual(foldingSteps("booklet", { ...run, marks: false }).map((s) => s.id), ["print", "fold", "staple"], "no room for them");
  const cut = (spare_half: boolean) => foldingSteps("booklet_four", { ...run, spare_half })[1].text;
  assert.ok(cut(true).includes("leave it out") && !cut(false).includes("leave it out"));
});

test("a page is drawn where the paper has it, at its scale", () => {
  const clip = { x: 148.5, y: 4, w: 75, h: 107 };
  const side = { size: { w: 297, h: 210 }, placed: [{ page: 1, x: 148.5, y: 5, scale: 0.5, clip }], marks: [] };
  const pages = [{ trim: { w: 1, h: 1 } }, { trim: { w: 148, h: 210 } }];
  assert.deepEqual(cellsOf(side, pages), [{ page: 1, at: { x: 148.5, y: 5, w: 74, h: 105 }, clip, view: { x: 0, y: -2, w: 150, h: 214 }, scale: 0.5 }]);
});

test("pages are listed shortly", () => {
  assert.equal(pagesText([3]), "3");
  assert.equal(pagesText([4, 3]), "3 and 4");
  assert.equal(pagesText([9, 3, 4, 5, 6, 3]), "3–6 and 9");
  assert.equal(pagesText([1, 3, 5]), "1, 3 and 5");
});

test("a problem is said once with its pages, warnings first", () => {
  const soft = "A photo prints at 169 ppi, which may look soft";
  const problems: ExportProblem[] = [
    { level: "note", page: 2, what: soft },
    { level: "note", page: 3, what: soft },
    { level: "warning", page: 7, what: "The library no longer has the photo k" },
    { level: "note", page: 3, what: soft },
    { level: "warning", page: null, what: "No page" },
  ];
  const lines = problemLines(problems);
  assert.deepEqual(lines.map((l) => l.level), ["warning", "warning", "note"]);
  assert.equal(lineText(lines[0]), "Page 7: The library no longer has the photo k");
  assert.equal(lineText(lines[1]), "No page");
  assert.equal(lineText(lines[2]), `Pages 2 and 3: ${soft}`);
});

test("a file's size is said in kB or MB", () => {
  assert.equal(sizeText(400), "1 kB");
  assert.equal(sizeText(532_000), "532 kB");
  assert.equal(sizeText(1_840_000), "1.8 MB");
  assert.equal(sizeText(18_215_730), "18 MB");
});

test("a book's photo source is read back, and the previews are the default", async () => {
  const { sourceFrom, finalsOf, PREVIEWS } = await import("../src/lib/exportEdition");
  const kept = { final: true, folder: "D:\\print", picked: { "mem:1": "D:\\print\\a.jpg", "mem:2": 3 } };
  const source = sourceFrom(JSON.parse(JSON.stringify(kept)));
  assert.deepEqual(source, { final: true, folder: "D:\\print", picked: { "mem:1": "D:\\print\\a.jpg" } });
  assert.deepEqual(finalsOf(source), { folder: "D:\\print", picked: { "mem:1": "D:\\print\\a.jpg" } });
  assert.deepEqual(sourceFrom({ final: true }), PREVIEWS, "no folder: the previews");
  assert.equal(finalsOf({ ...source, final: false }), null);
  assert.deepEqual(sourceFrom("junk"), PREVIEWS);
});

test("what a folder has is said in a line, and each file on its card", async () => {
  const { finalsText, finalCounts, fileText, onPages } = await import("../src/lib/exportEdition");
  const file = { id: 0, tag: "00ab", name: "DSCF1 bw.jpg", size: [6000, 4000] as [number, number], likeness: 93, mono: true };
  const photo = (state: "found" | "choose" | "missing", how: "name" | "look" | null = null) => ({
    key: state, row: 1, name: "DSCF1.RAF", pages: [4], state, file: state === "found" ? file : null, how, candidates: [], why: null,
  });
  const m = { folder: "D:\\print", files: ["D:\\print\\DSCF1 bw.jpg"], photos: [photo("found", "look"), photo("found", "name"), photo("choose"), photo("missing")] };
  assert.equal(finalsText(m), "2 of 4 photos found · 1 to choose · 1 missing");
  assert.deepEqual(finalCounts(m), { found: 2, choose: 1, missing: 1, byLook: 1 });
  assert.equal(finalsText({ ...m, photos: [photo("found")] }), "1 of 1 photo found");
  assert.equal(fileText(file), "6000 × 4000 · B&W · 93% alike");
  assert.equal(fileText({ ...file, likeness: null, mono: null }), "6000 × 4000");
  assert.equal(onPages([9, 4]), "pages 4 and 9");
  assert.equal(onPages([]), "");
});
