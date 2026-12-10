import { test } from "node:test";
import assert from "node:assert/strict";
import type { ChangeEntry, RevisionInfo, TimelineSession, TimelineSummary } from "../src/lib/api";
import {
  agoText, bringLabel, dateTime, dayGroups, dayLabel, editsOf, editsText, glanceRevs, joinPages, legend, lookMarks, madeText, originText, pastText, rangeText,
  refreshPages, restoreLabel, sessionSays, summaryParts, summaryText, targetOf, timelineRows, undoneText, whenLong, withOlder, type SessionEdits,
} from "../src/lib/timeline";

const at = (d: number, h: number, m = 0) => new Date(2026, 11, d, h, m).getTime();
const NOW = at(9, 16, 20);

const ZERO: TimelineSummary = {
  moved: 0, added: 0, removed: 0, chosen: 0, alternates: 0, notes: 0, texts: 0,
  chapters_added: 0, chapters_removed: 0, chapters_moved: 0, chapters_renamed: 0, chapter_notes: 0, pool_added: 0, pool_removed: 0,
};

const rev = (n: number, on = true, extra: Partial<RevisionInfo> = {}): RevisionInfo => ({
  rev: n, parent: n - 1, at: at(9, 10, n), begun: at(9, 10, n), label: `Edit ${n}`, name: null, ops: 1, on_path: on, restored: null, ...extra,
});
/** The edits of every session made by `session`, all read: as the panel holds them once read. */
const EDITS = new Map<number, SessionEdits>();
const session = (first: number, last: number, o: Partial<TimelineSession> & { revisions?: RevisionInfo[] } = {}): TimelineSession => {
  const { revisions = Array.from({ length: last - first + 1 }, (_, i) => rev(first + i)), ...rest } = o;
  const on = revisions.filter((r) => r.on_path);
  const s: TimelineSession = {
    first, last, begun: revisions[0].begun, ended: revisions.at(-1)!.at, edits: on.length,
    start: on.length ? on[0].parent : null, end: on.at(-1)?.rev ?? null, name: null,
    summary: on.length ? { ...ZERO, moved: 1 } : null, unreadable: null, undone: revisions.length - on.length, restored: null, ...rest,
  };
  EDITS.set(first, { last: s.last, end: s.end, revisions, more: null });
  return s;
};

test("days, times and how long ago", () => {
  assert.equal(dayLabel(at(9, 9), NOW), "Today");
  assert.equal(dayLabel(at(8, 23, 59), NOW), "Yesterday");
  assert.equal(dayLabel(at(7, 14), NOW), "Mon 7 Dec");
  assert.equal(dayLabel(new Date(2025, 11, 7, 14).getTime(), NOW), "Sun 7 Dec 2025");
  assert.equal(whenLong(at(7, 14, 45), NOW), "Mon 7 Dec 14:45");
  assert.equal(rangeText(at(9, 14, 5), at(9, 14, 40)), "14:05–14:40");
  assert.equal(rangeText(at(9, 14, 5), at(9, 14, 5)), "14:05");
  assert.equal(agoText(NOW - 20_000, NOW), "just now");
  assert.equal(agoText(NOW - 5 * 60_000, NOW), "5 min ago");
  assert.equal(agoText(at(9, 14, 20), NOW), "2 h ago");
  assert.equal(agoText(at(8, 10), NOW), "yesterday");
  assert.equal(agoText(at(3, 10), NOW), "3 Dec");
});

test("plurals of edits and undone edits", () => {
  assert.equal(editsText(1), "1 edit");
  assert.equal(editsText(23), "23 edits");
  assert.equal(undoneText(1), "1 undone edit (branch)");
  assert.equal(undoneText(5), "5 undone edits (branch)");
});

