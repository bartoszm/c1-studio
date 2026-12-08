// The Projects tab's storyboard: where its slots are, where a drop or a key puts them, and
// the ops that do it. Pure: ProjectsPane and Storyboard turn these into calls to
// `projectEdit`. Positions shown to the user count slots across chapters from 1.

import type { PhotoUsage, PlaceholderKind, ProjectDoc, ProjectOp, Section, SectionId, Slot, SlotId, VersionId } from "./api";
import { changesNothing } from "./reorder";

/** A slot and where it is: its chapter (`s`, its index), its index there (`i`) and its
 *  position across the whole sequence (`n`, from 0). */
export type Placed = { slot: Slot; section: Section; s: number; i: number; n: number };

/** Where slots go: into `section`, after the slot `after` (at its start for null). */
export type Place = { section: SectionId; after: SlotId | null };

/** Where a drop lands: a place in the sequence, or onto a photo slot (as alternates). */
export type Target = Place | { onto: SlotId };

/** What is being dragged over the Projects tab: slots of the storyboard, photos of the
 *  pool, or photos of the grid (by row). */
export type Dragged = { type: "slots"; ids: SlotId[] } | { type: "photos"; keys: string[] } | { type: "rows"; rows: number[] };

/** Whether what is dragged can be stacked onto a photo slot: photos can; slots only when
 *  they all hold photos. */
export function stackable(what: Dragged, byId: ReadonlyMap<SlotId, Placed>): boolean {
  return what.type !== "slots" || what.ids.every((id) => byId.get(id)?.slot.kind.type === "photo");
}

/** Whether a slot is a missing photo (a placeholder of one still to be found or taken). */
export const isMissing = (slot: Slot | undefined): boolean => slot?.kind.type === "placeholder" && slot.kind.kind === "wanted";

/** Whether `what`, dropped on `target`, fills it: photos of the pool on a missing photo (the
 *  first shown, any others its alternates). */
export function fills(what: Dragged, target: Slot | undefined): boolean {
  return isMissing(target) && what.type === "photos" && what.keys.length > 0;
}

/** Every slot in order, with where it is. */
export function flatten(doc: ProjectDoc): Placed[] {
  const out: Placed[] = [];
  doc.sequence.sections.forEach((section, s) => section.slots.forEach((slot, i) => out.push({ slot, section, s, i, n: out.length })));
  return out;
}

/** The place a drop beside `target` stands for: right after it, or after the slot before
 *  it in its chapter (its chapter's start when it is the first). */
export function placeBeside(target: Placed, side: "before" | "after"): Place {
  if (side === "after") return { section: target.section.id, after: target.slot.id };
  return { section: target.section.id, after: target.i > 0 ? target.section.slots[target.i - 1].id : null };
}

/** The end of a chapter, after the last of its slots not among `moving`. */
export function endOf(section: Section, moving: readonly SlotId[] = []): Place {
  const rest = section.slots.filter((x) => !moving.includes(x.id));
  return { section: section.id, after: rest.at(-1)?.id ?? null };
}

/** Whether moving the slots `ids` to `place` leaves the sequence as it is: they are all in
 *  that chapter already, one block, and the place is inside or at either edge of it. */
export function movesNothing(doc: ProjectDoc, ids: readonly SlotId[], place: Place): boolean {
  const section = doc.sequence.sections.find((x) => x.id === place.section);
  if (!section) return false;
  const index = new Map(section.slots.map((x, i) => [x.id, i]));
  const from = ids.map((id) => index.get(id));
  if (from.some((i) => i === undefined)) return false;
  const to = place.after === null ? 0 : (index.get(place.after) ?? -2) + 1;
  return to >= 0 && changesNothing(from as number[], to);
}

/**
 * Where Alt+← (`dir` -1) or Alt+→ (1) takes the slots `ids` (in sequence order): one
 * place along. At the edge of a chapter they first cross into the next or the one before,
 * at its near end, so a chapter is never skipped; none at either end of the sequence.
 */
