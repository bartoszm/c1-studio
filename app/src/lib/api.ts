// The Rust side as typed calls. Shapes follow serde's defaults for the Rust types in
// crates/c1index (Filter, QueryOptions, QueryResult) and crates/c1model (Photo).

import { invoke as call, type InvokeArgs } from "@tauri-apps/api/core";
import { failedCall } from "./failures";
import type { LeftOut } from "./keywordChoice";
import { isWindows } from "./platform";

/** A call to the Rust side; one that fails is noted, for the events log's line on the
 *  error it makes the window show (lib/errors.svelte.ts). */
function invoke<T>(cmd: string, args?: InvokeArgs): Promise<T> {
  return call<T>(cmd, args).catch((e: unknown) => {
    failedCall(cmd, args && !Array.isArray(args) && !(args instanceof ArrayBuffer) && !(args instanceof Uint8Array) ? (args as Record<string, unknown>) : undefined, e);
    throw e;
  });
}

export type Dim =
  | "rating" | "color" | "year" | "month" | "week" | "camera" | "lens" | "keyword_tree" | "collection" | "folder" | "country" | "city"
  | "place_tree" | "flag" | "shape" | "hue" | "light" | "focus" | "group" | "make" | "ext" | "orientation";

export type Range = { min?: number; max?: number; min_exclusive?: boolean; max_exclusive?: boolean };
export type Presence<T> = "None" | "Any" | { Values: T };
/** Inclusive Unix milliseconds; either end may be left open. */
export type TimeRange = { from?: number; to?: number };
export type Color = "Red" | "Orange" | "Yellow" | "Green" | "Blue" | "Pink" | "Purple";

/** Only the fields set narrow the result; the rest take Rust's defaults. */
export type Filter = {
  text?: string;
  rating?: Presence<Range>;
  /** The grade photos have in one album (C1 Studio's own); None: not graded there. */
  album_grade?: { album: string; grade: Presence<Range> };
  color?: Presence<Color[]>;
  year?: number;
  /** `YYYY-MM`, a local month. */
  month?: string;
  /** `YYYY-MM-Www`: the days of an ISO week inside a month. */
  week?: string;
  /** Any of these places, each with everything in it: `Poland|Malopolska`, a missing
   *  level as `—`. A city with a last level of `—` is its photos with no location. */
  places_under?: string[];
  /** None of these places. */
  places_under_not?: string[];
  /** Only photos with a country but no ISO country code. */
  no_country_code?: boolean;
  /** Photos with a position (GPS), or without one. */
  gps?: boolean;
  /** Photos with a place (any of country, state, city, location), or without one. */
  placed?: boolean;
  /** Photos with a location (the place's finest level), or without one. */
  located?: boolean;
  /** Photos without a position of their own (none, or one given from their place's name). */
  approx?: boolean;
  /** Capture time. */
  captured?: TimeRange;
  /** A trip's span: kept apart from `captured`, so days picked inside a trip narrow it. */
  trip?: TimeRange;
  camera?: string;
  /** Exact camera models: any of them / none of them. */
  cameras?: string[];
  cameras_not?: string[];
  /** Substring of the lens / the camera's maker, ignoring case. */
  lens?: string;
  make?: string;
  /** Exact lenses / makers: any of them / none of them. */
  lenses?: string[];
  lenses_not?: string[];
  makes?: string[];
  makes_not?: string[];
  iso?: Range;
  /** The f-number. */
  aperture?: Range;
  /** Millimetres. */
  focal?: Range;
  /** Exposure time in seconds. */
  shutter?: Range;
  /** The original's size in bytes. */
  file_size?: Range;
  /** The picture as shown (turned and cropped). */
  megapixels?: Range;
  width?: Range;
  height?: Range;
  /** Lower-case file extensions without the dot: any of them / none of them. */
  ext?: string[];
  ext_not?: string[];
  /** `landscape`, `portrait`, `square`, `panorama` as shown: any of them / none of them. */
  orientation?: string[];
  orientation_not?: string[];
  /** None of these colour labels. */
  colors_not?: Color[];
  country?: string;
  keywords_under?: string[];
  /** None of these keywords, nor anything beneath them. */
  keywords_under_not?: string[];
  /** Photos with no keyword at all. */
  unkeyworded?: boolean;
  collections?: string[];
  not_in_collections?: string[];
  /** In no album (`true`), or in at least one (`false`). */
  uncollected?: boolean;
  /** Each also holds / at least one of these holds. */
  all_of?: Filter[];
  any_of?: Filter[];
  /** The photos a part of the change log is about (the History tab). */
  history?: HistoryPick;
  /** Folder subtree, `H:/fotos/2026` or `/home/me/Photos/2026`. */
  folder?: string;
  /** From the analysis, each any of its values. */
  shape?: string[];
  hues?: string[];
  light?: string[];
  focus?: string[];
  /** One duplicate group or series: `dup:<row>`, `series:<row>`. */
  group?: string;
  duplicates?: boolean;
  series?: boolean;
  /** Measured by the analysis, or not yet. */
  analysed?: boolean;
  /** Photos the user hid: left out unless "Include" (or "Only"). */
  hidden?: "Exclude" | "Include" | "Only";
  /** Photos in the app's trash: left out of every view but the trash's ("Only"). */
  bin?: "Exclude" | "Include" | "Only";
  /** Photos in the source's own trash (Capture One's): left out unless asked for. */
  trashed?: "Exclude" | "Include" | "Only";
  /** One photo per duplicate group or series (its sharpest), unless one group is picked. */
  stacked?: boolean;
  /** One photo per image: of its variants that match, the lowest-numbered. */
  collapse_variants?: boolean;
  /** Every variant of this photo's image (a row), collapsed or stacked or not. */
  variants_of?: number;
  /** Only photos whose original cannot be reached now, or only those that can. */
  offline?: boolean;
  /** Only photos with a position inside this area (the map's view). */
  within?: BBox;
};
export type BBox = { min_lat: number; max_lat: number; min_lon: number; max_lon: number };
/** One marker on the map: a photo (count 1) or a cluster; `best` is the photo shown for it. */
/** `rows`: all its photos, when there are several all at one spot. */
export type Cluster = { lat: number; lon: number; count: number; best: number; bounds: BBox; rows?: number[] };
/** How precisely a position from a place's name stands for the photo. */
export type Level = "Country" | "State" | "City" | "Location";
/** A marker for photos placed only by their place's name: one place (`place`) or several. */
export type PlaceCluster = {
  lat: number;
  lon: number;
  count: number;
  best: number;
  bounds: BBox;
  level: Level;
  /** When all its places sit at one point: what they share (`Poland|Malopolska|Kraków`). */
  place: string | null;
  /** Those places, then. */
  paths?: string[];
  places: number;
};
export type MapResult = {
  located: number;
  in_view: number;
  clusters: Cluster[];
  /** Photos placed by their place's name, shown while zoomed out about as far as it reaches. */
  approx: PlaceCluster[];
  approx_located: number;
  approx_in_view: number;
  /** In view but not shown: the map is zoomed in closer than their place. */
  approx_hidden: number;
  /** Photos with a place and no position of their own. */
  place_only: number;
  /** Of them, those whose place no position is known for (yet). */
  unresolved: number;
  /** Photos with neither a position nor a place. */
  unplaced: number;
  /** Photos given a position by AI Locate, accepted as approximate: apart from `clusters`. */
  ai: Cluster[];
  ai_located: number;
  ai_in_view: number;
};

/** What the analysis found for a photo, with its classes and groups (id, size). */
export type LookView = {
  analysis: {
    width: number;
    height: number;
    palette: { rgb: [number, number, number]; share: number }[];
    chroma: number;
    /** How far the tints stray from the photo's own (Lab a/b, 95th percentile). */
    tint_spread: number;
    brightness: number;
    contrast: number;
    highlights: number;
    shadows: number;
    sharpness: number;
    /** Per name in `HUE_NAMES`: share of the pixels, biggest patch, mean chroma. */
    hue_stats: { share: number; patch: number; chroma: number }[];
  };
  /** The lines the classes were drawn with. */
  lines: ClassSettings;
  shape: string;
  hues: string[];
  light: string[];
  focus: string;
  duplicates: [string, number] | null;
  series: [string, number] | null;
};
export type AnalysisState = { running: boolean; done: number; total: number; failed: number };
/** Photos without a thumbnail (once counted), and how far making theirs has got. */
export type ThumbsState = {
  running: boolean;
  done: number;
  total: number;
  made: number;
  failed: number;
  missing: number | null;
  /** Why the last run could not make some, most common first, with how many each. */
  reasons: [string, number][];
};

export type Sort =
  | "DateDesc" | "Date" | "RatingDesc" | "Rating" | "ImportedDesc" | "Imported" | "Filename" | "FilenameDesc"
  | "SharpnessDesc" | "Sharpness" | "BrightnessDesc" | "Brightness"
  | "ColorLabel" | "ColorLabelRev" | "Match" | "MatchWorst" | "AlbumGrade" | "AlbumGradeWorst";

export type QueryOptions = {
  sort?: Sort;
  limit?: number;
  offset?: number;
  facets?: Dim[];
  /** Count each group as if its own value weren't picked, so the alternatives stay visible. */
  facets_ignore_own?: boolean;
  /** The album whose grades come back with the page (`grades`), and that AlbumGrade sorts by. */
  grade_album?: string;
};

/** The order photos are in: a sort, and the album an AlbumGrade sort reads. */
export type Ordering = { sort: Sort; grade_album?: string };

export type QueryResult = {
  total: number;
  rows: number[];
  /** Positions in `rows` of the photos whose file is offline. */
  offline: number[];
  /** [position in `rows`, how many variants its image has] for images with several. */
  variants: [number, number][];
  /** [position in `rows`, stars, colour label's place in Red…Purple plus one] for the
   *  photos rated or labelled (0: none). */
  marks: [number, number, number][];
  /** [position in `rows`, grade] for the photos graded in `grade_album`. */
  grades: [number, number][];
  facets: Partial<Record<Dim, [string, number][]>>;
  micros: number;
};

/** How the app names the open source in its text. */
export type Wording = {
  /** As a label: "Capture One", "Photo folders". */
  name: string;
  /** In a sentence: "Write to Capture One", "write to the photo folders". */
  word: string;
  /** What holds the photos, after "the": "catalog", "library". */
  noun: string;
  /** What a backup holds, after "a copy of the": "catalog", "edits and albums kept for the folders". */
  backup: string;
  /** The program that keeps the source open and has to be closed before writing. */
  owner: string | null;
};

export type Status = {
  catalog: string;
  source: string;
  wording: Wording;
  photos: number;
  writes: WriteStatus;
  sync_error: string | null;
  compatibility: Compatibility;
  /** The provider's id: `capture-one`, `folders`. */
  provider: string;
  /** The source can be asked to look at its files again. */
  can_rescan: boolean;
  /** The source can list the photos without a preview of its own (Capture One). */
  can_list_missing_previews: boolean;
  /** Roots of a folder source that could not be reached at the last scan. */
  offline_roots: string[];
  /** How far a scan has got, while one runs. */
  progress: SourceProgress | null;
  /** What emptying the trash does at the source. */
  removes: Removal;
  /** A position belongs to the image, so moving one variant moves the others (Capture One). */
  geo_per_asset: boolean;
  /** An album's photos can be put in order by hand: a project version exported as an album. */
  ordered_albums: boolean;
  /** Photos in the app's trash. */
  binned: number;
};

/** What deleting a photo for good does at its source: nothing (it cannot), its files go to
 * the recycle bin, or the source marks it deleted in its own trash (Capture One). */
export type Removal = "None" | "Files" | "MarksTrashed";

/** What emptying the trash did; `failed` holds the photos left in it, by name, with why. */
export type EmptyReport = { removed: number; failed: [string, string][]; backup: string | null; warnings: string[] };

/** How far a long piece of work in the source has got (`source-progress` events). */
export type SourceProgress = { phase: string; done: number; total: number | null; note: string | null };

/** How far the app is checked against a source's format, each way. */
export type Support = "Tested" | "Untested" | "Off";
export type Compatibility = { format: string; read: Support; write: Support; note: string | null };

/** What to open: which provider (`capture-one`), and where. An empty provider lets the
 *  first that recognises the location open it. */
export type SourceSpec = { provider: string; location: string };
export type SourceEntry = SourceSpec & { kind: string; name: string; available: boolean };
export type ProviderView = {
  id: string;
  name: string;
  pick: { File: { label: string; extensions: string[] } } | "Folder";
};
/** A kind of source, and whether the app offers it (`providers.json` in the app's settings folder). */
export type KindView = { id: string; name: string; offered: boolean };
export type SourcesView = {
  current: SourceEntry | null;
  compatibility: Compatibility | null;
  error: string | null;
  recent: SourceEntry[];
  /** The kinds offered, to open. */
  providers: ProviderView[];
  /** Every kind there is, to turn on or off. */
  kinds: KindView[];
};

export type GeoOrigin = "Exif" | "Manual" | "Gpx" | "Geocoded";

export type Photo = {
  id: { source: string; ext: string };
  asset: string;
  variant_index: number;
  file: { name: string; ext: string; path: string | null; size: number | null; offline?: boolean };
  captured_at: number | null;
  imported_at: number | null;
  exif: {
    camera_make: string | null;
    camera_model: string | null;
    lens: string | null;
    iso: number | null;
    aperture: number | null;
    shutter: number | null;
    focal: number | null;
    width: number | null;
    height: number | null;
  };
  rating: number | null;
  color: Color | null;
  keywords: string[][];
  iptc: {
    title: string | null;
    headline: string | null;
    description: string | null;
    creator: string | null;
    copyright: string | null;
    job_id: string | null;
    instructions: string | null;
    source: string | null;
  };
  place: {
    city: string | null;
    state: string | null;
    country: string | null;
    country_code: string | null;
    location: string | null;
  };
  geo: { lat: number; lon: number; alt: number | null; origin: GeoOrigin } | null;
  collections: string[];
  /** `shown`: width and height as displayed (turned and cropped), when known. */
  edit: { edited: boolean; styles: string[]; local_layers: number; retouch_layers: number; shown: [number, number] | null };
  trashed: boolean;
  /** Hidden by the user in C1 Studio (not a Capture One field). */
  hidden?: boolean;
  /** In C1 Studio's trash (not a Capture One field). */
  binned?: boolean;
  /** The lens as the sidebar lists it: one name however files name it (`exif.lens` is
   *  what this file says). Only from `photo`. */
  lens_name?: string | null;
};

export type CollectionKind = "Album" | "Smart" | "Group" | "Project" | "Folder" | "Other";
export type Condition =
  | { KeywordContains: string }
  | { Rating: { min: number; max: number } }
  | { Year: number }
  | { Unsupported: string };
