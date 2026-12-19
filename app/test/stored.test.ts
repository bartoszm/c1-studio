import { test } from "node:test";
import assert from "node:assert/strict";
import { keepJson, readJson } from "../src/lib/stored";

/** A webview's storage, kept in a map. */
function storage(): Map<string, string> {
  const kept = new Map<string, string>();
  Object.defineProperty(globalThis, "localStorage", {
    configurable: true,
    value: { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v) },
  });
  return kept;
}

test("JSON comes back as it was kept", () => {
  storage();
  keepJson("tiles", { by: "count", n: 4 });
  assert.deepEqual(readJson("tiles", null), { by: "count", n: 4 });
});

test("nothing kept, or something unreadable, gives the fallback", () => {
  const kept = storage();
  assert.deepEqual(readJson("expanded", []), []);
  kept.set("expanded", "not json");
  assert.deepEqual(readJson("expanded", []), []);
});

test("storage that is off keeps nothing and reads the fallback", () => {
  Object.defineProperty(globalThis, "localStorage", {
    configurable: true,
    get() {
      throw new Error("off");
    },
  });
  keepJson("clipboard", { from: 1 });
  assert.equal(readJson("clipboard", null), null);
});
