// The book window's own sums, kept out of the components: the templates as the strip draws
// them, the format dialog's presets and checks, what a frame shows, where its photo sits,
// the keyboard's nudges, the alternates of a slot, the caption's source, which of the
// strip's spreads are drawn, the chapter pages, and how a book differs from its story. Rects are fractions of a page (x 0..2
// across the spread).

import type {
  BookCrop, BookFormat, BookPhoto, BookRect, BookTemplate, CaptionMode, ChapterOpening, Edition, Fastening, FirstPage, InsertKind, LaidFrame, LaidSpread, Near, NewBook, PageDefault, PageInfo,
  Place, ReviewWhy, SectionId, SlotId, StoryChange,
} from "./api";
import { pageMargins, reviewText } from "./book";
import { centred, clamped, fitZoom } from "./bookCrop";
import { plural } from "./format";

/** The layouts of one page, in the layout bar's order, and their names. */
export const PAGE_TEMPLATES: { id: Exclude<BookTemplate, "spread" | "unknown">; name: string }[] = [
  { id: "whole", name: "Whole photo" },
  { id: "full", name: "Full (bleed)" },
  { id: "margin", name: "Margin" },
  { id: "window", name: "Window" },
  { id: "two_tall", name: "2 tall" },
  { id: "two_wide", name: "2 wide" },
  { id: "three_wide", name: "3 wide" },
  { id: "four_column", name: "4 in a column" },
  { id: "four", name: "4 grid" },
  { id: "text", name: "Text" },
  { id: "blank", name: "Blank" },
];

export function templateName(t: BookTemplate): string {
  if (t === "spread") return "Spread";
  return PAGE_TEMPLATES.find((p) => p.id === t)?.name ?? "Unknown";
}

/** A book's Default layouts. */
export const DEFAULT_LAYOUTS: { id: Exclude<PageDefault, "unknown">; name: string; title: string }[] = [
  { id: "whole", name: "Whole photo", title: "Every photo page: one photo, all of it, within the margins" },
  { id: "margin", name: "Margin", title: "Every photo page: one photo filling the page within the margins, cut to fit" },
  { id: "full", name: "Full bleed", title: "Every photo page: one photo to the edges" },
  { id: "window", name: "Window", title: "Every photo page: one smaller photo, with room around it" },
  { id: "varied_by_shape", name: "Varied", title: "Whole photo, Window, Whole photo, Full in turn, by each photo's shape: Window only for a landscape photo, and Window or Full only where it cuts a quarter of the photo or less; else Whole photo" },
  { id: "varied", name: "Varied (classic)", title: "Margin, Window, Margin, Full in turn, whatever the photo's shape" },
  { id: "rhythm", name: "Classic rhythm", title: "As books were laid out before page layouts: spread by spread, on a rhythm of templates" },
];

/** The Default layouts Book setup offers a book on `now`: the older ones ("varied", "rhythm")
 *  only while the book has them. */
export const offeredLayouts = (now: PageDefault | null) => DEFAULT_LAYOUTS.filter((d) => (d.id !== "varied" && d.id !== "rhythm") || d.id === now);

export const defaultLayoutName = (d: PageDefault) => DEFAULT_LAYOUTS.find((x) => x.id === d)?.name ?? "Unknown";

/** A book's pages with a layout of their own: page number → its template. */
export function ownLayouts(e: Pick<Edition, "layout">): Map<number, BookTemplate> {
  if (e.layout.type !== "book") return new Map();
  return new Map(Object.entries(e.layout.pages ?? {}).flatMap(([k, v]) => (/^\d+$/.test(k) ? [[Number(k), v.template] as const] : [])));
}

/** A page of a laid book that takes a layout (its key: `PageInfo.key`), in the book's order. */
export type LayoutPage = { at: number; side: 0 | 1; info: PageInfo; template: BookTemplate; key: number };

/** The pages of `spreads` that take a layout, in order. */
export function layoutPages(spreads: readonly Pick<LaidSpread, "sides" | "template">[]): LayoutPage[] {
  const out: LayoutPage[] = [];
  spreads.forEach((s, at) => {
    const across = s.template[0] === "spread";
    for (const side of [0, 1] as const) {
      const info = s.sides[side];
      if (info.key == null || (side === 1 && across)) continue;
      out.push({ at, side, info, template: across ? "spread" : s.template[side], key: info.key });
    }
  });
  return out;
}

