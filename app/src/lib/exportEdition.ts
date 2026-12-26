// The words and choices of the Export window: what a book is exported for, what a plan
// gives, how to print and fold it, and its problems said once each, however many pages
// have them.

import type { Blanks, ExportPlan, ExportPreset, ExportProblem, FinalMatch, Finals, Imposition, MmRect, Paper, PrintRun, Sharing, Sheet } from "./api";

/** What an export is for: it decides which layouts and options the window offers. */
export type Goal = "screen" | "online" | "home" | "shop";
export type ZineForm = ExportPreset["form"];
export type ScreenLayout = "spreads" | "singles";
export type HomeLayout = "one_up" | "booklet" | "booklet_four";

/** Where the paper is printed: it decides what the details start as. */
export type Place = "home" | "copyshop";
/** How a place prints. */
export type PlaceSetup = {
  paper: Paper;
  /** The paper's outer 5 mm stay empty. */
  clearEdge: boolean;
  /** A booklet's cover as a file of its own. */
  coverApart: boolean;
  /** Marks to trim to, photos running past them. */
  marks: boolean;
  /** A booklet's pages moved towards the fold, for paper of this weight (g/m²). */
  creep: number | null;
};

/** What the window remembers: the goal, and what was chosen for each. */
export type Choice = {
  goal: Goal;
  screen: ScreenLayout;
  home: HomeLayout;
  /** Online: a folder to put on a site, or one file to send. */
  form: ZineForm;
  /** On paper: where it is printed, and how each place prints. */
  place: Place;
  places: Record<Place, PlaceSetup>;
  /** Where a booklet's blank pages go. */
  blanks: Blanks;
  /** Whether the place's details are open. */
  details: boolean;
  /** For a print shop: pages with their bleed. */
  bleed: boolean;
  /** Whether the steps for folding are shown. */
  steps: boolean;
};

export const GOALS: { id: Goal; name: string; hint: string }[] = [
  { id: "screen", name: "On a screen", hint: "A PDF to read" },
  { id: "online", name: "Online", hint: "To put on a site or send" },
  { id: "home", name: "On paper", hint: "Booklets, at home or a copy shop" },
  { id: "shop", name: "For a print shop", hint: "Bleed and trim" },
];
export const ZINE_FORMS: { id: ZineForm; name: string; hint: string }[] = [
  { id: "folder", name: "A folder to put on a site", hint: "index.html and its pictures: upload the folder as it is" },
  { id: "one_file", name: "One file to send", hint: "One .html with the pictures inside: opens in any browser" },
];
export const SCREEN_LAYOUTS: { id: ScreenLayout; name: string; hint: string }[] = [
  { id: "spreads", name: "Facing pages side by side", hint: "As the book lies open" },
  { id: "singles", name: "One page at a time", hint: "The book's own page size" },
];
export const HOME_LAYOUTS: { id: HomeLayout; name: string; hint: string }[] = [
  { id: "one_up", name: "One page on each side", hint: "In order, to bind at the edge" },
  { id: "booklet", name: "Booklet, 2 pages on a side", hint: "Folded once, stapled in the fold" },
  { id: "booklet_four", name: "Booklet, 4 pages on a side", hint: "Cut in half, then folded: half the paper" },
];
export const PLACES: { id: Place; name: string; hint: string }[] = [
  { id: "home", name: "Home printer", hint: "A4 or Letter, one paper" },
  { id: "copyshop", name: "Copy shop, or cut by hand", hint: "Larger paper, true size, cut marks" },
];
export const PAPERS: { id: Paper; name: string }[] = [
  { id: "a4", name: "A4" },
  { id: "letter", name: "Letter" },
  { id: "a3", name: "A3" },
  { id: "sra3", name: "SRA3" },
];
/** The papers a booklet's inner pages can be moved in for. */
export const WEIGHTS = [90, 120, 170];
export const BLANKS: { id: Blanks; name: string }[] = [
  { id: "end", name: "At the end" },
  { id: "front", name: "Two in front, the rest at the end" },
  { id: "last", name: "Before the last page" },
];
const paperName = (id: Paper) => PAPERS.find((p) => p.id === id)?.name ?? id;
/** Whether a layout is folded into a booklet. */
export const folds = (l: Imposition) => l === "booklet" || l === "booklet_four";

