// The History panel's timeline: a version's sessions of work (see
// `c1index::projects::timeline`) as rows under day headings, what a session changed in
// words, the rows of a tree that opens a session to its edits, and the marks a past state
// shows against now. Pure: HistoryTimeline and ProjectsPane turn these into calls. The
// sessions and their net changes are the backend's.

import type {
  ChangeEntry, Glanced, RevisionInfo, SectionId, SessionRange, SessionRevisions, SlotId, TimelineOrigin, TimelinePage, TimelineQuery, TimelineSession,
  TimelineSummary, VersionId,
} from "./api";
import { TAGS } from "./versions";

/** Where the History panel reads a document's timeline from: a version's (or, later, a
 *  book's). `doc` names the document: another one starts the panel afresh. `stamp` changes
 *  whenever its history may have (an edit, an undo, a name given): the panel reads its
 *  newest sessions again. `deep` changes when older ones may have too (a name given to an
 *  old revision): it reads all it shows again. */
export type TimelineSource = {
  doc: string;
  stamp: string;
  deep: string;
  /** The revision the document stands at. */
  head: number;
  read: (query: TimelineQuery) => Promise<TimelinePage>;
  glances: (revs: number[], tiles: number) => Promise<Glanced[]>;
  edits: (ranges: SessionRange[]) => Promise<SessionRevisions[]>;
};

const pad = (n: number) => String(n).padStart(2, "0");
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** A time of day: "14:05". */
export const hm = (at: number) => {
  const d = new Date(at);
  return `${pad(d.getHours())}:${pad(d.getMinutes())}`;
};
const dayOf = (at: number) => {
  const d = new Date(at);
  return d.getFullYear() * 10000 + d.getMonth() * 100 + d.getDate();
};
/** "3 Dec", with the year when it is not this year's. */
export function shortDate(at: number, now = Date.now()): string {
  const d = new Date(at);
  const year = d.getFullYear() === new Date(now).getFullYear() ? "" : ` ${d.getFullYear()}`;
  return `${d.getDate()} ${MONTHS[d.getMonth()]}${year}`;
}

/** The day a time is on, as a heading: "Today", "Yesterday", "Mon 7 Dec". */
export function dayLabel(at: number, now = Date.now()): string {
  const today = new Date(now);
  if (dayOf(at) === dayOf(now)) return "Today";
  if (dayOf(at) === dayOf(new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1).getTime())) return "Yesterday";
  return `${DAYS[new Date(at).getDay()]} ${shortDate(at, now)}`;
}

/** A time with its day: "Today 14:05", "Mon 7 Dec 14:05". For the screen only: what is
 *  kept (a label, a name) says `dateTime`. */
export const whenLong = (at: number, now = Date.now()) => `${dayLabel(at, now)} ${hm(at)}`;

/** A time with its date, as kept in a label or a name: "7 Dec 14:05" ("7 Dec 2025 14:05" in
 *  another year than `now`'s), never "Today", which would be wrong tomorrow. */
export const dateTime = (at: number, now = Date.now()) => `${shortDate(at, now)} ${hm(at)}`;

/** How long ago: "just now", "5 min ago", "2 h ago", "yesterday", "3 Dec". */
export function agoText(at: number, now = Date.now()): string {
  const min = Math.round((now - at) / 60000);
  if (min < 1) return "just now";
  if (min < 60) return `${min} min ago`;
  const today = new Date(now);
  if (dayOf(at) === dayOf(now)) return `${Math.round(min / 60)} h ago`;
  if (dayOf(at) === dayOf(new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1).getTime())) return "yesterday";
  return shortDate(at, now);
}

/** A span of time on one day: "14:05–14:40", or "14:05" when it starts and ends then. */
export function rangeText(begun: number, ended: number): string {
  const [a, b] = [hm(begun), hm(ended)];
  return a === b ? a : `${a}–${b}`;
}

export const editsText = (n: number) => plural(n, "edit");
export const undoneText = (n: number) => `${plural(n, "undone edit")} (branch)`;

