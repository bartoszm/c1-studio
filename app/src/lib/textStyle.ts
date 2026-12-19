// How a book's texts look in the book window, and the pure parts of its Text styles window.
// The looks come resolved from Rust (`BookLayout.looks`): this only turns them into CSS.

import type { BookFormat, BookRect, Folios, FolioSkip, Look, Looks, TextAlign, TextKind, TextSize, TextStyle, TextStyles, TextVAlign } from "./api";

export const PT_PER_MM = 72 / 25.4;
/** How far in from the page's sides a page number's line runs, in fractions of the page's
 *  width (as `FOLIO_IN` in c1export's book.rs). */
export const FOLIO_IN = 0.056;

/** The kinds of text the Text styles window lists, in its order. Texts added by hand
 *  ("added") have a style in the book too, offered here once a page can have them. */
export type KindId = "title" | "text" | "added" | "caption" | "folio";
export const KINDS: { id: KindId; name: string; hint: string }[] = [
  { id: "title", name: "Chapter titles", hint: "A chapter's title page" },
  { id: "text", name: "Text pages", hint: "The story's texts and the book's own text pages" },
  { id: "caption", name: "Captions", hint: "Under a photo, or in the margin below" },
  { id: "folio", name: "Page numbers", hint: "At the foot of the page" },
];

/** The serif the book window sets texts in when a style names no font, then its stand-ins. */
export const BOOK_SERIF = `Georgia, "Times New Roman", "Liberation Serif", "DejaVu Serif", "Noto Serif", "Yu Mincho", serif`;

/** A font named in CSS: quoted, with what could end the quote or the declaration left out. */
export const fontStack = (font: string | null | undefined) =>
  font ? `"${font.replace(/["\\<>{};]/g, "")}", ${BOOK_SERIF}` : BOOK_SERIF;

/** Points as hundredths of the spread's width (cqw), on pages of `f`. */
export const cqwOf = (pt: number, f: Pick<BookFormat, "width">) => (pt / PT_PER_MM / (2 * f.width)) * 100;

const ALIGN_CSS: Record<TextAlign, string> = { start: "start", centre: "center", end: "end", justify: "justify", unknown: "start" };
const VALIGN_CSS: Record<TextVAlign, string> = { top: "flex-start", middle: "center", bottom: "flex-end", unknown: "flex-start" };

/** The CSS custom properties of every kind's look, set on the spread: `--title-font`,
 *  `--title-size`, `--title-colour`, `--title-lh`, `--title-align`, `--title-v`, and so on
 *  for text, added, caption and folio. */
export function lookVars(looks: Looks, f: Pick<BookFormat, "width">): string {
  const one = (k: KindId, l: Look) =>
    `--${k}-font:${fontStack(l.font)};--${k}-size:${+cqwOf(l.pt, f).toFixed(4)}cqw;--${k}-colour:${l.colour};` +
    `--${k}-lh:${l.leading};--${k}-align:${ALIGN_CSS[l.align]};--${k}-v:${VALIGN_CSS[l.valign]}`;
  return (Object.keys(looks) as KindId[]).map((k) => one(k, looks[k])).join(";");
}

/** Where a page number stands on the page `side` for its alignment: the outer edge (start),
 *  the middle, or the inner edge (end), as CSS text-align. */
export function folioAlign(align: TextAlign, side: 0 | 1): "left" | "right" | "center" {
  if (align === "centre") return "center";
  const outer = align !== "end";
  return (side === 0) === outer ? "left" : "right";
}

/** A kind's own style as the book sets it. */
export function styleOf(s: TextStyles, k: KindId): TextStyle {
  return k === "folio" ? s.folio : s[k].style;
}

/** Text styles with `patch` over a kind's style: a value `undefined` goes back to the book window's. */
export function withStyle(s: TextStyles, k: KindId, patch: Partial<TextStyle>): TextStyles {
  const style: TextStyle = { ...styleOf(s, k), ...patch };
  for (const key of Object.keys(style) as (keyof TextStyle)[]) if (style[key] === undefined) delete style[key];
  if (k === "folio") return { ...s, folio: style };
  return { ...s, [k]: { ...s[k], style } };
}

/** Text styles with a kind's default box set; null: where the book window put it. */
export function withBox(s: TextStyles, k: "title" | "text" | "added", frame: BookRect | null): TextStyles {
  const kind: TextKind = { ...s[k] };
  if (frame) kind.frame = frame;
  else delete kind.frame;
  return { ...s, [k]: kind };
}

