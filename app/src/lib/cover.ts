// A book's cover in the book window: its four pages, where they stand among the spreads, and
// changes to them. As c1projects::cover.
import type { BookCover, BookRect, CoverKey, CoverLayout, CoverPage, CoverText, LaidCoverPage, LaidCoverText, Look } from "./api";

/** The pages of a cover in reading order (as `book.cover.pages`), and the side of the open
 *  book each is on. */
export const COVER_PAGES: { key: CoverKey; name: string; side: 0 | 1 }[] = [
  { key: "front", name: "Front cover", side: 1 },
  { key: "inside_front", name: "Inside front", side: 0 },
  { key: "inside_back", name: "Inside back", side: 1 },
  { key: "back", name: "Back cover", side: 0 },
];
export const coverIndex = (key: CoverKey) => COVER_PAGES.findIndex((p) => p.key === key);
export const coverName = (key: CoverKey) => COVER_PAGES[coverIndex(key)].name;
export const coverSide = (key: CoverKey) => COVER_PAGES[coverIndex(key)].side;

export const COVER_LAYOUTS: { id: Exclude<CoverLayout, "unknown">; name: string; photo: "full" | "whole" | null; words: "top" | "middle" | null }[] = [
  { id: "photo_title", name: "Photo and title", photo: "full", words: "top" },
  { id: "around", name: "Around the cover", photo: "full", words: "top" },
  { id: "full", name: "Full (bleed)", photo: "full", words: null },
  { id: "whole", name: "Whole photo", photo: "whole", words: null },
  { id: "title", name: "Title only", photo: null, words: "middle" },
  { id: "blank", name: "Blank", photo: null, words: null },
];

/** A stop of the strip: a spread of the book, or pages of the cover with none of the book's
 *  beside them (left and right). */
export type Stop = { spread: number } | { cover: [CoverKey | null, CoverKey | null] };

/** The stops of a book of `n` spreads, in reading order. With a cover, its inner pages stand
 *  on the first and the last spread where those have an empty page for them (`left`, `right`),
 *  else by themselves. */
export function stopsOf(n: number, cover: boolean, left: boolean, right: boolean): Stop[] {
  const spreads = Array.from({ length: n }, (_, spread) => ({ spread }));
  if (!cover) return spreads;
  const inner: Stop[] = n
    ? [...(left ? [] : [{ cover: ["inside_front", null] } as Stop]), ...spreads, ...(right ? [] : [{ cover: [null, "inside_back"] } as Stop])]
    : [{ cover: ["inside_front", "inside_back"] }];
  return [{ cover: [null, "front"] }, ...inner, { cover: ["back", null] }];
}

/** The stop shown: the cover page `on` where it stands by itself, else the spread `cur`. */
export function stopAt(stops: readonly Stop[], on: CoverKey | null, cur: number): number {
  const own = on ? stops.findIndex((s) => "cover" in s && s.cover.includes(on)) : -1;
  return own >= 0 ? own : stops.findIndex((s) => "spread" in s && s.spread === cur);
}

/** `cover` with its page `key` changed; what is set to undefined goes. */
export function withPage(cover: BookCover, key: CoverKey, change: Partial<CoverPage>): BookCover {
  const page = { ...cover[key], ...change };
  for (const k of ["photo", "crop", "text", "at"] as const) if (page[k] === undefined) delete page[k];
  if (!page.more?.length) delete page.more;
  return { ...cover, [key]: page };
}

/** The page's own words among its texts; those added count from 0. */
export const MAIN = -1;
export const textAt = (page: LaidCoverPage, n: number): LaidCoverText | null => (n === MAIN ? page.text : (page.more[n] ?? null));

/** The numbers of the page's texts, its own words first. */
export const textsOf = (page: LaidCoverPage): number[] => [...(page.text ? [MAIN] : []), ...page.more.map((_, n) => n)];