/** One part of what a session changed, with the colour of its kind. */
export type Part = { kind: "mv" | "ad" | "rm" | "ch" | "nt" | "cr" | "pl"; text: string };

/** What changed, net, in short parts: "moved 8", "added 4", "removed 2", "3 alternates
 *  chosen", "2 notes", "1 chapter renamed"; the pool's photos last. None: nothing changed. */
export function summaryParts(s: TimelineSummary): Part[] {
  const out: Part[] = [];
  const add = (n: number, kind: Part["kind"], text: string) => n && out.push({ kind, text });
  add(s.moved, "mv", `${s.moved} moved`);
  add(s.added, "ad", `${s.added} added`);
  add(s.removed, "rm", `${s.removed} removed`);
  const chosen = s.chosen + s.alternates;
  add(chosen, "ch", `${plural(chosen, "alternate")} chosen`);
  add(s.notes, "nt", plural(s.notes, "note"));
  add(s.texts, "nt", `${plural(s.texts, "text")} changed`);
  add(s.chapters_added, "cr", `${plural(s.chapters_added, "chapter")} added`);
  add(s.chapters_removed, "cr", `${plural(s.chapters_removed, "chapter")} removed`);
  add(s.chapters_moved, "cr", `${plural(s.chapters_moved, "chapter")} moved`);
  add(s.chapters_renamed, "cr", `${plural(s.chapters_renamed, "chapter")} renamed`);
  add(s.chapter_notes, "cr", `${plural(s.chapter_notes, "chapter note")}`);
  add(s.pool_added, "pl", `${s.pool_added} to the pool`);
  add(s.pool_removed, "pl", `${s.pool_removed} out of the pool`);
  return out;
}

/** What changed, in words: "8 moved · 4 added", or what to say when nothing did. */
export function summaryText(s: TimelineSummary | null): string {
  if (!s) return "only undone edits";
  const parts = summaryParts(s);
  return parts.length ? parts.map((p) => p.text).join(" · ") : "no net change: the edits cancel out";
}

/** What a restore is called in the history (kept as its label): `Restored to “Print test”`,
 *  `Restored to 7 Dec 14:45`. */
export const restoreLabel = (name: string | null, at: number, now = Date.now()) =>
  name ? `Restored to “${name}”` : `Restored to ${dateTime(at, now)}`;

/** A version as it was at a past revision, to compare with now and pick changes from. */
export type PastState = { version: VersionId; rev: number; at: number; name: string | null };

/** When a past state was, on the screen: `“Print test”`, `Today 14:05`. */
export const pastText = (p: Pick<PastState, "name" | "at">, now = Date.now()) => (p.name ? `“${p.name}”` : whenLong(p.at, now));

/** What changes picked from a past state are called in the history (kept as its label):
 *  `Bring 2 changes from “Main” at “Print test”`, `Bring 1 change from “Main” as of 7 Dec 14:05`. */
export const bringLabel = (n: number, version: string, p: Pick<PastState, "name" | "at">, now = Date.now()) =>
  `Bring ${n} change${n === 1 ? "" : "s"} from “${version}” ${p.name ? `at “${p.name}”` : `as of ${dateTime(p.at, now)}`}`;

/** What a session's summary says: what it changed, or why that cannot be said. */
export function sessionSays(s: Pick<TimelineSession, "summary" | "unreadable">): string {
  if (s.unreadable) return "not summed up here: saved by a newer C1 Studio";
  return summaryText(s.summary);
}

/** Where a version came from, as its card says: "from Main · 3 Dec", "from Main (deleted)",
 *  "original · made 3 Dec". */
export function originText(from: TimelineOrigin | null, made: number, now = Date.now()): string {
  if (!from) return `original · made ${shortDate(made, now)}`;
  const name = from.name ? from.name : "a version";
  return from.deleted ? `from ${name} (deleted) · ${shortDate(made, now)}` : `from ${name} · ${shortDate(made, now)}`;
}

