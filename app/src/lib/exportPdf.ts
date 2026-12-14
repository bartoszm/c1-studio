// The words of the "Export as PDF" window: what a plan gives, and its problems said once
// each, however many pages have them.

import type { ExportProblem, PdfPlan, PdfPreset } from "./api";

/** What a book is exported as until the user chooses: facing pages, to read on a screen. */
export const DEFAULT_PRESET: PdfPreset = { imposition: "spreads", bleed: false, folios: true };

/** A preset read back from what was kept (anything else: the default's). */
export function presetFrom(kept: unknown): PdfPreset {
  const k = (kept && typeof kept === "object" ? kept : {}) as Record<string, unknown>;
  return {
    imposition: k.imposition === "singles" || k.imposition === "spreads" ? k.imposition : DEFAULT_PRESET.imposition,
    bleed: typeof k.bleed === "boolean" ? k.bleed : DEFAULT_PRESET.bleed,
    folios: typeof k.folios === "boolean" ? k.folios : DEFAULT_PRESET.folios,
  };
}

const plural = (n: number, word: string) => `${n.toLocaleString("en")} ${word}${n === 1 ? "" : "s"}`;
const mm = (v: number) => String(Math.round(v * 10) / 10);

/** The size of a PDF page in mm: the book's page, doubled for facing pages, with its bleed. */
export function sheetSize(plan: Pick<PdfPlan, "format">, preset: PdfPreset): [number, number] {
  const around = preset.bleed ? 2 * plan.format.bleed : 0;
  return [plan.format.width * (preset.imposition === "spreads" ? 2 : 1) + around, plan.format.height + around];
}

/** A plan in a line: "36 pages, 40 photos: a PDF of 19 pages, 296 × 210 mm". */
export function planText(plan: PdfPlan, preset: PdfPreset): string {
  const [w, h] = sheetSize(plan, preset);
  return `${plural(plan.pages, "page")}, ${plural(plan.photos, "photo")}: a PDF of ${plural(plan.sheets, "page")}, ${mm(w)} × ${mm(h)} mm`;
}

/** Pages as a short list: "3", "3, 4 and 9", "3–6 and 9". */
export function pagesText(pages: number[]): string {
  const sorted = [...new Set(pages)].sort((a, b) => a - b);
  const runs: string[] = [];
  for (let i = 0; i < sorted.length; ) {
    let j = i;
    while (j + 1 < sorted.length && sorted[j + 1] === sorted[j] + 1) j++;
    runs.push(j === i ? `${sorted[i]}` : j === i + 1 ? `${sorted[i]}, ${sorted[j]}` : `${sorted[i]}–${sorted[j]}`);
    i = j + 1;
  }
  const flat = runs.join(", ").split(", ");
  return flat.length < 2 ? flat.join("") : `${flat.slice(0, -1).join(", ")} and ${flat[flat.length - 1]}`;
}

/** A problem as listed: its words once, with every page that has it. */
export type ProblemLine = { level: ExportProblem["level"]; what: string; pages: number[] };

/** Problems said once each, warnings first, in the order they came. */
export function problemLines(problems: ExportProblem[]): ProblemLine[] {
  const lines = new Map<string, ProblemLine>();
  for (const p of problems) {
    const key = `${p.level}\n${p.what}`;
    const line = lines.get(key) ?? { level: p.level, what: p.what, pages: [] };
    if (p.page != null && !line.pages.includes(p.page)) line.pages.push(p.page);
    lines.set(key, line);
  }
  return [...lines.values()].sort((a, b) => Number(b.level === "warning") - Number(a.level === "warning"));
}

/** A problem line in words: "Pages 3 and 4: a photo prints at 169 ppi…". */
export function lineText(line: ProblemLine): string {
  if (!line.pages.length) return line.what;
  return `${line.pages.length === 1 ? "Page" : "Pages"} ${pagesText(line.pages)}: ${line.what}`;
}

/** A file's size in words. */
export function sizeText(bytes: number): string {
  if (bytes < 1e6) return `${Math.max(1, Math.round(bytes / 1e3))} kB`;
  return `${(bytes / 1e6).toFixed(bytes < 1e7 ? 1 : 0)} MB`;
}
