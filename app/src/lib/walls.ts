// An exhibition's walls as the window edits them: where a print snaps when dragged (the
// centre line, the wall's middle, the other prints' edges and centres, else a 1 cm grid),
// sizes in cm as typed, and the print list. Everything is in mm from a wall's top-left
// corner, as `walls::layout` gives it.

import type { Align, ArrangeKind, FrameSize, FrameType, FrameTypeId, Hang, LaidPrint, LaidWall, MmRect, NewWall, ShowFrame, SlotId, WallsAction, WallsLayout } from "./api";

/** Compare stable wall and slot IDs after an automatic reflow. Newly placed prints
 *  are not moves, and inserting a wall may change positions without moving prints. */
export function reassignedPrints(before: readonly LaidWall[], after: readonly LaidWall[]): number[] {
  const prior = new Map(before.flatMap((w) => w.prints.map((p) => [p.slot, w.id] as const)));
  return after.flatMap((w) => w.prints.filter((p) => prior.has(p.slot) && prior.get(p.slot) !== w.id).map((p) => p.number));
}

/** The grid a print's offset snaps to where no line is near, mm. */
export const GRID_MM = 10;
/** How near a line pulls a print, in screen pixels (turned into mm at the wall's scale). */
export const SNAP_PX = 7;

/** A guide drawn while snapped: a vertical line at x, or a horizontal one at y (mm). */
export type WallGuide = { x: number } | { y: number };

/** The line of `lines` nearest one of `at`'s points (start, middle, end of a span `size`
 *  long from `start`) within `tol`: where the span then starts, and the line. */
function snapAxis(start: number, size: number, lines: number[], tol: number): { v: number; line: number } | null {
  let best: { v: number; line: number; d: number } | null = null;
  for (const [i, p] of [start, start + size / 2, start + size].entries()) {
    for (const line of lines) {
      const d = Math.abs(line - p);
      if (d < tol && (!best || d < best.d)) best = { v: line - (i * size) / 2, line, d };
    }
  }
  return best && { v: best.v, line: best.line };
}

/** Where a print's frame goes dragged by (dx, dy) mm from `start`: its centre to the centre
 *  line (`centreY`, mm from the top: first, before any other line) or the wall's middle,
 *  an edge or centre to another print's (`others`), within `tol` mm; else its offset from
 *  `base` (where the wall puts it) to the grid. Kept on the wall. */
export function movedPrint(
  wall: { width_mm: number; height_mm: number },
  base: MmRect,
  start: MmRect,
  dx: number,
  dy: number,
  others: MmRect[],
  centreY: number,
  tol: number,
): { rect: MmRect; offset: [number, number]; guides: WallGuide[] } {
  const xs = [wall.width_mm / 2, ...others.flatMap((r) => [r.x, r.x + r.w / 2, r.x + r.w])];
  const ys = [centreY, ...others.flatMap((r) => [r.y, r.y + r.h / 2, r.y + r.h])];
  const guides: WallGuide[] = [];
  const grid = (v: number, b: number) => b + Math.round((v - b) / GRID_MM) * GRID_MM;
  const sx = snapAxis(start.x + dx, start.w, xs, tol);
  const onLine = Math.abs(start.y + dy + start.h / 2 - centreY) < tol;
  const sy = onLine ? { v: centreY - start.h / 2, line: centreY } : snapAxis(start.y + dy, start.h, ys, tol);
  let x = sx ? sx.v : grid(start.x + dx, base.x);
  let y = sy ? sy.v : grid(start.y + dy, base.y);
  if (sx) guides.push({ x: sx.line });
  if (sy) guides.push({ y: sy.line });
  x = Math.max(-start.w / 2, Math.min(wall.width_mm - start.w / 2, x));
  y = Math.max(-start.h / 2, Math.min(wall.height_mm - start.h / 2, y));
  const rect = { x, y, w: start.w, h: start.h };
  return { rect, offset: [Math.round(x - base.x), Math.round(y - base.y)], guides };
}

/** mm as cm in words: 500 → "50", 425 → "42.5". */
export const cm = (mm: number) => String(Math.round(mm) / 10);

/** A size typed in cm ("50", "42,5"), as whole mm; null when it is no number above 0. */
export function parseCm(text: string): number | null {
  const v = Number(text.trim().replace(",", "."));
  return Number.isFinite(v) && v > 0 ? Math.round(v * 10) : null;
}