export type SmartRule = { match_all: boolean; conditions: Condition[] };
export type Collection = {
  id: string;
  name: string;
  kind: CollectionKind;
  parent: string | null;
  path: string;
  rule: SmartRule | null;
  /** Capture One's own (Recent Imports): never renamed, deleted or given albums here. */
  system: boolean;
};
/** An album change. A new one's id is `new:<uuid>`; send "" and the app makes one. */
export type CollectionChange =
  | { Create: { id: string; name: string; kind: "Album" | "Smart" | "Group"; parent: string | null; rule: SmartRule | null } }
  | { Rename: { id: string; name: string } }
  | { SetRule: { id: string; rule: SmartRule } }
  | { Delete: { id: string } }
  /** Into a group or project; null is the top level. */
  | { Move: { id: string; parent: string | null } }
  /** The album's photos in this order by hand (a project exported), its other members after. */
  | { SetOrder: { id: string; photos: { source: string; ext: string }[] } };

/** An edit as Rust's `c1model::Op` serialises it; only the field edits are sent from here. */
export type Op =
  | { SetRating: { base: number | null; value: number | null } }
  | { SetColor: { base: Color | null; value: Color | null } }
  | Record<string, unknown>;
export type Change = { photo: { source: string; ext: string }; op: Op };
/** Who made a logged change: this app, Capture One (seen by a sync), a GPX track, a
 * backup restored from this app, or a vision model's suggestion accepted here. */
export type Origin = "App" | "Source" | "Gpx" | "Restore" | "Ai";
type PhotoRef = { photo: { source: string; ext: string }; name: string };
/** One entry of the change log (`c1index::Event`). */
export type LogEvent = {
  /** Its place in the log, when the read knew it. */
  seq?: number;
  at: number;
  origin: Origin;
  /** The entry kept what it replaced (a removed photo, an album, rewritten keywords). */
  has_before?: boolean;
} & (
  | { change: Change }
  | { added: PhotoRef }
  | { removed: PhotoRef }
  | { deleted: PhotoRef }
  | { collection: { change: CollectionChange; label: string } }
  | { remap: { label: string } }
  | { written: { photos: number; changes: number; albums: number; keywords: number } }
  | { undone: { label: string } }
);
/** What sort of entry the log holds (`c1index::LogKind`). */
export type LogKind =
  | "rating" | "color" | "keywords" | "iptc" | "place" | "geo" | "albums"
  | "added" | "removed" | "deleted" | "collection" | "remap" | "written" | "undone";
/** Which entries to list (`c1index::LogQuery`). Times are inclusive milliseconds. */
export type LogQuery = { before?: number; from?: number; to?: number; origins?: Origin[]; kinds?: LogKind[]; limit?: number };
/** Consecutive entries of one batch: the same time, origin and kind. */
export type LogGroup = {
  first: number;
  last: number;
  at: number;
  origin: Origin;
  kind: LogKind;
  entries: number;
  photos: number;
  /** The newest entry, for wording a group of one. */
  sample: LogEvent;
  /** The photo's row, when the group is about one that is still in the library. */
  row: number | null;
};
export type LogPage = { groups: LogGroup[]; albums: Record<string, string>; next: number | null };
export type LogDays = { start: number | null; days: [number, number][] };
/** What a pick of "changed between two dates" is about (`c1index::NetWhat`). */
export type NetWhat =
  | "Any"
  | "Added"
  | { Field: LogKind }
  | { KeywordAdded: string }
  | { KeywordRemoved: string }
  | { AlbumIn: string }
  | { AlbumOut: string };
/** The photos a part of the change log is about: the filter's `history`. `to` of null is now. */
export type HistoryPick =
  | { Changed: { from: number; to: number | null; what: NetWhat } }
  | { Entries: { first: number; last: number; kind: LogKind | null; origin: Origin | null } };
export type Compare = {
  from: number | null;
  to: number | null;
  entries: number;
  /** Photos that ended up different in any way, or added. */
  changed: number;
  by_origin: Partial<Record<Origin, number>>;
  added: number;
  removed: number;
  deleted: number;
  /** Photos whose field ended up different, by field. */
  fields: [LogKind, number][];
  keywords_added: [string, number][];
  keywords_removed: [string, number][];
  albums: { id: string; name: string | null; photos_in: number; photos_out: number }[];
  album_changes: LogEvent[];
  keyword_changes: LogEvent[];
  /** Keyword tree changes in range that did not keep their photos: the keyword counts fall short by what they did. */
  keywords_unkept: number;
  written: number;
  /** When the log starts: nothing before is known. */
  log_start: number | null;
  /** Entries among them logged while History was off: they kept nothing of what they
   *  replaced, so keyword tree changes and album deletes among them are not counted by photo. */
  logged_off: number;
};
/** A stretch of the log written while History was off; `to` is null while it still is. */
export type HistoryOff = { from: number; to: number | null; entries: number };
export type PendingEdit = {
  key: string;
  row: number | null;
  name: string | null;
  change: Change;
  at: number;
  /** Set when Capture One changed the same field meanwhile: base → its value. */
  theirs: Op | null;
};
export type WriteStatus = "Ready" | "ReadOnly" | { Locked: { by: string } };
export type WritePlan = {
  status: WriteStatus;
  compatibility: Compatibility;
  apply: PendingEdit[];
  unchanged: PendingEdit[];
  conflicts: PendingEdit[];
  blocked: [PendingEdit, string][];
  /** Keyword tree changes, written first: number and what they do. */
  remaps: [number, string][];
  blocked_remaps: [number, string, string][];
  /** Album changes, written after the keyword tree and before photo edits. */
  collections: [number, string][];
  blocked_collections: [number, string, string][];
};

/** A keyword tree change. Paths join levels with `|`. */
export type RemapRequest =
  | { Rename: { path: string; name: string } }
  | { Join: { from: string[]; into: string } }
  | { Group: { paths: string[]; under: string | null } }
  | { Ungroup: { path: string } };
export type Edit =
  | { Rating: number | null }
  | { Color: Color | null }
  | { AddKeywords: string[] }
  | { RemoveKeywords: string[] }
  /** Location fields by name; "" clears one. */
  | { Place: Partial<Record<PlaceField, string>> }
  | { Iptc: Partial<Record<CaptionField, string>> }
  /** Latitude, longitude; null clears. */
  | { Geo: [number, number] | null }
  /** Into an album or out of it, by collection id. */
  | { AddToAlbum: string }
  | { RemoveFromAlbum: string };
export type PlaceField = "country" | "country_code" | "state" | "city" | "location";
/** IPTC text fields. `title` is IPTC's Object Name: a short identifier, not a caption. */
export type CaptionField =
  | "description" | "title" | "headline" | "creator" | "copyright" | "job_id" | "instructions" | "source";
/** What can be copied from one photo to others. `keywords` adds them; `keywords_exact`
 *  makes the targets' keywords the same. */
export type CopyField = "rating" | "color" | "keywords" | "keywords_exact" | PlaceField | "geo" | CaptionField;

export const status = () => invoke<Status>("status");
/** Which build this is: the version from git (`0.13.0` on a release, `0.13.0-5-gabc1234`
 *  five commits past it) and the commit, empty in a build made without git. */
export type AppVersion = { version: string; commit: string };
let appVersionAsked: Promise<AppVersion> | null = null;
/** The build's version, asked once: it never changes while the app runs. A failed ask
 *  is not kept, so the next one tries again. */
export const appVersion = () =>
  (appVersionAsked ??= invoke<AppVersion>("app_version").catch((e) => {
    appVersionAsked = null;
    throw e;
  }));
/** How far opening a source has got; null once it is ready to use. Also sent as the
 *  `startup-progress` event. */
export type Startup = {
  step: "opening" | "repairing" | "reading" | "indexing" | "saving";
  /** While opening or repairing: which part of the library ("store", "edits", "index"…). */
  part: string | null;
  /** While indexing: photos; while repairing: thousandths. */
  done: number;
  total: number;
  /** While reading: how far the source has got by its own count (a folder scan). */
  source: SourceProgress | null;
  /** What holds the photos ("catalog", "library"), once the source is open. */
  noun: string | null;
};
export const startupProgress = () => invoke<Startup | null>("startup_progress");
/** Stops the source being opened. With nothing left to use, the app then says
 *  OPEN_STOPPED; otherwise the source open before stays. */
export const abortOpen = () => invoke<void>("abort_open");
/** What opening a source answers once it was stopped (Abort). */
export const OPEN_STOPPED = "Opening was stopped";
export const sources = () => invoke<SourcesView>("sources");
/** The system dialog for a provider's kind of source; null if cancelled. */
export const pickSource = (provider: string) => invoke<string | null>("pick_source", { provider });
/** Opens another source; the window should reload after. */
export const openSource = (spec: SourceSpec) => invoke<void>("open_source", { spec });
/** The system dialog for a folder; null if cancelled. */
export const pickFolder = () => invoke<string | null>("pick_folder");
/** Asks the source to look at its files again, and reads it in the background. */
export const rescan = () => invoke<void>("rescan");

/** How a folder source keeps its generated images (`source_folders::Preset`). */
export type Preset = "Central" | "PerRoot" | "Beside" | "Custom";
export type ImageStore = { preset: Preset; thumb: string; preview: string; central_limit_mb: number | null };
export type RootDef = { id: string; path: string; label: string | null };
/** `Stem`: `DSCF0001.xmp`; `Name`: `DSCF0001.RAF.xmp`. */
export type SidecarNaming = "Stem" | "Name";
/** A folder source's definition file (`source_folders::Definition`). */
export type FoldersDefinition = {
  version: number;
  id: string;
  name: string;
  roots: RootDef[];
  excludes: string[];
  images: ImageStore;
  sidecar: SidecarNaming;
  write_xmp: boolean;
  modify_originals: boolean;
};
export type FoldersView = { location: string | null; definition: FoldersDefinition; is_open: boolean };
/** What becomes of the images already made when the image store changes. */
export type Migrate = "Move" | "Regenerate";
/** A definition for a new folder source, not saved yet. */
export const foldersNew = (name: string, roots: string[]) => invoke<FoldersView>("folders_new", { name, roots });
export const foldersLoad = (location: string) => invoke<FoldersView>("folders_load", { location });
/** Writes the definition (a new one to the app's folder) and returns where. The open source
 * reads it again and walks its roots; another is for `openSource`. */
export const foldersSave = (def: FoldersDefinition, location: string | null, migrate: Migrate | null) =>
  invoke<string>("folders_save", { def, location, migrate });
/** Why the image store would not do, or null. */
export const foldersCheckStore = (store: ImageStore) => invoke<string | null>("folders_check_store", { store });
export const forgetSource = (spec: SourceSpec) => invoke<void>("forget_source", { spec });
/** Offers these kinds of source from now on (at least one); the source open stays open. */
export const setProviders = (ids: string[]) => invoke<void>("set_providers", { ids });
export const query = (filter: Filter, options: QueryOptions) => invoke<QueryResult>("query", { filter, options });
/** Where a photo is among those the filter selects, in that order (null: not among them). */
export const position = (filter: Filter, options: Ordering, row: number) =>
  invoke<number | null>("position", { filter, options, row });
/** Where each of `rows` is among the photos the filter selects: [row, position] for those
 *  it selects, in that order. */
export const positions = (filter: Filter, options: Ordering, rows: number[]) =>
  invoke<[number, number][]>("positions", { filter, options, rows });
/** The photos the filter selects that have a position, clustered for the map's view. */
export const map = (filter: Filter, view: { bounds: BBox; zoom: number }) => invoke<MapResult>("map", { filter, view });
/** Where some photos are: the box their positions span (their own, or their places'), the
 *  least precise place among them (null: all their own), and how many are where. */
export type Area = { bounds: BBox | null; coarsest: Level | null; exact: number; approx: number; unknown: number };
export const area = (rows: number[]) => invoke<Area>("area", { rows });
/** Where a place is by the offline gazetteer, at the finest level it knows it; null: it does not. */
export const placePoint = (place: Photo["place"]) => invoke<Approx | null>("place_point", { place });
export type Approx = { lat: number; lon: number; level: Level };
/** A place no position is known for at the level it names. */
export type Unresolved = { path: string; place: Photo["place"]; photos: number; have: Level | null; want: Level };
/** Places the gazetteer lacks, to look up online. */
export const unresolvedPlaces = (filter: Filter) => invoke<Unresolved[]>("unresolved_places", { filter });
/** What online lookups found for places (null: nothing; not asked again). */
export const setPlacePoints = (items: { path: string; found: Approx | null }[]) =>
  invoke<void>("set_place_points", { items });
/** Gives the photos at each place (of those `filter` selects, with no position) the
 *  place's position, kept marked as approximate. Returns the ops that undo it. */
export const promotePlaces = (filter: Filter, paths: string[]) =>
  invoke<[number, Op][]>("promote_places", { filter, paths });
/** Gives the photos at `rows` with no position their place's, kept marked as approximate. */
export const promoteRows = (rows: number[]) => invoke<[number, Op][]>("promote_rows", { rows });
export type FillGroup = { place: Photo["place"]; rows: number[] };
/** For the photos at `rows` with a position, the place to fill their empty fields with. */
export const fillPlan = (rows: number[]) => invoke<FillGroup[]>("fill_plan", { rows });
/** Fills the empty place fields of the photos at `rows` from their positions. */
export const fillPlaces = (rows: number[]) => invoke<[number, Op][]>("fill_places", { rows });
export type NeighbourSettings = {
  positions: boolean;
  position_gap_minutes: number;
  places: boolean;
  place_gap_minutes: number;
};
export type NeighbourPlan = {
  /** Photos with no position, or only their place's (≈). */
  unpositioned: number;
  positions: number;
  /** Photos with no location. */
  unlocated: number;
  places: number;
  sample: [number, number, number][];
  /** From (empty: no place), to, how many photos. */
  place_counts: [string, string, number][];
};
/** Positions from the GPS photos taken around photos without one of their own; places from
 *  a neighbour's that says the same and more. Nothing is written. */
export const neighbourPlan = (filter: Filter, settings: NeighbourSettings) =>
  invoke<NeighbourPlan>("neighbour_plan", { filter, settings });
/** Places the photos as the plan showed; returns the ops that undo it. */
export const neighbourApply = (filter: Filter, settings: NeighbourSettings) =>
  invoke<[number, Op][]>("neighbour_apply", { filter, settings });
export type GpxSettings = { path: string; offset_minutes: number; max_gap_minutes: number; overwrite: boolean };
export type GpxPlan = {
  fixes: number;
  from: number;
  to: number;
  candidates: number;
  matched: number;
  sample: [number, number, number][];
};
/** The system dialog for a GPX file; null if cancelled. */
export const pickGpx = () => invoke<string | null>("pick_gpx");
export const gpxPlan = (filter: Filter, settings: GpxSettings) => invoke<GpxPlan>("gpx_plan", { filter, settings });
/** Places the photos the track covers; returns the ops that undo it. */
export const gpxApply = (filter: Filter, settings: GpxSettings) => invoke<[number, Op][]>("gpx_apply", { filter, settings });
/** A duplicate group or series: its size, how many of it the filter picks, the first few of those. */
export type Group = { id: string; size: number; matched: number; rows: number[] };
export type GroupPage = { total: number; groups: Group[] };
/** Groups the Analysis tab shows at a time. */
export const GROUP_PAGE = 60;
/** A page of the duplicate groups (or series) among the photos the filter selects, biggest
 *  first, with how many there are in all. */
