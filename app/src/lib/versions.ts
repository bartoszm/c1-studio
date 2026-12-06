// The Projects tab's versions: their tree (each made from another), a version's history as
// the panel lists it, promoting alternates into a new version, and two versions compared
// (the marks on their strips, each change in words). Pure: VersionsPanel and CompareView
// turn these into calls. The diff itself is the backend's (`c1projects::diff`).

import type { ChangeEntry, Comparison, HistoryView, ProjectDoc, Project, Section, SectionId, Slot, SlotId, VersionId, VersionStatus } from "./api";
import { flatten, pos, slotName, type Placed } from "./storyboard";

/** A version as the tree shows it: indented under the one it was made from. */
export type TreeRow = {
  id: VersionId;
  name: string;
  status: VersionStatus;
  depth: number;
  /** Where it came from, in words. */
  origin: string;
};

/** The project's versions as a tree, each under the version it was made from (in the
 *  project's order among its siblings). A version made from one since deleted is a root. */
export function versionTree(project: Project): TreeRow[] {
  const ids = new Set(project.versions.map((v) => v.id));
  const names = new Map(project.versions.map((v) => [v.id, v.meta.name || "Untitled version"]));
  const parentOf = (v: Project["versions"][number]) => (v.meta.from && ids.has(v.meta.from[0]) ? v.meta.from[0] : null);
  const out: TreeRow[] = [];
  const seen = new Set<VersionId>();
  const visit = (v: Project["versions"][number], depth: number) => {
    if (seen.has(v.id)) return;
    seen.add(v.id);
    const from = v.meta.from;
    const origin = !from
      ? "first version"
      : ids.has(from[0])
        ? `from “${names.get(from[0])}”, revision ${from[1]}`
        : `from a version deleted, revision ${from[1]}`;
    out.push({ id: v.id, name: names.get(v.id)!, status: v.meta.status, depth, origin });
    for (const child of project.versions) if (parentOf(child) === v.id) visit(child, depth + 1);
  };
  for (const v of project.versions) if (parentOf(v) === null) visit(v, 0);
  // A loop of origins (never made by the app) still lists every version.
  for (const v of project.versions) visit(v, 0);
  return out;
}

/** Asks of which only the last answer counts: `run` resolves to `null` when another `run`
 *  or a `drop` came after it (a revision looked at, then another, or Esc, while the first
 *  was still being read). */
export function latestOnly<A extends unknown[], R>(ask: (...args: A) => Promise<R>) {
  let n = 0;
  return {
    async run(...args: A): Promise<R | null> {
      const mine = ++n;
      const answer = await ask(...args);
      return mine === n ? answer : null;
    },
    /** Whatever is on its way is dropped. */
    drop() {
      n++;
    },
  };
}

/** A name for a new version made of `name`, with `what` after it: "Version 1 (alternates)",
 *  "Version 1 (alternates 2)" when that is taken. */
export function variantName(project: Project, name: string, what: string): string {
  const taken = new Set(project.versions.map((v) => v.meta.name));
  const base = `${name} (${what})`;
  if (!taken.has(base)) return base;
  for (let n = 2; ; n++) if (!taken.has(`${name} (${what} ${n})`)) return `${name} (${what} ${n})`;
}

/** The version to compare the open one with first: the one it was made from, else the one
 *  made from it last, else the first other. */
export function otherVersion(project: Project, current: VersionId): VersionId | null {
  const others = project.versions.filter((v) => v.id !== current);
  const me = project.versions.find((v) => v.id === current);
  const from = me?.meta.from?.[0];
  if (from && others.some((v) => v.id === from)) return from;
  const children = others.filter((v) => v.meta.from?.[0] === current);
  return children.at(-1)?.id ?? others[0]?.id ?? null;
}

/** Where a revision is, for the head: the head itself, before it on its path (undo reaches
 *  it), after it (undone, redo reaches it), or on another branch. */
export type RevState = "head" | "before" | "undone" | "branch";
export type HistoryRow = { rev: number; label: string; name: string | null; at: number; state: RevState };

/** A version's history as the panel lists it: the newest first, each with where it is (on
 *  the head's path as the store says; the revisions read are what is listed). */