/** The same where 0 is a size too (no mat, no gap). */
export const parseCm0 = (text: string): number | null => (text.trim() === "0" ? 0 : parseCm(text));

/** A frame's size rule in words: "50 × 70 cm", "50 × 70 cm as given", "long edge 50 cm";
 *  " glass" after a size that is the glass's (`outer` false), not the outer edge. */
export function sizeText(s: FrameSize, outer = true): string {
  if (s.type === "unknown") return "a size only a newer C1 Studio knows";
  const glass = outer ? "" : " glass";
  if (s.type === "long_edge") return `long edge ${cm(s.long_mm)} cm${glass}`;
  const t = `${cm(s.w_mm)} × ${cm(s.h_mm)} cm${glass}`;
  return s.turns ? t : `${t} as given`;
}

/** A frame in a line: its size, mat, face and (exact ones) fit or fill. */
export function frameText(f: FrameType): string {
  const mat = f.mat_mm ? `mat ${cm(f.mat_mm)}` : "no mat";
  const fit = f.size.type === "exact" ? (f.fit === "fill" ? ", fills (crops)" : ", fits") : "";
  return `${sizeText(f.size, f.outer)}, ${mat}, face ${cm(f.face_mm)}${fit}`;
}

/** A frame's name made from what it is: "40×50, mat 3", "Long edge 40, no mat",
 *  "40×90 as given, mat 5". */
export function autoName(f: Pick<FrameType, "size" | "mat_mm" | "outer">): string {
  const mat = f.mat_mm ? `mat ${cm(f.mat_mm)}` : "no mat";
  const glass = f.outer ? "" : " glass";
  if (f.size.type === "long_edge") return `Long edge ${cm(f.size.long_mm)}${glass}, ${mat}`;
  if (f.size.type === "exact") return `${cm(f.size.w_mm)}×${cm(f.size.h_mm)}${glass}${f.size.turns ? "" : " as given"}, ${mat}`;
  return "Frame";
}

/** A print's frame in a few words: its name, and what of it is the print's own. */
export const frameWords = (name: string, own: readonly string[]) => (own.length ? `${name} (own ${own.join(", ")})` : name);

/** Whether a print's photo was fitted or cropped by a frame of another shape, in words
 *  ("" when it matches). */
export function fitNote(p: Pick<LaidPrint, "fitted" | "crop">): string {
  if (p.crop > 0.005) return `cropped ${Math.max(1, Math.round(p.crop * 100))}%`;
  return p.fitted ? "fitted" : "";
}

/** A new frame to edit: 50 × 70 cm (its outer edge, or the glass's), turned with the
 *  photo, a 5 cm mat, a 2 cm face. */
export const newFrame = (id: string, outer: boolean, name = "New frame"): FrameType => ({
  id,
  name,
  size: { type: "exact", w_mm: 500, h_mm: 700, turns: true },
  mat_mm: 50,
  face_mm: 20,
  fit: "fit",
  outer,
});

/** The show's copy of the library frame `f`: the one it has, or a new one (`id`) and the
 *  action that adds it. */
export function copyOf(f: FrameType, frames: ShowFrame[], id: FrameTypeId): { id: FrameTypeId; add: WallsAction[] } {
  const have = frames.find((sf) => sf.from === f.id);
  return have ? { id: have.frame.id, add: [] } : { id, add: [{ action: "add_frame", frame: { frame: { ...f, id }, from: f.id } }] };
}

/** A show's *Frame* menu: its own frames, the one used last first, and the library's it has
 *  no copy of yet. */
export function frameMenu(frames: ShowFrame[], library: readonly FrameType[], last: FrameTypeId | undefined): { show: ShowFrame[]; library: FrameType[] } {
  return {
    show: [...frames.filter((sf) => sf.frame.id === last), ...frames.filter((sf) => sf.frame.id !== last)],
    library: library.filter((f) => !frames.some((sf) => sf.from === f.id)),
  };
}
/** The frame `actions` hang prints in (the last, when several), if any does; `show`: the
 *  show's frame, which a print given none hangs in. */
export function frameUsed(actions: readonly WallsAction[], show: FrameTypeId): FrameTypeId | undefined {
  return actions.flatMap((a) => (a.action === "set_print_frame" ? [a.frame ?? show] : a.action === "save_as_frame" ? [a.frame.frame.id] : [])).at(-1);
}