export function stepPlace(doc: ProjectDoc, ids: readonly SlotId[], dir: -1 | 1): Place | null {
  const flat = flatten(doc);
  const moving = new Set(ids);
  const placed = flat.filter((p) => moving.has(p.slot.id));
  if (!placed.length) return null;
  const sections = doc.sequence.sections;
  if (dir < 0) {
    const first = placed[0];
    if (first.i === 0) {
      if (first.s === 0) return null;
      return endOf(sections[first.s - 1], ids);
    }
    // Two back: the drop goes after the slot before the one it passes (MoveSlots reads an
    // `after` among those moving as the nearest staying slot before it).
    return { section: first.section.id, after: first.i >= 2 ? first.section.slots[first.i - 2].id : null };
  }
  const last = placed[placed.length - 1];
  if (last.i === last.section.slots.length - 1) {
    if (last.s === sections.length - 1) return null;
    return { section: sections[last.s + 1].id, after: null };
  }
  return { section: last.section.id, after: last.section.slots[last.i + 1].id };
}

/** Where "Move to position…" puts the slots `ids`: the first of them at `position` (from
 *  1) of the sequence without them, the rest after it. */
export function placeAt(doc: ProjectDoc, ids: readonly SlotId[], position: number): Place | null {
  const sections = doc.sequence.sections;
  if (!sections.length) return null;
  const rest = flatten(doc).filter((p) => !ids.includes(p.slot.id));
  const k = Math.max(0, Math.min(rest.length, Math.round(position) - 1));
  if (k === 0) return { section: rest[0]?.section.id ?? sections[0].id, after: null };
  const before = rest[k - 1];
  return { section: before.section.id, after: before.slot.id };
}

/** Two-digit position, as the tiles show it. */
export const pos = (n: number) => String(n + 1).padStart(2, "0");

/** What the live region says once slots moved: "Moved 12 → after 07", "Moved 3 slots →
 *  start of “Night”". The numbers are those the tiles had before the move, as they were
 *  seen when it was made. `ids` are the slots moved. */
export function movedText(before: ProjectDoc, after: ProjectDoc, ids: readonly SlotId[]): string {
  const was = new Map(flatten(before).map((p) => [p.slot.id, p.n]));
  const flat = flatten(after);
  const first = flat.find((p) => p.slot.id === ids[0]);
  const what = ids.length === 1 ? pos(was.get(ids[0]) ?? 0) : `${ids.length} slots`;
  if (!first) return `Moved ${what}`;
  if (first.i > 0) return `Moved ${what} → after ${pos(was.get(flat[first.n - 1].slot.id) ?? first.n - 1)}`;
  const title = first.section.title.trim();
  return `Moved ${what} → start of ${title ? `“${title}”` : `chapter ${first.s + 1}`}`;
}

/** How this version's sequence uses each photo: shown wins over alternate. */
export function usageOf(doc: ProjectDoc): Map<string, "chosen" | "alternate"> {
  const out = new Map<string, "chosen" | "alternate">();
  for (const section of doc.sequence.sections)
    for (const slot of section.slots)
      if (slot.kind.type === "photo")
        for (const key of slot.kind.stack) {
          if (key === slot.kind.chosen) out.set(key, "chosen");
          else if (!out.has(key)) out.set(key, "alternate");
        }
  return out;
}

/** The names of the other versions whose sequence uses each photo, from the project's
 *  usage (`projectUsage`), in the project's order. */
export function otherUses(usage: readonly PhotoUsage[], version: VersionId, names: ReadonlyMap<VersionId, string>): Map<string, string[]> {
  const out = new Map<string, string[]>();
  for (const u of usage) {
    const others = u.uses.filter(([v]) => v !== version && names.has(v)).map(([v]) => names.get(v)!);
    if (others.length) out.set(u.key, others);
  }
  return out;
}

/** The first photo of the pool (in its order) this version's sequence does not use. */
export function nextUnused(doc: ProjectDoc): string | undefined {
  const used = usageOf(doc);
  return doc.pool.find((e) => !used.has(e.photo.key))?.photo.key;
}

/** A page left blank: before the first page when it is on the right (the inside cover), or
 *  so that the next chapter starts on a spread of its own. */
export const BLANK: unique symbol = Symbol("blank page");
export type Page<T> = T | typeof BLANK | null;

/**
 * The sequence as facing pages. The first page is on the right (`firstLeft` false, as a
 * book opens), the first spread's left page `BLANK`, or on the left. The last spread may
 * have no right page (null). With `chapterOf` (chapters start on a new spread), a chapter
 * that would start on a right-hand page starts on the next spread instead, the page before
 * it left `BLANK`; the first chapter starts on the first page, wherever that is. A chapter
 * with no slots has no pages, and nor does an empty sequence.
 */