export type GroupSort = "Matched" | "Size" | "Newest" | "Oldest" | "Sharpest";
export const groups = (
  filter: Filter,
  series: boolean,
  offset = 0,
  limit = GROUP_PAGE,
  sort: GroupSort = "Matched",
  reverse = false,
) => invoke<GroupPage>("groups", { filter, series, sort, reverse, offset, limit });
/** Every duplicate group (or series) among the photos the filter selects, oldest first: the
 *  order they are gone through when choosing the best of each. `picked`: one of its photos
 *  is picked already as the one to keep. */
export const cullGroups = (filter: Filter, series: boolean) =>
  invoke<{ id: string; picked: boolean }[]>("cull_groups", { filter, series });

/** What the order of a group's photos rests on: a model that compared them, how they are
 *  composed, the local model's view of each, or what was measured alone. */
export type Judge = "cloud" | "composition" | "local" | "sharpness";
/** How a photo is framed, measured from its pixels: each part 0 to 1. `subject`: where what
 *  stands out sits, across and down, if anything does; `tilt`: degrees off level of a long
 *  near-level line, if there is one. */
export type Framing = {
  score: number;
  placement: number;
  subject: [number, number] | null;
  cut: number;
  clutter: number;
  tilt: number | null;
};
/** The local model's view of a photo: each 0 to 1, above a half the better side. It tells the
 *  frames of a group apart; it is no rating. */
export type Aesthetic = { composition: number; moment: number; mood: number; technical: number };
/** A photo of a group, with what the order goes by. `kept`: picked before as the one to keep. */
export type CullPhoto = {
  row: number;
  name: string;
  rating: number | null;
  color: Color | null;
  edited: boolean;
  kept: boolean;
  sharpness: number;
  focus: string;
  /** How the local model saw it, once it has looked. */
  aesthetic: Aesthetic | null;
  /** How it is framed, once measured. */
  framing: Framing | null;
  /** How well composed, 0 to 1, next to the others: its framing, with the local model's view
   *  once it has looked at them all. Null until every photo of the group is framed. */
  composition: number | null;
  /** 0 to 1, next to the others of its group. */
  score: number;
  reasons: string[];
};
/** A group's photos the filter selects, oldest first, and their rows in order of which to
 *  keep. `close`: the two best are too close to call. `model`: the local model is downloaded.
 *  `unseen`: how many of the photos the local model has no view of; while there is one, its
 *  view of the others does not count. `verdict`: what a model that compared the frames said. */
export type CullGroup = {
  id: string;
  photos: CullPhoto[];
  order: number[];
  judge: Judge;
  close: boolean;
  model: boolean;
  unseen: number;
  verdict: CullVerdict | null;
  /** The photos worth keeping, the one to keep first: the best and the few as good that are
   *  other pictures (or the ones picked before). */
  suggested: number[];
  /** The first of `order` for keeping a number asked for: the best, then the others but the
   *  blurry ones where the best is not. Three at most. */
  top: number[];
  /** Photos picked by hand, not a group the analysis found. */
  selection: boolean;
  /** Photos asked for that could not be measured, left out. */
  left_out: number;
  /** How many of the photos have no framing measured: while there is one, composition does
   *  not count in the order. */
  unframed: number;
};
/** What a model that compared a group's frames said: who, how clear the choice is in its
 *  words, and how many of the frames it was shown (16 at most). */
export type CullVerdict = { provider: string; model: string; note: string; sent: number };
/** What becomes of the photos of a group that are not kept, and what the kept ones are marked with. */
export type Rest = "Trash" | "Hide" | "Nothing" | { Rating: number } | { Color: Color };
export type Mark = "Nothing" | { Rating: number } | { Color: Color };
/** A pick as made (`on`) or as taken back: what `cullRevert` turns round. `unkept`: rows
 *  picked before whose pick this one took back. `skipped`: rows left alone, variants of an
 *  image that is kept. */
export type CullStep = { on: boolean; ops: [number, Op][]; binned: number[]; hidden: number[]; kept: number[]; unkept: number[]; skipped: number[] };
export const cullGroup = (filter: Filter, id: string) => invoke<CullGroup>("cull_group", { filter, id });
/** Keeps `keep` and deals with `rest`, as one step. `remember`: the kept are remembered as
 *  their group's pick (not for photos picked by hand). */
export const cullApply = (keep: number[], rest: number[], action: Rest, mark: Mark, remember = true) =>
  invoke<CullStep>("cull_apply", { keep, rest, action, mark, remember });
/** Takes a pick back, or makes it again: returns the step that turns it round once more. */
export const cullRevert = (step: CullStep) => invoke<CullStep>("cull_revert", { step });
/** Has the local model look at one group's photos; the group in its new order. */
export const rankGroup = (filter: Filter, id: string) => invoke<CullGroup>("rank_group", { filter, id });
/** How far looking at every group of this catalog (or, with `cloud`, asking a model about
 *  it) has got: groups done of how many, photos (or groups asked about) that failed, and
 *  the group handled last. */
export type RankState = { running: boolean; cloud: boolean; done: number; total: number; failed: number; group: string | null; error: string | null };
/** Has the local model look at every series (or duplicate group) under the filter, in the
 *  background: `ranking` events carry a RankState, `ranking-done` ends it. With `cloud`, a
 *  model is asked about each group instead. */
export const startRanking = (filter: Filter, series: boolean, cloud = false) =>
  invoke<void>("start_ranking", { filter, series, cloud });
/** Asks the model the AI settings choose which frame of one group to keep; the group in the
 *  order it said, with its reasons. */
export const askGroup = (filter: Filter, id: string) => invoke<CullGroup>("ask_group", { filter, id });
/** What asking about every group would take: groups not asked yet, frames sent, groups
 *  left out (asked already), and the cost in US dollars with an API key, as at effort low
 *  (`null`: the model has no price to work it out from). `effort`: what the settings ask
 *  for; above low, thinking adds to the cost. `workers`: calls made at once. `unable`: why
 *  no model can be asked as the settings are (no key, not signed in, the local model). */
export type AskEstimate = {
  groups: number;
  photos: number;
  skipped: number;
  cost: number | null;
  plan: boolean;
  via: string;
  model: string;
  effort: string;
  workers: number;
  unable: string | null;
};
export const askEstimate = (filter: Filter, series: boolean) => invoke<AskEstimate>("ask_estimate", { filter, series });
export const stopRanking = () => invoke<void>("stop_ranking");
export const rankingState = () => invoke<RankState>("ranking_state");
/** The choosing is over: the local model is let go (after the run in the background, if one goes on). */
export const cullDone = () => invoke<void>("cull_done");
export const smartCounts = (filter: Filter) => invoke<[string, number][]>("smart_counts", { filter });

/** Where home is: never part of a trip. No city: the whole country, so only trips abroad. */
export type Home = { country: string | null; city: string | null };
export type TripSettings = {
  home: Home | null;
  gap_hours: number;
  bridge_days: number;
  min_photos: number;
  suggest_days: number;
  suggest_photos: number;
};
/** found: photos placed away from home; suggested: a busy stretch with no place; kept:
 *  touched by the user; dismissed: not a trip. */
export type TripKind = "found" | "suggested" | "kept" | "dismissed";
export type Trip = {
  id: number;
  /** First and last photo, Unix ms. */
  start: number;
  end: number;
  name: string | null;
  kind: TripKind;
  /** Its main places, for when it has no name. */
  label: string;
  /** Photos in its span, and of them the ones the filter selects. */
  photos: number;
  count: number;
  /** The photo shown for it. */
  cover: number | null;
};
export type TripList = { settings: TripSettings; home_guess: Home | null; trips: Trip[] };
export type TripEdit =
  | { op: "rename"; id: number; name: string | null }
  | { op: "keep"; id: number }
  | { op: "dismiss"; id: number }
  | { op: "forget"; id: number }
  | { op: "merge"; ids: number[] }
  | { op: "split"; id: number; at: number }
  | { op: "create"; start: number; end: number; name: string | null };
/** Every trip, counted under `filter` (its own trip aside). */
export const trips = (filter: Filter) => invoke<TripList>("trips", { filter });
/** Photos per day under `filter`: [local midnight in ms, count], in date order. */
export const timeline = (filter: Filter) => invoke<[number, number][]>("timeline", { filter });
/** The span of the shoot the photo at `row` is part of: no two photos more than `gapMs` apart. */
export const sessionAround = (row: number, gapMs: number) => invoke<TimeRange | null>("session_around", { row, gapMs });
/** A photo on a route: when and where it was taken. */
export type RoutePoint = { at: number; lat: number; lon: number; row: number };
/** The photos `filter` selects that have a position, in the order they were taken. */
export const route = (filter: Filter) => invoke<RoutePoint[]>("route", { filter });
export const setTripSettings = (settings: TripSettings) => invoke<void>("set_trip_settings", { settings });
/** Returns the trip to select afterwards, if any. */
export const editTrips = (edit: TripEdit) => invoke<number | null>("edit_trips", { edit });
export const photo = (row: number) => invoke<Photo | null>("photo", { row });
/** Hides photos from every view (or shows them again); returns the rows whose mark changed. */
export const setHidden = (rows: number[], hidden: boolean) => invoke<number[]>("set_hidden", { rows, hidden });
/** Of the photos the filter selects, those that are hidden. */
export const hiddenRows = (filter: Filter) => invoke<number[]>("hidden_rows", { filter });
/** Of these photos, the ones that are hidden (whether or not hidden photos are shown). */
/** Grades photos in an album (1–5; null takes the grade away): C1 Studio's own, never
 *  written. Returns each photo whose grade changed with the grade it had, for undo. */
export const setAlbumGrades = (album: string, grades: [number, number | null][]) =>
  invoke<[number, number | null][]>("set_album_grades", { album, grades });
/** Of the photos `filter` selects, how many are not graded in `album` and how many have
 *  each grade there: [none, 1, 2, 3, 4, 5]. */
export const albumGradeCounts = (filter: Filter, album: string) => invoke<number[]>("album_grade_counts", { filter, album });
/** These photos' grades in `album`, in order (null: not graded there). */
export const albumGrades = (album: string, rows: number[]) => invoke<(number | null)[]>("album_grades", { album, rows });
export const hiddenOf = (rows: number[]) => invoke<number[]>("hidden_of", { rows });
/** Moves photos to the app's trash, or restores them; returns the rows whose mark changed. */
export const setBinned = (rows: number[], binned: boolean) => invoke<number[]>("set_binned", { rows, binned });
/** Deletes the photos in the trash for good (only those at `rows`, if given). */
export const emptyBin = (rows?: number[]) => invoke<EmptyReport>("empty_bin", { rows: rows ?? null });
/** What the change log holds about a photo, newest first. */
/** `albums`: what the albums the entries name were called when last seen, by id. */
/** `history_off`: when History was off, oldest first. */
export const photoHistory = (row: number) =>
  invoke<{ events: LogEvent[]; albums: Record<string, string>; history_off: HistoryOff[] }>("photo_history", { row });
/** A page of the change log, newest first, in groups of one batch each. */
export const changeLogPage = (query: LogQuery) => invoke<LogPage>("change_log_page", { query });
/** What changed between two times (inclusive); `to` of null is now. */
export const historyCompare = (from: number, to: number | null) => invoke<Compare>("history_compare", { from, to });
/** Photos per import day under `filter`: [local midnight in ms, count], in date order. */
export const growth = (filter: Filter) => invoke<[number, number][]>("growth", { filter });
/** Entries logged per day, and when the log starts. */
export const logDays = () => invoke<LogDays>("log_days");
export const collections = () => invoke<Collection[]>("collections");
export const sync = () => invoke("sync");
/** Returns the ops that undo it. */
export const edit = (rows: number[], edit: Edit) => invoke<[number, Op][]>("edit", { rows, edit });
/** Pastes fields copied from `from` onto the photos at `rows`; `fill` only fills the
 *  fields they leave empty (keywords are added). Returns the ops that undo it. */
export const paste = (rows: number[], from: Photo, fields: CopyField[], fill = false) =>
  invoke<[number, Op][]>("paste", { rows, from, fields, fill });
/** Photos in view with a country but no ISO code, by country. */
export const missingCountryCodes = (filter: Filter) =>
  invoke<[string, number[]][]>("missing_country_codes", { filter });
/** Sets ISO codes on photos as one edit; returns the ops that undo it. */
export const setCountryCodes = (items: [number[], string][]) => invoke<[number, Op][]>("set_country_codes", { items });
/** Renames or joins a place: every photo at or under `from` moves to `to` (same depth);
 *  `code` sets the ISO code with a new country. Returns the ops that undo it. */
export const movePlace = (from: string, to: string, code: string | null) =>
  invoke<[number, Op][]>("move_place", { from, to, code });
export const editOps = (changes: [number, Op][]) => invoke<[number, Op][]>("edit_ops", { changes });
/** Every keyword path in the catalog with its use count. */
export const keywords = () => invoke<[string, number][]>("keywords");
/** Queues a keyword tree change; returns its number, for undo. */
export const remapKeywords = (request: RemapRequest) => invoke<number>("remap_keywords", { request });
export const undoRemap = (seq: number) => invoke<void>("undo_remap", { seq });
export const remaps = () => invoke<[number, string][]>("remaps");
/** One field over several photos: the value all of them share, how many different values
 *  they have, how many have none, and the most used values with their counts. */
export type Merged<T> = { same: T | null; values: number; empty: number; top: [T, number][] };
/** What the photos at `rows` have: keywords and albums with how many carry each, places with
 *  the photos that have each (most used first; those with no location share the empty
 *  place), and each editable field merged. */
export type Selection = {
  keywords: [string, number][];
  albums: [string, number][];
  places: [Photo["place"], number[]][];
  rating: Merged<number>;
  color: Merged<Color>;
  geo: Merged<[number, number]>;
  iptc: Record<CaptionField, Merged<string>>;
};
export const selectionSummary = (rows: number[]) => invoke<Selection>("selection_summary", { rows });
/** Queues an album change; returns its number (for undo) and the change as queued (for redo). */
export const changeCollection = (change: CollectionChange) =>
  invoke<[number, CollectionChange]>("change_collection", { change });
export const undoCollection = (seq: number) => invoke<void>("undo_collection", { seq });
export const look = (row: number) => invoke<LookView | null>("look", { row });
export const analysisState = () => invoke<AnalysisState>("analysis_state");
export const thumbsState = () => invoke<ThumbsState>("thumbs_state");
/** Makes a thumbnail for every photo without one, in the background ("thumbs" events). */
export const fillThumbnails = () => invoke<void>("fill_thumbnails");
/** Photos counted without a preview of the source's own ("no-preview" events); null until
 *  counted, or for a source that cannot tell. */
export const noPreviewCount = () => invoke<number | null>("no_preview_count");
/** Of the photos `filter` selects, those without a preview of the source's own. */
export const rowsWithoutPreview = (filter: Filter) => invoke<number[]>("rows_without_preview", { filter });
/** What `largeUrl(row)` last sent: the source's preview, or the original standing in for
 *  one it lacks or cannot read. Asked once the image has loaded. */