test("what a session changed, in words", () => {
  const s = { ...ZERO, moved: 8, added: 4, removed: 2, chosen: 2, alternates: 1, notes: 1, chapters_renamed: 2, pool_added: 3 };
  assert.deepEqual(summaryParts(s).map((p) => p.kind), ["mv", "ad", "rm", "ch", "nt", "cr", "pl"]);
  assert.equal(summaryText(s), "8 moved · 4 added · 2 removed · 3 alternates chosen · 1 note · 2 chapters renamed · 3 to the pool");
  assert.equal(summaryText({ ...ZERO, chosen: 1, notes: 2, chapters_added: 1 }), "1 alternate chosen · 2 notes · 1 chapter added");
  assert.equal(summaryText(ZERO), "no net change: the edits cancel out");
  assert.equal(summaryText(null), "only undone edits");
  // A session a newer build changed: not 'no net change', which nobody knows.
  assert.equal(sessionSays({ summary: null, unreadable: "was saved by a newer C1 Studio" }), "not summed up here: saved by a newer C1 Studio");
  assert.equal(sessionSays({ summary: ZERO, unreadable: null }), "no net change: the edits cancel out");
});

test("restores, origins and the version as made, in words", () => {
  assert.equal(restoreLabel("Print test", at(7, 14), NOW), "Restored to “Print test”");
  // Kept as a label: a date, never "Today" (wrong tomorrow).
  assert.equal(restoreLabel(null, at(9, 14, 45), NOW), "Restored to 9 Dec 14:45");
  assert.equal(restoreLabel(null, at(7, 14, 45), NOW), "Restored to 7 Dec 14:45");
  assert.equal(dateTime(new Date(2025, 11, 7, 14, 45).getTime(), NOW), "7 Dec 2025 14:45");
  // Changes picked from a past state: on the screen with its day, kept with its date.
  assert.equal(pastText({ name: null, at: at(9, 14, 5) }, NOW), "Today 14:05");
  assert.equal(pastText({ name: "Print test", at: at(7, 14) }, NOW), "“Print test”");
  assert.equal(bringLabel(1, "Main", { name: null, at: at(9, 14, 5) }, NOW), "Bring 1 change from “Main” as of 9 Dec 14:05");
  assert.equal(bringLabel(2, "Main", { name: "Print test", at: at(7, 14) }, NOW), "Bring 2 changes from “Main” at “Print test”");
  const from = { version: "a", rev: 4, name: "Main", deleted: false, at: at(3, 12) };
  assert.equal(originText(null, at(3, 10), NOW), "original · made 3 Dec");
  assert.equal(originText(from, at(3, 12, 5), NOW), "from Main · 3 Dec");
  assert.equal(originText({ ...from, deleted: true, at: null }, at(3, 12, 5), NOW), "from Main (deleted) · 3 Dec");
  assert.equal(originText({ ...from, name: "", deleted: true, at: null }, at(3, 12), NOW), "from a version (deleted) · 3 Dec");
  assert.equal(madeText({ made: { at: at(3, 12), label: "Made", name: null, from } }, null, NOW), "from Main as it was Thu 3 Dec 12:00");
  assert.equal(madeText({ made: { at: at(3, 12), label: "Made", name: null, from: { ...from, deleted: true, at: null } } }, null, NOW), "from Main (deleted)");
  assert.equal(madeText({ made: { at: at(3, 12), label: "Made", name: null, from: null } }, 25, NOW), "25 photos at first");
});