export function spreads<T>(items: readonly T[], o: { chapterOf?: (item: T) => unknown; firstLeft?: boolean } = {}): [Page<T>, Page<T>][] {
  if (!items.length) return [];
  const pages: Page<T>[] = o.firstLeft ? [] : [BLANK];
  const { chapterOf } = o;
  items.forEach((item, i) => {
    // Odd: the next page is a right-hand one.
    if (chapterOf && i > 0 && pages.length % 2 === 1 && chapterOf(item) !== chapterOf(items[i - 1])) pages.push(BLANK);
    pages.push(item);
  });
  const out: [Page<T>, Page<T>][] = [];
  for (let k = 0; k < pages.length; k += 2) out.push([pages[k], pages[k + 1] ?? null]);
  return out;
}

/** The pages of the `k`th spread, as printed under it: "p. 1", "pp. 2–3" (`both`: it has a
 *  right-hand page). The blank before a first page on the right has no number. */
export function pagesOf(k: number, both: boolean, firstLeft = false): string {
  if (firstLeft) return both ? `pp. ${2 * k + 1}–${2 * k + 2}` : `p. ${2 * k + 1}`;
  return k === 0 ? "p. 1" : both ? `pp. ${2 * k}–${2 * k + 1}` : `p. ${2 * k}`;
}

/** A new id for a slot or a chapter. */
export const newId = (): string => crypto.randomUUID();

export function photoSlot(key: string): Slot {
  return { id: newId(), kind: { type: "photo", stack: [key], chosen: key }, note: "" };
}

export function placeholderSlot(kind: Exclude<PlaceholderKind, "unknown">, label = ""): Slot {
  return { id: newId(), kind: { type: "placeholder", kind, label }, note: "" };
}

export function textSlot(text: string): Slot {
  return { id: newId(), kind: { type: "text", text }, note: "" };
}

/** `S`: the photo slots among `ids` (in sequence order) stacked onto the first of them;
 *  none for fewer than two. */
export function stackOp(doc: ProjectDoc, ids: readonly SlotId[]): Extract<ProjectOp, { op: "stack" }> | null {
  const set = new Set(ids);
  const photos = flatten(doc).filter((p) => set.has(p.slot.id) && p.slot.kind.type === "photo");
  if (photos.length < 2) return null;
  return { op: "stack", into: photos[0].slot.id, from: photos.slice(1).map((p) => p.slot.id) };
}

/** "Unstack": every alternate of a photo slot in a slot of its own, right after it. */
export function unstackOp(slot: Slot): Extract<ProjectOp, { op: "unstack" }> | null {
  if (slot.kind.type !== "photo" || slot.kind.stack.length < 2) return null;
  return { op: "unstack", id: slot.id, new: slot.kind.stack.slice(1).map(() => newId()) };
}

/** `]` (1) and `[` (-1): the photo of the slot's stack after or before the one shown,
 *  round; none for a slot with no alternates. */
export function cycled(slot: Slot, dir: -1 | 1): string | null {
  if (slot.kind.type !== "photo" || slot.kind.stack.length < 2) return null;
  const { stack, chosen } = slot.kind;
  return stack[(stack.indexOf(chosen) + dir + stack.length) % stack.length];
}

/** What a placeholder is called in the tile and the menu. A blank page or a pause is a
 *  book's now (a page or a break of its own): one written before stays readable, and its
 *  books took it over when the projects were first opened by 0.13. */
export const PLACEHOLDERS: Record<Exclude<PlaceholderKind, "unknown">, string> = {
  wanted: "Missing photo",
  blank_page: "Blank page (old)",
  pause: "Pause (old)",
};

/** What a slot is called: its photo's name, a placeholder's label or kind, a text's start. */
export function slotName(slot: Slot, photoName: (key: string) => string): string {
  const k = slot.kind;
  if (k.type === "photo") return photoName(k.chosen);
  if (k.type === "placeholder") return k.label.trim() || (k.kind === "unknown" ? "Placeholder" : PLACEHOLDERS[k.kind]);
  if (k.type === "text") return k.text.trim().split("\n")[0] || "Text";
  return "Unknown";
}

/** The smallest tile, and the biggest on any board, in px. */
export const TILE_MIN = 12;
export const TILE_CAP = 1200;
/** The biggest tile never goes under this, however small the board. */
const MAX_FLOOR = 96;