/** What is wrong with a frame as typed (as `FrameType::problem` says), or null. */
export function frameProblem(f: FrameType): string | null {
  if (!f.name.trim() || f.name.length > 80) return "A frame has a name of up to 80 letters";
  if (f.mat_mm > 300 || f.face_mm > 200) return "A mat is at most 30 cm, a frame's face at most 20 cm";
  const side = (v: number) => v >= 50 && v <= 5000;
  let shortest: number;
  if (f.size.type === "exact") {
    if (!side(f.size.w_mm) || !side(f.size.h_mm)) return "A frame is from 5 cm to 5 m a side";
    shortest = Math.min(f.size.w_mm, f.size.h_mm);
  } else if (f.size.type === "long_edge") {
    if (!side(f.size.long_mm)) return "A frame's long edge is from 5 cm to 5 m";
    shortest = f.size.long_mm;
  } else return "A frame only a newer C1 Studio knows";
  if (f.outer) return 2 * f.mat_mm + 2 * f.face_mm + 10 > shortest ? "The face and the mat leave no room for the photo" : null;
  return 2 * f.mat_mm + 10 > shortest ? "The mat leaves no room for the photo" : null;
}

/** A change of a wall's own settings: the parts given. */
export type WallChange = Partial<{ name: string; width_mm: number; height_mm: number; kind: ArrangeKind; align: Align; gap_mm: number }>;

/** What a wall can be, in mm (as `Wall::problem` has it). */
export const WALL_LIMITS = { width: [500, 50_000], height: [1000, 10_000], gap: [0, 2000] } as const;

export type LayoutType = Exclude<ArrangeKind["type"], "unknown">;
/** The layouts a wall can have, by name. */
export const LAYOUTS: readonly (readonly [LayoutType, string])[] = [
  ["row", "One row"],
  ["rows", "Rows"],
  ["grid", "Grid"],
  ["even", "Even gaps"],
  ["symmetric", "Symmetric"],
];
/** The number a layout takes, and what it counts; none for one that takes none. */
export function countOf(k: ArrangeKind): { n: number; max: number; of: "rows" | "across" } | null {
  if (k.type === "rows") return { n: k.n, max: 10, of: "rows" };
  return k.type === "grid" || k.type === "even" ? { n: k.cols, max: 20, of: "across" } : null;
}
/** The layout `type`, keeping the count of the one there `was` where both count the same. */
export function kindOf(type: LayoutType, was: ArrangeKind): ArrangeKind {
  const c = countOf(was);
  if (type === "rows") return { type, n: c?.of === "rows" ? c.n : 2 };
  if (type === "grid" || type === "even") return { type, cols: c?.of === "across" ? c.n : 3 };
  return { type };
}
/** The layout with the count `n`, brought within what it can be; as it was for no number. */
export function withCount(k: ArrangeKind, n: number): ArrangeKind {
  const c = countOf(k);
  if (!c || !Number.isFinite(n)) return k;
  const to = Math.max(1, Math.min(c.max, Math.round(n)));
  return c.of === "rows" ? { type: "rows", n: to } : { type: k.type as "grid" | "even", cols: to };
}

/** The new walls' size, layout and gap as kept in the settings, each part that is not (or
 *  is none a wall can have) as walls start: 500 × 300 cm, one row, 8 cm apart. */
export function newWall(saved: unknown): NewWall {
  const part = (v: unknown) => (v && typeof v === "object" ? v : {}) as Record<string, unknown>;
  const mm = (v: unknown, [min, max]: readonly [number, number], or: number) => (Number.isInteger(v) && (v as number) >= min && (v as number) <= max ? (v as number) : or);
  const s = part(saved);
  const arrange = part(s.arrange);
  const kind = part(arrange.kind);
  const type = LAYOUTS.find(([t]) => t === kind.type)?.[0] ?? "row";
  return {
    width_mm: mm(s.width_mm, WALL_LIMITS.width, 5000),
    height_mm: mm(s.height_mm, WALL_LIMITS.height, 3000),
    arrange: {
      kind: withCount(kindOf(type, { type: "row" }), Number(kind.n ?? kind.cols ?? NaN)),
      align: (["top", "bottom"] as const).find((a) => a === arrange.align) ?? "centre",
      gap_mm: mm(arrange.gap_mm, WALL_LIMITS.gap, 80),
    },
  };
}

