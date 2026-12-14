import { test } from "node:test";
import assert from "node:assert/strict";
import type { ExportProblem, PdfPlan } from "../src/lib/api";
import { DEFAULT_PRESET, lineText, pagesText, planText, presetFrom, problemLines, sheetSize, sizeText } from "../src/lib/exportPdf";

const plan: PdfPlan = {
  name: "Zine",
  format: { width: 148, height: 210, bleed: 3, margins: { outer: 10, inner: 12, top: 12, bottom: 16 } },
  pages: 36,
  sheets: 19,
  photos: 40,
  problems: [],
};

test("a PDF page is the book's page, doubled for facing pages, with its bleed", () => {
  assert.deepEqual(sheetSize(plan, DEFAULT_PRESET), [296, 210]);
  assert.deepEqual(sheetSize(plan, { imposition: "singles", bleed: true, folios: true }), [154, 216]);
  assert.equal(planText(plan, DEFAULT_PRESET), "36 pages, 40 photos: a PDF of 19 pages, 296 × 210 mm");
  assert.equal(planText({ ...plan, pages: 1, photos: 1, sheets: 1 }, DEFAULT_PRESET), "1 page, 1 photo: a PDF of 1 page, 296 × 210 mm");
});

test("a kept preset is read back, and anything else is the default", () => {
  assert.deepEqual(presetFrom({ imposition: "singles", bleed: true, folios: false }), { imposition: "singles", bleed: true, folios: false });
  assert.deepEqual(presetFrom({ imposition: "booklet", bleed: "yes" }), DEFAULT_PRESET);
  assert.deepEqual(presetFrom(null), DEFAULT_PRESET);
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