/**
 * The biggest tile for a board `width` × `height`: one tile (in pairs, one spread of two)
 * filling the board's width or height, whichever is the tighter, less what is drawn around
 * it (`around`: the chapter's heading, the caption; in pairs, the spread's margins).
 * `TILE_CAP` while the board is not laid out yet.
 */
export function maxTile(width: number, height: number, pairs = false, around = { w: 44, h: 84 }): number {
  if (!(width > 0 && height > 0)) return TILE_CAP;
  const fits = pairs ? Math.min((width - 80) / 2, height - 90) : Math.min(width - around.w, height - around.h);
  return Math.max(MAX_FLOOR, Math.min(TILE_CAP, Math.floor(fits)));
}

/** The tile size kept from last time (any whole px the slider, Fit or zoom set), within
 *  `TILE_MIN`..`max`; `fallback` when none was kept or it does not read as a number. */
export function tileSize(kept: string | null, fallback = 120, max = TILE_CAP): number {
  const n = kept === null || kept.trim() === "" ? NaN : Number(kept);
  return Number.isFinite(n) ? Math.max(TILE_MIN, Math.min(max, Math.round(n))) : Math.min(fallback, max);
}

/** The tile size one zoom step (Ctrl+wheel, Ctrl+plus, Ctrl+minus) bigger (`dir` 1) or
 *  smaller (-1): ×1.15, at least 2 px, within `TILE_MIN`..`max`. */
export function zoomStep(size: number, dir: 1 | -1, max = TILE_CAP): number {
  const s = Math.round(size);
  const to = dir > 0 ? Math.max(s + 2, Math.round(s * 1.15)) : Math.min(s - 2, Math.round(s / 1.15));
  return Math.max(TILE_MIN, Math.min(max, to));
}

/** What a zoom key does: Ctrl+plus (or Ctrl+=) one step bigger (1), Ctrl+minus one smaller
 *  (-1), Ctrl+0 the size that fits ("fit"); null for any other key. */
export function zoomKey(e: { key: string; ctrlKey?: boolean; metaKey?: boolean; altKey?: boolean }): 1 | -1 | "fit" | null {
  if (!(e.ctrlKey || e.metaKey) || e.altKey) return null;
  return e.key === "=" || e.key === "+" ? 1 : e.key === "-" ? -1 : e.key === "0" ? "fit" : null;
}

/** The position typed into *Move to position…*, as a whole number within 1..`count`; null
 *  when nothing usable was typed, so nothing moves. */
export function positionOf(typed: string, count: number): number | null {
  const t = typed.trim();
  if (!/^\d+$/.test(t) || count < 1) return null;
  return Math.max(1, Math.min(count, Number(t)));
}

type FitOptions = { gap: number; head: number; caption: number; bare: number; min: number; max: number };

/**
 * The tile size at which every slot fits in a board `width` × `height`: each chapter
 * starts a row of its own, with a heading `head` tall and an end cell to drop on, and
 * tiles under `bare` px show no caption (`caption` tall otherwise). Whole pixels, at least
 * `min`, at most `max`.
 */
export function fitSize(counts: readonly number[], width: number, height: number, given: Partial<FitOptions> = {}): number {
  const o = { gap: 8, head: 34, caption: 18, bare: 56, min: TILE_MIN, max: TILE_CAP, ...given };
  const fits = (s: number) => {
    const cols = Math.max(1, Math.floor((width + o.gap) / (s + o.gap)));
    const rowH = s + (s < o.bare ? 0 : o.caption) + o.gap;
    const rows = counts.reduce((sum, c) => sum + Math.ceil((c + 1) / cols), 0);
    return rows * rowH + counts.length * o.head <= height;
  };
  let lo = o.min;
  let hi = o.max;
  if (fits(hi)) return hi;
  while (lo < hi) {
    const mid = Math.ceil((lo + hi) / 2);
    if (fits(mid)) lo = mid;
    else hi = mid - 1;
  }
  return lo;
}

/** How fast to scroll a list being dragged over at `at` (px per dragover, negative up or
 *  left): faster nearer an edge, within `zone` px of it. */
export function edgeSpeed(at: number, start: number, end: number, zone = 48, max = 24): number {
  if (at < start + zone) return -Math.ceil(max * Math.min(1, (start + zone - at) / zone));
  if (at > end - zone) return Math.ceil(max * Math.min(1, (at - (end - zone)) / zone));
  return 0;
}