/** How a wall arranges its prints, in words. */
export function kindText(k: ArrangeKind): string {
  switch (k.type) {
    case "row":
      return "One row";
    case "rows":
      return `${k.n} rows`;
    case "grid":
      return `Grid, ${k.cols} across`;
    case "even":
      return `Even gaps, ${k.cols} across`;
    case "symmetric":
      return "Symmetric";
    default:
      return "An arrangement only a newer C1 Studio knows";
  }
}
/** What an arrangement does, in a line (beside its picker). */
export function arrangeHint(k: ArrangeKind): string {
  switch (k.type) {
    case "row":
      return "side by side, a gap apart";
    case "rows":
      return "rows as even in width as can be, each print a gap from the next";
    case "grid":
      return "columns in line: each print in a cell the size of the largest, so a smaller one has more room";
    case "even":
      return "each print exactly a gap from the next, whatever its size; the columns do not line up";
    case "symmetric":
      return "one row mirrored round the middle: each pair as wide as its wider print";
    default:
      return "";
  }
}

/** Why a print has no wall, in words. */
export const unplacedText = (why: "no_room" | "before_pinned") =>
  why === "no_room" ? "no room left on the walls (add a wall, or make one wider)" : "comes before a pinned wall, and the walls before it are full";

/** What wants looking at on a pinned wall, in words. */
export const wallReviewText = (why: "marked" | "missing" | "moved") =>
  why === "missing" ? "a print it keeps is no longer in the story" : why === "moved" ? "its prints are no longer together in the story" : "the hang changed since it was pinned";

/** The wall's clear room: where prints should stay (inside the side, top and floor margins). */
export const clearRoom = (w: { width_mm: number; height_mm: number }, h: Hang): MmRect => ({
  x: h.side_mm,
  y: h.top_mm,
  w: Math.max(0, w.width_mm - 2 * h.side_mm),
  h: Math.max(0, w.height_mm - h.top_mm - h.floor_mm),
});

/** A print in the print list, in words: its frame (its name, and what of it is its own), its
 *  outer size, its glass and the mat's opening in cm, and whether the photo is fitted or
 *  cropped. */
export type PrintRow = { slot: SlotId; wall: string; number: number; photo: string; frame: string; outer: string; glass: string; opening: string; fit: string; own: boolean; bad: boolean };
/** The print list: every print hung, wall by wall. */
export function printRows(laid: WallsLayout, nameOf: (key: string) => string, frameName: (id: string) => string): PrintRow[] {
  const size = (w: number, h: number) => `${cm(w)} × ${cm(h)}`;
  return laid.walls.flatMap((w) =>
    w.prints.map((p) => ({
      slot: p.slot,
      wall: w.name,
      number: p.number,
      photo: p.key ? nameOf(p.key) : "(wanted)",
      frame: frameWords(frameName(p.frame_id), p.own),
      outer: size(p.frame.w, p.frame.h),
      glass: size(p.glass[0], p.glass[1]),
      opening: size(p.opening.w, p.opening.h),
      fit: fitNote(p),
      own: p.own_frame || p.own.length > 0,
      bad: p.too_small,
    })),
  );
}
/** A name as a cell of a pasted table: on one line, with no tab, and never a formula. */
const cell = (text: string) => text.replace(/\s+/g, " ").replace(/^ ?(?=[=+\-@])/, "'");
/** The print list as lines of tab-separated cells (a header first) that paste into a
 *  spreadsheet. */
export const printList = (rows: PrintRow[]): string =>
  [
    ["Wall", "No.", "Photo", "Frame", "Outer (cm)", "Glass (cm)", "Opening (cm)", "Fit"],
    ...rows.map((r) => [cell(r.wall), r.number, cell(r.photo), cell(r.frame), r.outer, r.glass, r.opening, r.fit]),
  ]
    .map((cells) => cells.join("\t"))
    .join("\n");

/** How many prints of each frame the show needs (by the outer edge), largest first:
 *  "4 × 50 × 70 cm". */
export function frameCounts(laid: WallsLayout): string[] {
  const n = new Map<string, { n: number; area: number }>();
  for (const p of laid.walls.flatMap((w: LaidWall) => w.prints)) {
    const [a, b] = [Math.min(p.frame.w, p.frame.h), Math.max(p.frame.w, p.frame.h)];
    const k = `${cm(a)} × ${cm(b)} cm`;
    n.set(k, { n: (n.get(k)?.n ?? 0) + 1, area: a * b });
  }
  return [...n].sort((x, y) => y[1].area - x[1].area).map(([k, v]) => `${v.n} × ${k}`);
}

