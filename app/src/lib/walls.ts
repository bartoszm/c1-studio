// An exhibition's walls as the window edits them: where a print snaps when dragged (the
// centre line, the wall's middle, the other prints' edges and centres, else a 1 cm grid),
// sizes in cm as typed, and the print list. Everything is in mm from a wall's top-left
// corner, as `walls::layout` gives it.

import type { Arrange, ArrangeKind, FrameSize, FrameType, Hang, LaidPrint, LaidWall, MmRect, WallsLayout } from "./api";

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

/** A frame's size rule in words: "50 × 70 cm", "50 × 70 cm as given", "long edge 50 cm". */
export function sizeText(s: FrameSize): string {
  if (s.type === "unknown") return "a size only a newer C1 Studio knows";
  if (s.type === "long_edge") return `long edge ${cm(s.long_mm)} cm`;
  const t = `${cm(s.w_mm)} × ${cm(s.h_mm)} cm`;
  return s.turns ? t : `${t} as given`;
}

/** A frame in a line: its size, mat, face and (exact ones) fit or fill. */
export function frameText(f: FrameType): string {
  const mat = f.mat_mm ? `mat ${cm(f.mat_mm)}` : "no mat";
  const fit = f.size.type === "exact" ? (f.fit === "fill" ? ", fills (crops)" : ", fits") : "";
  return `${sizeText(f.size)}, ${mat}, face ${cm(f.face_mm)}${fit}`;
}

/** Whether a print's photo was fitted or cropped by a frame of another shape, in words
 *  ("" when it matches). */
export function fitNote(p: Pick<LaidPrint, "fitted" | "crop">): string {
  if (p.crop > 0.005) return `cropped ${Math.max(1, Math.round(p.crop * 100))}%`;
  return p.fitted ? "fitted" : "";
}

/** A new frame to edit: 50 × 70 cm, turned with the photo, a 5 cm mat, a 2 cm face. */
export const newFrame = (id: string, name = "New frame"): FrameType => ({
  id,
  name,
  size: { type: "exact", w_mm: 500, h_mm: 700, turns: true },
  mat_mm: 50,
  face_mm: 20,
  fit: "fit",
});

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
  return 2 * f.mat_mm + 10 > shortest ? "The mat leaves no room for the photo" : null;
}

/** How a wall arranges its prints, in words. */
export function arrangeText(a: Arrange): string {
  return kindText(a.kind);
}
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

/** The print list: every print hung, wall by wall, as lines of tab-separated cells (a
 *  header first) that paste into a spreadsheet: wall, number, photo, frame (its name), its
 *  glass and the mat's opening in cm, and whether the photo is fitted or cropped. */
export function printList(laid: WallsLayout, nameOf: (key: string) => string, frameName: (id: string) => string): string {
  const lines = [["Wall", "No.", "Photo", "Frame", "Glass (cm)", "Opening (cm)", "Fit"].join("\t")];
  for (const w of laid.walls) {
    for (const p of w.prints) {
      lines.push(
        [
          w.name,
          String(p.number),
          p.key ? nameOf(p.key) : "(wanted)",
          frameName(p.frame_id),
          `${cm(p.glass[0])} × ${cm(p.glass[1])}`,
          `${cm(p.opening.w)} × ${cm(p.opening.h)}`,
          fitNote(p),
        ].join("\t"),
      );
    }
  }
  return lines.join("\n");
}

/** How many prints of each frame the show needs, largest first: "4 × 50 × 70 cm". */
export function frameCounts(laid: WallsLayout): string[] {
  const n = new Map<string, { n: number; area: number }>();
  for (const p of laid.walls.flatMap((w: LaidWall) => w.prints)) {
    const [a, b] = [Math.min(p.glass[0], p.glass[1]), Math.max(p.glass[0], p.glass[1])];
    const k = `${cm(a)} × ${cm(b)} cm`;
    n.set(k, { n: (n.get(k)?.n ?? 0) + 1, area: a * b });
  }
  return [...n].sort((x, y) => y[1].area - x[1].area).map(([k, v]) => `${v.n} × ${k}`);
}