/** The keys of the pages from `a` to `b` (either way round), in the book's order: a
 *  Shift+click's range. Just `b` when `a` is not a page of the book any more. */
export function keysBetween(pages: readonly LayoutPage[], a: number, b: number): number[] {
  const i = pages.findIndex((p) => p.key === a);
  const j = pages.findIndex((p) => p.key === b);
  if (j < 0) return [];
  if (i < 0) return [b];
  return pages.slice(Math.min(i, j), Math.max(i, j) + 1).map((p) => p.key);
}

/** The photo a page starts with: its first slot, else the one its layout pushed on. */
export const leadOf = (p: PageInfo) => p.slots[0] ?? p.lead ?? null;

/** The keys of the pages whose photos are in `chapter` (`sectionOf` tells a slot's). */
export function chapterKeys(pages: readonly LayoutPage[], chapter: SectionId, sectionOf: (s: SlotId) => SectionId | undefined): number[] {
  return pages
    .filter((p) => {
      const lead = leadOf(p.info);
      return lead != null && sectionOf(lead) === chapter;
    })
    .map((p) => p.key);
}

/** The photos the picked pages hold (for a page with none, the one it pushed on): after a
 *  layout, the pages leading with them are the pick again. */
export function anchorsOf(pages: readonly LayoutPage[], keys: readonly number[]): Set<SlotId> {
  const want = new Set(keys);
  const out = new Set<SlotId>();
  for (const p of pages) {
    if (!want.has(p.key)) continue;
    if (p.info.slots.length) for (const s of p.info.slots) out.add(s);
    else if (p.info.lead) out.add(p.info.lead);
  }
  return out;
}

/** The keys of the pages that lead with one of `anchors`, the first page for each (a text
 *  page that pushed its photo on, not the page the photo went to). */
export function keysLeading(pages: readonly LayoutPage[], anchors: ReadonlySet<SlotId>): number[] {
  const seen = new Set<SlotId>();
  const out: number[] = [];
  for (const p of pages) {
    const lead = leadOf(p.info);
    if (lead == null || !anchors.has(lead) || seen.has(lead)) continue;
    seen.add(lead);
    out.push(p.key);
  }
  return out;
}

/** How many pages a laid book has (the inside cover is none). */
export const pageCount = (spreads: readonly Pick<LaidSpread, "cover">[]) => spreads.reduce((n, s) => n + (s.cover ? 1 : 2), 0);

/** What a layout given to the pages `keys` did, in words: the photos they pulled in from
 *  the pages after, those they moved on, and the pages the book gained or lost. */
export function layoutEffect(before: readonly LayoutPage[], after: readonly LayoutPage[], keys: readonly number[], pagesBefore: number, pagesAfter: number): string {
  const anchors = anchorsOf(before, keys);
  const want = new Set(keys);
  const had = new Set(before.filter((p) => want.has(p.key)).flatMap((p) => p.info.slots));
  const lead = new Set(keysLeading(after, anchors));
  const now = new Set(after.filter((p) => lead.has(p.key)).flatMap((p) => p.info.slots));
  const pulled = [...now].filter((s) => !had.has(s)).length;
  const sent = [...had].filter((s) => !now.has(s)).length;
  const n = (k: number, one: string) => `${k} ${k === 1 ? one : `${one}s`}`;
  const parts: string[] = [];
  if (pulled) parts.push(`${n(pulled, "photo")} pulled in`);
  if (sent) parts.push(`${n(sent, "photo")} moved on`);
  const d = pagesAfter - pagesBefore;
  if (d) parts.push(`${n(Math.abs(d), "page")} ${d > 0 ? "more" : "fewer"}`);
  return parts.join("; ");
}

/** Pages' own layouts a change dropped by itself (their page held no photo page after
 *  it): those kept `before` and not `after`, but for those the change set or cleared
 *  (`named`) and those a pinned spread took in (`absorbed`). */
export function droppedLayouts(before: Iterable<number>, after: Iterable<number>, named: Iterable<number>, absorbed: Iterable<number>): number[] {
  const kept = new Set(after);
  const skip = new Set([...named, ...absorbed]);
  return [...before].filter((k) => !kept.has(k) && !skip.has(k)).sort((a, b) => a - b);
}

