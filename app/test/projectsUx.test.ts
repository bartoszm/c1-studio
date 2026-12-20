import { test } from "node:test";
import assert from "node:assert/strict";
import { inProjectsCanvas, leaveHiddenReview, poolAfterShow, poolAfterToggle, previewKeyAction, revealForReview } from "../src/lib/projectsUx";

test("showing the pool exits Focus without flipping its saved visibility", () => {
  assert.deepEqual(poolAfterToggle({ focused: true, story: true, poolOff: false, editionPool: false }), {
    focused: false, story: true, poolOff: false, editionPool: false,
  });
  assert.deepEqual(poolAfterShow({ focused: true, story: false, poolOff: false, editionPool: false }), {
    focused: false, story: false, poolOff: false, editionPool: true,
  });
});

test("the pool shortcut toggles outside Focus and the pool display opens explicitly", () => {
  assert.equal(poolAfterToggle({ focused: false, story: true, poolOff: false, editionPool: true }).poolOff, true);
  assert.equal(poolAfterToggle({ focused: false, story: false, poolOff: true, editionPool: false }).editionPool, true);
  assert.equal(poolAfterShow({ focused: false, story: true, poolOff: true, editionPool: false }).poolOff, false);
});

test("canvas mode belongs to Focus and edition tabs, not a hidden Story strip", () => {
  assert.equal(inProjectsCanvas(false, true), false);
  assert.equal(inProjectsCanvas(true, true), true);
  assert.equal(inProjectsCanvas(false, false), true);
});

test("Preview allows page navigation and focus keys, and swallows edits", () => {
  assert.equal(previewKeyAction("ArrowRight", false, false), "next");
  assert.equal(previewKeyAction("PageUp", false, false), "previous");
  assert.equal(previewKeyAction("Escape", false, false), "exit");
  assert.equal(previewKeyAction("Tab", false, false), "pass");
  assert.equal(previewKeyAction("Enter", false, true), "pass");
  assert.equal(previewKeyAction("Delete", false, false), "swallow");
  assert.equal(previewKeyAction("Backspace", false, false), "swallow");
  assert.equal(previewKeyAction("z", true, false), "swallow");
  assert.equal(previewKeyAction("ArrowRight", true, false), "swallow");
});

test("an export review reveals hidden content only on the warned spread", () => {
  const reveal = revealForReview(false, null, "spread-a", true);
  assert.deepEqual(reveal, { showHidden: true, review: { spreadId: "spread-a", restore: false } });
  assert.deepEqual(leaveHiddenReview(reveal.showHidden, reveal.review, "spread-a"), reveal);
  assert.deepEqual(leaveHiddenReview(reveal.showHidden, reveal.review, "spread-b"), { showHidden: false, review: null });
  assert.deepEqual(revealForReview(false, null, "spread-a", false), { showHidden: false, review: null });
  assert.deepEqual(revealForReview(true, null, "spread-a", true), { showHidden: true, review: null });
});
