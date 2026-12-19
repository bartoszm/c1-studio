// The calls to the Rust side that failed lately, so an error the window shows with a
// call's answer is logged with that call as its action (see errors.svelte.ts).

/** A call that failed: what it was, and what it answered. */
type Failure = { action: string; text: string; at: number };

/** How long a failed call is taken to be the cause of an error shown with its text. */
const CAUSE_WITHIN_MS = 5_000;
let failures: Failure[] = [];

/** How the log names a call: the command, with the book or walls actions it carried. */
export function callName(cmd: string, args?: Record<string, unknown>): string {
  const actions = args?.actions;
  if (Array.isArray(actions)) {
    const names = [...new Set(actions.flatMap((a) => (a && typeof a === "object" && typeof a.action === "string" ? [a.action as string] : [])))];
    if (names.length) return `${cmd} (${names.join(", ")})`;
  }
  return cmd;
}

/** Notes a call that failed (api.ts does, for each). */
export function failedCall(cmd: string, args: Record<string, unknown> | undefined, error: unknown, now = Date.now()) {
  failures = [...failures.filter((f) => now - f.at < CAUSE_WITHIN_MS).slice(-9), { action: callName(cmd, args), text: String(error), at: now }];
}

/** The call whose failure an error shown now reports (its answer is in the text), if any. */
export function causeOf(text: string, now = Date.now()): string | null {
  for (let i = failures.length - 1; i >= 0; i--) {
    const f = failures[i];
    if (now - f.at < CAUSE_WITHIN_MS && f.text && text.includes(f.text)) return f.action;
  }
  return null;
}
