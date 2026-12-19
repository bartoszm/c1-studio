// How a book's texts look in the book window, and the pure parts of its Text styles window.
// The looks come resolved from Rust (`BookLayout.looks`): this only turns them into CSS.

import type {
  BookFormat, BookRect, FolioSkip, FontFamily, FontKind, Folios, FrameContent, FrameId, Look, Looks, SpreadId, TextAlign, TextKind, TextOf, TextOwn, TextSize, TextStyle, TextStyles, TextVAlign,
} from "./api";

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
  { id: "added", name: "Added texts", hint: "Texts added anywhere on a page (Add text)" },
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
    `--${k}-lh:${l.leading};--${k}-align:${ALIGN_CSS[l.align]};--${k}-v:${VALIGN_CSS[l.valign]};` +
    `--${k}-weight:${l.weight};--${k}-style:${l.italic ? "italic" : "normal"};--${k}-ls:${l.tracking / 1000}em;--${k}-tt:${l.case === "upper" ? "uppercase" : "none"}` +
    (l.back ? `;--${k}-back:${l.back}` : "");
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
  const style = patched(styleOf(s, k), patch);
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

/** What the size field holds as a size: points from 2 to 400, or "auto" (as large as fits
 *  its frame); empty: the book window's; anything else: null. */
export function parseSize(text: string): TextSize | undefined | null {
  const t = text.trim().toLowerCase().replace(/\s*pt$/, "").replace(",", ".");
  if (!t) return undefined;
  if (t === "auto" || t === "a") return "auto";
  const pt = Number(t);
  return Number.isFinite(pt) && pt >= 2 && pt <= 400 ? Math.round(pt * 10) / 10 : null;
}

/** Whether a page-number rule is on. */
export const skips = (f: Folios, k: FolioSkip) => f.not_on.includes(k);

/** The highest number a book's first page may carry (as FOLIO_START_MAX in c1projects). */
export const FOLIO_START_MAX = 9999;

/** The number printed on the book's page `page` (as `Folios::number` in c1projects). */
export const folioNumber = (f: Folios | undefined, page: number) => page + Math.min(FOLIO_START_MAX, Math.max(1, f?.start ?? 1)) - 1;

/** `f` with its first page carrying `start`, and at the head of the page or not; the
 *  defaults (1, the foot) are left out, as the book writes them. */
export function withFolioPlace(f: Folios, start: number, top: boolean): Folios {
  const { start: _s, at: _a, ...rest } = f;
  return { ...rest, ...(start !== 1 ? { start } : {}), ...(top ? { at: "top" as const } : {}) };
}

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

/** The text a frame holds, if it holds words (a story's slot only when it is a text). */
export function textOf(spread: SpreadId, frame: FrameId, content: FrameContent, storyText: boolean): TextOf | null {
  switch (content.type) {
    case "caption":
      return { type: "caption", slot: content.slot };
    case "section":
      return { type: "section", section: content.section };
    case "slot":
      return storyText ? { type: "slot", slot: content.slot } : null;
    case "insert":
      return { type: "insert", insert: content.insert };
    case "text":
      return { type: "frame", spread, frame };
    default:
      return null;
  }
}

/** Whether a text is hidden by its own mark (a chapter's title goes with its page, a story's text is left out). */
export const hidesItself = (of: TextOf) => of.type === "caption" || of.type === "insert" || of.type === "frame";

/** A text's own entry in the book, if it has one. */
export function ownOf(texts: readonly TextOwn[], of: TextOf): TextOwn | null {
  const key = canon(of);
  return texts.find((t) => canon(t.of) === key) ?? null;
}

/** A size as the size field shows it: "auto", points, or nothing. */
export const sizeField = (size: TextSize | undefined) => (size === "auto" ? "auto" : typeof size === "number" ? sizeText(size) : "");

/** Every value of a style taken away: as the level above. */
export const UNSET: { [K in keyof Required<TextStyle>]: undefined } = {
  font: undefined, size: undefined, colour: undefined, align: undefined, valign: undefined, leading: undefined,
  weight: undefined, italic: undefined, tracking: undefined, case: undefined, back: undefined,
};

/** The fonts a book sets anywhere: its kinds' and its texts' own. */
export function fontsIn(styles: TextStyles, texts: readonly TextOwn[]): string[] {
  const all = [styles.title.style, styles.text.style, styles.caption.style, styles.added.style, styles.folio, ...texts.map((t) => t.style)];
  return [...new Set(all.flatMap((s) => (s.font ? [s.font] : [])))];
}

/** A style with `patch` over it; a value `undefined` is taken away. */
export function patched(style: TextStyle, patch: Partial<TextStyle>): TextStyle {
  const out: TextStyle = { ...style, ...patch };
  for (const key of Object.keys(out) as (keyof TextStyle)[]) if (out[key] === undefined) delete out[key];
  return out;
}

/** What a window sent to the book and what comes back: a value that comes back as it was
 *  sent (or as one sent before it, still on its way) is the window's own echo and is not
 *  shown again; any other is a change from elsewhere (Ctrl+Z, say). */