/** What a version as made says, in its History's first row. */
export function madeText(page: Pick<TimelinePage, "made">, photos: number | null, now = Date.now()): string {
  const from = page.made?.from;
  if (!from) return photos === null ? "the version as it was made" : `${plural(photos, "photo")} at first`;
  const name = from.name || "a version";
  return `from ${name}${from.deleted ? " (deleted)" : ""}${from.at != null ? ` as it was ${whenLong(from.at, now)}` : ""}`;
}

/** What a row of the timeline is: also, under an opened session, its edits still being
 *  read (`loading`) and older ones to read (`more`). */
export type RowKind = "session" | "checkpoint" | "undone" | "raw" | "made" | "loading" | "more";

/** A session's edits as read so far (newest pages first; `revisions` oldest first), for the
 *  session as it was (`last`, `end`): read again when it has grown or its path moved. */
export type SessionEdits = { last: number; end: number | null; revisions: RevisionInfo[]; more: number | null };
/** The edits read of `s`, when they are still its. */
export const editsOf = (s: TimelineSession, edits: ReadonlyMap<number, SessionEdits>): SessionEdits | undefined => {
  const e = edits.get(s.first);
  return e && e.last === s.last && e.end === s.end ? e : undefined;
};
/** Where to read a session's edits from: all its newest, or those below `before`. */
export const rangeOf = (s: TimelineSession, before: number | null = null): SessionRange => ({ first: s.first, last: s.last, end: s.end, before });
/** Older edits of a session read (`older`) put before those held. */
export const withOlder = (held: SessionEdits, older: SessionRevisions): SessionEdits => ({
  ...held,
  revisions: [...older.revisions, ...held.revisions],
  more: older.more,
});

/** A row of the timeline tree: a session (a checkpoint, when it ends on a named state), the
 *  undone edits of one, one edit, or the version as made. */
export type Row = {
  key: string;
  kind: RowKind;
  level: number;
  /** The day heading it is under. */
  day: string;
  session?: TimelineSession;
  rev?: RevisionInfo;
  /** Whether it opens (null: it does not), and is open. */
  expanded: boolean | null;
  /** For a raw edit: the session it is in is open because every change is shown. */
  undone?: boolean;
};

export const sessionKey = (s: TimelineSession) => `s:${s.first}`;
export const undoneKey = (s: TimelineSession) => `u:${s.first}`;
export const rawKey = (rev: number) => `r:${rev}`;
export const MADE_KEY = "m";

/** The rows of the sessions read (newest first), under day headings: each session (a
 *  checkpoint row when it closes on a named state; only its undone row when none of its
 *  edits is on the path), opened to its edits when `every` or when it is in `open` (and not
 *  both: with `every`, `open` closes one), its undone edits after it as a row of their own,
 *  opened when in `openUndone`; the version as made last, when read. */
export function timelineRows(
  sessions: readonly TimelineSession[],
  made: TimelinePage["made"],
  o: { every: boolean; open: ReadonlySet<string>; openUndone: ReadonlySet<string>; edits: ReadonlyMap<number, SessionEdits>; now?: number },
): Row[] {
  const now = o.now ?? Date.now();
  const out: Row[] = [];
  // A session's edits, newest first (on its path, or undone), as read so far; then what is
  // still to read: all of them, or older ones.
  const edits = (s: TimelineSession, day: string, undone: boolean) => {
    const e = editsOf(s, o.edits);
    const tag = undone ? "u" : "s";
    if (!e) {
      out.push({ key: `l${tag}:${s.first}`, kind: "loading", level: 2, day, session: s, expanded: null, undone });
      return;
    }
    for (const r of [...e.revisions].reverse()) {
      if (r.on_path !== undone) out.push({ key: rawKey(r.rev), kind: "raw", level: 2, day, session: s, rev: r, expanded: null, undone: undone || undefined });
    }
    if (e.more != null) out.push({ key: `x${tag}:${s.first}`, kind: "more", level: 2, day, session: s, expanded: null, undone });
  };
  for (const s of sessions) {
    const day = dayLabel(s.begun, now);
    if (s.edits > 0) {
      const key = sessionKey(s);
      const expanded = o.every !== o.open.has(key);
      out.push({ key, kind: s.name ? "checkpoint" : "session", level: 1, day, session: s, expanded });
      if (expanded) edits(s, day, false);
    }
    if (s.undone > 0) {
      const key = undoneKey(s);
      const expanded = o.openUndone.has(key);
      out.push({ key, kind: "undone", level: 1, day, session: s, expanded });
      if (expanded) edits(s, day, true);
    }
  }
  if (made) out.push({ key: MADE_KEY, kind: "made", level: 1, day: dayLabel(made.at, now), expanded: null });
  return out;
}