export type PreviewKind = "preview" | "original";
export const previewKind = (row: number) => invoke<PreviewKind>("preview_kind", { row });
/** Opens the events log (background work and what failed) in the system's text viewer. */
export const openLog = () => invoke<void>("open_log");

// Describing photos with a vision model (crates/c1ai, app/src-tauri/src/ai.rs).
/** What a run is for: describing photos, or locating them (the place alone, with clues). */
export type AiTask = "describe" | "locate";
export type AiLanguage = "en" | "pl" | "both";
/** The API with a key, Claude Code signed in with a Claude plan, Gemini through agy, or
 *  a small model run on this computer (keywords only, nothing sent anywhere). */
export type AiAccess = "api" | "plan" | "gemini" | "local";
/** What a description holds (crates/c1ai/src/prompt.rs, `Fields`). */
export type AiFields = {
  caption: boolean; headline: boolean; subject: boolean; keywords: boolean; keywords_new: boolean;
  rating: boolean; scores: boolean; place: boolean;
};
export type AiSettings = {
  access: AiAccess; model: string; language: AiLanguage; effort: "low" | "medium" | "high"; parallel: number;
  fields: AiFields;
  /** The user's own instructions; null: the default ones. */
  instructions: string | null;
  /** Lessons from the corrections in the review (or written by hand), after the instructions. */
  lessons: string | null;
  /** When the lessons last changed, Unix ms. */
  lessons_at: number | null;
  /** A place level guessed at least this likely (%) starts ticked where the photo has none. */
  place_tick: number;
  /** The Gemini model agy is asked for. */
  gemini_model: string;
  /** Gemini gets contact sheets of up to 36 photos rather than one photo per call. */
  sheets: boolean;
  /** The image sent of each photo, alone or on a sheet. */
  image: AiImage;
  /** Keywords not offered to the model, nor matched in its answers. */
  left_out: LeftOut;
  /** How photos are located. */
  locate: LocateSettings;
  /** The local model suggests a keyword it scores at least this (%, to a tenth) by itself, */
  local_threshold: number;
  /** ... or one with at least this share (%) of the say of the look-alike photos keyworded already. */
  local_share: number;
};
export type LocateSettings = {
  /** Photos with a position taken this many minutes either side are told of as clues. */
  window_minutes: number;
  /** A landmark's position at least this likely (%) and within PRECISE_KM starts ticked as precise. */
  precise: number;
  /** Photos taken one after another at one place go together, a call per scene ... */
  group: boolean;
  /** ... at most this many minutes apart, spanning at most this many, ... */
  group_gap_minutes: number;
  group_span_minutes: number;
  /** ... at most this many of a scene's photos sent. */
  group_max: number;
};
/** The source's thumbnail (for Capture One its render of the edits) or the preview. */
export type AiImage = "thumb" | "preview";
export type AiModel = { id: string; name: string; input: number; output: number };
/** Claude Code as a plan run would use it. */
export type AiPlan = { installed: boolean; loggedIn: boolean; authMethod: string | null; subscriptionType: string | null; error: string | null };
/** The local model's files, and how a download of them goes. */
export type AiLocal = {
  name: string; installed: boolean;
  /** The whole download, in bytes. */
  size: number;
  /** The folder it is kept in. */
  folder: string;
  downloading: boolean;
  /** Bytes there so far, while downloading. */
  done: number;
  /** Why the last download ended early. */
  error: string | null;
};
/** How far the local model has got with the photos keyworded by hand, which it learns from. */
export type AiLearn = {
  running: boolean;
  /** Photos looked at in this pass, of `total` it set out to. */
  done: number; total: number;
  /** Photos with no image to look at. */
  failed: number;
  /** Keyworded photos it has looked at, of `keyworded` in the library. */
  examples: number; keyworded: number;
  /** Why the last pass ended early. */
  error: string | null;
};
export type AiView = {
  settings: AiSettings;
  models: AiModel[];
  /** The key in use, masked, and where it comes from. */
  key: [string, "stored" | "environment"] | null;
  /** Only when the plan is chosen. */
  plan: AiPlan | null;
  /** With Gemini chosen: whether agy is installed. */
  gemini: boolean | null;
  /** Why agy's models could not be listed. */
  gemini_error: string | null;
  /** With the local model chosen: its files. */
  local: AiLocal | null;
  /** A run can start: a key, Claude Code signed in, agy there, or the local model downloaded. */
  ready: boolean;
  calls: number;
  /** US dollars spent in this library. */
  spent: number;
  default_instructions: string;
};
/** The prompt a run would send now. */
export type AiPrompt = { system: string; schema: unknown };
export type AiEstimate = {
  photos: number; skipped: number; cost: number; model: string; plan: boolean;
  /** Left out of a locating run: they have a position of their own. */
  positioned: number;
  /** Scenes of several photos a locating run sends together. */
  scenes: number;
  /** One per photo, or per contact sheet. */
  calls: number;
  via: "Claude" | "Gemini" | "Local";
};
export type DescribeState = {
  task: AiTask;
  running: boolean; done: number; total: number; failed: number;
  /** Of those done, the photos a locating run placed nowhere. */
  unplaced: number;
  /** Rows being described now. */
  working: number[];
  /** Unix ms. */
  started: number;
  cost: number; error: string | null;
  /** Photos go as contact sheets, a call each. */
  sheets: boolean;
  /** Calls made and to make: one per photo, or one per contact sheet. */
  calls_done: number; calls_total: number;
  /** The calls under way. */
  units: DescribeUnit[];
  /** What the run did, oldest first; kept after it ends. */
  log: DescribeLogLine[];
};
/** A call under way: one photo or a contact sheet. */
export type DescribeUnit = {
  /** From 1: a sheet's number. */
  call: number;
  rows: number[];
  sheet: boolean;
  /** Its image being made, sent and awaited, or about to be tried again. */
  phase: "preparing" | "waiting" | "retrying";
  /** Unix ms: when the phase began, and the call. */
  since: number; began: number;
  /** The try under way, from 1; 0 while preparing. */
  attempt: number;
  note: string | null;
};
export type DescribeLogLine = { at: number; call: number; ok: boolean; text: string };
export type Suggestion = {
  caption_en: string | null;
  caption_pl: string | null;
  headline: string | null;
  subject: string | null;
  /** Pipe paths the catalog has. */
  keywords: string[];
  /** The local model's score for each of `keywords`, 0..1, in their order; empty otherwise. */
  keyword_scores?: number[];
  /** For each of `keywords`, 0..1: the share of the say of the look-alike photos keyworded
   *  already (the local model); empty otherwise. */
  keyword_shares?: number[];
  /** Keywords the catalog lacks. */
  keywords_new: string[];
  rating: number | null;
  quality: number | null;
  composition: number | null;
  confidence: number;
  place: PlaceGuess | null;
  /** A locating run placed it nowhere: what the model said of why (null on older ones,
   *  which stored none; the backend always writes the field). */
  unplaced: Unplaced | null;
};
/** Why a locating run placed a photo nowhere: the model's reason (empty if it gave none)
 *  and the evidence it saw. */
export type Unplaced = { reason: string; clues: string[]; landmark: string | null };
/** A photo's place names. */
export type PlaceNames = Photo["place"];
/** A place level guessed, with the probability (0..1) that it is right. */
export type Guess = { name: string; p: number };
/** Where the model thinks the photo was taken, level by level, and a position. */
export type PlaceGuess = {
  country: Guess | null;
  state: Guess | null;
  city: Guess | null;
  location: Guess | null;
  /** Known when the gazetteer knows the country. */
  country_code: string | null;
  point: { lat: number; lon: number; p: number; radius_km: number } | null;
  /** A locating run's: what the position rests on most, the landmark recognised, the evidence. */
  basis?: "landmark" | "scene" | "context" | "region" | null;
  landmark?: string | null;
  clues?: string[];
  /** What keeps a level or the position empty or unsure, as the model said. */
  reason?: string | null;
};
export type SuggestionStatus = "Proposed" | "Accepted" | "Rejected";
export type SuggestionRow = {
  row: number;
  at: number;
  provider: string;
  model: string;
  suggestion: Suggestion;
  warnings: string[];
  cost: number;
  status: SuggestionStatus;
  /** What the model was told of the photo's whereabouts (a locating run's clues). */
  context?: string[];
  /** Photos located together share this. */
  group?: number | null;
  /** What the photo has now, for comparing. */
  current: {
    caption: string | null; headline: string | null; rating: number | null; keywords: string[];
    place: PlaceNames;
    /** It has a position: a guessed one is never given. */
    placed: boolean;
    /** ... only its place's (≈), which a located position may replace. */
    approx?: boolean;
  } | null;
};
/** What the review showed a photo to have: a field taken is set only while it still has it. */
export type Seen = { caption: string | null; headline: string | null; rating: number | null; place: PlaceNames };
/** What the user takes from a suggestion; fields left out are not touched. */
export type Accept = {
  row: number; keywords: string[]; caption?: string; headline?: string; rating?: number;
  /** The place levels taken. */
  place?: Partial<PlaceNames>;
  /** A position taken, given only to a photo with none (marked ≈ unless precise). */
  point?: [number, number];
  /** The position is taken as the photo's own, not ≈. */
  precise?: boolean;
  seen: Seen;
};
/** The ops that undo it, and the photos whose taken field changed since shown (left as is). */
export type Accepted = { undo: [number, Op][]; changed: number[] };
export const aiSettings = () => invoke<AiView>("ai_settings");
/** Settings > AI's ticks alone (%): cheap to read on every edit. */
export const aiThresholds = () => invoke<{ place_tick: number; precise: number }>("ai_thresholds");
export const setAiSettings = (settings: AiSettings) => invoke<AiView>("set_ai_settings", { settings });
/** Stores the key in the system keyring; an empty one removes it. */
export const setAiKey = (key: string) => invoke<AiView>("set_ai_key", { key });
/** Fetches the local model in the background ("model-download" events, an AiLocal each). */
export const aiModelDownload = () => invoke<AiLocal>("ai_model_download");
export const aiModelDownloadStop = () => invoke<AiLocal>("ai_model_download_stop");
/** Has the local model look at the keyworded photos in the background ("learn" events, an AiLearn each). */
export const aiLearn = () => invoke<AiLearn>("ai_learn");
export const aiLearnStop = () => invoke<void>("ai_learn_stop");
export const aiLearnState = () => invoke<AiLearn>("ai_learn_state");
export const aiPrompt = (task: AiTask = "describe") => invoke<AiPrompt>("ai_prompt", { task });
export const aiEstimate = (rows: number[], again: boolean, task: AiTask = "describe") =>
  invoke<AiEstimate>("ai_estimate", { rows, again, task });
/** Describes (or locates) the photos in the background ("describe" events, then "describe-done"). */
export const startDescribe = (rows: number[], again: boolean, task: AiTask = "describe") =>
  invoke<void>("start_describe", { rows, again, task });
export const stopDescribe = () => invoke<void>("stop_describe");
export const describeState = () => invoke<DescribeState>("describe_state");
export const suggestions = (status: SuggestionStatus | null, task: AiTask = "describe") =>
  invoke<SuggestionRow[]>("suggestions", { status, task });
/** Queues what was taken. */
export const acceptSuggestions = (picks: Accept[], task: AiTask = "describe") =>
  invoke<Accepted>("accept_suggestions", { picks, task });
export const setSuggestionStatus = (rows: number[], status: SuggestionStatus, task: AiTask = "describe") =>
  invoke<void>("set_suggestion_status", { rows, status, task });
/** What was taken from a suggestion accepted, as the card had it. */
export type Taken = {
  /** Pipe paths ticked, those the photo had included. */
  keywords: string[]; caption: string | null; headline: string | null; rating: number | null;
  /** The levels taken; null where none was. */
  place: PlaceNames;
  /** The guessed position was taken. */
  point: boolean;
  /** ... as the photo's own, not ≈. */
  precise?: boolean;
};
/** A suggestion accepted or rejected, kept until removed: what lessons are drawn from. */
export type Review = {
  seq: number;
  /** Its photo, while in the library. */
  row: number | null;
  at: number; key: string; model: string; prompt: number;
  /** A description's review, or a place found. */
  task?: AiTask;
  status: SuggestionStatus;
  suggestion: Suggestion;
  taken: Taken | null;
};
/** The reviews, newest first, and how many could not be read. */
export const aiReviews = () => invoke<{ reviews: Review[]; unreadable: number }>("ai_reviews");
export const deleteAiReviews = (seqs: number[]) => invoke<void>("delete_ai_reviews", { seqs });
/** Lessons proposed from the corrections, to replace those in use, and why; `cut` lessons
 *  past the limit were left out. */
export type Refined = { lessons: string; rationale: string; cut: number };
/** Asks Claude for lessons from corrections (a line each): those since the lessons in use
 *  were saved, those `earlier`, and the count accepted without one. */
export const refineLessons = (reviews: string[], earlier: string[], unchanged: number) =>
  invoke<Refined>("refine_lessons", { reviews, earlier, unchanged });