/** Pages' own layouts of no photo (text, blank), kept by their page numbers, that a change
 *  left on other photos: those of `before` still own `after` whose page starts with another
 *  photo, but for those the change named itself (`named`). A photo page's own layout is kept
 *  by its photo: it never shifts. */
export function shiftedLayouts(before: readonly LayoutPage[], after: readonly LayoutPage[], named: Iterable<number>): number[] {
  const skip = new Set(named);
  const was = new Map(before.filter((p) => p.info.own && !p.info.slots.length).map((p) => [p.key, leadOf(p.info)]));
  return after
    .filter((p) => p.info.own && !p.info.slots.length && !skip.has(p.key) && was.has(p.key) && was.get(p.key) !== leadOf(p.info))
    .map((p) => p.key)
    .sort((a, b) => a - b);
}

/** The pages' own layouts in `shifted`, in words. */
export const shiftedText = (shifted: readonly number[]) =>
  shifted.length === 1
    ? `the own layout of p.${shifted[0]} stays on its page, now with another photo`
    : `the own layouts of pp.${shifted.join(", ")} stay on their pages, now with other photos`;

/** The pages' own layouts in `dropped`, in words. */
export const droppedText = (dropped: readonly number[]) =>
  dropped.length === 1
    ? `the own layout of p.${dropped[0]} was dropped: no photo page there now`
    : `the own layouts of pp.${dropped.join(", ")} were dropped: no photo pages there now`;

/** The gap between two photos of a template, mm (as `c1projects::book`). */
const GAP_MM = 5;

/** The frames of `template` on page `side` of `format`: kind and rect, in reading order.
 *  As `c1projects::book::template_frames`, whole photos taken as 3:2; the strip draws its
 *  icons with it. */
export function templateFrames(template: BookTemplate, side: 0 | 1, f: BookFormat): { text: boolean; rect: BookRect }[] {
  const m = pageMargins(f, side);
  const [gx, gy] = [GAP_MM / f.width, GAP_MM / f.height];
  const [bw, bh] = [1 - m.left - m.right, 1 - m.top - m.bottom];
  const at = (x: number, y: number, w: number, h: number) => ({ text: false, rect: { x: x + side, y, w, h } });
  // A 3:2 photo, all of it, in a cell; `up`: how far down the room left over it sits.
  const whole = (y: number, h: number, up: number) => {
    const w = Math.min(bw, (h * f.height * 1.5) / f.width);
    const tall = (w * f.width) / 1.5 / f.height;
    return at(m.left + (bw - w) / 2, y + (h - tall) * up, w, tall);
  };
  const column = (n: number) => {
    const h = (bh - gy * (n - 1)) / n;
    return Array.from({ length: n }, (_, i) => whole(m.top + i * (h + gy), h, 0.5));
  };
  switch (template) {
    case "whole":
      return [whole(m.top, bh, 0.42)];
    case "three_wide":
      return column(3);
    case "four_column":
      return column(4);
    case "full":
      return [at(0, 0, 1, 1)];
    case "margin":
      return [at(m.left, m.top, bw, bh)];
    case "window": {
      const w = bw * 0.84;
      const h = Math.min((w * f.width) / f.height / 1.5, bh);
      return [at(m.left + (bw - w) / 2, m.top + (bh - h) * 0.42, w, h)];
    }
    case "two_tall": {
      const w = (bw - gx) / 2;
      return [at(m.left, m.top, w, bh), at(m.left + w + gx, m.top, w, bh)];
    }
    case "two_wide": {
      const h = (bh - gy) / 2;
      return [at(m.left, m.top, bw, h), at(m.left, m.top + h + gy, bw, h)];
    }
    case "four": {
      const [w, h] = [(bw - gx) / 2, (bh - gy) / 2];
      return [
        [0, 0],
        [1, 0],
        [0, 1],
        [1, 1],
      ].map(([a, b]) => at(m.left + a * (w + gx), m.top + b * (h + gy), w, h));
    }
    case "text":
      return [{ text: true, rect: { x: m.left + side, y: 0.36, w: bw, h: 0.16 } }];
    case "spread":
      return [{ text: false, rect: { x: 0, y: 0, w: 2, h: 1 } }];
    default:
      return [];
  }
}