test("the timeline's rows: sessions, a checkpoint, undone edits, opened ones, made", () => {
  const older = session(1, 4, { revisions: [rev(1), rev(2), rev(3, false), rev(4, false, { parent: 3 })] });
  const cp = session(5, 7, { name: "Print test" });
  const newest = session(8, 9);
  const sessions = [newest, cp, older];
  const made = { at: at(9, 9), label: "Made", name: null, from: null };
  const rows = timelineRows(sessions, made, { every: false, open: new Set(), openUndone: new Set(), edits: EDITS, now: NOW });
  assert.deepEqual(rows.map((r) => [r.key, r.kind, r.expanded]), [
    ["s:8", "session", false], ["s:5", "checkpoint", false], ["s:1", "session", false], ["u:1", "undone", false], ["m", "made", null],
  ]);
  // One session opened; with every change shown, the same key closes it.
  const open = timelineRows(sessions, null, { every: false, open: new Set(["s:5"]), openUndone: new Set(["u:1"]), edits: EDITS, now: NOW });
  assert.deepEqual(open.map((r) => r.key), ["s:8", "s:5", "r:7", "r:6", "r:5", "s:1", "u:1", "r:4", "r:3"]);
  assert.ok(open.find((r) => r.key === "r:4")!.undone);
  const every = timelineRows(sessions, null, { every: true, open: new Set(["s:5"]), openUndone: new Set(), edits: EDITS, now: NOW });
  assert.deepEqual(every.map((r) => r.key), ["s:8", "r:9", "r:8", "s:5", "s:1", "r:2", "r:1", "u:1"]);
  assert.ok(every.filter((r) => r.kind === "raw").every((r) => r.level === 2));
  // A session of undone edits only: its undone row alone.
  const lost = session(10, 11, { revisions: [rev(10, false), rev(11, false)] });
  assert.deepEqual(timelineRows([lost], null, { every: true, open: new Set(), openUndone: new Set(), edits: EDITS, now: NOW }).map((r) => r.kind), ["undone"]);
  // Under day headings, in order.
  const days = timelineRows([session(8, 9), { ...session(1, 2), begun: at(7, 10), ended: at(7, 11) }], made, { every: false, open: new Set(), openUndone: new Set(), edits: EDITS, now: NOW });
  assert.deepEqual(dayGroups(days).map((g) => [g.day, g.rows.length]), [["Today", 1], ["Mon 7 Dec", 1], ["Today", 1]]);
});

test("what a row stands for when looked at", () => {
  const s = session(5, 7, { name: "Print test" });
  const rows = timelineRows([s], { at: at(9, 9), label: "Made", name: null, from: null }, { every: true, open: new Set(), openUndone: new Set(), edits: EDITS, now: NOW });
  const cp = targetOf(rows[0], null)!;
  assert.deepEqual([cp.rev, cp.base, cp.unit, cp.what], [7, 4, "session", "checkpoint “Print test”"]);
  const raw = targetOf(rows[1], null)!;
  assert.deepEqual([raw.rev, raw.base, raw.unit, raw.what], [7, 6, "edit", "after: Edit 7"]);
  const made = targetOf(rows.at(-1)!, at(9, 9))!;
  assert.deepEqual([made.rev, made.base, made.at], [0, null, at(9, 9)]);
  const plain = targetOf(timelineRows([session(8, 9)], null, { every: false, open: new Set(), openUndone: new Set(), edits: EDITS, now: NOW })[0], null)!;
  assert.equal(plain.what, `end of the session ${rangeText(at(9, 10, 8), at(9, 10, 9))}`);
  const u = session(10, 10, { revisions: [rev(10, false)] });
  assert.equal(targetOf(timelineRows([u], null, { every: false, open: new Set(), openUndone: new Set(), edits: EDITS, now: NOW })[0], null), null, "an undone row opens");
});

test("a past state's marks, since then and within its session", () => {
  const changes: ChangeEntry[] = [
    { key: "added:n", kind: "added", b: "n", section: "c", after: null },
    { key: "removed:x", kind: "removed", a: "x" },
    { key: "moved:m", kind: "moved", a: "m", b: "m", section: "c", after: null },
    { key: "chosen:k", kind: "chosen", a: "k", b: "k" },
    { key: "note:k", kind: "note", a: "k", b: "k" },
    { key: "section_renamed:c", kind: "section_renamed", a: "c", b: "c" },
  ];
  const since = lookMarks(changes, "since", "session");
  assert.deepEqual([...since.tiles].map(([id, m]) => [id, m.map((x) => x.kind)]), [["x", ["rm"]], ["m", ["mv"]], ["k", ["ch", "nt"]]]);
  assert.deepEqual(since.extra, ["n"]);
  assert.equal(since.chapters.get("c"), "renamed since");
  assert.deepEqual(legend(since.counts, "since", "session").map((l) => `${l.kind}${l.n}`), ["ad1", "rm1", "mv1", "ch1", "nt1"]);
  const within = lookMarks(changes, "within", "edit");
  assert.deepEqual([...within.tiles.keys()], ["n", "m", "k"]);
  assert.equal(within.tiles.get("n")![0].title, "added in this edit");
  assert.deepEqual(within.extra, ["x"]);
  assert.equal(legend(within.counts, "within", "edit")[1].text, "removed in this edit");
});

