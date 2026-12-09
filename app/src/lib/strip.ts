// The book tab's story strip: the story's slots in the book's order, chapter by chapter,
// with what the book does of its own marked on them, and what a drop or a key there does.
// Pure: StoryStrip draws it and ProjectsPane makes the change. A drag changes the story
// (every book follows) unless Alt is held: then it changes this book only (a local move, a
// slot left out). Ctrl+← → and Ctrl+Shift+← → are the keyboard's way to do the same.

import type { BookInsert, Edition, Place as Side, ProjectDoc, Section, SlotId, StoryChange } from "./api";
import { endOf, flatten, isMissing, movesNothing, placeBeside, type Dragged, type Place } from "./storyboard";

/** A slot as the book orders it, with the index of the chapter it is in there. */
export type Ordered = readonly [SlotId, number];

/** A chapter of the strip: its slots in the book's order (those left out too). */
export type StripGroup = { section: Section; s: number; slots: SlotId[] };

/** The book's order, chapter by chapter, every chapter of the story there (an empty one too:
 *  it takes drops). `order` is the layout's: each slot with its chapter's index in the book. */
export function stripGroups(doc: ProjectDoc, order: readonly Ordered[]): StripGroup[] {
  const groups: StripGroup[] = doc.sequence.sections.map((section, s) => ({ section, s, slots: [] }));
  for (const [id, s] of order) groups[s]?.slots.push(id);
  return groups;
}

/** What the book does of its own, as the strip marks it: slots left out, slots it puts
 *  elsewhere (with where), and its pages and breaks by the slot they are anchored to. */
export type Marks = {
  out: ReadonlySet<SlotId>;
  moved: ReadonlyMap<SlotId, { anchor: SlotId; place: Side }>;
  before: ReadonlyMap<SlotId, BookInsert[]>;
  after: ReadonlyMap<SlotId, BookInsert[]>;
};

/** The marks of `edition` from its `changes` (the layout's): only moves that still count are
 *  marked, and only pages whose anchor the story has. */
export function marksOf(edition: Edition, changes: readonly StoryChange[]): Marks {
  const moved = new Map<SlotId, { anchor: SlotId; place: Side }>();
  const out = new Set<SlotId>();
  for (const c of changes) {
    if (c.type === "moved") moved.set(c.slot, { anchor: c.anchor, place: c.place });
    else if (c.type === "left_out") out.add(c.slot);
  }
  const before = new Map<SlotId, BookInsert[]>();
  const after = new Map<SlotId, BookInsert[]>();
  const shown = new Set(changes.flatMap((c) => (c.type === "insert" ? [c.insert] : [])));
  const inserts = edition.layout.type === "book" ? (edition.layout.inserts ?? []) : [];
  for (const i of inserts) {
    if (!shown.has(i.id)) continue;
    const side = i.place === "before" ? before : after;
    side.set(i.anchor, [...(side.get(i.anchor) ?? []), i]);
  }
  return { out, moved, before, after };
}

/** Where a drop on the strip lands: beside a tile, at a chapter's start (its label) or end,
 *  onto a missing photo (to fill it), or on the pool. */
export type StripTarget =
  | { at: "tile"; id: SlotId; side: Side }
  | { at: "onto"; id: SlotId }
  | { at: "start"; section: string }
  | { at: "end"; section: string }
  | { at: "pool" };

/** What a drop does, with the words the drag shows for it; `local`: in this book only. */
export type StripDrop = { hint: string; local: boolean } & (
  | { do: "story-move"; ids: SlotId[]; place: Place }
  | { do: "local-move"; ids: SlotId[]; anchor: SlotId; place: Side }
  | { do: "story-add"; what: Exclude<Dragged, { type: "slots" }>; place: Place }
  | { do: "fill"; id: SlotId; keys: string[] }
  | { do: "remove"; ids: SlotId[] }
  | { do: "leave-out"; ids: SlotId[] }
);

const STORY = "story: every book follows";
const BOOK = "this book only; the story stays";

/**
 * What dropping `what` on `to` does, with Alt held (`alt`) or not. `order` is the book's
 * order of the story's slots, each with its chapter there (the layout's); `name` names a
 * slot for the hint. None where a drop does nothing (a slot beside itself, a local move
 * with nothing to go next to, photos of the pool dropped back on it).
 */