/** What a new book is made as: only what it starts with, no kind of its own later. */
export type BookKind = "zine" | "book";
export type FormatPreset = { name: string; kind: BookKind; width: number; height: number; margins: BookFormat["margins"] };
const LARGE = { outer: 15, inner: 20, top: 18, bottom: 26 };
const B5 = { outer: 12, inner: 15, top: 12, bottom: 18 };
/** The page sizes offered (mm), each with margins that fit it. */
export const FORMAT_PRESETS: FormatPreset[] = [
  { name: "A5", kind: "zine", width: 148, height: 210, margins: { outer: 10, inner: 13, top: 10, bottom: 15 } },
  { name: "B5 (JIS)", kind: "zine", width: 182, height: 257, margins: B5 },
  { name: "B5 (ISO)", kind: "zine", width: 176, height: 250, margins: B5 },
  { name: "20×25 portrait", kind: "book", width: 200, height: 250, margins: LARGE },
  { name: "24×30 portrait", kind: "book", width: 240, height: 300, margins: LARGE },
  { name: "30×30 square", kind: "book", width: 300, height: 300, margins: LARGE },
  { name: "30×21 landscape", kind: "book", width: 300, height: 210, margins: LARGE },
  { name: "A4 portrait", kind: "book", width: 210, height: 297, margins: LARGE },
];

const sameMargins = (a: BookFormat["margins"], b: BookFormat["margins"]) =>
  a.outer === b.outer && a.inner === b.inner && a.top === b.top && a.bottom === b.bottom;
/** `f` in the size of `p`: with its margins too, unless `f` has margins set by hand. */
export const withPreset = (f: BookFormat, p: FormatPreset): BookFormat => ({
  ...f,
  width: p.width,
  height: p.height,
  margins: { ...(FORMAT_PRESETS.some((q) => sameMargins(q.margins, f.margins)) ? p.margins : f.margins) },
});

export const BOOK_KINDS: { id: BookKind; name: string; hint: string }[] = [
  { id: "zine", name: "Zine", hint: "Stapled, A5 or B5, with a cover" },
  { id: "book", name: "Photo book", hint: "Glued or bound, larger pages" },
];
type Bound = Exclude<Fastening, "unknown">;
export const FASTENINGS: { id: Bound; name: string; title: string }[] = [
  { id: "stapled", name: "Stapled", title: "Sheets folded into one another and stapled in the fold: four pages each" },
  { id: "glued", name: "Glued", title: "Single leaves glued or sewn at the spine: two pages each" },
];

/** What the New book window starts from: the kind made last, and each kind's own size (a
 *  preset's name) and binding. */
export type NewBookChoice = { kind: BookKind } & Record<BookKind, { size: string; fastening: Bound; cover: boolean }>;
/** The choice as kept in the settings; a part that is not one is as at first. */
export function newBookChoice(saved: unknown): NewBookChoice {
  const part = (v: unknown) => (v && typeof v === "object" ? v : {}) as Record<string, unknown>;
  const s = part(saved);
  const of = (kind: BookKind, size: string, fastening: Bound) => {
    const k = part(s[kind]);
    return {
      size: FORMAT_PRESETS.find((p) => p.kind === kind && p.name === k.size)?.name ?? size,
      fastening: FASTENINGS.find((f) => f.id === k.fastening)?.id ?? fastening,
      // A zine is made whole here; a photo book's cover often comes from its print shop.
      cover: typeof k.cover === "boolean" ? k.cover : kind === "zine",
    };
  };
  return { kind: s.kind === "zine" ? "zine" : "book", zine: of("zine", "A5", "stapled"), book: of("book", "24×30 portrait", "glued") };
}
/** The preset a choice is of. */
export const chosenPreset = (c: NewBookChoice): FormatPreset => FORMAT_PRESETS.find((p) => p.kind === c.kind && p.name === c[c.kind].size) ?? FORMAT_PRESETS[0];
/** The book a choice makes. */
export function newBookOf(c: NewBookChoice): NewBook {
  const p = chosenPreset(c);
  return { format: { width: p.width, height: p.height, bleed: 3, margins: { ...p.margins } }, fastening: c[c.kind].fastening, cover: c[c.kind].cover };
}

/** Whether a book's pages come out even in its binding: sheets of four, or leaves of two.
 *  `lead`: the blank page before a book that starts on the left. `more`: the pages it lacks;
 *  `over`: those past the last full sheet. */