export class Echoes {
  private inflight = new Set<string>();
  private last = "";
  /** `v` as sent: a plain copy. */
  sent<T>(v: T): T {
    const json = canon(v);
    this.inflight.add(json);
    this.last = json;
    return JSON.parse(json) as T;
  }
  /** Whether `v`, come from the book, is a change from elsewhere. */
  outside(v: unknown): boolean {
    const now = canon(v);
    if (now === this.last) {
      this.inflight.clear();
      return false;
    }
    return !this.inflight.has(now);
  }
}

/** A text frame's own look as inline CSS: font, size (none for Auto: it is measured),
 *  colour, line height, alignment; with `vertical`, its place up and down the frame too. */
export function frameLook(l: Look, f: Pick<BookFormat, "width">, vertical = true): string {
  const size = l.size === "auto" ? "" : `font-size:${+cqwOf(l.pt, f).toFixed(4)}cqw;`;
  const v = vertical ? `align-items:${VALIGN_CSS[l.valign]};` : "";
  return `font-family:${fontStack(l.font)};${size}color:${l.colour};line-height:${l.leading};text-align:${ALIGN_CSS[l.align]};${v}${faceCss(l)}${l.back ? `background:${l.back};` : ""}`;
}

/** A look's weight, slant, letter spacing and capitals as inline CSS. */
export function faceCss(l: Pick<Look, "weight" | "italic" | "tracking" | "case">): string {
  return `font-weight:${l.weight};font-style:${l.italic ? "italic" : "normal"};letter-spacing:${l.tracking / 1000}em;text-transform:${l.case === "upper" ? "uppercase" : "none"};`;
}

/** The smallest size an Auto text is set in, points (as FIT_MIN_PT in c1export-pdf). */
export const FIT_MIN_PT = 4;
/** The smallest size an Auto caption is set in, points: under it, its box grows instead
 *  (as CAPTION_FIT_MIN_PT in c1export-pdf). */
export const CAPTION_FIT_MIN_PT = 6;

/** The largest size an Auto text in a frame `h` (fraction of the page's height) high can be, in cqw. */
export const fitMaxCqw = (h: number, f: Pick<BookFormat, "width" | "height">) => cqwOf(Math.min(400, h * f.height * PT_PER_MM), f);

/** The largest of `lo`..`hi` for which `fits` holds, to a thousandth; `lo` when none does. */
export function largestFitting(lo: number, hi: number, fits: (v: number) => boolean): number {
  if (!fits(lo)) return lo;
  if (fits(hi)) return hi;
  for (let i = 0; i < 16 && hi - lo > 0.001; i++) {
    const mid = (lo + hi) / 2;
    if (fits(mid)) lo = mid;
    else hi = mid;
  }
  return Math.floor(lo * 1000) / 1000;
}

/** Faces made for reading at length, offered first where this machine has them. */
export const BOOK_FACES = [
  "Georgia", "Garamond", "EB Garamond", "Palatino Linotype", "Book Antiqua", "Cambria", "Constantia", "Baskerville Old Face",
  "Minion Pro", "Adobe Garamond Pro", "Libre Baskerville", "Crimson Text", "Source Serif Pro", "Charter",
  "Segoe UI", "Calibri", "Candara", "Corbel", "Bahnschrift", "Gill Sans MT", "Futura", "Helvetica Neue", "Inter", "Source Sans Pro",
];

export const FONT_KINDS: { id: FontKind; name: string }[] = [
  { id: "serif", name: "Serif" },
  { id: "sans", name: "Sans serif" },
  { id: "script", name: "Script" },
  { id: "display", name: "Display" },
  { id: "mono", name: "Monospace" },
  { id: "other", name: "Symbols and other" },
];

/** The font list as the picker shows it: those already in this book, faces made for books,
 *  then every family by its kind; only those whose name has `query` in it (any case), each
 *  family once in each group it is in. Groups left empty are left out. */
export function fontGroups(families: readonly FontFamily[], query: string, used: readonly string[]): { title: string; families: FontFamily[] }[] {
  const q = query.trim().toLowerCase();
  const shown = q ? families.filter((f) => f.name.toLowerCase().includes(q)) : families;
  const byName = new Map(shown.map((f) => [f.name, f]));
  const pick = (names: readonly string[]) => names.flatMap((n) => byName.get(n) ?? []);
  const groups = [
    { title: "In this book", families: pick([...new Set(used)]) },
    { title: "Suggested for books", families: pick(BOOK_FACES) },
    ...FONT_KINDS.map((k) => ({ title: k.name, families: shown.filter((f) => f.kind === k.id) })),
  ];
  return groups.filter((g) => g.families.length);
}

/** Whether a family has weights to choose from besides regular and bold. */
export const hasWeights = (f: FontFamily | undefined) => !!f && f.weights.some((w) => w !== 400 && w !== 700);

export const WEIGHT_NAMES: Record<number, string> = {
  100: "Thin", 200: "Extra light", 300: "Light", 400: "Regular", 500: "Medium", 600: "Semibold", 700: "Bold", 800: "Extra bold", 900: "Black",
};
