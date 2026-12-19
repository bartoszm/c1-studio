// The filter as terms, one per value, that the filter bar groups into pills (see
// `filterLine`); × on a term drops just that value.
import type { Collection, Filter, Range, TimeRange } from "./api";
import { wholeDays } from "./around";
import { gradeFilterText, ratingText } from "./criteria";
import { weekText } from "./dates";
import type { Term } from "./filterLine";
import { COLORS } from "./format";
import { pickText } from "./history";
import { RANGES, rangeChip } from "./search";
import { placeText } from "./tree";

/** What the terms need besides the filter. */
export type TermsContext = {
  /** The albums by id, for their names and paths. */
  albums: Map<string, Collection>;
  /** The trip shown, by name, when the filter's `trip` is one. */
  trip: string | null;
  /** The map's area is the one tile picked on it. */
  oneTile: boolean;
};

type TermText = Omit<Term, "key">;

/** The filter's terms, field by field in the table's order. */
export function filterTerms(filter: Filter, ctx: TermsContext): Term[] {
  const table = termsTable(filter, ctx);
  return (Object.keys(table) as (keyof Filter)[]).flatMap((key): Term[] => {
    const v = filter[key];
    return v === undefined ? [] : table[key](v as never).map((c) => ({ ...c, key }));
  });
}

const without = <T>(list: T[], v: T) => {
  const left = list.filter((x) => x !== v);
  return left.length ? left : undefined;
};
/** The search box's number tokens: ISO, aperture, shutter, size… */
const rangeChips = Object.fromEntries(
  RANGES.map(({ key, field, what }) => [field, (v: Range) => [{ what, text: rangeChip(key, v) }]]),
) as { [K in "iso" | "aperture" | "focal" | "shutter" | "file_size" | "megapixels" | "width" | "height"]: (v: Range) => TermText[] };