/** Text styles with the caption frame's height or gap (fractions of the page's height) set; undefined: the usual. */
export function withCaption(s: TextStyles, patch: { height?: number; gap?: number }): TextStyles {
  const caption = { ...s.caption, ...patch };
  if (caption.height === undefined) delete caption.height;
  if (caption.gap === undefined) delete caption.gap;
  return { ...s, caption };
}

/** Whether a kind sets anything of its own. */
export function isOwn(s: TextStyles, k: KindId): boolean {
  if (Object.keys(styleOf(s, k)).length) return true;
  if (k === "caption") return s.caption.height !== undefined || s.caption.gap !== undefined;
  return k !== "folio" && !!s[k].frame;
}

/** A size as the size field shows it: points with one decimal at most. */
export const sizeText = (pt: number) => String(Math.round(pt * 10) / 10);

/** What the size field holds as a size: points from 2 to 400; empty: the book window's; anything else: null. */
export function parseSize(text: string): TextSize | undefined | null {
  const t = text.trim().toLowerCase().replace(/\s*pt$/, "").replace(",", ".");
  if (!t) return undefined;
  const pt = Number(t);
  return Number.isFinite(pt) && pt >= 2 && pt <= 400 ? Math.round(pt * 10) / 10 : null;
}

/** Whether a page-number rule is on. */
export const skips = (f: Folios, k: FolioSkip) => f.not_on.includes(k);

/** Page numbers with a rule turned on or off; the rules in the book's order (as it sends them back). */
export function withSkip(f: Folios, k: FolioSkip, on: boolean): Folios {
  const not_on = f.not_on.filter((x) => x !== k);
  if (on) not_on.push(k);
  const at = (x: FolioSkip) => FOLIO_ORDER.indexOf(x);
  return { ...f, not_on: not_on.sort((a, b) => at(a) - at(b)) };
}
const FOLIO_ORDER: FolioSkip[] = ["full_bleed", "title_page", "blank", "unknown"];

export const FOLIO_SKIPS: { id: FolioSkip; name: string }[] = [
  { id: "full_bleed", name: "Photos to the edge" },
  { id: "title_page", name: "Chapter title pages" },
  { id: "blank", name: "Blank pages" },
];

/** Snapping of a default box, in fractions of the margin box: to its edges and its middle,
 *  else to hundredths. */
const LINES = [0, 0.5, 1];
const SNAP = 0.025;
const MIN = 0.05;

function snapStart(start: number, size: number): number {
  for (const line of LINES) {
    if (Math.abs(start - line) < SNAP) return line;
    if (Math.abs(start + size - line) < SNAP) return line - size;
    if (Math.abs(start + size / 2 - line) < SNAP) return line - size / 2;
  }
  return Math.round(start * 100) / 100;
}

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** A default box moved by (`dx`, `dy`), snapped, kept inside the margin box. */
export function boxMoved(r: BookRect, dx: number, dy: number): BookRect {
  const x = Math.round(clamp(snapStart(r.x + dx, r.w), 0, Math.max(0, 1 - r.w)) * 1e6) / 1e6;
  const y = Math.round(clamp(snapStart(r.y + dy, r.h), 0, Math.max(0, 1 - r.h)) * 1e6) / 1e6;
  return { ...r, x, y };
}

/** A default box with its bottom right corner moved by (`dx`, `dy`), snapped, no smaller than 5% a side. */
export function boxResized(r: BookRect, dx: number, dy: number): BookRect {
  const edge = (start: number, end: number) => {
    const snapped = LINES.find((l) => Math.abs(end - l) < SNAP) ?? Math.round(end * 100) / 100;
    return Math.round((clamp(snapped, start + MIN, 1) - start) * 1e6) / 1e6;
  };
  return { ...r, w: edge(r.x, r.x + r.w + dx), h: edge(r.y, r.y + r.h + dy) };
}

/** A value as JSON with its keys sorted at every level: the same for the same styles,
 *  whichever order their keys were set in (the book sends them back in its own). */
export function canon(v: unknown): string {
  if (Array.isArray(v)) return `[${v.map(canon).join(",")}]`;
  if (v && typeof v === "object") {
    const o = v as Record<string, unknown>;
    return `{${Object.keys(o).filter((k) => o[k] !== undefined).sort().map((k) => `${JSON.stringify(k)}:${canon(o[k])}`).join(",")}}`;
  }
  return JSON.stringify(v);
}