export type PageFit = { lead: 0 | 1; more: number; over: number; sheets: number };
export function pageFit(pages: number, first: FirstPage, fastening: Bound): PageFit {
  const per = fastening === "stapled" ? 4 : 2;
  const lead = first === "left" && pages ? 1 : 0;
  const over = (pages + lead) % per;
  return { lead, over, more: over && per - over, sheets: Math.ceil((pages + lead) / per) };
}
/** The count in the book's bar: "35 pages · 1 more for a stapled booklet". */
export function pageCountText(pages: number, fit: PageFit | null, fastening: Fastening | null): string {
  const n = plural(pages, "page");
  if (!fit || !pages) return n;
  if (fit.more) return fastening === "stapled" ? `${n} · ${fit.more} more for a stapled booklet` : `${n} · ${fit.more} more: leaves have two pages`;
  return fastening === "stapled" ? `${n} · ${plural(fit.sheets, "sheet")} ✓` : n;
}

/** What is wrong with a format, in words; null for one the backend takes. As
 *  `c1projects::edition::Format::problem`. */
export function formatProblem(f: BookFormat): string | null {
  const { outer, inner, top, bottom } = f.margins;
  const all = [f.width, f.height, f.bleed, outer, inner, top, bottom];
  if (all.some((v) => !Number.isFinite(v) || v < 0)) return "Sizes are millimetres, none below 0";
  if (f.width < 50 || f.width > 1000 || f.height < 50 || f.height > 1000) return "A page is 50 to 1000 mm on each side";
  if (f.bleed > 25) return "A bleed is 0 to 25 mm";
  if (outer + inner >= f.width * 0.8 || top + bottom >= f.height * 0.8) return "The margins leave too little of the page";
  return null;
}

export const sameFormat = (a: BookFormat, b: BookFormat) =>
  a.width === b.width &&
  a.height === b.height &&
  a.bleed === b.bleed &&
  a.margins.outer === b.margins.outer &&
  a.margins.inner === b.margins.inner &&
  a.margins.top === b.margins.top &&
  a.margins.bottom === b.margins.bottom;

/** A format in words: "24 × 30 cm". */
export const formatText = (f: BookFormat) => `${+(f.width / 10).toFixed(1)} × ${+(f.height / 10).toFixed(1)} cm`;

/** The pages of a spread in words: "p. 1", "pp. 2–3". */
export function pagesText(s: Pick<LaidSpread, "pages">): string {
  const [l, r] = s.pages;
  if (l != null && r != null) return `pp. ${l}–${r}`;
  const one = l ?? r;
  return one != null ? `p. ${one}` : "";
}

/** A frame holding a slot's photo: one that crops, swaps and shows alternates. */
export const isPhoto = (f: LaidFrame) => f.content.type === "slot" && f.key !== null;
/** A frame of words the edition keeps: it can be typed into. */
export const isText = (f: LaidFrame) => f.content.type === "text";
/** A frame that takes a photo: one with a slot's photo, or an empty one (a swap fills it). */
export const takesPhoto = (f: LaidFrame) => isPhoto(f) || f.content.type === "empty";
/** The slot a frame (or a caption) is of. */
export const slotOf = (f: LaidFrame): SlotId | null => (f.content.type === "slot" || f.content.type === "caption" ? f.content.slot : null);

/** Which page a rect is on: by its centre. */
export const sideOf = (r: BookRect): 0 | 1 => (r.x + r.w / 2 < 1 ? 0 : 1);

/** A photo's shape (width / height); 3:2 until its size is known. */
export const aspectOf = (p: BookPhoto | undefined) => (p?.shown ? p.shown[0] / p.shown[1] : 1.5);

/** A frame's crop as shown: the one set, else centred on the photo's subject, kept in
 *  bounds for the frame's shape now. */
export function cropOf(f: Pick<LaidFrame, "crop">, p: BookPhoto | undefined, shape: number): BookCrop {
  return clamped(f.crop ?? centred(p?.subject), aspectOf(p), shape);
}

/** The most of a photo a frame cuts without a mark. */
const MARK_CUT = 0.25;

/** The share of its photo the frame `f` (now of shape `shape`) cuts, in percent, where that
 *  is a lot; null for less, for a crop set by hand, and until the photo's size is known. */