export function historyRows(history: HistoryView, onlyNamed = false): HistoryRow[] {
  const redo = new Set(history.head.redo);
  const out: HistoryRow[] = [];
  for (let i = history.revisions.length - 1; i >= 0; i--) {
    const r = history.revisions[i];
    if (onlyNamed && !r.name) continue;
    const state: RevState = r.rev === history.head.rev ? "head" : r.on_path ? "before" : redo.has(r.rev) ? "undone" : "branch";
    out.push({ rev: r.rev, label: r.rev === 0 ? "Made" : r.label || "Change", name: r.name, at: r.at, state });
  }
  return out;
}

/** The revisions held (a run of them, newest to oldest with no gap) and a page read since,
 *  as one: the page's head, and its revisions in place of those it `covers` (the range it
 *  asked for: a name given, a revision the next change joined). A page revision outside the
 *  run joins it only next to it (older ones read, new ones made): one further off (an older
 *  revision named, an older head) would leave a gap, and is left out. Which are on the
 *  head's path is walked again over what is held, from the page's head: parents are older,
 *  and the run has no gap, so it is exact for every revision held. */
export function mergeHistory(held: HistoryView | null, page: HistoryView, covers: (rev: number) => boolean): HistoryView {
  if (!held) return page;
  const byRev = new Map(held.revisions.filter((r) => !covers(r.rev)).map((r) => [r.rev, r]));
  const revs = [...byRev.keys()];
  let [low, high] = revs.length ? [Math.min(...revs), Math.max(...revs)] : [Infinity, -Infinity];
  const sorted = [...page.revisions].sort((x, y) => x.rev - y.rev);
  if (!revs.length) {
    // Nothing kept to join: the page's own run, from its newest down.
    for (const r of sorted.reverse()) {
      if (byRev.size && r.rev !== low - 1) break;
      byRev.set(r.rev, r);
      low = r.rev;
    }
  } else {
    for (const r of sorted) if (r.rev >= low && r.rev <= high) byRev.set(r.rev, r);
    for (const r of sorted.filter((r) => r.rev < low).reverse()) {
      if (r.rev !== low - 1) break;
      byRev.set(r.rev, r);
      low = r.rev;
    }
    for (const r of sorted.filter((r) => r.rev > high)) {
      if (r.rev !== high + 1) break;
      byRev.set(r.rev, r);
      high = r.rev;
    }
  }
  const parent = new Map([...byRev.values()].map((r) => [r.rev, r.parent]));
  const path = new Set<number>();
  for (let at: number | null | undefined = page.head.rev; at != null && !path.has(at); at = parent.get(at)) path.add(at);
  const revisions = [...byRev.values()]
    .sort((x, y) => x.rev - y.rev)
    .map((r) => (r.on_path === path.has(r.rev) ? r : { ...r, on_path: path.has(r.rev) }));
  return { head: page.head, revisions };
}

/** Whether which older revisions are on the head's path may have changed, from a head at
 *  `was` to the one `page` says: the head moved (undo, redo, a restore, onto another
 *  branch), unless only onto a new revision made on top of it, which keeps the path below. */
export function pathMoved(was: number, page: HistoryView): boolean {
  if (page.head.rev === was) return false;
  return page.revisions.find((r) => r.rev === page.head.rev)?.parent !== was;
}

const pad = (n: number) => String(n).padStart(2, "0");
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** When a revision was made: "14:05" today, "Yesterday 14:05", "3 Dec 14:05", "3 Dec 2025" in
 *  another year. */
export function whenText(at: number, now = Date.now()): string {
  const d = new Date(at);
  const today = new Date(now);
  const time = `${pad(d.getHours())}:${pad(d.getMinutes())}`;
  const day = (x: Date) => `${x.getFullYear()}-${x.getMonth()}-${x.getDate()}`;
  if (day(d) === day(today)) return time;
  const yesterday = new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1);
  if (day(d) === day(yesterday)) return `Yesterday ${time}`;
  const date = `${d.getDate()} ${MONTHS[d.getMonth()]}`;
  return d.getFullYear() === today.getFullYear() ? `${date} ${time}` : `${date} ${d.getFullYear()}`;
}

/** The photo slots with alternates: what a promoted version can show otherwise. */
export function promotable(doc: ProjectDoc): Placed[] {
  return flatten(doc).filter((p) => p.slot.kind.type === "photo" && p.slot.kind.stack.length > 1);
}

/** The picks that change a slot's photo, as the promoted version's choices. */
export function promotePicks(doc: ProjectDoc, picks: ReadonlyMap<SlotId, string>): { slot: SlotId; key: string }[] {
  const out: { slot: SlotId; key: string }[] = [];
  for (const p of promotable(doc)) {
    const key = picks.get(p.slot.id);
    if (p.slot.kind.type === "photo" && key && key !== p.slot.kind.chosen && p.slot.kind.stack.includes(key)) out.push({ slot: p.slot.id, key });
  }
  return out;
}

