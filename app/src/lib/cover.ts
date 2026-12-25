// A book's cover in the book window: its four pages, where they stand among the spreads, and
// changes to them. As c1projects::cover.
import type { BookCover, CoverKey, CoverLayout, CoverPage } from "./api";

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
  for (const k of ["photo", "crop", "text"] as const) if (page[k] === undefined) delete page[k];
  return { ...cover, [key]: page };
}

/** A cover as it is when turned on (`Cover::default`). */
export const newCover = (): BookCover => ({
  front: { layout: "photo_title", style: {} },
  inside_front: { layout: "blank", style: {} },
  inside_back: { layout: "blank", style: {} },
  back: { layout: "blank", style: {} },
});