/** What a book is exported as until the user chooses: facing pages, to read on a screen. */
export const DEFAULT_CHOICE: Choice = {
  goal: "screen",
  screen: "spreads",
  home: "booklet",
  form: "folder",
  place: "home",
  places: {
    home: { paper: "a4", clearEdge: true, coverApart: false, marks: false, creep: null },
    copyshop: { paper: "sra3", clearEdge: false, coverApart: true, marks: true, creep: 120 },
  },
  blanks: "end",
  details: false,
  bleed: true,
  steps: true,
};

/** A choice read back from what was kept; anything else in it is the default's. */
export function choiceFrom(kept: unknown): Choice {
  const k = (kept && typeof kept === "object" ? kept : {}) as Record<string, unknown>;
  const one = <T extends string>(list: { id: T }[], v: unknown, or: T): T => list.find((x) => x.id === v)?.id ?? or;
  const flag = (v: unknown, or: boolean) => (typeof v === "boolean" ? v : or);
  const d = DEFAULT_CHOICE;
  const object = (v: unknown) => (v && typeof v === "object" ? v : {}) as Record<string, unknown>;
  const setup = (id: Place): PlaceSetup => {
    const p = object(object(k.places)[id]);
    const or = d.places[id];
    return {
      paper: one(PAPERS, p.paper, or.paper),
      // Kept on its own before there were places, when all printing was at home.
      clearEdge: flag(p.clearEdge, id === "home" ? flag(k.clearEdge, or.clearEdge) : or.clearEdge),
      coverApart: flag(p.coverApart, or.coverApart),
      marks: flag(p.marks, or.marks),
      creep: p.creep === null || WEIGHTS.includes(p.creep as number) ? (p.creep as number | null) : or.creep,
    };
  };
  return {
    goal: one(GOALS, k.goal, d.goal),
    screen: one(SCREEN_LAYOUTS, k.screen, d.screen),
    home: one(HOME_LAYOUTS, k.home, d.home),
    form: one(ZINE_FORMS, k.form, d.form),
    place: one(PLACES, k.place, d.place),
    places: { home: setup("home"), copyshop: setup("copyshop") },
    blanks: one(BLANKS, k.blanks, d.blanks),
    details: flag(k.details, d.details),
    bleed: flag(k.bleed, d.bleed),
    steps: flag(k.steps, d.steps),
  };
}

/** How the book is exported for a choice. Only what its goal offers counts. */
export function presetOf(c: Choice): ExportPreset {
  const online = c.goal === "online";
  const place = c.goal === "home" ? c.places[c.place] : null;
  const layout: Imposition = c.goal === "screen" ? c.screen : c.goal === "home" ? c.home : online ? "spreads" : "singles";
  return {
    format: online ? "zine" : "pdf",
    form: c.form,
    layout,
    paper: place?.paper ?? "a4",
    clear_edge: place?.clearEdge ?? true,
    cover_apart: folds(layout) && !!place?.coverApart,
    marks: !!place?.marks,
    creep: folds(layout) ? (place?.creep ?? null) : null,
    blanks: folds(layout) ? c.blanks : "end",
    bleed: c.goal === "shop" && c.bleed,
    // The book says which pages show their numbers (Text styles).
    folios: true,
  };
}

/** A place's details in a line: "SRA3, full size, cut marks, 120 g/m², cover in its own file". */
export function placeText(p: PlaceSetup, cover: boolean, booklet: boolean): string {
  const out = [paperName(p.paper), p.clearEdge ? "5 mm left at the edge" : "full size"];
  if (p.marks) out.push("cut marks");
  if (booklet && p.creep) out.push(`${p.creep} g/m²`);
  if (cover) out.push(p.coverApart ? "cover in its own file" : "cover on the same paper");
  return out.join(", ");
}

const plural = (n: number, word: string) => `${n.toLocaleString("en")} ${word}${n === 1 ? "" : "s"}`;
const mm = (v: number) => String(Math.round(v * 10) / 10);