/** A measurement drawn on a wall, mm from its top-left corner (y down): from (x1, y1) to
 *  (x2, y2), with its length in words. `wall` its size (drawn outside it), `rule` what the
 *  hang keeps (the centre line, the room kept clear), `print` the picked print's. */
export type Dim = { x1: number; y1: number; x2: number; y2: number; label: string; kind: "wall" | "rule" | "print" };

/** The measurements of a wall (`out` mm: how far outside it its own are drawn, and apart
 *  from each other): its width and height; the centre line's height above the floor, the
 *  room kept clear under the ceiling, above the floor and at the sides; and with a print
 *  picked (`pick`, its frame), its size, its bottom and top above the floor, and how far it
 *  is left and right from the next print in line (`others`, overlapping it up and down)
 *  or the wall's edge, and above and below from the next print over or under it. */
export function wallDims(wall: { width_mm: number; height_mm: number }, hang: Hang, pick: MmRect | null, others: MmRect[], out: number): Dim[] {
  const [W, H] = [wall.width_mm, wall.height_mm];
  const len = (mm: number) => `${cm(mm)} cm`;
  const dims: Dim[] = [
    { x1: 0, y1: -out, x2: W, y2: -out, label: len(W), kind: "wall" },
    { x1: -out, y1: 0, x2: -out, y2: H, label: len(H), kind: "wall" },
    { x1: W - out, y1: H, x2: W - out, y2: H - hang.centre_mm, label: `centre ${len(hang.centre_mm)}`, kind: "rule" },
  ];
  const rx = W - 3 * out;
  if (hang.top_mm > 0) dims.push({ x1: rx, y1: 0, x2: rx, y2: hang.top_mm, label: `clear ${len(hang.top_mm)}`, kind: "rule" });
  if (hang.floor_mm > 0) dims.push({ x1: rx, y1: H - hang.floor_mm, x2: rx, y2: H, label: `clear ${len(hang.floor_mm)}`, kind: "rule" });
  if (hang.side_mm > 0) {
    const y = Math.min(H - out, hang.top_mm + out);
    dims.push({ x1: 0, y1: y, x2: hang.side_mm, y2: y, label: `clear ${len(hang.side_mm)}`, kind: "rule" });
  }
  if (!pick) return dims;
  const p = pick;
  const [cx, cy, right, bottom] = [p.x + p.w / 2, p.y + p.h / 2, p.x + p.w, p.y + p.h];
  const rows = others.filter((o) => o.y < bottom && o.y + o.h > p.y);
  const cols = others.filter((o) => o.x < right && o.x + o.w > p.x);
  const left = Math.max(0, ...rows.map((o) => o.x + o.w).filter((x) => x <= p.x + 0.5));
  const rightTo = Math.min(W, ...rows.map((o) => o.x).filter((x) => x >= right - 0.5));
  const above = Math.max(-Infinity, ...cols.map((o) => o.y + o.h).filter((y) => y <= p.y + 0.5));
  const below = Math.min(H, ...cols.map((o) => o.y).filter((y) => y >= bottom - 0.5));
  dims.push(
    { x1: p.x, y1: p.y - out, x2: right, y2: p.y - out, label: len(p.w), kind: "print" },
    { x1: p.x - out, y1: p.y, x2: p.x - out, y2: bottom, label: len(p.h), kind: "print" },
    { x1: right + out, y1: H, x2: right + out, y2: p.y, label: `top ${len(H - p.y)}`, kind: "print" },
  );
  if (p.x - left > 0.5) dims.push({ x1: left, y1: cy, x2: p.x, y2: cy, label: len(p.x - left), kind: "print" });
  if (rightTo - right > 0.5) dims.push({ x1: right, y1: cy, x2: rightTo, y2: cy, label: len(rightTo - right), kind: "print" });
  if (Number.isFinite(above) && p.y - above > 0.5) dims.push({ x1: cx, y1: above, x2: cx, y2: p.y, label: len(p.y - above), kind: "print" });
  if (below - bottom > 0.5) dims.push({ x1: cx, y1: bottom, x2: cx, y2: below, label: below === H ? `floor ${len(H - bottom)}` : len(below - bottom), kind: "print" });
  return dims;
}