/** Thumbnails that failed to load try again: one may have been made for them since. */
let retries = 0;
export function retryBrokenImages() {
  retries++;
  for (const img of document.querySelectorAll<HTMLImageElement>("img[data-broken]")) {
    delete img.dataset.broken;
    img.src = img.src.replace(/[?#].*$/, "") + `?r=${retries}`;
  }
}
/** Marks images that fail to load, so they hide and can be tried again. */
export function watchBrokenImages(): () => void {
  const failed = (e: Event) => {
    if (e.target instanceof HTMLImageElement && e.target.src.startsWith(base)) e.target.dataset.broken = "";
  };
  const loaded = (e: Event) => {
    if (e.target instanceof HTMLImageElement) delete e.target.dataset.broken;
  };
  document.addEventListener("error", failed, true);
  document.addEventListener("load", loaded, true);
  return () => {
    document.removeEventListener("error", failed, true);
    document.removeEventListener("load", loaded, true);
  };
}
/** A copy of the catalog kept before writing to it. */
export type BackupInfo = { id: string; path: string; created_ms: number; size: number; note: string | null };
/** The backups, newest first, and whether the catalog can be written now (a restore needs it). */
export const backups = () => invoke<{ list: BackupInfo[]; status: WriteStatus; folder: boolean }>("backups");
/** Deletes a backup for good; the catalog is not touched. */
export const deleteBackup = (id: string) => invoke<void>("delete_backup", { id });
/** Opens the folder the backups are kept in, in the system's file manager. */
export const openBackupsFolder = () => invoke<void>("open_backups_folder");
/** Puts a backup back as the catalog; returns the backup of the catalog it replaced. */
export const restoreBackup = (id: string) => invoke<BackupInfo>("restore_backup", { id });
/** Queued album changes: number, what it does, the collection it is about. */
export const collectionChanges = () => invoke<[number, string, string][]>("collection_changes");
export const keywordUsers = (paths: string[]) => invoke<number>("keyword_users", { paths });
export const pending = () => invoke<PendingEdit[]>("pending");
export const discard = (keys: string[]) => invoke<void>("discard", { keys });
export const resolve = (keys: string[], keepMine: boolean) => invoke<void>("resolve", { keys, keepMine });
export const writePlan = () => invoke<WritePlan>("write_plan");
export type AutosaveState =
  | { state: "off" | "idle" | "pending" }
  | { state: "waiting"; by: string }
  | { state: "attention"; conflicts: number; blocked: number }
  | { state: "saved"; written: number; at: number }
  | { state: "failed"; error: string };
/** Whether autosave is on, and what it last reported. */
export const autosave = () => invoke<[boolean, AutosaveState]>("autosave");
export const setAutosave = (on: boolean) => invoke<void>("set_autosave", { on });
/** Whether the History tab is on for the open catalog (it is unless turned off). */
export const historyEnabled = () => invoke<boolean>("history_enabled");
/** Off, the change log stops keeping what changes replaced and nothing reads it as history. */
export const setHistory = (on: boolean) => invoke<void>("set_history", { on });
/** Why the catalog's settings file could not be read when it was opened, if it could not. */
export const settingsProblem = () => invoke<string | null>("settings_problem");
export type WriteReport = { written: number; backup: string | null; warnings: string[] };
export const writeApply = () => invoke<WriteReport>("write_apply");

// WebView2 on Windows reaches custom protocols as http://<scheme>.localhost.
const base = isWindows ? "http://c1img.localhost" : "c1img://localhost";
export const thumbUrl = (row: number) => `${base}/thumb/${row}`;
/** A small picture of a final file a plan named, by its tag (the same for the same file). */
export const finalThumbUrl = (tag: string) => `${base}/final/${tag}`;
/** The source's own large preview, or a 404 without one: for grid tiles, which must not
 *  decode originals. */
export const previewUrl = (row: number) => `${base}/preview/${row}`;
/** The preview, else the original standing in for it (scaled, without the edits): for the
 *  viewer and Compare. `previewKind` says which was sent. */
export const largeUrl = (row: number) => `${base}/large/${row}`;
/** The contact sheet an AI run (started at `run`, Unix ms) sent in call `call`, while kept. */
export const sheetUrl = (run: number, call: number) => `${base}/sheet/${run}/${call}`;

/** Where the analysis draws the lines between classes (shares are 0..1). */
/** The colour names the analysis measures, in the order of `hue_stats` (`c1analysis::HUES`). */
export const HUE_NAMES = ["brown", "red", "orange", "yellow", "green", "teal", "blue", "purple", "pink"] as const;
/** What makes a photo a colour: covering a share of it, or a vivid patch of it. */
export type ColourMode = "Covers" | "Patch";
export type ClassSettings = {
  mono_chroma: number;
  mono_spread: number;
  colour_share: number;
  colour_floor: number;
  colour_mode: ColourMode;
  patch_share: number;
  patch_chroma: number;
  dark_below: number;
  bright_above: number;
  clipped_share: number;
  blocked_share: number;
  flat_below: number;
  soft_below: number;
  blurry_below: number;
  square_ratio: number;
  panorama_ratio: number;
  duplicate_bits: number;
  series_bits: number;
  series_gap_ms: number;
  series_min: number;
};
/** What some settings would give: `<dimension>|<class>` → photos, and photos in groups. */
export type ClassPreview = {
  measured: number;
  counts: Record<string, number>;
  duplicates: number;
  series: number;
};
export const classSettings = () => invoke<ClassSettings>("class_settings");
export const defaultClassSettings = () => invoke<ClassSettings>("default_class_settings");
/** Classes the measured photos again; returns the settings kept (brought into range). */
export const setClassSettings = (settings: ClassSettings) =>
  invoke<ClassSettings>("set_class_settings", { settings });
export const previewClasses = (settings: ClassSettings) =>
  invoke<ClassPreview>("preview_classes", { settings });

// Projects (books, exhibitions, photo stories): crates/c1projects, kept by
// crates/c1index/src/projects.rs. Not Capture One's own projects, which are albums. Each
// version is a document changed by batches of ops; every position is "after an id".

export type ProjectId = string;
export type VersionId = string;
export type SectionId = string;
export type SlotId = string;
/** A photo by key, with the name it had when it was added. */
export type ProjectPhotoRef = { key: string; name: string };
export type PoolEntry = { photo: ProjectPhotoRef; note: string };
/** "unknown": a kind only a newer build knows (the document is then read-only). */
export type PlaceholderKind = "wanted" | "blank_page" | "pause" | "unknown";
/** A photo's `stack` holds it and its alternates (never empty); `chosen` is the one shown. */
export type SlotKind =
  | { type: "photo"; stack: string[]; chosen: string }
  | { type: "placeholder"; kind: PlaceholderKind; label: string }
  | { type: "text"; text: string }
  | { type: "unknown" };
export type Slot = { id: SlotId; kind: SlotKind; note: string };
export type Section = { id: SectionId; title: string; note: string; slots: Slot[] };
/** One version: its candidate photos (every photo of a slot is among them) and their order. */
export type ProjectDoc = { schema: number; pool: PoolEntry[]; sequence: { sections: Section[] } };
/** Changes to a document. `after: null` (or left out) is the start of the section or sequence.
 *  New ids (sections, slots, unstacked slots) are made here, never left empty. `move_slots`
 *  with `after` among the slots moved goes after the nearest slot before it that stays. */
export type ProjectOp =
  | { op: "add_photos"; photos: ProjectPhotoRef[] }
  | { op: "remove_photos"; keys: string[] }
  | { op: "note_photo"; key: string; note: string }
  | { op: "add_section"; id: SectionId; title: string; after?: SectionId | null }
  | { op: "rename_section"; id: SectionId; title: string }
  | { op: "note_section"; id: SectionId; note: string }
  | { op: "move_section"; id: SectionId; after?: SectionId | null }
  | { op: "remove_section"; id: SectionId }
  | { op: "insert_slots"; section: SectionId; after?: SlotId | null; slots: Slot[] }
  | { op: "move_slots"; ids: SlotId[]; section: SectionId; after?: SlotId | null }
  | { op: "remove_slots"; ids: SlotId[] }
  | { op: "note_slot"; id: SlotId; note: string }
  | { op: "set_kind"; id: SlotId; kind: SlotKind }
  | { op: "stack"; into: SlotId; from: SlotId[] }
  | { op: "unstack"; id: SlotId; new: SlotId[] }
  | { op: "add_alternate"; id: SlotId; key: string }
  | { op: "remove_alternate"; id: SlotId; key: string }
  | { op: "choose"; id: SlotId; key: string };
/** "unknown": a status only a newer build knows (shown, never sent). */
export type VersionStatus = "draft" | "review" | "final" | "unknown";
export type VersionMeta = {
  name: string;
  status: VersionStatus;
  note: string;
  /** The version and revision it was forked from. */
  from: [VersionId, number] | null;
  /** The name of the version it was forked from, kept once that one was deleted. */
  from_name?: string | null;
  /** Whether changes made to another version's pool "for every version" reach this one. */
  receives_pool_updates: boolean;
  /** The album it was last exported to, one per source (catalog). */
  exports?: AlbumExport[];
};
/** The album a version was exported to. `album`: its id (`new:…` while made here and not yet
 *  found again under the source's own); `path` as it was then; `at` Unix ms. */
export type AlbumExport = { source: string; album: string; path: string; at: number };
/** Where new candidates go by default: this version only, or every version taking pool updates. */
export type PoolScope = "this" | "all";
/** The versions a change to one version's pool reaches, besides that version. */
export type Scope = "this" | "all" | { some: VersionId[] };
/** Where a chapter starts in pairs: on a spread of its own (the default), or right after the
 *  one before. A later build may add more (a right-hand page). */
export type ChapterStart = "new_spread" | "continuous";
/** Which page of the first spread the sequence starts on, in pairs: right (the default, as
 *  a book opens), or left. */
export type FirstPage = "right" | "left";
export type Project = {
  schema: number;
  id: ProjectId;
  meta: { name: string; note: string; pool_scope: PoolScope; chapter_start?: ChapterStart; first_page?: FirstPage };
  /** Unix ms. */
  created: number;
  modified: number;
  versions: { id: VersionId; meta: VersionMeta }[];
  /** The version the project opens on. */
  current: VersionId;
};
/** A version's document at its head. `read_only`: why this build cannot change it. */
export type DocView = {
  project: ProjectId;
  version: VersionId;
  rev: number;
  doc: ProjectDoc;
  read_only: string | null;
  can_undo: boolean;
  can_redo: boolean;
};
/** Only the fields given change. */
export type ProjectUpdate = {
  name?: string;
  note?: string;
  current?: VersionId;
  version?: { id: VersionId; name?: string; status?: VersionStatus; note?: string; receives_pool_updates?: boolean };
  pool_scope?: PoolScope;
  chapter_start?: ChapterStart;
  first_page?: FirstPage;
};
export type PhotoState = "Ok" | "Missing" | "Trashed" | "Binned" | "Hidden" | "Offline";
/** A project's photo as the library has it; `row` (for the thumbnail) and `name` are null when missing. */
export type ProjectPhoto = { key: string; row: number | null; name: string | null; state: PhotoState };
/** What one version took of a change to the pool: `kept`, photos it was asked to take out and
 *  kept as its sequence uses them; `conflicts`, photos whose note it kept as it differs. */
export type PoolOutcome = { version: VersionId; changed: boolean; kept: string[]; conflicts: string[]; error: string | null };
/** A change to the pool made: the version it was made in now, and every version's outcome (it first). */
export type PoolEdited = { view: DocView; versions: PoolOutcome[] };
/** How a photo is used across a project's versions; no uses: used by none. */
export type PhotoUsage = { key: string; uses: [VersionId, "chosen" | "alternate"][] };
/** Where grid rows go in the sequence: after a slot of a section, or onto a photo slot as its alternates. */
export type RowsPlace = { section: SectionId; after: SlotId | null; onto?: SlotId };

/** Every project, the one changed last first. */
export const projectList = () => invoke<Project[]>("project_list");
export const projectCreate = (name: string) => invoke<Project>("project_create", { name });
export const projectUpdate = (id: ProjectId, update: ProjectUpdate) =>
  invoke<Project>("project_update", { id, update });
export const projectDelete = (id: ProjectId) => invoke<void>("project_delete", { id });
export const projectGet = (id: ProjectId) => invoke<Project>("project_get", { id });
export const projectDoc = (version: VersionId) => invoke<DocView>("project_doc", { version });
/** One revision. Batches of one kind (`coalesce`: "note", "drag") on the same slots, sections
 *  or photos, each within 2 s of the last, join into one: the backend adds the ids they act on to
 *  the key, so notes on two slots stay two steps. A batch that fails changes nothing; an op
 *  or field the backend does not know is an error. */
export const projectEdit = (version: VersionId, ops: ProjectOp[], label: string, coalesce?: string) =>
  invoke<DocView>("project_edit", { version, ops, label, coalesce: coalesce ?? null });
export const projectUndo = (version: VersionId) => invoke<DocView>("project_undo", { version });
export const projectRedo = (version: VersionId) => invoke<DocView>("project_redo", { version });
/** What became of these photos (missing, trashed, hidden, …), in the same order. */
export const projectPhotos = (keys: string[]) => invoke<ProjectPhoto[]>("project_photos", { keys });
/** Adds grid rows to the pool and, with `to`, each in a slot of its own to the sequence
 *  after `to.after` (at the section's start for null), or onto `to.onto` as alternates. The
 *  pools of the other versions `scope` reaches (the project's default for none) take them too. */
export const projectAddRows = (version: VersionId, rows: number[], to?: RowsPlace | null, scope?: Scope) =>
  invoke<PoolEdited>("project_add_rows", { version, rows, to: to ?? null, scope: scope ?? null });
/** Pool ops (add, remove, note) made in `version` and spread by `scope`: a photo a version's
 *  sequence uses stays in its pool; a note that differs from this version's before is left,
 *  unless `overwrite`. */
export const projectPoolEdit = (version: VersionId, scope: Scope, ops: ProjectOp[], label: string, overwrite = false) =>
  invoke<PoolEdited>("project_pool_edit", { version, scope, ops, label, overwrite });
/** A new version, a copy of `version` as it is now, or as it was at the revision `rev` ("Branch
 *  from here"), with the same slot ids; the project opens on it. */
export const projectFork = (version: VersionId, name: string, rev?: number) =>
  invoke<Forked>("project_fork", { version, name, rev: rev ?? null });
/** How each photo pooled in any version of the project is used across its versions. */
export const projectUsage = (id: ProjectId) => invoke<PhotoUsage[]>("project_usage", { id });

/** A new version made of another: the project, now opening on it. */
export type Forked = { project: Project; version: VersionId };
/** A revision as a version's history lists it. `parent`: the one it was made on (null for 0). */
export type RevisionInfo = {
  rev: number;
  parent: number | null;
  at: number;
  /** When its first batch was made (`at` for one batch). */
  begun: number;
  label: string;
  name: string | null;
  ops: number;
  /** On the head's path: the head, or a revision undo reaches. */
  on_path: boolean;
  /** The revision it restored, for a restore. */
  restored: number | null;
};
/** Which revisions `projectHistory` reads: after `after`, before `before`, the newest
 *  `newest` of them, the named ones only. Every one when left out. */
export type HistoryPage = { after?: number | null; before?: number | null; newest?: number | null; named?: boolean };
/** Where a version's history stands: the revision shown, the newest, and those undone (the next to redo last). */
export type Head = { rev: number; last: number; redo: number[] };
/** Revisions of a version, oldest first, and its head. */
export type HistoryView = { head: Head; revisions: RevisionInfo[] };
/** One thing version B has that version A has not. `a` names a slot or chapter of A, `b` one of B;
 *  `section` and `after` (a slot of A, the start for null) say where an added or moved slot goes. */
export type VersionChange =
  | { kind: "added"; b: SlotId; section: SectionId; after: SlotId | null }
  | { kind: "removed"; a: SlotId }
  | { kind: "moved"; a: SlotId; b: SlotId; section: SectionId; after: SlotId | null }
  | { kind: "chosen" | "alternates" | "note" | "content"; a: SlotId; b: SlotId }
  | { kind: "section_added"; b: SectionId; after: SectionId | null }
  | { kind: "section_removed"; a: SectionId }
  | { kind: "section_moved"; a: SectionId; b: SectionId; after: SectionId | null }
  | { kind: "section_renamed" | "section_noted"; a: SectionId; b: SectionId };
/** A change with the key it is picked by. */
export type ChangeEntry = VersionChange & { key: string };
/** Two versions at their heads and what B has that A has not; slots matched by id (forked
 *  from one another) or, when they share none, by photo. */
export type Comparison = {
  a: DocView;
  b: DocView;
  /** Where A and B stood when compared: a pick from this comparison names them. */
  heads: [ComparedAt, ComparedAt];
  matching: "ids" | "photos";
  changes: ChangeEntry[];
};
/** Where a version stood when compared: its head revision, and a stamp of what it held (an
 *  edit joined to the head revision keeps its number, not its stamp). */
export type ComparedAt = { version: VersionId; rev: number; stamp: string };
/** What `projectCherryPick` fails with when a version changed since the comparison. */
export const CHANGED_SINCE = "the versions changed since they were compared: compare them again";

/** A new version with alternates promoted: a copy of `version` in which each slot picked shows
 *  the photo picked, as its first revision. The project opens on it. */
export const projectPromote = (version: VersionId, name: string, picks: { slot: SlotId; key: string }[]) =>
  invoke<Forked>("project_promote", { version, name, picks });
/** Deletes a version and its history; a project keeps one version at least. */
export const projectDeleteVersion = (version: VersionId) => invoke<Project>("project_delete_version", { version });
/** The revisions `page` asks for (every one for none), read from the newest end. */
export const projectHistory = (version: VersionId, page?: HistoryPage) => invoke<HistoryView>("project_history", { version, page: page ?? null });
/** Makes the version as it was at `rev` the one shown, as a new revision called `label` on
 *  its head: nothing is deleted, and one undo goes back. Nothing is made (the revision stays)
 *  when it is like that already. */
export const projectRestore = (version: VersionId, rev: number, label: string) => invoke<DocView>("project_restore", { version, rev, label });

/** What changed between two states of a sequence, counted; the pool's photos last. */
export type TimelineSummary = {
  moved: number;
  added: number;
  removed: number;
  chosen: number;
  alternates: number;
  notes: number;
  texts: number;
  chapters_added: number;
  chapters_removed: number;
  chapters_moved: number;
  chapters_renamed: number;
  chapter_notes: number;
  pool_added: number;
  pool_removed: number;
};
/** A session of work: revisions `first`..`last`, the times of those on the head's path
 *  (`edits` of them), the state it found (`start`) and left (`end`), the name of `end` (a
 *  checkpoint), what it changed net, and its `undone` revisions off the path. */
export type TimelineSession = {
  first: number;
  last: number;
  begun: number;
  ended: number;
  edits: number;
  start: number | null;
  end: number | null;
  name: string | null;
  /** None: no edit of it on the path, or it cannot be read here (`unreadable`). */
  summary: TimelineSummary | null;
  /** Why what it changed cannot be said here (a change only a newer build knows). */
  unreadable: string | null;
  undone: number;
  /** The label of its last restore on the head's path. */
  restored: string | null;
};
/** Which edits of a session `projectSessionRevisions` reads: `first`..`last`, on the head's
 *  path from `end` down, the newest below `before`. */
export type SessionRange = { first: number; last: number; end: number | null; before?: number | null };
/** Edits of a session, oldest first; `more`: older ones are left, below that revision. */
export type SessionRevisions = { first: number; revisions: RevisionInfo[]; more: number | null };
/** The version another was forked from: `name` kept once it was deleted. */
export type TimelineOrigin = { version: VersionId; rev: number; name: string; deleted: boolean; at: number | null };
/** Where the next page of sessions starts. */
export type TimelineMore = { before: number; path: number | null };
/** A page of a version's History: sessions newest first, revision 0 once reached. */
export type TimelinePage = {
  head: Head;
  /** The head revision itself. */
  now: RevisionInfo | null;
  sessions: TimelineSession[];
  made: { at: number; label: string; name: string | null; from: TimelineOrigin | null } | null;
  more: TimelineMore | null;
};
/** Which sessions `projectTimeline` reads: older than `before` (with `path` from `more`), how
 *  many, and the pause that ends a session (ms). */
export type TimelineQuery = { before?: number | null; path?: number | null; sessions?: number; gap_ms?: number };
/** The sequence at a revision at a glance: its first photos (`keys`, as the library has them
 *  in `shown`), how many slots and photo slots. */
export type Glanced = { rev: number; slots: number; photos: number; keys: string[]; unreadable: string | null; shown: ProjectPhoto[] };
/** A version as a card. */
export type VersionCard = {
  id: VersionId;
  name: string;
  status: VersionStatus;
  receives_pool_updates: boolean;
  from: TimelineOrigin | null;
  made: number;
  edited: number;
  head: number;
  revisions: number;
  read_only: string | null;
  glance: { rev: number; slots: number; photos: number; keys: string[]; unreadable: string | null };
  shown: ProjectPhoto[];
};
/** A revision of a version for `projectCompareAt`: its head for none. */
export type At = { version: VersionId; rev?: number | null };

/** A page of a version's sessions of work. */
export const projectTimeline = (version: VersionId, query?: TimelineQuery) => invoke<TimelinePage>("project_timeline", { version, query: query ?? null });
/** The sequence at up to 8 revisions, at a glance (its first `tiles` photos). */
export const projectGlances = (version: VersionId, revs: number[], tiles: number) => invoke<Glanced[]>("project_glances", { version, revs, tiles });
/** The edits of sessions, at most `limit` of each (200 for none). */
export const projectSessionRevisions = (version: VersionId, ranges: SessionRange[], limit?: number) =>
  invoke<SessionRevisions[]>("project_session_revisions", { version, ranges, limit: limit ?? null });
/** Two states (a version at a revision, or at its head) and what `b` has that `a` has not. */
export const projectCompareAt = (a: At, b: At) => invoke<Comparison>("project_compare_at", { a, b });
/** Every version of a project as a card, with its first `tiles` photos. */
export const projectVersionCards = (id: ProjectId, tiles: number) => invoke<VersionCard[]>("project_version_cards", { id, tiles });
/** Names a revision (null or blank takes the name off); not undone. Answers with that
 *  revision as listed now, and the head. */
export const projectNameRevision = (version: VersionId, rev: number, name: string | null) =>
  invoke<HistoryView>("project_name_revision", { version, rev, name });
/** What version `b` has that `a` has not. */
export const projectCompare = (a: VersionId, b: VersionId) => invoke<Comparison>("project_compare", { a, b });
/** Makes the changes `keys` of `source` in `target`, as one revision (one undo). `source` is a
 *  version at its head, or as it was at a past revision (`rev`; of `target` too). `seen`: the
 *  comparison's `heads`; an error (`CHANGED_SINCE`) when a head compared changed since.
 *  `label` names the revision ("Bring N changes from …" for none). */
export const projectCherryPick = (target: VersionId, source: At, seen: [ComparedAt, ComparedAt], keys: string[], label?: string) =>
  invoke<DocView>("project_cherry_pick", { target, source, seen, keys, label: label ?? null });

/** Where a version is exported to: a new album (at the top level for no parent, or in a
 *  group or Capture One project), or an album there already. */
export type AlbumTarget = { kind: "new"; name: string; parent: string | null } | { kind: "album"; id: string };
/** A photo an export names; `row` null when the library no longer has it. */
export type PlanPhoto = { key: string; row: number | null; name: string };
/** What exporting a version as an album would do. `album` null for a new one, or when nothing
 *  is picked yet; `order`: the photos the album holds afterwards, in the version's order;
 *  `remove`: members not in the version (taken out only if the user agrees, else after);
 *  `skipped`: photos left out and why; `shared`: pairs of variants of one image, which share a
 *  place; `notes`: photos whose slot's note differs from their caption (written as captions if asked). */
export type AlbumPlan = {
  album: string | null;
  path: string;
  new: boolean;
  remembered: { id: string | null; path: string; at: number } | null;
  order: PlanPhoto[];
  add: PlanPhoto[];
  remove: PlanPhoto[];
  kept: number;
  skipped: { photo: PlanPhoto; why: PhotoState }[];
  shared: [string, string][];
  notes: number;
  /** Of `notes`, photos with a caption of their own that it would replace. */
  notes_replace: number;
  /** Photos whose slot's note is their caption already. */
  notes_same: number;
};
/** What an export queued; written with the other queued edits. */
export type AlbumQueued = { album: string; path: string; added: number; removed: number; ordered: number; captions: number };
/** What exporting `version` to `target` would do; no target: to the album it was exported to last. */
export const projectAlbumPlan = (version: VersionId, target: AlbumTarget | null) =>
  invoke<AlbumPlan>("project_album_plan", { version, target });
/** Queues the export, all or nothing: album made or picked, photos in, those `remove` names (the
 *  plan's `remove` keys, as confirmed; null: none) out, the order, and with `captions` the slots'
 *  notes as captions. Refused when the album changed since the plan. */
export const projectAlbumQueue = (version: VersionId, target: AlbumTarget, remove: string[] | null, captions: boolean) =>
  invoke<AlbumQueued>("project_album_queue", { version, target, remove, captions });

// Editions of a project (books; exhibitions later): crates/c1projects/src/edition.rs and
// book.rs, kept by crates/c1index/src/projects/editions.rs. An edition lays out one version;
// only spreads the user changed are kept (pinned), the rest is laid out from the sequence
// each time. Rects are fractions of a page: x 0..2 across both pages, y 0..1 down.

export type EditionId = string;
export type SpreadId = string;
export type FrameId = string;
/** Sizes in mm. The left page has the outer margin on its left. */
export type BookFormat = {
  width: number;
  height: number;
  bleed: number;
  margins: { outer: number; inner: number; top: number; bottom: number };
};
/** "spread": across both pages (on both sides). "unknown": one only a newer build knows. */
export type BookTemplate =
  | "blank"
  | "full"
  | "margin"
  | "whole"
  | "window"
  | "two_tall"
  | "two_wide"
  | "three_wide"
  | "four_column"
  | "four"
  | "text"
  | "spread"
  | "unknown";
export type BookRect = { x: number; y: number; w: number; h: number };
/** What a frame shows: a slot (photo, placeholder, text), a section's title, words of the
 *  edition's own, or a photo's caption (a caption frame, linked to its slot). */
export type FrameContent =
  | { type: "empty" }
  | { type: "slot"; slot: SlotId }
  | { type: "section"; section: SectionId }
  /** `added`: put on its page with Add text (the Added kind of Text styles). */
  | { type: "text"; text: string; added?: boolean }
  | { type: "caption"; slot: SlotId }
  /** The words of a text page of the book's own (`Edition.layout.inserts`). */
  | { type: "insert"; insert: InsertId }
  | { type: "unknown" };
/** A photo in its frame: zoom (1 covers the frame) and the photo point at the frame's
 *  centre. See lib/bookCrop.ts; the same numbers as `c1projects::crop`. */
export type BookCrop = { zoom: number; cx: number; cy: number };
/** How a book opened its chapters before Chapter start (0.12): read only while the book has
 *  not set its `chapter_start`. */
export type ChapterPages = "title_and_photo" | "title_only" | "none" | "unknown";
/** A book's Chapter start: no title page (the chapter runs on), the title on a page where it
 *  comes, or a title spread (a new spread, the title on its left page, the first photo full
 *  facing it; an automatic blank before when needed). Untitled chapters never get a title page. */
export type ChapterOpening = "continue" | "title_page" | "title_spread" | "unknown";
/** How a book lays its photos on spreads (its Pairs): facing pages (what a book from before
 *  the setting lays out), or one photo to a spread, on its right page. */
export type Pairing = "facing" | "one_per_spread" | "unknown";
/** How a book's leaves are held together (its Binding): sheets folded into one another and
 *  stapled (four pages each), or single leaves glued (two each). */
export type Fastening = "stapled" | "glued" | "unknown";
/** What a new book starts as. */
export type NewBook = { format: BookFormat; fastening: Exclude<Fastening, "unknown">; cover: boolean };
/** What a page of a cover shows. */
export type CoverLayout = "photo_title" | "around" | "full" | "whole" | "title" | "blank" | "unknown";
export type CoverKey = "front" | "inside_front" | "inside_back" | "back";
/** A page of a cover as set. No `photo`: the book's first (the last, at the back). No
 *  `text`: the book's name on the front, nothing elsewhere. */
export type CoverPage = { layout: CoverLayout; photo?: string; crop?: { key: string; crop: BookCrop }; text?: string; style: TextStyle; at?: BookRect; more?: CoverText[] };
/** A text added to a page of a cover; places are in fractions of the page. */
export type CoverText = { text: string; at: BookRect; style: TextStyle };
export type LaidCoverText = { rect: BookRect; text: string | null; look: Look; placed: boolean };
export type BookCover = Record<CoverKey, CoverPage>;
/** A page of a cover as laid out: its places are a spread's (`text.text` null: the book's name). */
export type LaidCoverPage = {
  layout: CoverLayout;
  photo: { rect: BookRect; key: string | null; crop: BookCrop | null } | null;
  text: LaidCoverText | null;
  more: LaidCoverText[];
  /** The look a text added to it starts with. */
  added: Look;
};
/** Which captions a book shows: Capture One's unless typed, only those typed, none. */
export type CaptionMode = "from_c1" | "typed" | "none" | "unknown";
/** How large a text is set: points, or as large as fits its frame. */
export type TextSize = number | "auto" | "unknown";
export type TextAlign = "start" | "centre" | "end" | "justify" | "unknown";
export type TextVAlign = "top" | "middle" | "bottom" | "unknown";
/** What a book sets of a text's look; what is left out is the book window's. */
export type TextStyle = {
  font?: string;
  size?: TextSize;
  /** #rrggbb */
  colour?: string;
  align?: TextAlign;
  valign?: TextVAlign;
  /** The line's height, in sizes of the font. */
  leading?: number;
  /** 100 (thin) to 900 (black); 400 regular, 700 bold. */
  weight?: number;
  italic?: boolean;
  /** Room added between letters, in thousandths of the size. */
  tracking?: number;
  case?: TextCase;
  /** A box behind the words, `#rrggbbaa`. */
  back?: string;
};
/** As typed, or in capitals. */
export type TextCase = "as_typed" | "upper" | "unknown";
/** A kind of text: its look, and its default box in fractions of the page's margin box. */
export type TextKind = { style: TextStyle; frame?: BookRect };
/** Captions: their look, their frame's height and gap below the photo (fractions of the page's height). */
export type CaptionKind = { style: TextStyle; height?: number; gap?: number };
/** A book's Text styles. */
export type TextStyles = { title: TextKind; text: TextKind; caption: CaptionKind; added: TextKind; folio: TextStyle };
export type FolioSkip = "full_bleed" | "title_page" | "blank" | "unknown";
/** Which pages show their numbers. */
export type Folios = {
  show: boolean;
  not_on: FolioSkip[];
  /** The number the book's first page carries; left out: 1. */
  start?: number;
  /** Left out: at the foot. */
  at?: FolioAt;
};
export type FolioAt = "bottom" | "top" | "unknown";
/** A text's look with every value set; `pt`: the size it is set in. `font` null: the book window's serif. */
export type Look = {
  font: string | null; size: TextSize; pt: number; colour: string; align: TextAlign; valign: TextVAlign; leading: number;
  weight: number; italic: boolean; tracking: number; case: TextCase;
  back: string | null;
};
/** Which text a look of its own is for: named by what it is, so it follows the text. */
export type TextOf =
  | { type: "caption"; slot: SlotId }
  | { type: "section"; section: SectionId }
  | { type: "slot"; slot: SlotId }
  | { type: "insert"; insert: InsertId }
  | { type: "frame"; spread: SpreadId; frame: FrameId }
  | { type: "unknown" };
/** One text's own look over its kind's, and whether the book hides it. */
export type TextOwn = { of: TextOf; style: TextStyle; hidden?: boolean };
export type TextBoxes = { title: BookRect; text: BookRect; added: BookRect; caption: { h: number; gap: number } };
export type Looks = { title: Look; text: Look; caption: Look; added: Look; folio: Look };
/** The font families on this machine. */
/** What kind of face a font family is. */
export type FontKind = "serif" | "sans" | "script" | "display" | "mono" | "other";
/** A font family of this machine: its kind, the weights it has faces for, whether it has an italic. */
export type FontFamily = { name: string; kind: FontKind; weights: number[]; italic: boolean };
export const fonts = () => invoke<FontFamily[]>("fonts");
/** A book's Default layout: the layout of its photo pages that have none of their own.
 *  "rhythm": a book from before page layouts, laid out as it was (spread by spread, on the
 *  rhythm of templates); new books start on "whole"; "varied_by_shape" goes by
 *  the photo's shape too; "varied" (books already on it) gives Margin, Window, Margin, Full
 *  in turn. */
export type PageDefault = "whole" | "margin" | "full" | "window" | "varied_by_shape" | "varied" | "rhythm" | "unknown";
/** A page's layout of its own (and the words of a text layout). */
export type PageLayout = { template: BookTemplate; text: string };
export type InsertId = string;
/** Before or after the slot something is anchored to. */
export type Place = "before" | "after";
/** A page of the book's own (blank or text), or a break: the next page starts on a new spread. */
export type InsertKind = "blank" | "text" | "break" | "unknown";
/** A page or break of the book's own, anchored before or after a slot of the story. */
export type BookInsert = { id: InsertId; kind: InsertKind; anchor: SlotId; place: Place; text: string };
/** What a page of the book's own is put next to: a slot's page, another page of its own, or a
 *  chapter's title page. */
export type Near =
  | { type: "slot"; slot: SlotId }
  | { type: "insert"; insert: InsertId }
  | { type: "chapter"; section: SectionId };
/** A way an edition differs from its story. `moved` and `left_out` can go to the story
 *  (Apply to story); every one can be dropped (Follow story). */
export type StoryChange =
  | { type: "moved"; slot: SlotId; anchor: SlotId; place: Place }
  | { type: "left_out"; slot: SlotId }
  | { type: "insert"; insert: InsertId; kind: InsertKind; anchor: SlotId; place: Place }
  | { type: "chapter_page"; section: SectionId }
  /** The layout of its own of a page that holds no photo, by the page number it is kept by (`PageInfo.key`). */
  | { type: "page_layout"; page: number; template: BookTemplate }
  /** The layout of its own of the photo page `slot` leads. */
  | { type: "slot_layout"; slot: SlotId; template: BookTemplate };
/** A spread the user changed, as the edition keeps it. */
export type BookSpread = {
  id: SpreadId;
  template: [BookTemplate, BookTemplate];
  review: boolean;
  after: SlotId | null;
  slots: SlotId[];
  frames: { id: FrameId; rect: BookRect; content: FrameContent }[];
  /** The chapter it opened when pinned: its title page stays off once taken off. */
  opens: SectionId | null;
  /** The book's own pages on it. */
  inserts?: InsertId[];
};
export type Edition = {
  schema: number;
  version: VersionId;
  /** The alternate a slot shows in this edition, where not the version's. */
  chosen: Record<SlotId, string>;
  /** A slot's caption of this edition's own (else the catalog's). */
  captions: Record<SlotId, string>;
  /** A slot's crop, for the photo it was set for. */
  crops: Record<SlotId, { key: string; crop: BookCrop }>;
  /** The story's slots this edition leaves out. */
  left_out?: SlotId[];
  /** Slots this edition puts elsewhere than the story, each right before or after its anchor. */
  moves?: { slot: SlotId; anchor: SlotId; place: Place }[];
  layout:
    | {
        type: "book";
        format: BookFormat;
        rhythm: [BookTemplate, BookTemplate][];
        spreads: BookSpread[];
        chapter_pages: ChapterPages;
        /** Chapters whose title page is taken out of this book. */
        untitled: SectionId[];
        /** Its pages and breaks of its own. */
        inserts?: BookInsert[];
        cover?: BookCover;
        /** null: a book from before the setting (see `BookLayout.chapter_start` for what it shows). */
        chapter_start?: ChapterOpening | null;
        first_page?: FirstPage | null;
        /** null: a book from before the setting (facing pages). */
        pairing?: Pairing | null;
        captions?: CaptionMode;
        /** null: a book from before page layouts (its rhythm). */
        default_layout?: PageDefault | null;
        /** The own layouts of its pages that hold no photo (text, blank), by page number (as text: JSON's keys). */
        pages?: Record<string, PageLayout>;
        /** The own layouts of its photo pages, by the slot that leads the page. */
        slots?: Record<SlotId, PageLayout>;
        styles?: TextStyles;
        /** null: a book from before the setting (a number on every page). */
        folios?: Folios | null;
      }
    | ({ type: "walls" } & Walls)
    | { type: "unknown" };
};
export type EditionMeta = { name: string };
/** What an edition lays its story out as. */
export type EditionKind = "book" | "walls" | "unknown";
export type WallId = string;
export type FrameTypeId = string;
/** How a frame's size is given (its glass, in mm): `exact` (turned to the photo's way when
 *  `turns`), or by its `long_edge` (the short side follows the photo). */
export type FrameSize = { type: "exact"; w_mm: number; h_mm: number; turns: boolean } | { type: "long_edge"; long_mm: number } | { type: "unknown" };
/** What an exact frame does with a photo of another shape: the whole photo (`fit`, the mat
 *  wider on a side) or an opening of the frame's shape (`fill`, the photo cropped). */
export type Fit = "fit" | "fill" | "unknown";
/** A frame: its size rule, the narrowest mat (0: none), the face (moulding) width; `outer`:
 *  its size is the outer edge (the face inside), else the glass's. */
export type FrameType = { id: FrameTypeId; name: string; size: FrameSize; mat_mm: number; face_mm: number; fit: Fit; outer: boolean };
/** An exhibition's own copy of a frame, and the library frame it came from. */
export type ShowFrame = { frame: FrameType; from: FrameTypeId | null };
/** How a print is framed when not as the show does: another of its frames, and the parts
 *  of that frame it has its own (size, mat, face, fit). */
export type PrintFrame = { frame?: FrameTypeId; fit?: Fit; size?: FrameSize; mat_mm?: number; face_mm?: number };
/** A part of a frame a print makes its own (value null: its frame's again). */
export type PrintOwn = { part: "size"; value: FrameSize | null } | { part: "mat"; value: number | null } | { part: "face"; value: number | null } | { part: "fit"; value: Fit | null };
/** The user's library (one per user, every catalog); `problem`: what went wrong reading it. */
export type FrameLibrary = { frames: FrameType[]; problem: string | null };
export type WallStart = "new_wall" | "continue" | "unknown";
/** How an exhibition is hung, in mm: the line prints centre on (from the floor), the show's
 *  frame (one of its frames), and the room kept clear at a wall's sides, top and floor. */
export type Hang = {
  centre_mm: number;
  frame: FrameTypeId;
  side_mm: number;
  top_mm: number;
  floor_mm: number;
  chapter_start: WallStart;
};
export type ArrangeKind = { type: "row" } | { type: "rows"; n: number } | { type: "grid"; cols: number } | { type: "even"; cols: number } | { type: "symmetric" } | { type: "unknown" };
export type Align = "centre" | "top" | "bottom" | "unknown";
export type Arrange = { kind: ArrangeKind; align: Align; gap_mm: number };
/** What a wall keeps from now on, in order, and how far a print was moved by hand (x right, y down). */
export type WallPin = { slots: SlotId[]; offsets: Record<SlotId, [number, number]> };
/** What a new wall is like: its size and arrangement. */
export type NewWall = { width_mm: number; height_mm: number; arrange: Arrange };
export type Wall = { id: WallId; name: string; width_mm: number; height_mm: number; arrange: Arrange; pin?: WallPin };
export type Walls = { hang: Hang; walls: Wall[]; inserts?: BookInsert[]; frames: ShowFrame[]; prints?: Record<SlotId, PrintFrame> };
/** mm from a wall's top-left corner. */
export type MmRect = { x: number; y: number; w: number; h: number };
/** A print as hung: `base` where its wall's arrangement puts the frame, `frame` with the hand's
 *  `offset`; `opening` the mat's window, `glass` the frame's size inside its face. `key` null: a
 *  wanted photo's place. */
export type LaidPrint = {
  slot: SlotId;
  key: string | null;
  number: number;
  base: MmRect;
  offset: [number, number];
  frame: MmRect;
  opening: MmRect;
  glass: [number, number];
  /** The show's frame it hangs in; `own_frame`: not the show's default. */
  frame_id: FrameTypeId;
  own_frame: boolean;
  /** What of its frame is its own. */
  own: ("size" | "mat" | "face" | "fit")[];
  /** Fitted in a frame of another shape (the mat or paper wider on a side), or cropped to
   *  fill it (`crop`: the share of the photo cut away, 0 to 1). */
  fitted: boolean;
  crop: number;
  shape_known: boolean;
  off_wall: boolean;
  too_small: boolean;
};
/** A wall as hung; `over_w`/`over_h` how far its prints reach past its clear room (≤ 0: they fit). */
export type LaidWall = {
  id: WallId;
  name: string;
  width_mm: number;
  height_mm: number;
  arrange: Arrange;
  pinned: boolean;
  review: ReviewWhy[];
  prints: LaidPrint[];
  over_w: number;
  over_h: number;
};
export type WallsLayout = {
  hang: Hang;
  walls: LaidWall[];
  /** Prints no wall has room for: past the last wall, or before a pinned wall. */
  unplaced: { slot: SlotId; key: string | null; why: "no_room" | "before_pinned" }[];
};
/** An edition as a project lists it. `version`: the one its head names; `lays_out`: the one it lays out now (the project's current
 *  one when that is gone); `changes`: how many ways it differs from that story. */
export type EditionInfo = {
  id: EditionId;
  project: ProjectId;
  meta: EditionMeta;
  created: number;
  kind: EditionKind;
  version: VersionId;
  lays_out: VersionId;
  changes: number;
};
/** An edition at its head. `read_only`: why this build cannot change it. */
export type EditionView = {
  project: ProjectId;
  edition: EditionId;
  meta: EditionMeta;
  rev: number;
  doc: Edition;
  read_only: string | null;
  can_undo: boolean;
  can_redo: boolean;
};
/** Why a pinned spread wants looking at (see lib/book.ts reviewText). */
export type ReviewWhy = "marked" | "missing" | "moved";
/** A frame as laid out: `key` the photo shown (of a photo or caption frame), `crop` as set
 *  (null: centred on the subject), `number` the photo's number on the spread, shared with
 *  its caption frame. */
export type LaidFrame = {
  id: FrameId;
  rect: BookRect;
  content: FrameContent;
  key: string | null;
  crop: BookCrop | null;
  number: number | null;
  /** For a text: how it looks (its kind's look with its own over it). */
  look: Look | null;
  /** A text the book hides: faint in the window, in no export. */
  hidden: boolean;
};
/** A spread as laid out. `pinned`: kept as the user changed it; `cover`: the first spread
 *  of a book starting on the right (its left page is the inside cover); `pages`: page
 *  numbers, null for the cover. */
export type LaidSpread = {
  id: SpreadId;
  template: [BookTemplate, BookTemplate];
  pinned: boolean;
  review: ReviewWhy[];
  cover: boolean;
  pages: [number | null, number | null];
  /** Whether each page shows its number (the book's Page numbers). */
  folios: [boolean, boolean];
  after: SlotId | null;
  slots: SlotId[];
  frames: LaidFrame[];
  /** The book's own pages on it. */
  inserts: InsertId[];
  /** What each page is, left and right (one across both: the left). */
  sides: [PageInfo, PageInfo];
};
/** A page of a laid out spread: the story's slots on it, the page of the book's own it is,
 *  the chapter whose title it shows, whether the layout left it blank (`auto`, for the next
 *  page to start a spread), and the breaks right after it. */
export type PageInfo = {
  slots: SlotId[];
  insert: InsertId | null;
  chapter: SectionId | null;
  auto: boolean;
  breaks: InsertId[];
  /** A photo page laid out by the book's layouts (not on a pinned spread): the page number
   *  its layout is kept by (its own, unless the layout put a blank before it). */
  key: number | null;
  /** Its layout is its own, not the book's default. */
  own: boolean;
  /** The photo it starts with (for a text or blank layout: the one it pushed on). */
  lead: SlotId | null;
};
/** An edition's book. `version`: the one laid out (the project's current one when the
 *  edition's was deleted: `version_gone`). `changes`: how it differs from the story.
 *  `first_page` and `chapter_start` as the book lays out (its own, or what it showed before
 *  it had its own). */
export type EditionLayout = {
  view: EditionView;
  version: VersionId;
  version_gone: boolean;
  /** Empty for walls. */
  book: {
    format: BookFormat;
    spreads: LaidSpread[];
    /** Its pages, without the empty one that fills the last spread. */
    page_count: number;
    /** None for a book from before the setting. */
    fastening: Fastening | null;
    /** Its cover, front to back (`COVER_PAGES`): none of `spreads` or `page_count`. */
    cover: { pages: LaidCoverPage[] } | null;
    first_page: FirstPage;
    chapter_start: ChapterOpening;
    pairing: Pairing;
    captions: CaptionMode;
    default_layout: PageDefault;
    /** Its Text styles as set. */
    styles: TextStyles;
    /** How each kind of text looks, every value set. */
    looks: Looks;
    /** Where each kind of text goes, every box set (fractions of the margin box). */
    boxes: TextBoxes;
    folios: Folios;
    /** Texts with a look of their own, or hidden. */
    texts: TextOwn[];
    /** Page numbers shown or hidden by hand, by page number (as text: JSON's keys). */
    folio_pages: Record<string, boolean>;
  };
  /** The walls hung; null for a book. */
  walls: WallsLayout | null;
  changes: StoryChange[];
  /** The story's slots in the book's order (those it leaves out too), each with the index of
   *  the chapter it is in there. */
  order: [SlotId, number][];
};
/** A change made in the book window. One to a spread laid out from the sequence pins it
 *  (a crop pins nothing). `set_template` with "spread" goes across both pages. */
export type BookAction =
  | { action: "set_template"; spread: SpreadId; side: "left" | "right"; template: BookTemplate }
  | { action: "move_frame"; spread: SpreadId; frame: FrameId; rect: BookRect }
  | { action: "swap_frames"; spread: SpreadId; a: FrameId; b: FrameId }
  | { action: "set_text"; spread: SpreadId; frame: FrameId; text: string }
  | { action: "add_text"; spread: SpreadId; side: "left" | "right"; frame: FrameId; rect?: BookRect }
  | { action: "remove_text"; spread: SpreadId; frame: FrameId }
  | { action: "set_crop"; slot: SlotId; crop: BookCrop | null }
  | { action: "set_caption"; slot: SlotId; text: string | null }
  | { action: "choose"; slot: SlotId; key: string | null }
  | { action: "reset_spread"; spread: SpreadId }
  | { action: "reviewed"; spread: SpreadId }
  | { action: "set_format"; format: BookFormat }
  | { action: "set_version"; version: VersionId }
  | { action: "remove_chapter_page"; section: SectionId }
  /** Also one gone with another template on a pinned spread: it comes back before it. */
  | { action: "restore_chapter_page"; section: SectionId }
  | { action: "leave_out"; slots: SlotId[] }
  | { action: "bring_back"; slots: SlotId[] }
  /** In this book only, right before or after `anchor`, in the order given. */
  | { action: "move_local"; slots: SlotId[]; anchor: SlotId; place: Place }
  | { action: "insert_page"; near: Near; place: Place; kind: "blank" | "text"; text?: string }
  /** A page of the book's own; one on a pinned spread lets the spread go (back to its template). */
  | { action: "delete_page"; insert: InsertId }
  | { action: "break_after"; near: Near }
  | { action: "remove_break"; insert: InsertId }
  | { action: "set_page_text"; insert: InsertId; text: string }
  | { action: "set_chapter_start"; start: Exclude<ChapterOpening, "unknown"> }
  | { action: "set_first_page"; page: FirstPage }
  | { action: "set_pairing"; pairing: Exclude<Pairing, "unknown"> }
  | { action: "set_fastening"; fastening: Exclude<Fastening, "unknown"> }
  /** All of the book's cover; null: no cover. */
  | { action: "set_cover"; cover: BookCover | null }
  | { action: "set_captions"; mode: Exclude<CaptionMode, "unknown"> }
  /** All of the book's Text styles; a run of them is one change. */
  | { action: "set_text_styles"; styles: TextStyles }
  | { action: "set_folios"; folios: Folios }
  /** One text's own look and hidden mark; one that changes nothing goes. A run of them on one text is one change. */
  | { action: "set_text_own"; own: TextOwn }
  /** A page's number shown or hidden by hand; null: as the rules say. */
  | { action: "set_folio_page"; page: number; show: boolean | null }
  /** Pages' own layouts (by `PageInfo.key`), several at once in one change, each page
   *  following the photo it started with; null: the book's default again. */
  | { action: "set_layout"; pages: number[]; template: BookTemplate | null }
  | { action: "set_default_layout"; layout: Exclude<PageDefault, "unknown"> }
  /** The change dropped: the book follows the story there again. */
  | { action: "follow_story"; change: StoryChange };
/** A change made in an exhibition's window. The ones a book has too have the same shape. A
 *  print moved by hand, or traded, pins its wall. */
export type WallsAction =
  | { action: "set_version"; version: VersionId }
  | { action: "leave_out"; slots: SlotId[] }
  | { action: "bring_back"; slots: SlotId[] }
  | { action: "move_local"; slots: SlotId[]; anchor: SlotId; place: Place }
  | { action: "follow_story"; change: StoryChange }
  /** How far from where its wall puts it, in mm. */
  | { action: "move_print"; wall: WallId; slot: SlotId; offset: [number, number] }
  | { action: "reset_print"; wall: WallId; slot: SlotId }
  | { action: "swap_prints"; a: SlotId; b: SlotId }
  /** One place on in the order (-1: back). */
  | { action: "step"; slot: SlotId; by: number }
  | { action: "reset_wall"; wall: WallId }
  /** Slots new in the story kept by a pinned wall, before or after `anchor` among its prints
   *  (none, or not on it: at its end). */
  | { action: "hang_on"; wall: WallId; slots: SlotId[]; anchor: SlotId | null; place: Place }
  | { action: "break_after"; slot: SlotId }
  | { action: "remove_break"; insert: InsertId }
  | { action: "add_frame"; frame: ShowFrame }
  | { action: "set_frame"; frame: ShowFrame }
  /** Its prints hang in `replace` (null: the show's frame). */
  | { action: "remove_frame"; frame: FrameTypeId; replace: FrameTypeId | null }
  /** null: the show's frame again. */
  | { action: "set_print_frame"; slots: SlotId[]; frame: FrameTypeId | null }
  | { action: "set_print_own"; slots: SlotId[]; own: PrintOwn }
  /** Framed as their frame is again (the frame kept). */
  | { action: "reset_print_own"; slots: SlotId[] }
  /** Their framing as a frame of the show's, which they then hang in. */
  | { action: "save_as_frame"; slots: SlotId[]; frame: ShowFrame }
  | { action: "set_hang"; hang: Hang }
  | { action: "add_wall"; before: WallId | null; name: string; like: NewWall }
  | { action: "remove_wall"; wall: WallId }
  | { action: "move_wall"; wall: WallId; before: WallId | null }
  | { action: "set_wall"; wall: WallId; name: string; width_mm: number; height_mm: number; arrange: Arrange };
/** A photo as a book needs it: `shown` its size in pixels as shown (shape, and print
 *  sharpness), `caption` the catalog's, `subject` where a crop starts centred. */
export type BookPhoto = {
  key: string;
  row: number | null;
  state: PhotoState;
  shown: [number, number] | null;
  caption: string | null;
  subject: [number, number] | null;
};

/** A project's books; their changes against the story counted for those laying out `count` (every one for none). */
export const projectEditions = (id: ProjectId, count?: VersionId) => invoke<EditionInfo[]>("project_editions", { id, count: count ?? null });
/** A new book (or walls) laying out `version` (the project's current one for none). */
export const projectEditionCreate = (id: ProjectId, name: string, version?: VersionId, kind: EditionKind = "book", like?: NewWall, book?: NewBook) =>
  invoke<EditionView>("project_edition_create", { id, name, version: version ?? null, kind, like: like ?? null, book: book ?? null });
/** A copy of a book as it is now, with a history of its own from there. */
export const projectEditionDuplicate = (edition: EditionId, name: string) =>
  invoke<EditionView>("project_edition_duplicate", { edition, name });
export const projectEditionRename = (edition: EditionId, name: string) =>
  invoke<EditionView>("project_edition_rename", { edition, name });
export const projectEditionDelete = (edition: EditionId) => invoke<void>("project_edition_delete", { edition });
export const projectEditionLayout = (edition: EditionId) => invoke<EditionLayout>("project_edition_layout", { edition });
export const libraryGet = () => invoke<FrameLibrary>("library_get");
export const librarySaveFrame = (frame: FrameType) => invoke<FrameLibrary>("library_save_frame", { frame });
export const libraryRemoveFrame = (id: FrameTypeId) => invoke<FrameLibrary>("library_remove_frame", { id });
/** One revision called `label`, all or nothing. A run of one kind of small change (frames
 *  moved, a crop, a caption, a text), each within 2 s of the last, joins into one; a pin and
 *  the drag that made it are one step. A caption equal to the catalog's follows it again. */
export const projectEditionAct = (edition: EditionId, actions: BookAction[] | WallsAction[], label: string) =>
  invoke<EditionView>("project_edition_act", { edition, actions, label });
/** An order or a slot left out made in the story instead (one revision in the version, and
 *  one in each book whose pages move along), and dropped from the edition. */
export const projectEditionApplyToStory = (edition: EditionId, change: StoryChange, label: string) =>
  invoke<EditionView>("project_edition_apply_to_story", { edition, change, label });
export const projectEditionUndo = (edition: EditionId) => invoke<EditionView>("project_edition_undo", { edition });
export const projectEditionRedo = (edition: EditionId) => invoke<EditionView>("project_edition_redo", { edition });
export const projectBookPhotos = (keys: string[]) => invoke<BookPhoto[]>("project_book_photos", { keys });
/** "Zapisz do C1": the slot's caption in this edition written to its photo as the caption
 *  in the catalog (queued with the other edits); the edition then follows the catalog. */
export const projectEditionCaptionToSource = (edition: EditionId, slot: SlotId) =>
  invoke<EditionView>("project_edition_caption_to_source", { edition, slot });

// A book exported (`c1export`, `c1export-pdf`).
/** How pages go on the file's pages: one each or facing pages side by side, at the book's
 *  size; or on paper printed on both sides: one, two or four on a side, the last two in
 *  the order that folds into a booklet. */
export type Paper = "a4" | "letter" | "a3" | "sra3";
export type Imposition = "singles" | "spreads" | "one_up" | "booklet" | "booklet_four";
/** Where the blank pages go that a booklet needs: at the end, two in front, or before the last page. */
export type Blanks = "end" | "front" | "last";
/** How a book is exported. */
export type ExportPreset = {
  /** A PDF, or an online zine to page through in a browser. */
  format: "pdf" | "zine";
  /** A zine: a folder to put on a site, or one file to send. */
  form: "folder" | "one_file";
  layout: Imposition;
  paper: Paper;
  /** The paper's outer 5 mm stay empty, as a printer at home needs it. */
  clear_edge: boolean;
  /** A booklet's cover as a file of its own, for other paper. */
  cover_apart: boolean;
  /** On paper: marks at the pages' corners to trim to, photos running past them. */
  marks: boolean;
  /** A booklet's pages moved towards the fold for paper of this weight (g/m²); null: not moved. */
  creep: number | null;
  /** Where a booklet's blank pages go. */
  blanks: Blanks;
  /** Pages with their bleed around them, and where to cut. Not for the layouts on paper. */
  bleed: boolean;
  /** Page numbers on the pages the book numbers (its Text styles); false: none (c1cat --no-folios). */
  folios: boolean;
};
/** Something wrong with an export: a `warning` is missing or prints badly, a `note` is worth a look. */
export type ExportProblem = { level: "note" | "warning"; page: number | null; what: string };
export type SizeMm = { w: number; h: number };
/** What printing a book on paper comes to. */
export type PrintRun = {
  paper: Paper;
  /** Without the cover's sheet when that is apart. */
  papers: number;
  /** The edge the paper is turned over at, as a printer's window asks. */
  flip: "long" | "short";
  /** How large the pages are, of the book's size. */
  scale: number;
  blanks_first: number;
  blanks_before_last: number;
  blanks_last: number;
  /** How many sheets are folded into one another, the cover's too; 0 when none are. */
  folded: number;
  /** The cover on a sheet of its own: the edge that one is turned over at. */
  cover: "long" | "short" | null;
  /** The cut leaves one half with nothing on it. */
  spare_half: boolean;
  /** The pages' corners are marked; false: there is no room for it, null: not asked. */
  marks: boolean | null;
  /** How far (mm) the innermost pages are moved towards the fold. */
  creep: number;
};
/** A side of the paper: the book's pages on it, by their index, where, how large and how far
 *  they draw (mm), and the lines printed to cut, fold and trim at. */
export type Sheet = {
  size: SizeMm;
  placed: { page: number; x: number; y: number; scale: number; clip: MmRect }[];
  marks: { kind: "cut" | "fold" | "trim"; line: MmRect }[];
};
/** The sides of the paper, a front and its back in turn, and the book's pages with their photos. */
export type ExportPreview = {
  sides: Sheet[];
  /** The front and the back of the cover's own sheet; empty when it is not apart. */
  cover: Sheet[];
  pages: { trim: SizeMm; number: number | null; photos: { row: number; clip: MmRect; photo: MmRect }[] }[];
};
/** What exporting a book would give. */
export type ExportPlan = {
  name: string;
  format: BookFormat;
  /** The book's pages, and the file's (with the cover apart, both files'). */
  pages: number;
  /** Whether it has a cover, which a booklet can have apart. */
  has_cover: boolean;
  sheets: number;
  /** The size of the file's pages, with the bleed around them. */
  size: SizeMm;
  photos: number;
  problems: ExportProblem[];
  /** For a layout on paper: what it takes, and how it looks. */
  run: PrintRun | null;
  preview: ExportPreview | null;
  /** The photos' final files, when they come from a folder. */
  finals: FinalMatch | null;
  /** A zine: about how many bytes it comes to, and the photos a link to it can show. */
  bytes: number | null;
  pictures: { key: string; row: number }[];
};
/** What a zine says of itself, and what a link to it shows: `picture` is a photo's key
 *  (the book's first when none), `address` where it will be on the web. */
export type Sharing = {
  title: string;
  description: string;
  author: string;
  rights: string;
  address: string;
  picture: string | null;
};
/** Where a book's final files are, and those chosen by hand, by photo key. */
export type Finals = { folder: string; picked: Record<string, string> };
/** A file a photo could be: its id (for its picture), its name in the folder, upright size,
 *  how much it looks like the photo (0–100) and whether it is black and white, where measured. */
export type FinalFile = { id: number; tag: string; name: string; size: [number, number]; likeness: number | null; mono: boolean | null };
export type FinalPhoto = {
  key: string;
  row: number | null;
  /** The original's file name. */
  name: string;
  pages: number[];
  /** `choose`: several files could be it and none looks clearly closest. */
  state: "found" | "choose" | "missing";
  file: FinalFile | null;
  how: "name" | "look" | "picked" | null;
  /** Several files it could be, most alike first. */
  candidates: FinalFile[];
  why: string | null;
};
/** What a folder has for a book's photos; `files` holds each file's path by its id. */
export type FinalMatch = { folder: string; photos: FinalPhoto[]; files: string[] };
/** An export that ended: no `path` when it was stopped. */
export type ExportDone = { path: string | null; /** The cover's own file. */ cover: string | null; bytes: number; problems: ExportProblem[] };
/** How far an export is, as the `edition-export` event tells it: the file's pages done, of how many. */
export type ExportProgress = { done: number; of: number };
/** What exporting the book would give and what is wrong with it; nothing is written. */
export const projectEditionExportPlan = (edition: EditionId, preset: ExportPreset, finals: Finals | null) =>
  invoke<ExportPlan>("project_edition_export_plan", { edition, preset, finals });
/** Asks for the folder of the book's final files; null when the user backs out. */
export const projectEditionExportFolder = () => invoke<string | null>("project_edition_export_folder");
/** Asks for the final file of the photo `name`, starting in `folder`; null when the user backs out. */
export const projectEditionExportFile = (name: string, folder: string) =>
  invoke<string | null>("project_edition_export_file", { name, folder });
/** Asks where to save the file, offered as `name`.pdf; null when the user backs out. */
export const projectEditionExportPick = (name: string) => invoke<string | null>("project_edition_export_pick", { name });
/** Exports the book to `path`, replacing a file there. `edition-export` events say how far it is. */
export const projectEditionExport = (edition: EditionId, preset: ExportPreset, finals: Finals | null, path: string) =>
  invoke<ExportDone>("project_edition_export", { edition, preset, finals, path });
/** Stops the export that is running: it writes nothing. */
export const projectEditionExportStop = () => invoke<void>("project_edition_export_stop");

/** Where to write a zine: a folder, or a file offered as `name`.html. */
export const projectEditionExportPickZine = (name: string, form: ExportPreset["form"]) =>
  invoke<string | null>("project_edition_export_pick_zine", { name, form });

export const projectEditionExportZine = (
  edition: EditionId,
  preset: ExportPreset,
  finals: Finals | null,
  sharing: Sharing,
  path: string,
) => invoke<ExportDone>("project_edition_export_zine", { edition, preset, finals, sharing, path });
/** Opens the file written last, or with `folder` the folder it is in. */
export const projectEditionExportShow = (folder: boolean) => invoke<void>("project_edition_export_show", { folder });