/** A plan in a line: "36 pages, 40 photos: a PDF of 19 pages, 296 × 210 mm", or the paper it takes. */
export function planText(plan: ExportPlan): string {
  const what = `${plural(plan.pages, "page")}, ${plural(plan.photos, "photo")}`;
  if (plan.bytes != null) return `${what}: an online zine of ${plural(plan.sheets, "spread")}, about ${sizeText(plan.bytes)}`;
  return plan.run
    ? `${what}: ${plural(plan.run.papers, "sheet")} of ${paperName(plan.run.paper)}${plan.run.cover ? ", and 1 for the cover" : ""}`
    : `${what}: a PDF of ${plural(plan.sheets, "page")}, ${mm(plan.size.w)} × ${mm(plan.size.h)} mm`;
}

/** What to set in the printer's window. */
export const printText = (run: PrintRun) =>
  `Print on both sides, flip on the ${run.flip} edge, at actual size (100%).`;

/** What else is worth knowing about the paper: how large the pages are, the blanks added. */
export function runText(run: PrintRun): string {
  const out = [`Pages at ${Math.round(run.scale * 100)}% of the book's size.`];
  if (run.blanks_first === 1) out.push("A blank page comes first, so that facing pages stay facing.");
  if (run.blanks_first > 1) out.push(`${plural(run.blanks_first, "blank page")} added before the first page.`);
  if (run.blanks_before_last) out.push(`${plural(run.blanks_before_last, "blank page")} added before the last page, to fold.`);
  if (run.blanks_last) out.push(`${plural(run.blanks_last, "blank page")} added after the last page, to fold.`);
  if (run.creep >= 0.05) out.push(`Inner pages move up to ${mm(run.creep)} mm to the fold.`);
  return out.join(" ");
}

/** How many blank pages a booklet needs that can go elsewhere, and where the plan has them. */
export function blanksOf(run: PrintRun): { count: number; at: Blanks } {
  // One in front is there for facing pages, wherever the others go.
  const front = run.blanks_first - (run.blanks_first % 2);
  return { count: front + run.blanks_before_last + run.blanks_last, at: run.blanks_before_last ? "last" : front ? "front" : "end" };
}

export type StepId = "print" | "cover" | "wrap" | "cut" | "stack" | "fold" | "staple" | "trim" | "bind";
/** What to do with the paper, step by step. */
export function foldingSteps(layout: Imposition, run: PrintRun): { id: StepId; text: string }[] {
  const print = { id: "print" as const, text: `Print on both sides, flip on the ${run.flip} edge.` };
  type Step = { id: StepId; text: string };
  const trim = (text: string): Step[] => (run.marks ? [{ id: "trim", text }] : []);
  if (layout === "one_up") return [print, ...trim("Trim to the marks at the corners."), { id: "bind", text: "Bind at the left edge." }];
  const cover: Step[] = run.cover
    ? [{ id: "cover", text: `Print the cover's file on heavier paper, flip on the ${run.cover} edge.` }]
    : [];
  const wrap: Step[] = run.cover ? [{ id: "wrap", text: "Lay the stack on the cover, its inside up." }] : [];
  const fold: Step[] = [
    ...wrap,
    { id: "fold", text: "Fold the stack in the middle, the first page outside." },
    { id: "staple", text: "Staple along the fold." },
    ...trim("Trim the three open sides to the marks on the outside."),
  ];
  if (layout === "booklet") return [print, ...cover, ...fold];
  const spare = run.spare_half ? " The last lower half is empty: leave it out." : "";
  return [
    print,
    ...cover,
    { id: "cut", text: `Cut the whole stack across the middle.${spare}` },
    { id: "stack", text: "Lay the upper half on the lower half, fronts up." },
    ...fold,
  ];
}

/** A page drawn in the preview: where it is on the paper, how far it draws there, and that
 *  part of it in the page's own mm. */