/** The rows grouped under their day headings, in order. */
export function dayGroups(rows: readonly Row[]): { day: string; rows: Row[] }[] {
  const out: { day: string; rows: Row[] }[] = [];
  for (const r of rows) {
    const last = out.at(-1);
    if (last && last.day === r.day) last.rows.push(r);
    else out.push({ day: r.day, rows: [r] });
  }
  return out;
}

/** A state of the version to look at: what a row stands for. `rev`: the state shown; `base`:
 *  the state before it (where the session began, the edit's parent), for "within"; `unit`:
 *  what "within this …" says. */
export type Target = {
  key: string;
  kind: RowKind;
  rev: number;
  base: number | null;
  unit: "session" | "edit";
  at: number;
  name: string | null;
  /** An edit undone or on a branch left behind. */
  undone: boolean;
  /** What it is, in words: `checkpoint “Print test”`, `end of the session 14:05–14:40`. */
  what: string;
};

/** What a row stands for when looked at; none for an undone row (it opens). */
export function targetOf(row: Row, madeAt: number | null): Target | null {
  const s = row.session;
  if (row.kind === "made") return { key: row.key, kind: "made", rev: 0, base: null, unit: "edit", at: madeAt ?? 0, name: null, undone: false, what: "as the version was made" };
  if ((row.kind === "session" || row.kind === "checkpoint") && s && s.end != null) {
    const what = row.kind === "checkpoint" ? `checkpoint “${s.name}”` : `end of the session ${rangeText(s.begun, s.ended)}`;
    return { key: row.key, kind: row.kind, rev: s.end, base: s.start, unit: "session", at: s.ended, name: s.name, undone: false, what };
  }
  if (row.kind === "raw" && row.rev) {
    const r = row.rev;
    const label = r.rev === 0 ? "Made" : r.label || "Change";
    return { key: row.key, kind: "raw", rev: r.rev, base: r.parent, unit: "edit", at: r.at, name: r.name, undone: !r.on_path, what: `${r.on_path ? "after" : "an undone edit"}: ${label}` };
  }
  return null;
}

/** A mark on a tile of a past state: gone now, moved, another alternate, a note or text
 *  changed (looking "since then"); added, moved, chosen, noted in the session ("within"). */
export type MarkKind = "rm" | "mv" | "ad" | "ch" | "nt";
export type TileMark = { kind: MarkKind; title: string };
export const MARK_SIGN: Record<MarkKind, string> = { rm: "−", mv: "↔", ad: "+", ch: "≈", nt: "✎" };

/** How a past state is looked at: against now ("since then → now"), or against where its
 *  session (or edit) began ("within this session"). */
export type LookMode = "since" | "within";

/** The marks of a past state, from a comparison: "since", `a` the state shown and `b` now;
 *  "within", `a` where it began and `b` the state shown. The tiles marked are the shown
 *  state's (by slot id); the chapters' marks by chapter id; `extra`, the slots of the other
 *  side the state does not show (added since, removed within), for the legend. */