test("a session's edits: read when opened, a page at a time, read again once it changed", () => {
  const s = session(20, 25);
  const edits = new Map<number, SessionEdits>();
  const opened = (m: Map<number, SessionEdits>) => timelineRows([s], null, { every: false, open: new Set(["s:20"]), openUndone: new Set(), edits: m, now: NOW });
  assert.deepEqual(opened(edits).map((r) => r.kind), ["session", "loading"], "not read yet");
  // The newest three read: the older ones to read on.
  edits.set(20, { last: 25, end: 25, revisions: [rev(23), rev(24), rev(25)], more: 23 });
  assert.deepEqual(opened(edits).map((r) => r.key), ["s:20", "r:25", "r:24", "r:23", "xs:20"]);
  const all = withOlder(edits.get(20)!, { first: 20, revisions: [rev(20), rev(21), rev(22)], more: null });
  edits.set(20, all);
  assert.deepEqual(opened(edits).map((r) => r.key), ["s:20", "r:25", "r:24", "r:23", "r:22", "r:21", "r:20"]);
  // The session grew (an edit joined it): what was read is not its any more.
  assert.equal(editsOf({ ...s, last: 26, end: 26 }, edits), undefined);
  assert.ok(editsOf(s, edits));
});

test("the newest sessions read again over those held", () => {
  const [c, b, a] = [session(9, 12), session(5, 8), session(1, 4)];
  // An edit joined the newest session: read again, it replaces the held one, the rest stays.
  const grown = { ...c, last: 13, end: 13 };
  assert.deepEqual(refreshPages([c, b, a], [grown], false, 12)?.map((x) => [x.first, x.last]), [[9, 13], [5, 8], [1, 4]]);
  // A new session on top, the page now ending at b: no gap.
  const top = session(14, 14);
  assert.deepEqual(refreshPages([c, b, a], [top, c, b], false, 13)?.map((x) => x.first), [14, 9, 5, 1]);
  // Fresh sessions that do not meet the held ones (a gap): read all again.
  assert.equal(refreshPages([c, b, a], [top, { ...c, first: 10 }], false, 13), null);
  // Undone down to 6 meanwhile: b (5..8) may say otherwise now, so it is not kept.
  assert.equal(refreshPages([c, b, a], [grown], false, 6), null);
  assert.deepEqual(refreshPages([c, b, a], [grown, b], false, 6)?.map((x) => x.first), [9, 5, 1]);
  // Fresh down to revision 0: it is all.
  assert.deepEqual(refreshPages([c, b, a], [top, c], true, 0)?.map((x) => x.first), [14, 9]);
});

test("revisions to glance at, and pages joined", () => {
  const a = session(8, 9);
  const b = session(5, 7, { name: "cp" });
  const u = session(1, 2, { revisions: [rev(1, false), rev(2, false)] });
  const rows = timelineRows([a, b, u], null, { every: true, open: new Set(), openUndone: new Set(), edits: EDITS, now: NOW });
  assert.deepEqual(glanceRevs(rows, new Set()), [9, 7]);
  assert.deepEqual(glanceRevs(rows, new Set([9])), [7]);
  assert.deepEqual(joinPages([a, b], [b, u]).map((s) => s.first), [8, 5, 1]);
});
