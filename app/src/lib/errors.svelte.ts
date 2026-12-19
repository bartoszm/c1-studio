// Errors the window shows, written to the events log (`log_error` in src-tauri/src/lib.rs):
// the footer's red messages, those a window shows in its own place, and errors nothing
// caught. `log_error` is the only way in; it counts the same error repeated quickly.

import { invoke } from "@tauri-apps/api/core";
import { untrack } from "svelte";
import { causeOf } from "./failures";

/** Writes an error shown in `place` (a tab or window) to the events log. Never fails. */
export function logError(place: string, text: string, details: string[] = []) {
  if (!text) return;
  void invoke("log_error", { place, action: causeOf(text), text, details }).catch(() => {});
}

/** Logs each error a component shows in its own place, as it appears: `shown` reads it.
 *  Call while the component is set up. */
export function logShown(place: string, shown: () => string | null | undefined) {
  $effect(() => {
    const text = shown();
    if (text) untrack(() => logError(place, text));
  });
}

/** Errors the browser reports that are no fault: the layout settles on the next frame. */
const HARMLESS = [/^ResizeObserver loop/];

/** Logs errors thrown and promises rejected that nothing caught. */
export function logUncaught() {
  const log = (text: string, stack: unknown) => {
    if (HARMLESS.some((re) => re.test(text))) return;
    const details = typeof stack === "string" ? stack.split("\n").map((l) => l.trim()).filter((l) => l && !text.includes(l)).slice(0, 8) : [];
    logError("Window", text, details);
  };
  window.addEventListener("error", (e) => {
    const at = e.filename ? ` (${e.filename.replace(/^.*\//, "")}:${e.lineno}:${e.colno})` : "";
    log(`${e.message || String(e.error)}${at}`, e.error?.stack);
  });
  window.addEventListener("unhandledrejection", (e) => {
    const reason = e.reason;
    log(`Unhandled: ${reason instanceof Error ? `${reason.name}: ${reason.message}` : String(reason)}`, reason?.stack);
  });
}