export function stripDrop(
  doc: ProjectDoc,
  order: readonly Ordered[],
  what: Dragged,
  to: StripTarget,
  alt: boolean,
  name: (id: SlotId) => string,
): StripDrop | null {
  const byId = new Map(flatten(doc).map((p) => [p.slot.id, p]));
  const sections = doc.sequence.sections;
  const title = (id: string) => {
    const s = sections.findIndex((x) => x.id === id);
    return sections[s]?.title.trim() || `Part ${s + 1}`;
  };
  const where = (t: Exclude<StripTarget, { at: "pool" } | { at: "onto" }>, into = "to") =>
    t.at === "tile" ? `${t.side} ${name(t.id)}` : `${into} the ${t.at} of “${title(t.section)}”`;
  if (what.type === "slots") {
    const ids = what.ids;
    if (to.at === "pool") {
      return alt
        ? { do: "leave-out", ids, hint: `Leave out — ${BOOK}`, local: true }
        : { do: "remove", ids, hint: "Take out of the story — every book; the photos stay in the pool", local: false };
    }
    const t = to.at === "onto" ? ({ at: "tile", id: to.id, side: "after" } as const) : to;
    if (alt) {
      const local = localPlace(order, ids, t, sections.findIndex((x) => t.at !== "tile" && x.id === t.section));
      if (!local) return null;
      return { do: "local-move", ids, anchor: local.anchor, place: local.place, hint: `Move ${where(t)} — ${BOOK}`, local: true };
    }
    let place: Place;
    if (t.at === "tile") {
      const p = byId.get(t.id);
      if (!p || ids.includes(t.id)) return null;
      place = placeBeside(p, t.side);
    } else {
      const s = sections.find((x) => x.id === t.section);
      if (!s) return null;
      place = t.at === "start" ? { section: s.id, after: null } : endOf(s, ids);
    }
    if (movesNothing(doc, ids, place)) return null;
    return { do: "story-move", ids, place, hint: `Move ${where(t)} — ${STORY}`, local: false };
  }
  // Photos of the pool, or of the grid: into the story, or a missing photo filled.
  if (to.at === "pool") return null;
  if (to.at === "onto") {
    const p = byId.get(to.id);
    if (what.type === "photos" && p && isMissing(p.slot)) {
      return { do: "fill", id: to.id, keys: what.keys, hint: "Fill the missing photo — in the story, every book gets it", local: false };
    }
  }
  const t = to.at === "onto" ? ({ at: "tile", id: to.id, side: "after" } as const) : to;
  let place: Place;
  if (t.at === "tile") {
    const p = byId.get(t.id);
    if (!p) return null;
    place = placeBeside(p, t.side);
  } else {
    const s = sections.find((x) => x.id === t.section);
    if (!s) return null;
    place = t.at === "start" ? { section: s.id, after: null } : endOf(s);
  }
  return { do: "story-add", what, place, hint: `Add to the story ${where(t, "at")} — every book follows`, local: false };
}

/** Where a local move to `to` puts `ids` in the book: next to a slot not among them. A
 *  chapter's start or end (the chapter at `s`) stands for its first or last slot in the
 *  book's `order`. None when there is none to go next to (an empty chapter, or one of only
 *  those moving). */
function localPlace(
  order: readonly Ordered[],
  ids: readonly SlotId[],
  to: Exclude<StripTarget, { at: "pool" } | { at: "onto" }>,
  s: number,
): { anchor: SlotId; place: Side } | null {
  if (to.at === "tile") return ids.includes(to.id) ? null : { anchor: to.id, place: to.side };
  const there = order.filter(([id, at]) => at === s && !ids.includes(id)).map(([id]) => id);
  if (s < 0 || !there.length) return null;
  return to.at === "start" ? { anchor: there[0], place: "before" } : { anchor: there[there.length - 1], place: "after" };
}

/**
 * Where Ctrl+← (`dir` -1) or Ctrl+→ (1) takes `ids`: next to the slot before the first of
 * them, or after the last, in the book's `order`. Made in the story (Ctrl alone), it goes
 * beside that slot in the story (`storyPlace`); in the book (Ctrl+Shift), beside it in the
 * book. None at either end.
 */
export function stripStep(order: readonly SlotId[], ids: readonly SlotId[], dir: -1 | 1): { anchor: SlotId; place: Side } | null {
  const at = ids.map((id) => order.indexOf(id)).filter((i) => i >= 0).sort((a, b) => a - b);
  if (!at.length) return null;
  const moving = new Set(ids);
  if (dir < 0) {
    for (let i = at[0] - 1; i >= 0; i--) if (!moving.has(order[i])) return { anchor: order[i], place: "before" };
  } else {
    for (let i = at[at.length - 1] + 1; i < order.length; i++) if (!moving.has(order[i])) return { anchor: order[i], place: "after" };
  }
  return null;
}

/** The story's place beside the slot `anchor` (before or after it). */
export function storyPlace(doc: ProjectDoc, anchor: SlotId, side: Side): Place | null {
  const p = flatten(doc).find((x) => x.slot.id === anchor);
  return p ? placeBeside(p, side) : null;
}

/** A page or break of the book's own, in words, for its marker on the strip. */
export function insertText(i: BookInsert, name: (id: SlotId) => string): string {
  if (i.kind === "break") return `Break ${i.place} ${name(i.anchor)}: the next page starts a new spread, in this book only`;
  return `${i.kind === "text" ? "Text page" : "Blank page"} ${i.place} ${name(i.anchor)}, in this book only`;
}

/** The marker a page or break of the book's own shows on the strip. */
export const insertGlyph = (i: BookInsert): string => (i.kind === "break" ? "⤓" : i.kind === "text" ? "T" : "□");