/** Every filter field, in the order its terms come. A new field needs a line here. */
function termsTable(filter: Filter, ctx: TermsContext): { [K in keyof Filter]-?: (v: NonNullable<Filter[K]>) => TermText[] } {
  const albumText = (id: string) => {
    const c = ctx.albums.get(id);
    return c ? (c.kind === "Group" ? `${c.name || "(unnamed)"} (group)` : c.name) : id;
  };
  return {
    text: (v) => [{ what: "Search", text: `“${v}”` }],
    rating: (v) => [{ text: ratingText(v), stars: typeof v === "object" }],
    album_grade: (v) => [{ what: "Grade", text: gradeFilterText(v.grade) }],
    color: (v) =>
      typeof v === "string"
        ? [{ what: "Colour", text: v === "None" ? "none" : "any" }]
        : v.Values.map((c) => {
            const rest = without(v.Values, c);
            return { what: "Colour", text: c.toLowerCase(), value: c, dot: COLORS[c.toLowerCase()], rest: rest && { Values: rest } };
          }),
    // A week carries its month and year: one term, and dropping it goes up a level.
    year: (v) => (filter.month ? [] : [{ text: String(v) }]),
    month: (v) => (filter.week ? [] : [{ text: monthText(v) }]),
    week: (v) => [{ text: weekText(v) }],
    captured: (v) => [{ text: rangeText(v) }],
    trip: (v) => [{ what: "Trip", text: ctx.trip ?? rangeText(v), title: rangeText(v) }],
    camera: (v) => [{ what: "Camera", text: v }],
    cameras: (v) => v.map((c) => ({ what: "Camera", text: c, value: c, rest: without(v, c) })),
    cameras_not: (v) => v.map((c) => ({ what: "Camera", text: c, out: true, value: c, rest: without(v, c) })),
    make: (v) => [{ what: "Make", text: v }],
    makes: (v) => v.map((c) => ({ what: "Make", text: c, value: c, rest: without(v, c) })),
    makes_not: (v) => v.map((c) => ({ what: "Make", text: c, out: true, value: c, rest: without(v, c) })),
    lens: (v) => [{ what: "Lens", text: v }],
    lenses: (v) => v.map((c) => ({ what: "Lens", text: c, value: c, rest: without(v, c) })),
    lenses_not: (v) => v.map((c) => ({ what: "Lens", text: c, out: true, value: c, rest: without(v, c) })),
    ...rangeChips,
    ext: (v) => v.map((x) => ({ what: "Format", text: x.toUpperCase(), value: x, rest: without(v, x) })),
    ext_not: (v) => v.map((x) => ({ what: "Format", text: x.toUpperCase(), out: true, value: x, rest: without(v, x) })),
    orientation: (v) => v.map((x) => ({ what: "Orientation", text: x, value: x, rest: without(v, x) })),
    orientation_not: (v) => v.map((x) => ({ what: "Orientation", text: x, out: true, value: x, rest: without(v, x) })),
    colors_not: (v) =>
      v.map((c) => ({ what: "Colour", text: c.toLowerCase(), out: true, dot: COLORS[c.toLowerCase()], value: c, rest: without(v, c) })),
    country: (v) => [{ what: "Country", text: v }],
    keywords_under: (v) => v.map((p) => ({ what: "Keyword", text: p.split("|").join(" › "), title: p, value: p, rest: without(v, p) })),
    keywords_under_not: (v) =>
      v.map((p) => ({ what: "Keyword", text: p.split("|").join(" › "), out: true, title: p, value: p, rest: without(v, p) })),
    unkeyworded: (v) => (v ? [{ text: "no keywords" }] : []),
    collections: (v) =>
      v.map((id) => ({ what: "Album", text: albumText(id), title: ctx.albums.get(id)?.path, value: id, rest: without(v, id) })),
    not_in_collections: (v) =>
      v.map((id) => ({ what: "Album", text: albumText(id), out: true, title: ctx.albums.get(id)?.path, value: id, rest: without(v, id) })),
    uncollected: (v) => [{ what: "Album", text: v ? "none" : "any" }],
    all_of: () => [],
    any_of: () => [],
    folder: (v) => [{ what: "Folder", text: v }],
    places_under: (v) => v.map((p) => ({ what: "Place", text: placeText(p), title: p, value: p, rest: without(v, p) })),
    places_under_not: (v) =>
      v.map((p) => ({ what: "Place", text: placeText(p), out: true, title: p, value: p, rest: without(v, p) })),
    gps: (v) => [{ what: "GPS", text: v ? "has a position" : "no position" }],
    placed: (v) => [{ what: "Place", text: v ? "has a place" : "no place" }],
    located: (v) => [{ text: v ? "has a location" : "no location" }],
    approx: (v) => [{ what: "GPS", text: v ? "none of its own" : "its own" }],
    no_country_code: (v) => (v ? [{ text: "no ISO country code" }] : []),
    shape: (v) => v.map((x) => ({ what: "Shape", text: x, rest: without(v, x) })),
    hues: (v) => v.map((x) => ({ what: "Main colour", text: x, rest: without(v, x) })),
    light: (v) => v.map((x) => ({ what: "Light", text: x, rest: without(v, x) })),
    focus: (v) => v.map((x) => ({ what: "Focus", text: x, rest: without(v, x) })),
    history: (v) => [{ what: "History", text: pickText(v, (id) => (ctx.albums.get(id) ? `“${ctx.albums.get(id)?.name}”` : id)), title: "Photos the change log says changed" }],
    group: (v) => [{ text: v.startsWith("dup:") ? "one photo's duplicates" : "one series" }],
    duplicates: (v) => (v ? [{ text: "duplicates" }] : []),
    series: (v) => (v ? [{ text: "in a series" }] : []),
    analysed: (v) => [{ text: v ? "measured" : "not measured yet" }],
    // Set by the header's Hidden button, not a filter the user picks.
    hidden: () => [],
    // Set by the Trash row, whose bar says so; the source's own trash is never shown.
    bin: () => [],
    trashed: () => [],
    // Set from the header's Stack button, not a filter the user picks.
    stacked: () => [],
    // Set from the header's Variants button.
    collapse_variants: () => [],
    variants_of: () => [{ text: "one image's variants", title: "Esc goes back" }],
    offline: (v) => [{ text: v ? "offline" : "online" }],
    within: () => [{ what: "Map", text: ctx.oneTile ? "one tile" : "area" }],
  };
}
/** "March 2024", for a month key "2024-03". */
export function monthText(key: string) {
  const [y, m] = key.split("-").map(Number);
  return new Date(y, m - 1, 1).toLocaleDateString(undefined, { month: "long", year: "numeric" });
}
/** A span of time as the filter bar and the dates section say it. */
export function rangeText(r: TimeRange) {
  const day = (ms: number) => new Date(ms).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
  if (r.from !== undefined && r.to !== undefined && !wholeDays(r)) {
    // Photos around one (a shoot, an hour either side): the times say more than the day.
    const time = (ms: number) => new Date(ms).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
    if (r.from === r.to) return `${day(r.from)} ${time(r.from)}`;
    return day(r.from) === day(r.to)
      ? `${day(r.from)} ${time(r.from)} – ${time(r.to)}`
      : `${day(r.from)} ${time(r.from)} – ${day(r.to)} ${time(r.to)}`;
  }
  if (r.from !== undefined && r.to !== undefined) return `${day(r.from)} – ${day(r.to)}`;
  return r.from !== undefined ? `from ${day(r.from)}` : r.to !== undefined ? `until ${day(r.to)}` : "any";
}