/** What changes on `page` when its text `n` does; null takes an added one away. */
export function changedText(page: CoverPage, n: number, change: Partial<CoverText> | null): Partial<CoverPage> {
  if (n === MAIN) return change ?? {};
  const more = page.more ?? [];
  return { more: change ? more.map((t, i) => (i === n ? { ...t, ...change } : t)) : more.filter((_, i) => i !== n) };
}

/** `r` on the open book, kept on the page `side`, as places are kept: in fractions of it. */
export function onPage(r: BookRect, side: 0 | 1): BookRect {
  const [w, h] = [Math.min(1, r.w), Math.min(1, r.h)];
  return { x: Math.max(0, Math.min(1 - w, r.x - side)), y: Math.max(0, Math.min(1 - h, r.y)), w, h };
}

/** The place words take up, on the open book: their box inside the margins is too large to
 *  move. `el` is their frame on the stage; they stay where they are in what is returned. */
export function tightBox(el: HTMLElement, look: Pick<Look, "align" | "valign">, side: 0 | 1): BookRect | null {
  const page = el.closest("[data-cover]")?.getBoundingClientRect();
  const text = el.querySelector("span");
  if (!page || !text) return null;
  const range = document.createRange();
  range.selectNodeContents(text);
  const [r, lines] = [range.getBoundingClientRect(), text.getBoundingClientRect()];
  if (!r.width || !lines.height) return null;
  // Room for a line set a little wider elsewhere, on the sides the words do not stand by.
  const [px, py] = [page.width * 0.03, page.height * 0.005];
  const left = r.left - (look.align === "end" || look.align === "centre" ? px : 0);
  const right = r.right + (look.align === "end" ? 0 : px);
  const top = lines.top - (look.valign === "top" ? 0 : py);
  const bottom = lines.bottom + (look.valign === "bottom" ? 0 : py);
  const at = onPage({ x: side + (left - page.left) / page.width, y: (top - page.top) / page.height, w: (right - left) / page.width, h: (bottom - top) / page.height }, side);
  return { ...at, x: at.x + side };
}

/** `box` made `w` by `h`: it stays where its words stand (its left edge for words set from the
 *  left, its middle for centred ones), kept on the page `side` of the open book. */
export function grown(box: BookRect, w: number, h: number, look: Pick<Look, "align" | "valign">, side: 0 | 1): BookRect {
  const x = box.x + (box.w - w) * (look.align === "centre" ? 0.5 : look.align === "end" ? 1 : 0);
  const y = box.y + (box.h - h) * (look.valign === "middle" ? 0.5 : look.valign === "bottom" ? 1 : 0);
  const at = onPage({ x, y, w, h }, side);
  return { ...at, x: at.x + side };
}

/** Whether one photo goes round the outside: the front's, across the back too. */
export const isAround = (cover: BookCover) => cover.front.layout === "around";

/** The page as it shows: around the cover, the back has the front's photo and layout. */
export const asShown = (cover: BookCover, key: CoverKey): CoverPage =>
  key === "back" && isAround(cover) ? { ...cover.back, layout: "around", photo: cover.front.photo, crop: cover.front.crop } : cover[key];

/** `cover` with a change made on its page `key`. What goes round the cover is the front's,
 *  from either side of it; another layout for one side ends it for both. */
export function changedPage(cover: BookCover, key: CoverKey, change: Partial<CoverPage>): BookCover {
  if (key !== "back") return withPage(cover, key, change);
  if (change.layout === "around") return withPage(cover, "front", { layout: "around" });
  if (!isAround(cover)) return withPage(cover, key, change);
  if (change.layout) return withPage(withPage(cover, "front", { layout: "photo_title" }), key, change);
  const { photo, crop, ...own } = change;
  const front = { ...("photo" in change ? { photo } : {}), ...("crop" in change ? { crop } : {}) };
  return withPage(withPage(cover, "front", front), key, own);
}

/** A cover as it is when turned on (`Cover::default`). */
export const newCover = (): BookCover => ({
  front: { layout: "photo_title", style: {} },
  inside_front: { layout: "blank", style: {} },
  inside_back: { layout: "blank", style: {} },
  back: { layout: "blank", style: {} },
});