export function heavyCut(f: Pick<LaidFrame, "crop">, p: BookPhoto | undefined, shape: number): number | null {
  if (f.crop || !p?.shown) return null;
  const cut = 1 - fitZoom(aspectOf(p), shape);
  return cut > MARK_CUT ? Math.round(cut * 100) : null;
}

/** Two crops the same, near enough to change nothing. */
export const sameCrop = (a: BookCrop, b: BookCrop) =>
  Math.abs(a.zoom - b.zoom) < 1e-6 && Math.abs(a.cx - b.cx) < 1e-6 && Math.abs(a.cy - b.cy) < 1e-6;

/** `rect` nudged by (dx, dy) mm, kept on the spread as a drag keeps it (a little into the
 *  bleed at most). The keyboard's way to move a frame. */
export function nudged(f: BookFormat, r: BookRect, dxMm: number, dyMm: number): BookRect {
  const x = Math.max(-0.02, Math.min(2.02 - r.w, r.x + dxMm / f.width));
  const y = Math.max(-0.02, Math.min(1.02 - r.h, r.y + dyMm / f.height));
  return { x, y, w: r.w, h: r.h };
}

/** The photo of `stack` `dir` steps from `shown`, round; null for a stack of one. */
export function cycledKey(stack: readonly string[], shown: string, dir: -1 | 1): string | null {
  if (stack.length < 2) return null;
  const at = Math.max(0, stack.indexOf(shown));
  return stack[(at + dir + stack.length) % stack.length];
}

/** What a choice in a book sends: none when it is the version's own again. */
export const chooseKey = (next: string, versionChosen: string) => (next === versionChosen ? null : next);

/** Where a slot's caption in a book comes from: its own words in this edition, the
 *  catalog's, or none in the catalog either. */
export type CaptionSource = "own" | "c1" | "none";

export function captionSource(e: Pick<Edition, "captions">, slot: SlotId, p: BookPhoto | undefined, mode: CaptionMode = "from_c1"): CaptionSource {
  if (slot in e.captions) return "own";
  return p?.caption && mode !== "typed" ? "c1" : "none";
}

/** The caption a book shows for a slot. */
export const captionText = (e: Pick<Edition, "captions">, slot: SlotId, p: BookPhoto | undefined, mode: CaptionMode = "from_c1") =>
  slot in e.captions ? e.captions[slot] : mode === "typed" ? "" : (p?.caption ?? "");

export const CAPTION_SOURCE: Record<CaptionSource, string> = {
  own: "changed in this book",
  c1: "from Capture One",
  none: "no caption in Capture One",
};

/** Why a spread wants looking at, all reasons in one line. */
export const reviewTitle = (why: readonly ReviewWhy[]) => why.map(reviewText).join("; ");

/** Which items of a strip of `count` items `item` px apart are drawn while it is scrolled
 *  to `left` and `width` wide: those on screen and `over` more on each side, [from, to). */
export function stripWindow(left: number, width: number, item: number, count: number, over = 6): [number, number] {
  if (count <= 0 || item <= 0) return [0, 0];
  const from = Math.min(count, Math.max(0, Math.floor(left / item) - over));
  const to = Math.min(count, Math.ceil((left + Math.max(width, item)) / item) + over);
  return [from, Math.max(from, to)];
}

/** Thumbnails are 450 px wide: a photo drawn wider than this, in device pixels, takes the
 *  preview, as the grid's tiles do. */
export const SHARP_OVER = 560;

/** Whether a photo drawn `cssWidth` px wide at `dpr` needs the preview. */
export const needsSharp = (cssWidth: number, dpr: number) => cssWidth * dpr > SHARP_OVER;

/** How much a corner dragged from (x0, y0) to (x1, y1) scales a photo about (cx, cy): the
 *  ratio of the distances. 1 for a press at the centre itself. */
export function cornerScale(cx: number, cy: number, x0: number, y0: number, x1: number, y1: number): number {
  const d0 = Math.hypot(x0 - cx, y0 - cy);
  if (d0 < 1) return 1;
  return Math.hypot(x1 - cx, y1 - cy) / d0;
}

/** The frame of `frames` under a point, as fractions of the spread (x 0..2), the topmost
 *  (last drawn) first; `only` filters which count. */
