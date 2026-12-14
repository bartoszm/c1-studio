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
const folderKey = (edition: string) => `${FOLDER_KEY}:${edition}`;
const SIZE_KEY = "book-export-size";

/** The folder the last export of the book `edition` went to, if one did: each book has its own. */
export const keptFolder = (edition: string): string => readKept(folderKey(edition)) ?? "";
export const keepFolder = (edition: string, dir: string): void => keepChoice(folderKey(edition), dir);
export const keptSize = (): ExportSize => readChoice(SIZE_KEY, EXPORT_SIZES.map((s) => s.id), DEFAULT_SIZE);
export const keepSize = (size: ExportSize): void => keepChoice(SIZE_KEY, size);

/** What is asked before an export replaces the export of the book `title`. */
export const replaceQuestion = (title: string): string => `This folder holds the export of “${title}”. Replace it?`;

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

/** What a key does in the export dialog; whatever it is, it goes no further than the dialog. */
export type DialogKey = "tab" | "back" | "close" | "export" | "none";

/** The meaning of `key` pressed on `onButton` or not, while the dialog is `busy`, `asking` to replace or `done`. */
export function dialogKey(key: string, onButton: boolean, state: { busy: boolean; asking: boolean; done: boolean }): DialogKey {
  if (key === "Tab") return "tab";
  if (key === "Escape") return state.asking ? "back" : state.busy ? "none" : "close";
  if (key === "Enter" && !onButton) return state.done ? "close" : state.asking ? "none" : "export";
  return "none";
}