/** How a slot is marked on a strip of the comparison: added (B only), removed (A only),
 *  moved, or changed (its photo, alternates, text or note). */
export type Mark = "add" | "rem" | "mov" | "chg";

/** The marks of each strip, by slot id: A's (removed, moved, changed), B's (added, moved,
 *  changed). A move is marked over a change. */
export function marks(changes: readonly ChangeEntry[]): { a: Map<SlotId, Mark>; b: Map<SlotId, Mark> } {
  const a = new Map<SlotId, Mark>();
  const b = new Map<SlotId, Mark>();
  for (const c of changes) {
    switch (c.kind) {
      case "added":
        b.set(c.b, "add");
        break;
      case "removed":
        a.set(c.a, "rem");
        break;
      case "moved":
        a.set(c.a, "mov");
        b.set(c.b, "mov");
        break;
      case "chosen":
      case "alternates":
      case "note":
      case "content":
        if (!a.has(c.a)) a.set(c.a, "chg");
        if (!b.has(c.b)) b.set(c.b, "chg");
        break;
    }
  }
  return { a, b };
}

/** The change a slot's mark on a strip stands for (the first of its changes listed). */
export function changeOf(changes: readonly ChangeEntry[], side: "a" | "b", id: SlotId): ChangeEntry | undefined {
  return changes.find((c) => (side === "a" ? "a" in c && c.a === id : "b" in c && c.b === id));
}

/** A change as it was seen: the change itself and what it is about in A and in B (the slot
 *  or chapter as each has it). Two changes with one key (`chosen:<slot>`) but another photo
 *  shown, another note or another place differ here. */
export function changeSig(c: ChangeEntry, cmp: Pick<Comparison, "a" | "b">): string {
  const part = (doc: ProjectDoc, id: string | undefined) => {
    if (!id) return null;
    for (const s of doc.sequence.sections) {
      if (s.id === id) return { title: s.title, note: s.note, n: s.slots.length };
      const slot = s.slots.find((x) => x.id === id);
      if (slot) return { kind: slot.kind, note: slot.note, in: s.id };
    }
    return null;
  };
  const a = "a" in c ? c.a : undefined;
  const b = "b" in c ? c.b : undefined;
  return JSON.stringify([c, part(cmp.a.doc, a), part(cmp.b.doc, b)]);
}

/** The changes ticked (key → as seen, `changeSig`) that a new comparison of the same two
 *  versions still has exactly as they were seen; the others are unticked. */
export function keptPicks(picked: ReadonlyMap<string, string>, cmp: Comparison): Map<string, string> {
  const now = new Map(cmp.changes.map((c) => [c.key, changeSig(c, cmp)]));
  return new Map([...picked].filter(([key, sig]) => now.get(key) === sig));
}

/** The tag a change is listed with. */
export const TAGS: Record<ChangeEntry["kind"], { tag: string; mark: Mark | "sec" }> = {
  added: { tag: "Added", mark: "add" },
  removed: { tag: "Removed", mark: "rem" },
  moved: { tag: "Moved", mark: "mov" },
  chosen: { tag: "Photo", mark: "chg" },
  alternates: { tag: "Alternates", mark: "chg" },
  note: { tag: "Note", mark: "chg" },
  content: { tag: "Text", mark: "chg" },
  section_added: { tag: "Chapter added", mark: "sec" },
  section_removed: { tag: "Chapter removed", mark: "sec" },
  section_moved: { tag: "Chapter moved", mark: "sec" },
  section_renamed: { tag: "Chapter title", mark: "sec" },
  section_noted: { tag: "Chapter note", mark: "sec" },
};

const cut = (text: string, n = 40) => (text.length > n ? `${text.slice(0, n - 1)}…` : text);

