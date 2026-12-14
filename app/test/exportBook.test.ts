import { test } from "node:test";
import assert from "node:assert/strict";
import { DEFAULT_SIZE, dialogKey, EXPORT_SIZES, exportOptions, exportProblem, folderName, keepFolder, keptFolder, keptSize, replaceQuestion, resultText, warningLines, warningsTitle } from "../src/lib/exportBook";

test("the picture sizes ask for a cap or none, and the default is one of them", () => {
  assert.ok(EXPORT_SIZES.some((s) => s.id === DEFAULT_SIZE));
  assert.equal(exportOptions("screen").max_px, 2000);
  assert.equal(exportOptions("largest").max_px, 0, "0: as large as the previews are");
  for (const s of EXPORT_SIZES) {
    const q = exportOptions(s.id).quality;
    assert.ok(q > 0 && q <= 100, s.id);
  }
});

test("with no storage, nothing is remembered and the defaults stand", () => {
  assert.equal(keptFolder("e1"), "");
  assert.equal(keptSize(), DEFAULT_SIZE);
});

test("a folder is named by its last part, whatever the separators", () => {
  assert.equal(folderName("/home/me/exports/zine"), "zine");
  assert.equal(folderName("C:\\Users\\me\\Zine\\"), "Zine");
  assert.equal(folderName("/"), "/");
  assert.equal(folderName(""), "");
});

test("an export needs a folder", () => {
  assert.equal(exportProblem(""), "Pick the folder to export to.");
  assert.equal(exportProblem("   "), "Pick the folder to export to.");
  assert.equal(exportProblem("/tmp/zine"), null);
});

test("a result says what was written, and long warnings are cut", () => {
  assert.equal(resultText({ files: [], pictures: 1, warnings: [] }), "Wrote the online zine, the pages to print and the booklet, with 1 picture.");
  assert.match(resultText({ files: [], pictures: 12, warnings: [] }), /with 12 pictures\.$/);
  const many = Array.from({ length: 11 }, (_, i) => `page ${i}: photo missing`);
  const lines = warningLines(many);
  assert.equal(lines.length, 9);
  assert.equal(lines[8], "…and 3 more");
  assert.deepEqual(warningLines(many.slice(0, 2)), many.slice(0, 2));
  assert.equal(warningsTitle(1), "1 thing left out or not as hoped");
  assert.equal(warningsTitle(4), "4 things left out or not as hoped");
});

test("each book remembers its own folder", () => {
  const kept = new Map<string, string>();
  const storage = { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v) };
  Object.defineProperty(globalThis, "localStorage", { value: storage, configurable: true });
  try {
    keepFolder("book-a", "/exports/a");
    assert.equal(keptFolder("book-a"), "/exports/a");
    assert.equal(keptFolder("book-b"), "", "another book starts with no folder");
    keepFolder("book-b", "/exports/b");
    assert.equal(keptFolder("book-a"), "/exports/a");
  } finally {
    Reflect.deleteProperty(globalThis, "localStorage");
  }
});

test("replacing another book's export is asked in the book's words", () => {
  assert.equal(replaceQuestion("Alpine"), "This folder holds the export of “Alpine”. Replace it?");
});

test("in the dialog, Esc, Enter and Tab have their meanings and every other key is left to the controls", () => {
  const open = { busy: false, asking: false, done: false };
  assert.equal(dialogKey("Tab", false, open), "tab");
  assert.equal(dialogKey("Escape", false, open), "close");
  assert.equal(dialogKey("Escape", false, { ...open, busy: true }), "none", "not while writing");
  assert.equal(dialogKey("Escape", false, { ...open, asking: true }), "back");
  assert.equal(dialogKey("Enter", false, open), "export");
  assert.equal(dialogKey("Enter", true, open), "none", "a button takes its own Enter");
  assert.equal(dialogKey("Enter", false, { ...open, asking: true }), "none", "never replaces unasked");
  assert.equal(dialogKey("Enter", false, { ...open, done: true }), "close");
  for (const key of ["z", "Delete", "ArrowLeft", " "]) assert.equal(dialogKey(key, false, open), "none", key);
});
