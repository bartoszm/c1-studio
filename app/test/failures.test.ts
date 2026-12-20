import { test } from "node:test";
import assert from "node:assert/strict";
import { callName, causeOf, failedCall } from "../src/lib/failures";

test("a call is named by its command, with the book actions it carried", () => {
  assert.equal(callName("write"), "write");
  assert.equal(callName("project_edition_act", { id: "e1", actions: [{ action: "set_crop" }, { action: "set_crop" }, { action: "move" }], label: "Crop" }), "project_edition_act (set_crop, move)");
  assert.equal(callName("tag", { actions: ["a"] }), "tag");
});

test("an error shown with a failed call's answer is put down to that call, while it is recent", () => {
  const t = 1_000_000;
  failedCall("project_edition_act", { actions: [{ action: "set_crop" }] }, "the slot shows no photo", t);
  assert.equal(causeOf("Crop: the slot shows no photo", t + 100), "project_edition_act (set_crop)");
  assert.equal(causeOf("something else", t + 100), null);
  assert.equal(causeOf("Crop: the slot shows no photo", t + 60_000), null);
  // The latest of two with the same answer.
  failedCall("write", undefined, "the slot shows no photo", t + 200);
  assert.equal(causeOf("the slot shows no photo", t + 300), "write");
});