/** A change in words, against the two documents compared: "“DSCF0012” after 07 “DSCF0005”". */
export function changeText(c: ChangeEntry, cmp: Pick<Comparison, "a" | "b">, nameOf: (key: string) => string): string {
  const [fa, fb] = [flatten(cmp.a.doc), flatten(cmp.b.doc)];
  const inA = new Map(fa.map((p) => [p.slot.id, p]));
  const inB = new Map(fb.map((p) => [p.slot.id, p]));
  const chapter = (sections: Section[], id: SectionId) => {
    const s = sections.findIndex((x) => x.id === id);
    return s < 0 ? "a chapter" : `“${sections[s].title || `Chapter ${s + 1}`}”`;
  };
  const slot = (p: Placed | undefined) => (p ? `${pos(p.n)} “${cut(slotName(p.slot, nameOf))}”` : "a slot");
  const where = (section: SectionId, after: SlotId | null) =>
    after ? `after ${slot(inA.get(after))}` : `at the start of ${chapter(cmp.b.doc.sequence.sections, section)}`;
  const kindText = (s: Slot | undefined) => {
    const k = s?.kind;
    if (!k) return "";
    if (k.type === "text") return `“${cut(k.text || "Text")}”`;
    if (k.type === "placeholder") return `placeholder${k.label ? ` “${cut(k.label)}”` : ""}`;
    if (k.type === "photo") return `“${cut(nameOf(k.chosen))}”`;
    return "?";
  };
  switch (c.kind) {
    case "added":
      return `${kindText(inB.get(c.b)?.slot) || "a slot"} ${where(c.section, c.after)}`;
    case "removed":
      return `${slot(inA.get(c.a))}`;
    case "moved":
      return `${slot(inA.get(c.a))} → ${where(c.section, c.after)}`;
    case "chosen":
      return `${slot(inA.get(c.a))} shows ${kindText(inB.get(c.b)?.slot)}`;
    case "alternates": {
      const [x, y] = [inA.get(c.a)?.slot.kind, inB.get(c.b)?.slot.kind];
      const count = (k: typeof x) => (k?.type === "photo" ? k.stack.length : 0);
      return `${slot(inA.get(c.a))}: ${count(x)} → ${count(y)} photos, showing ${kindText(inB.get(c.b)?.slot)}`;
    }
    case "note": {
      const note = inB.get(c.b)?.slot.note ?? "";
      return `${slot(inA.get(c.a))}: ${note ? `“${cut(note)}”` : "no note"}`;
    }
    case "content":
      return `${slot(inA.get(c.a))} → ${kindText(inB.get(c.b)?.slot)}`;
    case "section_added": {
      const after = c.after ? `after ${chapter(cmp.a.doc.sequence.sections, c.after)}` : "first";
      return `${chapter(cmp.b.doc.sequence.sections, c.b)}, ${after}`;
    }
    case "section_removed":
      // Its slots leave only by their own removals: the others move to the chapter beside it.
      return `${chapter(cmp.a.doc.sequence.sections, c.a)}; its slots stay, in the chapter beside it, unless taken out too`;
    case "section_moved": {
      const after = c.after ? `after ${chapter(cmp.a.doc.sequence.sections, c.after)}` : "first";
      return `${chapter(cmp.a.doc.sequence.sections, c.a)} → ${after}`;
    }
    case "section_renamed":
      return `${chapter(cmp.a.doc.sequence.sections, c.a)} → ${chapter(cmp.b.doc.sequence.sections, c.b)}`;
    case "section_noted": {
      const note = cmp.b.doc.sequence.sections.find((s) => s.id === c.b)?.note ?? "";
      return `${chapter(cmp.a.doc.sequence.sections, c.a)}: ${note ? `“${cut(note)}”` : "no note"}`;
    }
  }
}

/** Whether the comparison shown is of `a` and `b` at their heads now (`rev`: A's), so that
 *  what is ticked on it may be brought over: not while it is of the two before another B
 *  was chosen, a swap or an edit, until they are compared again. */
export function comparedAs(cmp: Pick<Comparison, "a" | "b"> | null, a: VersionId, rev: number, b: VersionId | null): boolean {
  return !!cmp && cmp.a.version === a && cmp.a.rev === rev && cmp.b.version === b;
}

/** The comparison's tiles: the size they have at first, and the smallest, at which a mark
 *  on one still reads. */
export const STRIP_TILE = 68;
export const STRIP_MIN = 32;

/**
 * The tile size at which a strip of `count` tiles and `breaks` chapter marks fits across
 * `width` without scrolling: tiles `gap` apart, a mark `mark` wide (and `gap` from the tile
 * after it). Whole px, within `min`..`max`; `max` for an empty strip.
 */
export function stripFit(count: number, breaks: number, width: number, o: { gap: number; mark: number; min: number; max: number }): number {
  if (count < 1) return o.max;
  const s = Math.floor((width - breaks * (o.mark + o.gap) - (count - 1) * o.gap) / count);
  return Math.max(o.min, Math.min(o.max, s));
}
