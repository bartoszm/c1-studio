// The book export's own sums, kept out of the dialog: the picture sizes, the folder kept
// between exports, and what a result says.

import type { ExportOptions, ExportReport } from "./api";
import { keepChoice, readChoice, readKept } from "./stored";

/** How large an export's pictures are. */
export type ExportSize = "screen" | "largest";

export const EXPORT_SIZES: { id: ExportSize; name: string; title: string }[] = [
  { id: "screen", name: "Screen · 2000 px", title: "Pictures up to 2000 px along the longer side: small files, enough for the screen and a booklet at home" },
  { id: "largest", name: "Largest", title: "Pictures as large as the previews are: bigger files" },
];

/** The size most exports want. */
export const DEFAULT_SIZE: ExportSize = "screen";

export const exportOptions = (size: ExportSize): ExportOptions => ({ max_px: size === "screen" ? 2000 : 0, quality: 88 });

const FOLDER_KEY = "book-export-folder";
const SIZE_KEY = "book-export-size";

/** The folder the last export went to, if one did. */
export const keptFolder = (): string => readKept(FOLDER_KEY) ?? "";
export const keepFolder = (dir: string): void => keepChoice(FOLDER_KEY, dir);
export const keptSize = (): ExportSize => readChoice(SIZE_KEY, EXPORT_SIZES.map((s) => s.id), DEFAULT_SIZE);
export const keepSize = (size: ExportSize): void => keepChoice(SIZE_KEY, size);

/** The last part of a folder's path, for showing: the whole path is its tooltip. */
export function folderName(path: string): string {
  const parts = path.split(/[\\/]+/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

/** Why a book cannot be exported to `dir` yet, if it cannot. */
export const exportProblem = (dir: string): string | null => (dir.trim() ? null : "Pick the folder to export to.");

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** What an export wrote, in a line. */
export const resultText = (r: ExportReport): string =>
  `Wrote the online zine, the pages to print and the booklet, with ${plural(r.pictures, "picture")}.`;

/** The warnings of a result, the first `max` and how many more there are. */
export function warningLines(warnings: readonly string[], max = 8): string[] {
  const shown = warnings.slice(0, max);
  return warnings.length > max ? [...shown, `…and ${warnings.length - max} more`] : shown;
}

/** The title over a result with warnings. */
export const warningsTitle = (n: number): string => `${plural(n, "thing")} left out or not as hoped`;