export function lookMarks(changes: readonly ChangeEntry[], mode: LookMode, unit: "session" | "edit") {
  const tiles = new Map<SlotId, TileMark[]>();
  const chapters = new Map<SectionId, string>();
  const extra: SlotId[] = [];
  const counts: Record<MarkKind, number> = { rm: 0, mv: 0, ad: 0, ch: 0, nt: 0 };
  const mark = (id: SlotId, kind: MarkKind, title: string) => {
    tiles.set(id, [...(tiles.get(id) ?? []), { kind, title }]);
    counts[kind]++;
  };
  const since = mode === "since";
  const it = `in this ${unit}`;
  for (const c of changes) {
    const tag = TAGS[c.kind].tag.toLowerCase();
    switch (c.kind) {
      case "added":
        if (since) {
          extra.push(c.b);
          counts.ad++;
        } else mark(c.b, "ad", `added ${it}`);
        break;
      case "removed":
        if (since) mark(c.a, "rm", "gone now");
        else {
          extra.push(c.a);
          counts.rm++;
        }
        break;
      case "moved":
        mark(since ? c.a : c.b, "mv", since ? "moved since then" : `moved ${it}`);
        break;
      case "chosen":
      case "alternates":
        mark(since ? c.a : c.b, "ch", since ? "another alternate shown now" : `alternate chosen ${it}`);
        break;
      case "note":
      case "content":
        mark(since ? c.a : c.b, "nt", since ? `${tag} changed since` : `${tag} changed ${it}`);
        break;
      case "section_added":
        if (!since) chapters.set(c.b, `added ${it}`);
        break;
      case "section_removed":
        if (since) chapters.set(c.a, "gone now");
        break;
      case "section_moved":
        chapters.set(since ? c.a : c.b, since ? "moved since then" : `moved ${it}`);
        break;
      case "section_renamed":
        chapters.set(since ? c.a : c.b, since ? "renamed since" : `renamed ${it}`);
        break;
      case "section_noted":
        chapters.set(since ? c.a : c.b, since ? "note changed since" : `note changed ${it}`);
        break;
    }
  }
  return { tiles, chapters, extra, counts };
}

/** The legend's entries for the counts of a look: sign, count and what it means. */
export function legend(counts: Record<MarkKind, number>, mode: LookMode, unit: "session" | "edit"): { kind: MarkKind; n: number; text: string }[] {
  const since = mode === "since";
  const words: Record<MarkKind, string> = {
    ad: since ? "added since then" : `added in this ${unit}`,
    rm: since ? "gone now" : `removed in this ${unit}`,
    mv: "moved",
    ch: "other alternate",
    nt: "note or text changed",
  };
  return (["ad", "rm", "mv", "ch", "nt"] as MarkKind[]).filter((k) => counts[k]).map((k) => ({ kind: k, n: counts[k], text: words[k] }));
}

/** The revisions to glance at for rows shown: each session's end (a checkpoint's too), the
 *  head first, none twice, none glanced at already. */
export function glanceRevs(rows: readonly Row[], have: ReadonlySet<number>): number[] {
  const out: number[] = [];
  for (const r of rows) {
    const rev = r.session?.end;
    if ((r.kind === "session" || r.kind === "checkpoint") && rev != null && !have.has(rev) && !out.includes(rev)) out.push(rev);
  }
  return out;
}

/** The sessions of two pages as one: `older` after `held`, none twice. */
export function joinPages(held: readonly TimelineSession[], older: readonly TimelineSession[]): TimelineSession[] {
  const seen = new Set(held.map((s) => s.first));
  return [...held, ...older.filter((s) => !seen.has(s.first))];
}

/** The newest sessions read again (`fresh`, after edits or undos at the top) over those
 *  held: the fresh ones, then the held ones older than them, when the two meet with no gap
 *  (the oldest fresh session starts just after a held one ends) and nothing held can have
 *  changed: `low` is the lowest revision the head stood at since they were read (an undo
 *  takes the revisions above it off the path; nothing at or below it changes). Null when
 *  they do not: all that is shown must be read again. `fresh` reaching revision 0 (`whole`)
 *  is all there is. */
export function refreshPages(held: readonly TimelineSession[], fresh: readonly TimelineSession[], whole: boolean, low: number): TimelineSession[] | null {
  if (whole) return [...fresh];
  const oldest = fresh.at(-1);
  if (!oldest || oldest.first > low + 1) return null;
  const at = held.findIndex((s) => s.last === oldest.first - 1);
  return at < 0 ? null : [...fresh, ...held.slice(at)];
}