export function frameAt<T extends { rect: BookRect }>(frames: readonly T[], x: number, y: number, only: (f: T) => boolean = () => true): T | null {
  for (let i = frames.length - 1; i >= 0; i--) {
    const f = frames[i];
    const r = f.rect;
    if (only(f) && x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h) return f;
  }
  return null;
}

/** How a book opens its chapters (its Chapter start), as the book bar names the ways. */
export const CHAPTER_START: { id: Exclude<ChapterOpening, "unknown">; name: string; title: string }[] = [
  { id: "continue", name: "Continue", title: "No title pages: each chapter runs on from the one before" },
  { id: "title_page", name: "Title page", title: "Each titled chapter opens with its title on a page where it comes" },
  {
    id: "title_spread",
    name: "Title spread",
    title: "Each titled chapter opens a spread: its title on the left page, its first photo full facing it (a blank page before when needed)",
  },
];

/** What the app calls a chapter: its title, else "Part N" (`at` counts from 0). */
export const chapterName = (title: string, at: number) => title.trim() || `Part ${at + 1}`;

/** The chapter whose title page is page `side` of a spread (a frame on it shows the
 *  chapter's title), or null. */
export function chapterPageOn(s: Pick<LaidSpread, "frames">, side: 0 | 1): SectionId | null {
  for (const f of s.frames) if (f.content.type === "section" && sideOf(f.rect) === side) return f.content.section;
  return null;
}

/** The chapters whose title page is out of a book, in the sequence's order: those taken
 *  out, and those whose page went with another template on a pinned spread (one that
 *  opened the chapter and shows its title no more, nor does any other spread). None while
 *  the book opens no chapter with a title page. */
export function removedChapterPages(
  e: Pick<Edition, "layout">,
  laid: readonly LaidSpread[],
  sections: readonly { id: SectionId; title: string }[],
  opening: ChapterOpening,
): SectionId[] {
  if (e.layout.type !== "book" || opening === "continue") return [];
  const untitled = new Set(e.layout.untitled ?? []);
  const shown = new Set(laid.flatMap((s) => s.frames.flatMap((f) => (f.content.type === "section" ? [f.content.section] : []))));
  const gone = new Set(e.layout.spreads.flatMap((s) => (s.opens && !shown.has(s.opens) ? [s.opens] : [])));
  return sections.filter((s) => untitled.has(s.id) || (gone.has(s.id) && s.title.trim())).map((s) => s.id);
}

/** What a page of the book's own (or a break) is called. */
export const INSERT_NAMES: Record<InsertKind, string> = { blank: "Blank page", text: "Text page", break: "Break", unknown: "Page" };

/** What a page's own pages and breaks are put next to, before or after it: its first (or
 *  last) slot, else the page of the book's own it is, else the chapter whose title it shows.
 *  None for a page the layout left blank. */
export function nearOf(page: PageInfo, place: Place): Near | null {
  const slot = place === "before" ? page.slots[0] : page.slots.at(-1);
  if (slot) return { type: "slot", slot };
  if (page.insert) return { type: "insert", insert: page.insert };
  if (page.chapter) return { type: "chapter", section: page.chapter };
  return null;
}

/** A change of a book against its story, in words: `slot` names a slot, `chapter` a
 *  chapter. */
export function changeText(c: StoryChange, slot: (id: SlotId) => string, chapter: (id: SectionId) => string): string {
  switch (c.type) {
    case "moved":
      return `${slot(c.slot)} moved ${c.place} ${slot(c.anchor)}`;
    case "left_out":
      return `${slot(c.slot)} left out`;
    case "insert":
      return c.kind === "break" ? `Break ${c.place} ${slot(c.anchor)}` : `${INSERT_NAMES[c.kind]} ${c.place} ${slot(c.anchor)}`;
    case "chapter_page":
      return `Chapter page of “${chapter(c.section)}” removed`;
    case "page_layout":
      return `Layout of p.${c.page}: ${templateName(c.template)}`;
    case "slot_layout":
      return `Layout of the page of ${slot(c.slot)}: ${templateName(c.template)}`;
  }
}

/** Whether the story can take a change over (Apply to story): a move or a slot left out. */
export const appliesToStory = (c: StoryChange) => c.type === "moved" || c.type === "left_out";