export type Cell = { page: number; at: MmRect; clip: MmRect; view: MmRect; scale: number };
/** The pages on a side of the paper, each in its place (mm). */
export function cellsOf(side: Sheet, pages: { trim: { w: number; h: number } }[]): Cell[] {
  return side.placed.map((p) => {
    const { w, h } = pages[p.page].trim;
    const { clip, scale } = p;
    const view = { x: (clip.x - p.x) / scale, y: (clip.y - p.y) / scale, w: clip.w / scale, h: clip.h / scale };
    return { page: p.page, at: { x: p.x, y: p.y, w: w * scale, h: h * scale }, clip, view, scale };
  });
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

/** Where a book's photos come from, as the window keeps it for that book. */
export type PhotoSource = {
  /** From the final files in `folder`; else from the library's previews. */
  final: boolean;
  folder: string | null;
  /** The file chosen or given for a photo, by its key. */
  picked: Record<string, string>;
};
export const PREVIEWS: PhotoSource = { final: false, folder: null, picked: {} };

/** A book's photo source read back from what was kept; anything else in it is left out. */
export function sourceFrom(kept: unknown): PhotoSource {
  const k = (kept && typeof kept === "object" ? kept : {}) as Record<string, unknown>;
  const folder = typeof k.folder === "string" && k.folder ? k.folder : null;
  const picked: Record<string, string> = {};
  if (k.picked && typeof k.picked === "object") {
    for (const [key, path] of Object.entries(k.picked as Record<string, unknown>)) {
      if (typeof path === "string" && path) picked[key] = path;
    }
  }
  return { final: k.final === true && folder != null, folder, picked };
}

/** What the export is asked to take the photos from: none for the previews. */
export const finalsOf = (s: PhotoSource): Finals | null =>
  s.final && s.folder ? { folder: s.folder, picked: s.picked } : null;

/** How many photos have their file, and how many still need one. */
export function finalCounts(m: FinalMatch): { found: number; choose: number; missing: number; byLook: number } {
  const of = (state: string) => m.photos.filter((p) => p.state === state).length;
  return { found: of("found"), choose: of("choose"), missing: of("missing"), byLook: m.photos.filter((p) => p.how === "look").length };
}

/** The folder's state in a line: "38 of 41 photos found · 2 to choose · 1 missing". */
export function finalsText(m: FinalMatch): string {
  const c = finalCounts(m);
  const out = [`${c.found} of ${plural(m.photos.length, "photo")} found`];
  if (c.choose) out.push(`${c.choose} to choose`);
  if (c.missing) out.push(`${c.missing} missing`);
  return out.join(" · ");
}

/** The photo's pages in words: "page 4", "pages 4 and 9". */
export const onPages = (pages: number[]) => (pages.length ? `${pages.length === 1 ? "page" : "pages"} ${pagesText(pages)}` : "");

/** A file in words for a card: its name, size, and how alike it is where measured. */
export function fileText(f: { name: string; size: [number, number]; likeness: number | null; mono: boolean | null }): string {
  const look = f.likeness != null ? ` · ${f.likeness}% alike` : "";
  const mono = f.mono == null ? "" : f.mono ? " · B&W" : " · colour";
  return `${f.size[0]} × ${f.size[1]}${mono}${look}`;
}

/** A file's size in words. */
export function sizeText(bytes: number): string {
  if (bytes < 1e6) return `${Math.max(1, Math.round(bytes / 1e3))} kB`;
  return `${(bytes / 1e6).toFixed(bytes < 1e7 ? 1 : 0)} MB`;
}

/** What a zine says of itself. The title, the description, the picture and the address are
 *  a book's own; the author and the rights line are the same for every book. */
export const NO_SHARING: Sharing = { title: "", description: "", author: "", rights: "", address: "", picture: null };
const BOOKS_OWN = ["title", "description", "address", "picture"] as const;

/** Sharing read back from what was kept for a book and for all books. */
export function sharingFrom(book: unknown, all: unknown): Sharing {
  const text = (o: unknown, k: string) => {
    const v = o && typeof o === "object" ? (o as Record<string, unknown>)[k] : undefined;
    return typeof v === "string" ? v : "";
  };
  const picture = text(book, "picture");
  return {
    title: text(book, "title"),
    description: text(book, "description"),
    address: text(book, "address"),
    picture: picture || null,
    author: text(all, "author"),
    rights: text(all, "rights"),
  };
}

/** What is kept of `s` for the book, and for all books. */
export function sharingKept(s: Sharing): { book: Partial<Sharing>; all: Partial<Sharing> } {
  const book: Partial<Sharing> = {};
  for (const k of BOOKS_OWN) if (s[k]) (book as Record<string, unknown>)[k] = s[k];
  return { book, all: { author: s.author, rights: s.rights } };
}

/** Sharing as it is sent: the words trimmed, the book's name for a title left empty. */
export function sharingOf(s: Sharing, name: string): Sharing {
  const t = (v: string) => v.trim();
  return { ...s, title: t(s.title) || name, description: t(s.description), author: t(s.author), rights: t(s.rights), address: t(s.address) };
}
