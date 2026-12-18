<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { onMount, tick, untrack } from "svelte";
  import { SvelteMap, SvelteSet } from "svelte/reactivity";
  import * as api from "./lib/api";
  import type { Dim, Filter, QueryResult } from "./lib/api";
  import { COLORS, COLOR_NAMES, FIELD_NAMES, HUES, gradeText, stars } from "./lib/format";
  import { dateTree, weekText } from "./lib/dates";
  import { albumTree, byCount, cityWithoutLocation, flatValues, hideRare, pathTree, placeText, placeTree, showsFind, treeSize, usesWithin, type Node } from "./lib/tree";
  import { treeFind, type TreeFind } from "./lib/treeFind.svelte";
  import { keepChoice, keepFlag, readChoice, readFlag } from "./lib/stored";
  import { allowPlaceLookups } from "./lib/placeHints";
  import { SECTION_DIMS, type SectionKey } from "./lib/sections";
  import { HELP, ORIENTATIONS, RANGES, parseSearch, rangeChip, withSearch, type Parsed } from "./lib/search";
  import {
    LIGHT_PROBLEMS, RATING_OPS, allOfCards, flipJoin, joinOf, joined, keptCombine, modeOf, pick as pickIn, pickHint, pickOf, pickPlace, placePick, ratingFor, ratingParts, gradeKept, gradeFilterText, gradeCount,
    ratingText, sameRating,
    type Combine, type CombineKey, type Pick, type PickMode, type RatingOp,
  } from "./lib/criteria";
  import {
    eitherPicks, eitherText, joinWord, keptEither, pillOf, pillText, pills as toPills, tidyEither, type Pill, type Term,
  } from "./lib/filterLine";
  import { settings } from "./lib/settings.svelte";
  import Grid, { DEFAULT_TILES, MAX_COUNT, MIN_TILE, type Layout, type Shape, type Tiles } from "./Grid.svelte";
  import AlbumDialog, { rows as ruleRows } from "./AlbumDialog.svelte";
  import BackupsDialog from "./BackupsDialog.svelte";
  import EmptyBinDialog from "./EmptyBinDialog.svelte";
  import StartupDialog from "./StartupDialog.svelte";
  import CopyDialog from "./CopyDialog.svelte";
  import CountryCodesDialog from "./CountryCodesDialog.svelte";
  import PlaceDialog from "./PlaceDialog.svelte";
  import Info from "./Info.svelte";
  import MapPane from "./MapPane.svelte";
  import AnalysisPane from "./AnalysisPane.svelte";
  import HistoryPane from "./HistoryPane.svelte";
  import { pickText } from "./lib/history";
  import { inverted } from "./lib/pick";
  import AiPane from "./AiPane.svelte";
  import GpxDialog from "./GpxDialog.svelte";
  import NeighbourDialog from "./NeighbourDialog.svelte";
  import SourceMenu from "./SourceMenu.svelte";
  import { source } from "./lib/source.svelte";
  import { offlineText, progressText } from "./lib/folders";
  import KeywordDialog from "./KeywordDialog.svelte";
  import Tree from "./Tree.svelte";
  import Timeline from "./Timeline.svelte";
  import TripsSection from "./TripsSection.svelte";
  import { tripDates, tripName } from "./lib/trips";
  import { focusCamera, shouldFollow, type Camera } from "./lib/mapview";
  import { PAGE, refreshPages, rowAt as rowIn } from "./lib/pages";
  import { ASK_ABOVE, describeEdit, needsAsk, editingNote, followStep, keptPicks, sameRows, wantedRows, type Picks } from "./lib/batch";
  import { followFilter } from "./lib/follow";
  import { aroundRange, dayOf, dayStart, isEmpty, wholeDays, within, type Around } from "./lib/around";
  import { Trail, type Shown } from "./lib/navigation";
  import { hiddenNote, hides, withHidden } from "./lib/hidden";
  import { binNote, deleteAction, withBin } from "./lib/bin";
  import { STRIP_DEFAULT, STRIP_MIN, clampStrip, dragged, storedStrip } from "./lib/splitter";
  import { FIELDS, effectiveField, matchAvailable, restore, toSort, words, type SortField } from "./lib/sorting";
  import SortControl from "./SortControl.svelte";
  import { LOCK_HELP, isLockError, ownerUnknown, waitingText } from "./lib/lock";
  import { activatesCell, projectsHistory, projectsKey, typingIn } from "./lib/keys";
  import { opensVariants } from "./lib/variants";
  import SettingsDialog from "./SettingsDialog.svelte";
  import ShortcutsDialog from "./ShortcutsDialog.svelte";
  import { MENU_ITEMS, keysFor } from "./lib/shortcuts";
  import { findAlbums } from "./lib/menu";
  import Viewer from "./Viewer.svelte";
  import Compare from "./Compare.svelte";
  import { COMPARE_MAX, compareRows, removeRow } from "./lib/compare";
  import Cull from "./Cull.svelte";
  import ProjectsPane from "./ProjectsPane.svelte";
  import AddToProject from "./AddToProject.svelte";
  import { pickAt, rangeOf } from "./lib/selection";
  import Menu from "./Menu.svelte";
  import { SELECTION_MAX, afterPick, afterTurn, describePick, firstUnpicked, isSelection, keeperMark, placeAfter, restAction, selectionId } from "./lib/cull";
  import WriteDialog from "./WriteDialog.svelte";

  /** Groups counted whatever the sidebar shows: the analysis tab and the Location fill-in need them. */
  const ALWAYS: Dim[] = ["country", "flag", "shape", "hue", "light", "focus"];
  /** The sidebar's sections as set in Settings, the hidden ones left out. */
  let shownSections = $derived(settings.sections.filter((s) => !s.hidden).map((s) => s.key));
  /** The groups each query counts: only those something shows. */
  let dims = $derived([...new Set([...shownSections.flatMap((k) => SECTION_DIMS[k]), ...ALWAYS])]);
  let albumsShown = $derived(shownSections.includes("albums"));

  let status = $state<api.Status | null>(null);
  /** How far the source's scan has got (`source-progress` events), while one runs. */
  let progress = $state<api.SourceProgress | null>(null);
  /** Rows of photos whose originals are out of reach, for dimming their tiles. */
  /** The source menu in the header; open by itself when nothing could be opened. */
  let choosingSource = $state(false);
  /** How far opening a source has got, while it is under way. */
  let startup = $state<api.Startup | null>(null);
  /** The window has read the source the app started with. It may start before it is open. */
  let loaded = $state(false);
  let error = $state<string | null>(null);
  let filter = $state<Filter>({});
  let search = $state("");
  /** The search box's tokens as last searched for, not yet made filters. Only ever replaced
   *  whole, so not deep: no proxies reach the filter sent to the index. */
  let typed = $state.raw<Parsed>(parseSearch(""));
  /** The filter the grid shows: the picks with the tokens still in the box over them.
   *  What is on screen (the Clear button, the sidebar's picks, Back and Forward) reads
   *  this, so tokens act the same before Enter as after. */
  let current = $derived(withSearch(filter, typed));
  let result = $state<QueryResult | null>(null);
  let collections = $state<api.Collection[]>([]);
  /** Keyword paths for completion, most used first. */
  let keywordList = $state<string[]>([]);
  /** How many photos use each keyword or one under it, across the catalog. */
  let keywordUses = $state(new Map<string, number>());
  const RARE = ["0", "2", "5", "10"] as const;
  let keywordSort = $state(readChoice("keywordSort", ["name", "count"] as const, "name"));
  /** Keywords used fewer times than this are hidden ("0": none are). */
  let keywordRare = $state(readChoice("keywordRare", RARE, "0"));
  /** The hidden rare keywords shown again, for now. */
  let showRare = $state(false);
  let smart = $state<Map<string, number> | null>(null);
  /** The album shown's photos among the matches, not graded and by grade: [none, 1…5]. */
  let gradeCounts = $state<number[] | null>(null);
  /** Position of the photo picked in the grid; the viewer and the panel show it. */
  let selected = $state<number | null>(null);
  /** The photo at `selected`. It stays while a refresh reads its page again, so the panel and
   *  the viewer never lose it in between. */
  let focusRow = $state<number | undefined>(undefined);
  let viewing = $state(false);
  /** Photos compared side by side (2 to 4, by row) and the one edits land on. */
  let comparing = $state<{ rows: number[]; active: number } | null>(null);
  /** Choosing the best of alike photos: the series (or duplicate groups) under `filter` as it
   *  was when this opened, or the photos picked by hand as one group (`selection`), the one
   *  shown, the photo edits land on, and the groups picked from. `picked`: the photos picked
   *  when it opened, to go back to from the series. */
  let culling = $state<{ series: boolean; groups: string[]; at: number; filter: Filter; row?: number; done: string[]; selection?: boolean; picked?: number[] } | null>(null);
  let syncNote = $state("syncing…");
  /** Why reading the source failed, in full: shown in the grid when it is left empty. */
  let syncFailed = $state<string | null>(null);
  let grid = $state<Grid>();

  // Views of the same filter: the grid, the map (with a strip of photos under it),
  // the analysis, the history and the AI suggestions; and the projects, with the grid under
  // them to drag photos from. While the map follows, the grid shows what the map shows.
  type Tab = "photos" | "map" | "analysis" | "history" | "ai" | "projects";
  function rememberedTab(): Tab {
    try {
      const t = localStorage.getItem("tab");
      if (t === "map" || t === "analysis" || t === "history" || t === "ai" || t === "projects") return t;
    } catch {
      // Opens on the photos.
    }
    return "photos";
  }
  let tab = $state<Tab>(rememberedTab());
  let mapOn = $derived(tab === "map");
  /** The grid is a strip under the view: on the map, the analysis, the history, the AI and the projects tab. */
  let stripped = $derived(mapOn || tab === "analysis" || tab === "history" || tab === "ai" || tab === "projects");
  let follow = $state(!remembered("map").includes("free"));
  /** A photo picked on the map: the panel shows it and edits reach it when nothing else is picked. */
  let mapRow = $state<number | null>(null);
  $effect(() => {
    try {
      localStorage.setItem("map", JSON.stringify(follow ? [] : ["free"]));
      localStorage.setItem("tab", tab);
    } catch {
      // Not remembered, that's all.
    }
  });
  let followTimer: ReturnType<typeof setTimeout>;
  /** What the map shows now, for when a picked tile is let go. */
  let mapView = $state.raw<api.BBox | null>(null);
  /** A tile picked on the map: the grid shows just its photos until it is let go. */
  let mapTile = $state.raw<api.BBox | null>(null);
  /** The area the grid kept to before the tile was picked (a drawn one, or none). */
  let beforeTile: api.BBox | undefined;
  function mapMoved(bounds: api.BBox) {
    mapView = bounds;
    // Photos with no position are in no area: while the grid shows them, it does not follow.
    if (!follow || mapTile || filter.gps === false || filter.approx) return;
    clearTimeout(followTimer);
    followTimer = setTimeout(() => {
      if (!mapOn || !follow) return;
      filter = { ...filter, within: bounds };
      run(true, true);
    }, 250);
  }
  /** Picking a tile (its photos' bounds: tiles never overlap, so exactly its photos), or
   *  letting go of it (null): the grid goes back to the map's area. */
  async function mapTilePick(bounds: api.BBox | null, row: number | null) {
    clearTimeout(followTimer);
    if (bounds) {
      if (!mapTile) beforeTile = filter.within;
      mapTile = bounds;
      filter = { ...filter, within: bounds };
    } else {
      if (!mapTile) return;
      mapTile = null;
      filter = { ...filter, within: follow ? (mapView ?? undefined) : beforeTile };
    }
    // Other photos altogether: the photos picked stay picked where the tile has them (by
    // row, not by their place in the grid); a photo clicked is picked instead. Tiles
    // clicked one after another are one step back.
    await run(false, false, bounds ? { kind: "tile" } : {});
    if (row !== null) await mapSelect(row);
  }
  function sameBox(a: api.BBox | undefined | null, b: api.BBox | undefined | null): boolean {
    return !!a && !!b && a.min_lat === b.min_lat && a.max_lat === b.max_lat && a.min_lon === b.min_lon && a.max_lon === b.max_lon;
  }
  // Anything else that changes the area (a drawn one, its pill, Clear filters) lets go.
  $effect(() => {
    if (mapTile && !sameBox(filter.within, mapTile)) mapTile = null;
  });
  /** The filter with the map's view as its area, when the grid follows the map. */
  function following(f: Filter): Filter {
    return mapView && shouldFollow({ follow, mapOn, tile: !!mapTile, filter: f }) ? { ...f, within: mapView } : f;
  }
  // Following turned on, or possible again (a tile let go, Clear filters, a pill that kept
  // the grid off the map dropped): the grid takes what the map shows now, not at its next move.
  $effect(() => {
    if (!mapView || !shouldFollow({ follow, mapOn, tile: !!mapTile, filter })) return;
    untrack(() => {
      // The map's own report of this view, waiting to be followed, would only run it again.
      clearTimeout(followTimer);
      filter = following(filter);
      run(true, true);
    });
  });
  /** Letting go of the map's area. */
  function mapReleased() {
    clearTimeout(followTimer);
    if (filter.within) {
      filter = { ...filter, within: undefined };
      run(true, true);
    }
  }
  function showTab(next: Tab) {
    // The map reports its view again when it opens: one kept from before would be followed first.
    // Where it was sent last is done with: opened again, it starts where it was left.
    if (next !== "map") {
      mapView = null;
      mapAim = null;
      mapGuess = null;
    }
    tab = next;
    mapRow = null;
    viewing = false;
  }
  function toggleFollow() {
    follow = !follow;
    if (!follow) mapReleased();
    else if (mapView && !mapTile && filter.within) {
      // A drawn area gives way to what the map shows.
      filter = { ...filter, within: undefined };
      run(true, true);
    }
  }
  /** Photos the map cannot show by position (no GPS): the grid lets go of the map's area. */
  function showOffMap(extra: Filter) {
    clearTimeout(followTimer);
    mapTile = null;
    filter = { ...filter, within: undefined, ...extra };
    run();
  }
  /** An area drawn on the map: the grid keeps to it, whatever the map shows next. */
  function mapBox(bounds: api.BBox) {
    follow = false;
    clearTimeout(followTimer);
    filter = { ...filter, within: bounds };
    run(true, true);
  }
  function mapPick(row: number) {
    picked.clear();
    selected = null;
    mapRow = row;
  }
  /** A photo focused that the map does not move to: one picked on it (it is under the
   *  pointer), or kept while the map moved. Only for that change of focus. */
  let holdMap: number | null = null;
  /** A photo picked on the map, or shown from the AI tab: picked in the grid too, scrolled
   *  to; one the grid does not show is only in the panel. */
  async function mapSelect(row: number) {
    const mine = generation;
    const i = await api.position(asking($state.snapshot(filter)), { ...ordered }, row).catch(() => null);
    if (mine !== generation) return;
    if (i === null) return mapPick(row);
    await need(i, i + 1);
    if (mine !== generation) return;
    holdMap = row;
    await pick(i);
    await tick();
    holdMap = null;
    grid?.reveal(i);
  }
  /** With the grid and map in sync, the map centres on the photo picked in the grid. */
  let mapCenter = $state.raw<{ row: number; lat: number; lon: number } | null>(null);
  $effect(() => {
    const row = focusRow;
    if (row === undefined || !mapOn || !follow) return;
    if (untrack(() => holdMap) === row) return;
    api.photo(row).then((p) => {
      if (focusRow === row && p?.geo) mapCenter = { row, lat: p.geo.lat, lon: p.geo.lon };
    }).catch(() => {});
  });
  /** Where the map goes to show some photos (*Show on map*): a new object each time. */
  let mapAim = $state.raw<Camera | null>(null);
  /** A photo's right-click menu: the photos it is for (the picked ones, when it is among
   *  them, as dragging takes them), and where they are, once known. */
  let photoMenu = $state.raw<{ x: number; y: number; row: number; rows: number[]; area: api.Area | null } | null>(null);
  /** The photo menu's album finder, while open (*Add to album…*). */
  let albumQuery = $state<string | null>(null);
  /** *Add to project…*: the photos (an album's, read when added) and what they are. */
  let addingToProject = $state.raw<{ rows: number[] | (() => Promise<number[]>); what: string } | null>(null);
  /** Bumped after it added photos: the Projects tab reads its project again. */
  let projectsChanged = $state(0);
  /** The sidebar hidden (Ctrl+B), for more room, kept; and what the Projects tab hides of the
   *  window for its focus mode or its own room (the sidebar, the photo strip). */
  let sideOff = $state(readFlag("side-off"));
  let projectsHide = $state.raw({ side: false, strip: false, rail: false, info: false });
  let projectsPane = $state<ProjectsPane>();
  const toggleSide = () => keepFlag("side-off", (sideOff = !sideOff));
  // However the menu closes (an item, Show on map, an error), its finder goes with it.
  $effect(() => {
    if (!photoMenu) albumQuery = null;
  });
  async function photoContext(i: number, e: MouseEvent) {
    const row = rowAt(i);
    if (row === undefined) return;
    // A new menu opens without the last one's album finder.
    albumQuery = null;
    // A photo not among those picked is picked instead, as a click would.
    if (!picked.has(row)) await pick(i);
    const rows = picked.size > 1 ? [...picked] : [row];
    const menu = { x: e.clientX, y: e.clientY, row, rows, area: null };
    photoMenu = menu;
    try {
      const area = await api.area(rows);
      if (photoMenu === menu) photoMenu = { ...menu, area };
    } catch (err) {
      // Only for the menu still open: one closed or replaced meanwhile says nothing.
      if (photoMenu === menu) {
        photoMenu = null;
        editError = String(err);
      }
    }
  }
  /** The map, showing all of an area's photos. */
  async function showOnMap(area: api.Area) {
    photoMenu = null;
    const camera = focusCamera(area);
    if (!camera) return;
    mapAim = camera;
    if (mapOn) return;
    // The map opening goes to the photo focused: it goes where all of them are instead.
    holdMap = focusRow ?? null;
    showTab("map");
    await tick();
    holdMap = null;
  }
  /** An AI Locate card's guess to check on the map (a new object each time). */
  let mapGuess = $state.raw<{ row: number; place: api.PlaceGuess | null; status: api.SuggestionStatus; count: number } | null>(null);
  /** The map, on a locate card's guess, with the card's photos picked (in place of what was
   *  picked, which the map's note says): its pin's card open to accept or drag; reviewed,
   *  the circle its position may be off by; with no position, *Put them here* and dragging
   *  to place them. */
  async function aiOnMap(rows: number[], row: number, place: api.PlaceGuess | null, status: api.SuggestionStatus) {
    picked.clear();
    for (const r of rows) picked.add(r);
    selected = null;
    mapRow = row;
    mapGuess = { row, place, status, count: rows.length };
    if (mapOn) return;
    // The map opening goes to the photo focused: it goes to the guess instead.
    holdMap = focusRow ?? null;
    showTab("map");
    await tick();
    holdMap = null;
  }
  async function mapSetGeo(rows: number[], lat: number, lon: number, from?: api.BBox) {
    dragging = null;
    const at: [number, number] = [Math.round(lat * 1e6) / 1e6, Math.round(lon * 1e6) / 1e6];
    const made = await applyEdit({ Geo: at }, rows);
    if (editError) return;
    note(`${rows.length.toLocaleString()} photo${rows.length === 1 ? "" : "s"} placed at ${at[0].toFixed(4)}, ${at[1].toFixed(4)}`, made && undoOf(made));
    void offerFill(rows);
    // The picked tile moved as a whole: the pick goes with it, so the grid keeps its photos.
    if (from && sameBox(from, mapTile)) {
      mapTile = { min_lat: at[0], max_lat: at[0], min_lon: at[1], max_lon: at[1] };
      filter = { ...filter, within: mapTile };
      run(true);
    }
  }

  /** Rows of the photos picked for editing; a click picks one, Ctrl and Shift add. */
  const picked = new SvelteSet<number>();
  /** Where a Shift-click range starts. */
  let anchor: number | null = null;
  /** Row → fields edited here and not yet written to Capture One. */
  let queued = $state.raw(new Map<number, string[]>());
  let queuedCount = $state(0);
  /** Bumped after every edit, so the details panel reads the photo again. */
  let version = $state(0);
  /** Bumped when the analysis has measured photos again: the panel's Look reads them again. */
  let analysed = $state(0);

  /** Photos the user hid are left out of every view; "Hidden" in the header lets them in. */
  let showHidden = $state(false);
  /** Of the photos shown, the hidden ones (only while they are shown): their tiles are marked. */
  let hiddenHere = $state.raw(new Set<number>());
  /** The trash is shown: the photos deleted here, and only those. */
  let inBin = $state(false);
  /** Asking before deleting photos in the trash for good: all of them, or the picked `rows`. */
  let emptying = $state<{ rows?: number[] } | null>(null);
  /** How tall the strip of photos under the map and the analysis is: dragged, remembered. */
  let stripH = $state(storedStrip((() => { try { return localStorage.getItem("strip"); } catch { return null; } })()));
  let paneEl = $state<HTMLDivElement>();
  let paneH = $state(0);
  /** The strip as shown: the stored height kept within what this window leaves room for. */
  let stripShown = $derived(clampStrip(stripH, paneH || 900));
  let splitting = $state(false);
  function setStrip(px: number, keep = true) {
    stripH = clampStrip(px, paneEl?.clientHeight ?? 900);
    if (keep) try { localStorage.setItem("strip", String(stripH)); } catch { /* not remembered */ }
  }
  function splitStart(e: PointerEvent) {
    const handle = e.currentTarget as HTMLElement;
    handle.setPointerCapture(e.pointerId);
    const [startY, start] = [e.clientY, stripShown];
    splitting = true;
    const move = (ev: PointerEvent) => setStrip(dragged(start, startY, ev.clientY, paneEl?.clientHeight ?? 900), false);
    const end = () => {
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", end);
      handle.removeEventListener("pointercancel", end);
      splitting = false;
      setStrip(stripH);
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", end);
    handle.addEventListener("pointercancel", end);
  }
  /** The Projects tab's strip, hidden, opened by dragging up the bar left in its place. */
  let railing = $state(false);
  function railStart(e: PointerEvent) {
    const bar = e.currentTarget as HTMLElement;
    bar.setPointerCapture(e.pointerId);
    const startY = e.clientY;
    let opened = false;
    railing = true;
    const move = (ev: PointerEvent) => {
      if (!opened && startY - ev.clientY > 4) {
        opened = true;
        projectsPane?.showStrip(true);
      }
      if (opened && paneEl) setStrip(paneEl.getBoundingClientRect().bottom - ev.clientY, false);
    };
    const end = () => {
      bar.removeEventListener("pointermove", move);
      bar.removeEventListener("pointerup", end);
      bar.removeEventListener("pointercancel", end);
      railing = false;
      if (opened) setStrip(stripH);
    };
    bar.addEventListener("pointermove", move);
    bar.addEventListener("pointerup", end);
    bar.addEventListener("pointercancel", end);
  }
  function splitKey(e: KeyboardEvent) {
    const step = e.shiftKey ? 80 : 20;
    if (e.key === "ArrowUp") setStrip(stripShown + step);
    else if (e.key === "ArrowDown") setStrip(stripShown - step);
    else if (e.key === "Home") setStrip(STRIP_DEFAULT);
    else return;
    e.preventDefault();
  }

  /** The order of the grid and of the strip under the map and the analysis. */
  const storedSort = (() => {
    try {
      return restore(localStorage.getItem("sortBy"), localStorage.getItem("sort"));
    } catch {
      return restore(null, null);
    }
  })();
  let sortField = $state<SortField>(storedSort.field);
  /** The direction is the other way round from the field's usual one. */
  let sortReversed = $state(storedSort.reversed);
  /** What the index sorts by: Best match with nothing picked to match shows as the date. */
  // Lazily: the album shown is worked out further down.
  let sortShown = $derived.by(() => effectiveField(sortField, filter, !!shownAlbum));
  let sortBy = $derived(toSort(sortShown, sortShown === sortField && sortReversed));
  const rememberSort = () => {
    // Best match depends on what is picked, and nothing is picked at the next start.
    // Best match and Album grade depend on what is shown, which the next start does not show.
    const stored = sortField === "match" || sortField === "grade" ? { field: "date", reversed: false } : { field: sortField, reversed: sortReversed };
    try { localStorage.setItem("sortBy", JSON.stringify(stored)); } catch { /* not remembered */ }
  };
  /** A new field starts in its usual direction. */
  function setSortField(next: SortField) {
    sortField = next;
    sortReversed = false;
    rememberSort();
    run();
  }
  function flipSort() {
    sortReversed = !sortReversed;
    rememberSort();
    run();
  }
  // Best match with nothing left to match (the picks were cleared): the date takes over for good.
  $effect(() => {
    if (sortField === "match" && !matchAvailable(filter)) {
      untrack(() => {
        sortField = "date";
        sortReversed = false;
        rememberSort();
      });
    }
  });
  /** One photo per burst or duplicate group: its sharpest. */
  let stack = $state((() => { try { return localStorage.getItem("stack") === "1"; } catch { return false; } })());
  /** The filter with Match applied, and the stacking when it is on: what the grid shows. */
  const asking = (f: Filter): Filter => ({
    ...compiled(f),
    ...(stack ? { stacked: true } : {}),
    ...(collapse ? { collapse_variants: true } : {}),
  });
  function toggleStack() {
    stack = !stack;
    try { localStorage.setItem("stack", stack ? "1" : "0"); } catch { /* not remembered */ }
    run();
  }
  /** One photo per image: of its variants that match, the lowest-numbered. */
  let collapse = $state((() => { try { return localStorage.getItem("variants") === "1"; } catch { return false; } })());
  function toggleCollapse() {
    collapse = !collapse;
    try { localStorage.setItem("variants", collapse ? "1" : "0"); } catch { /* not remembered */ }
    run();
  }
  /** Every variant of the image of the photo at `i`, within the other filters. */
  function showVariants(i: number) {
    const row = rowAt(i);
    if (row === undefined) return;
    filter = { ...filter, variants_of: row };
    showTab("photos");
    run();
  }
  /** How many variants the image of the photo at `i` has, once its page has loaded. */
  const variantsAt = (i: number) => variantPages.get(Math.floor(i / PAGE))?.get(i % PAGE) ?? 1;
  let writing = $state(false);
  let showBackups = $state(false);
  /** Write the queue to Capture One by itself; off unless turned on. */
  let autosaveOn = $state(false);
  /** The History tab is on for this catalog (Settings › History). Off, the tab is hidden, a
   *  History pick leaves the filter, and the log keeps only what 0.5 kept. Shown once the
   *  catalog says it is on, so a tab remembered from last time asks nothing of it before. */
  let historyOn = $state(false);
  let autosaveState = $state<api.AutosaveState>({ state: "off" });
  let editError = $state<string | null>(null);
  // An error stays a while (longer than a note), then goes: what went wrong before is no
  // longer what the footer says now. A click lets it go sooner.
  $effect(() => {
    if (!editError) return;
    const gone = setTimeout(() => (editError = null), 10_000);
    return () => clearTimeout(gone);
  });
  /** A word on what an edit did, shown a few seconds in the footer. */
  let editNote = $state<string | null>(null);
  /** A button beside the note: Undo after an edit, Redo after an undo. */
  let noteAction = $state<{ label: string; run: () => unknown } | null>(null);
  let noteTimer: ReturnType<typeof setTimeout>;
  function note(text: string, action: { label: string; run: () => unknown } | null = null) {
    editNote = text;
    noteAction = action;
    clearTimeout(noteTimer);
    noteTimer = setTimeout(() => { editNote = null; noteAction = null; }, action ? 8000 : 4000);
  }
  /** A keystroke edit of many photos, waiting for a yes. */
  let confirming = $state<{ text: string; verb: string; go: () => unknown } | null>(null);
  /** Runs a keystroke's edit of `rows` (the photos it acts on, counted for the question),
   *  asking first when they are more than ASK_ABOVE. */
  function guarded(rows: number[], text: (n: string) => string, verb: string, go: (rows: number[]) => unknown) {
    if (needsAsk(rows.length)) confirming = { text: text(rows.length.toLocaleString()), verb, go: () => go(rows) };
    else go(rows);
  }
  // The edits a key and the photo menu both make, asking first for many photos.
  const rateRows = (rows: number[], stars: number) =>
    guarded(rows, (n) => (stars ? `Rate ${n} photos ${"★".repeat(stars)}?` : `Clear the rating of ${n} photos?`), stars ? "Rate" : "Clear", (r) =>
      applyEdit({ Rating: stars || null }, r),
    );
  /** Grades photos in the album shown (Alt+0–5): C1 Studio's own, never written. */
  const gradeRows = (rows: number[], grade: number) => {
    const album = shownAlbum;
    if (!album || !rows.length) return;
    const what = gradeText(grade, rows.length, album.name);
    guarded(rows, (n) => (grade ? `Grade ${n} photos ${"◆".repeat(grade)} in “${album.name}”?` : `Clear the grade of ${n} photos in “${album.name}”?`), grade ? "Grade" : "Clear", async (r) => {
      try {
        const back = await api.setAlbumGrades(album.id, r.map((row) => [row, grade || null]));
        if (back.length) {
          const done: Done = { grades: back, album: album.id, what };
          undoStack.push(done);
          redoStack = [];
          note(what, undoOf(done));
        }
        editError = null;
      } catch (e) {
        editError = String(e);
      }
      await edited();
    });
  };
  const tagRows = (rows: number[], color: api.Color | null) =>
    guarded(rows, (n) => (color ? `Tag ${n} photos ${color.toLowerCase()}?` : `Clear the colour tag of ${n} photos?`), color ? "Tag" : "Clear", (r) =>
      applyEdit({ Color: color }, r),
    );
  const takeOutRows = (rows: number[], album: api.Collection) =>
    guarded(rows, (n) => `Take ${n} photos out of “${album.name}”?`, "Take out", (r) => applyEdit({ RemoveFromAlbum: album.id }, r));
  const trashRows = (rows: number[]) => guarded(rows, (n) => `Move ${n} photos to the trash?`, "Move to trash", (r) => setBinned(true, r));
  /** The background analysis, for the footer. */
  let analysis = $state<api.AnalysisState | null>(null);
  /** Photos being described by a vision model, for the footer and the AI tab. */
  let describing = $state<api.DescribeState | null>(null);
  /** The photos an AI run would describe: what an edit would reach. */
  let aiTargets = $derived.by(() => {
    void picked.size;
    return targets();
  });
  let thumbs = $state<api.ThumbsState | null>(null);
  /** Photos without a preview of the source's own (Capture One never built it), once counted. */
  let noPreview = $state<number | null>(null);
  let thumbsRetried = 0;
  let countsAt = 0;
  /** What is being dragged: photos (onto an album) or an album (onto a group). */
  let dragging = $state<{ rows: number[] } | { album: string } | null>(null);
  // Each entry undoes one edit (one key press or click, any number of photos).
  type Done =
    | { ops: [number, api.Op][]; what?: string }
    | { remap: number; request: api.RemapRequest }
    | { collection: number; change: api.CollectionChange }
    | { hidden: number[]; on: boolean }
    | { binned: number[]; on: boolean }
    | { grades: [number, number | null][]; album: string; what: string }
    | { cull: api.CullStep; what: string; group: string };
  type Undone =
    | { ops: [number, api.Op][]; what?: string }
    | { request: api.RemapRequest }
    | { change: api.CollectionChange }
    | { hidden: number[]; on: boolean }
    | { binned: number[]; on: boolean }
    | { grades: [number, number | null][]; album: string; what: string }
    | { cull: api.CullStep; what: string; group: string };
  let undoStack: Done[] = [];
  let redoStack: Undone[] = [];

  /** Keyword tree changes queued for Capture One. */
  let remapCount = $state(0);
  let keywordMenu = $state<{ x: number; y: number; node: Node } | null>(null);
  /** The Location tree's right-click menu, and its rename / join dialog. */
  let placeMenu = $state<{ x: number; y: number; node: Node } | null>(null);
  let placeDialog = $state<{ mode: "rename" | "join"; path: string } | null>(null);
  let keywordDialog = $state<{ mode: "rename" | "join" | "group"; start: string } | null>(null);
  /** Albums with changes queued for Capture One (made, renamed, given a rule). */
  let queuedAlbums = $state(new Set<string>());
  /** The Albums tree's menu: on an album, or (`node` null) from the section's + button. */
  let albumMenu = $state<{ x: number; y: number; node: Node | null } | null>(null);
  let albumDialog = $state<{
    mode: "create" | "rename" | "rule" | "delete" | "move";
    kind?: "Album" | "Smart" | "Group";
    collection?: api.Collection;
  } | null>(null);

  // Sidebar layout survives restarts: which branches are open, which sections folded.
  function remembered(key: string): string[] {
    try {
      return JSON.parse(localStorage.getItem(key) ?? "[]");
    } catch {
      return [];
    }
  }
  const expanded = new SvelteSet<string>(remembered("expanded"));
  const folded = new SvelteSet<string>(remembered("folded"));
  let showInfo = $state(!remembered("folded").includes("info"));
  /** The Details column: gone with the panel while the Projects tab's focus mode hides it. */
  let infoOn = $derived(showInfo && !(tab === "projects" && projectsHide.info));
  let showTimeline = $state(!remembered("folded").includes("timeline"));
  // Tile size and shape, remembered too.
  function rememberedTiles(): { tiles: Tiles; shape: Shape } {
    try {
      const t = JSON.parse(localStorage.getItem("tiles") ?? "null");
      const tiles: Tiles =
        t?.by === "count" && t.n >= 1 ? { by: "count", n: Math.min(MAX_COUNT, Math.round(t.n)) }
        : t?.by === "size" && t.px >= MIN_TILE ? { by: "size", px: Math.round(t.px) }
        : DEFAULT_TILES;
      return { tiles, shape: t?.shape === "1:1" ? "1:1" : "3:2" };
    } catch {
      return { tiles: DEFAULT_TILES, shape: "3:2" };
    }
  }
  const start = rememberedTiles();
  let tiles = $state<Tiles>(start.tiles);
  let shape = $state<Shape>(start.shape);
  let layout = $state<Layout>({ cols: 1, width: 170, room: 1000 });
  $effect(() => {
    try {
      localStorage.setItem("tiles", JSON.stringify({ ...tiles, shape }));
    } catch {
      // Not remembered, that's all.
    }
  });
  /** Tiles per row from the box in the header: kept as the window changes. */
  function setCount(value: string) {
    const n = Math.round(+value);
    if (n >= 1) tiles = { by: "count", n: Math.min(MAX_COUNT, n) };
  }

  $effect(() => {
    try {
      localStorage.setItem("expanded", JSON.stringify([...expanded]));
      const hidden = [...(showInfo ? [] : ["info"]), ...(showTimeline ? [] : ["timeline"])];
      localStorage.setItem("folded", JSON.stringify([...folded, ...hidden]));
    } catch {
      // Storage unavailable: the layout just isn't remembered.
    }
  });

  /** The groups the result on screen was counted with. */
  let counted: Dim[] = [];
  // A section shown again needs counts that result doesn't have. (Before the first result,
  // or after a failed query, the next query counts it anyway.)
  $effect(() => {
    const now = dims;
    untrack(() => { if (result && now.some((d) => !counted.includes(d))) run(true); });
  });
  $effect(() => allowPlaceLookups(settings.onlineMap));
  let showSettings = $state(false);
  /** The list of keys (`?`). */
  let showKeys = $state(false);
  /** The Settings tab it opens on: AI from the AI tab, else the sidebar's sections. */
  let settingsTab = $state<"sidebar" | "ai">("sidebar");
  /** A section header's right-click menu. */
  let sectionMenu = $state<{ x: number; y: number; key: SectionKey } | null>(null);
  function hideSection(key: SectionKey) {
    const s = settings.sections.find((s) => s.key === key);
    if (s) s.hidden = true;
  }

  // Each query gets a number; answers to older ones are dropped.
  let generation = 0;
  // The result's photos, fetched a page at a time as the grid reaches them. A new result
  // swaps in a new map, so the variable itself must be reactive too: cells already on
  // screen would otherwise keep reading the old one and show the previous result's photos.
  let pages = $state.raw(new SvelteMap<number, number[]>());
  /** Page → positions in it of the photos whose file is offline; swapped with `pages`. */
  let offlinePages = $state.raw(new SvelteMap<number, Set<number>>());
  /** Page → position in it → how many variants that photo's image has (several only). */
  let variantPages = $state.raw(new SvelteMap<number, Map<number, number>>());
  /** Page → position in it → [stars, colour label's place + 1, grade in the album shown]
   *  (rated, labelled or graded only). */
  let markPages = $state.raw(new SvelteMap<number, Map<number, [number, number, number]>>());
  function marksOf(r: api.QueryResult): Map<number, [number, number, number]> {
    const out = new Map(r.marks.map(([at, stars, label]) => [at, [stars, label, 0] as [number, number, number]]));
    for (const [at, grade] of r.grades ?? []) out.set(at, [out.get(at)?.[0] ?? 0, out.get(at)?.[1] ?? 0, grade]);
    return out;
  }
  const hasMarks = (r: api.QueryResult) => r.marks.length > 0 || (r.grades?.length ?? 0) > 0;
  /** Stars and colour tags drawn on the tiles. */
  let tileMarks = $state(!readFlag("tileMarksOff"));
  function markAt(i: number): { stars: number; color: string | null; tag: string | null; grade: number } | null {
    const m = markPages.get(Math.floor(i / PAGE))?.get(i % PAGE);
    if (!m) return null;
    const tag = m[1] ? COLOR_NAMES[m[1] - 1].toLowerCase() : null;
    return { stars: m[0], color: tag && COLORS[tag], tag, grade: m[2] };
  }
  let loading = new Map<number, Promise<void>>();

  /** Runs the filter. `keep` re-runs it in place after an edit: same scroll, same picks.
   *  `byRow`: a single pick stays on its photo, wherever it now is (the map moved),
   *  rather than on its place in the grid. Otherwise it is a new filter: the photos picked
   *  (or `how.restore`'s) stay picked where it still shows them, and the filter left is a
   *  step back (see `Step`). */
  async function run(keep = false, byRow = false, how: Step = {}) {
    const mine = ++generation;
    // Overtaking a new filter still looking for its picks (the map moved, a count was
    // needed): this run finishes that, as the same step.
    if (keep && carried) {
      keep = byRow = false;
      how = { restore: carried, travelling: true };
    }
    // A new filter: what was picked is looked for in it, and what was shown is kept to go
    // back to. Picks a run overtaken was still looking for are this one's to look for.
    const was = keep ? null : (how.restore ?? carried ?? untrack(pickedNow));
    if (was) {
      carried = was;
      untrack(() => leaving(was, how));
    }
    untrack(() => (filter = gradeKept(following(filter), shownAlbum?.id)));
    const asked = asking($state.snapshot(filter));
    const keepRow = keep && byRow && picked.size <= 1 && selected !== null ? focusRow : undefined;
    const kept = keepRow === undefined ? null : api.position(asked, { ...ordered }, keepRow).catch(() => null);
    let where: number | null = null;
    const groups = dims;
    // Which of the photos shown are hidden, to mark their tiles: none are while hidden.
    if (showHidden || inBin) api.hiddenRows(asked).then((rows) => { if (mine === generation) hiddenHere = new Set(rows); }).catch(() => {});
    else hiddenHere = new Set();
    // Smart albums are counted apart: one query each, so they never hold up the grid.
    if (albumsShown) api.smartCounts(asked).then((c) => { if (mine === generation) smart = new Map(c); }).catch(() => {});
    // The Grade row's counts, the same way.
    const grading = untrack(() => shownAlbum?.id);
    if (albumsShown && grading) api.albumGradeCounts(asked, grading).then((c) => { if (mine === generation) gradeCounts = c; }).catch(() => {});
    else gradeCounts = null;
    try {
      // In an album, with its grades (and Album grade sorting by them), as the other pages.
      const first = api.query(asked, {
        ...ordered, limit: PAGE, offset: 0, facets: groups, facets_ignore_own: true,
      });
      // A photo picked while this ran is the one kept: by its row, as the grid it was picked
      // in goes. Several picked go as after an edit.
      let keptRow = keepRow;
      if (kept) {
        where = await kept;
        if (mine !== generation) return;
        if (picked.size > 1) keptRow = undefined;
        else if (focusRow !== keepRow) {
          keptRow = focusRow;
          where = keptRow === undefined ? null : await api.position(asked, { ...ordered }, keptRow).catch(() => null);
          if (mine !== generation) return;
        }
      }
      // In place, the pages on screen and the focused photo's (and the next, for the viewer)
      // are read again alongside the first and swapped in with the result in one go: until
      // then the grid and the details panel keep the old ones.
      const shown = grid?.range() ?? [0, 0];
      const offline = new Map<number, Set<number>>();
      const variants = new Map<number, Map<number, number>>();
      const marks = new Map<number, Map<number, [number, number, number]>>();
      const { result: r, pages: fresh } = keep
        ? await refreshPages(
            first,
            (total) => {
              const at = Math.min(where ?? selected ?? 0, total - 1);
              return [shown, [at, at + 2]];
            },
            result?.total ?? 0,
            (page) => api.query(asked, { ...ordered, limit: PAGE, offset: page * PAGE }).then((p) => {
              if (p.offline.length) offline.set(page, new Set(p.offline));
              if (p.variants.length) variants.set(page, new Map(p.variants));
              if (hasMarks(p)) marks.set(page, marksOf(p));
              return p.rows;
            }),
          )
        : await first.then((r) => ({ result: r, pages: new Map([[0, r.rows]]) }));
      if (mine !== generation) return;
      if (r.offline.length) offline.set(0, new Set(r.offline));
      if (r.variants.length) variants.set(0, new Map(r.variants));
      if (hasMarks(r)) marks.set(0, marksOf(r));
      result = r;
      counted = groups;
      pages = new SvelteMap(fresh);
      offlinePages = new SvelteMap(offline);
      variantPages = new SvelteMap(variants);
      markPages = new SvelteMap(marks);
      loading = new Map();
      error = null;
      onScreen = shownNow();
      if (keptRow !== undefined) {
        // Set with the pages, so the focus never passes over the photo now at its old place;
        // one gone from the result leaves nothing picked, not whatever took its place.
        picked.clear();
        selected = anchor = null;
        if (where === null) return;
        if (rowAt(where) === undefined) {
          await need(where, where + 1);
          if (mine !== generation) return;
        }
        holdMap = keptRow;
        selected = anchor = where;
        picked.add(keptRow);
        await tick();
        holdMap = null;
        if (mine === generation) grid?.reveal(where);
      } else if (keep) {
        if (selected !== null && selected >= r.total) selected = r.total ? r.total - 1 : null;
        await followPicks(mine, asked);
      } else if (was) {
        const lost = await keepPicks(mine, asked, was);
        // Said for a filter picked here; going back or forward, Back would not find them.
        if (mine === generation && lost && was.picks.length > 1 && !how.travelling) {
          notice = { kind: "outside", lost, total: was.picks.length };
        }
      }
    } catch (e) {
      if (mine === generation) {
        error = String(e);
        carried = null;
      }
    }
  }

  const pickedNow = (): Picks => ({ picks: [...picked], focus: selected === null ? undefined : focusRow });
  /** The picks a new filter is looking for, until it has them in: a newer run that overtakes
   *  it looks for these, not for the selection it found cleared. Picking anew drops them. */
  let carried: Picks | null = null;

  /**
   * After a new filter ran: the photos picked before that it still shows stay picked, and
   * the focus stays on the focused one, or moves to the first of them, scrolled to; with
   * none of them left, the grid starts at the top with nothing picked. Says how many of the
   * picked photos it no longer shows.
   */
  async function keepPicks(mine: number, asked: Filter, was: Picks): Promise<number> {
    picked.clear();
    selected = anchor = null;
    const found = await api.positions(asked, { ...ordered }, wantedRows(was)).catch(() => []);
    if (mine !== generation) return 0;
    const { kept, at, lost } = keptPicks(was, found);
    if (at === null) {
      carried = null;
      viewing = false;
      grid?.reset();
      return lost;
    }
    await need(at, at + 1);
    if (mine !== generation) return 0;
    carried = null;
    const row = rowAt(at);
    for (const r of kept) picked.add(r);
    // The map stays where it is: the photo was picked before, not just now.
    holdMap = row ?? null;
    selected = anchor = at;
    focusRow = row;
    if (row !== was.focus) viewing = false;
    await tick();
    holdMap = null;
    if (mine === generation) grid?.center(at);
    return lost;
  }

  // Back and forward through the filters shown (Alt+← and Alt+→).
  const trail = new Trail();
  let canBack = $state(false);
  let canForward = $state(false);
  /** The filter on screen, once its result is in: what a new one leaves. */
  let onScreen: Shown | null = null;
  /** How a new filter came: `restore` picks these instead of the photos picked now;
   *  `travelling` is no new step and nothing said (going back or forward, or finishing a
   *  run overtaken); steps of one `kind` in a row
   *  (typing a search, clicking tiles) are one step back. */
  type Step = { restore?: Picks; travelling?: boolean; kind?: "search" | "tile" };
  // The filter kept is the one searched for, tokens still in the box included: a token typed
  // is a step, and going back or forward to it brings its tokens back as filters.
  const shownNow = (): Shown => ({
    filter: $state.snapshot(current), sortField, sortReversed, combine: $state.snapshot(combine), either: [...either], bin: inBin, hidden: showHidden,
    tile: mapTile, follow, picks: [],
  });
  function leaving(was: Picks, how: Step) {
    notice = null;
    if (!onScreen || how.travelling) return;
    trail.leave({ ...onScreen, ...was }, shownNow(), how.kind);
    canBack = trail.back.length > 0;
    canForward = trail.forward.length > 0;
  }
  function travel(back: boolean) {
    const now = { ...shownNow(), ...pickedNow() };
    const to = back ? trail.goBack(now) : trail.goForward(now);
    canBack = trail.back.length > 0;
    canForward = trail.forward.length > 0;
    if (!to) return;
    clearTimeout(followTimer);
    clearTimeout(typing);
    // The area as it was: a tile stays the tile, a drawn area keeps the grid off the map's
    // moves (as drawing it did).
    mapTile = to.tile;
    if (!to.follow && to.filter.within && !to.tile) follow = false;
    inBin = to.bin;
    showHidden = to.hidden;
    // Tokens that were still in the box come back as filters: the same photos, the box
    // keeping only the free text.
    filter = to.filter;
    setSearch(to.filter.text ?? "");
    sortField = to.sortField;
    sortReversed = to.sortReversed;
    combine = to.combine;
    either = to.either;
    rememberSort();
    run(false, false, { restore: { picks: to.picks, focus: to.focus }, travelling: true });
  }
  /** The footer's word on the selection: picked photos the new filter left out, or the
   *  filter having followed an edit (and how many of the photos it does not show). */
  let notice = $state<{ kind: "outside" | "followed"; lost: number; total: number } | null>(null);
  $effect(() => {
    if (notice?.kind !== "followed") return;
    const gone = setTimeout(() => (notice = null), 8000);
    return () => clearTimeout(gone);
  });

  /**
   * After an edit re-ran the filter in place: photos that left the result leave the
   * selection, and a single selection follows the focus to whatever photo now sits there
   * (removing `animal` under an `animal` filter moves on to the next photo).
   */
  async function followPicks(mine: number, asked: Filter) {
    if (picked.size > 1) {
      const all = new Set((await api.positions(asked, { ...ordered }, [...picked])).map(([row]) => row));
      if (mine !== generation) return;
      for (const row of [...picked]) if (!all.has(row)) picked.delete(row);
    }
    if (picked.size <= 1) {
      if (selected !== null) await need(selected, selected + 1);
      if (mine !== generation) return;
      picked.clear();
      const row = selected === null ? undefined : rowAt(selected);
      if (row !== undefined) picked.add(row);
    }
  }

  const rowAt = (i: number) => rowIn(pages, i);
  // The focused photo follows `selected` once its page is in.
  $effect(() => {
    if (selected === null) focusRow = undefined;
    else {
      const row = rowAt(selected);
      if (row !== undefined) focusRow = row;
    }
  });

  function load(page: number): Promise<void> {
    const pending = loading.get(page);
    if (pending) return pending;
    const mine = generation;
    const into = pages;
    const intoOffline = offlinePages;
    const intoVariants = variantPages;
    const intoMarks = markPages;
    const p = api.query(asking($state.snapshot(filter)), { ...ordered, limit: PAGE, offset: page * PAGE })
      .then((r) => {
        if (mine !== generation) return;
        if (r.offline.length) intoOffline.set(page, new Set(r.offline));
        if (r.variants.length) intoVariants.set(page, new Map(r.variants));
        if (hasMarks(r)) intoMarks.set(page, marksOf(r));
        into.set(page, r.rows);
      })
      .catch((e) => { if (mine === generation) error = String(e); });
    loading.set(page, p);
    return p;
  }

  /** Loads whatever of positions [from, to) is missing. */
  function need(from: number, to: number): Promise<unknown> {
    const wanted = [];
    for (let page = Math.floor(from / PAGE); page * PAGE < to; page++) {
      if (!pages.has(page)) wanted.push(load(page));
    }
    return Promise.all(wanted);
  }

  /** Reads everything again; `keep` holds the scroll and selection (after a sync). */
  async function refresh(keep = false) {
    try {
      status = await api.status();
      source.wording = status.wording;
      progress = status.progress;
      // A sync that failed before the window was listening (at start, or on opening
      // another catalog) still says so.
      syncFailed = status.sync_error;
      if (syncFailed) syncNote = "sync failed";
      await refreshCollections();
      await refreshKeywords();
      await refreshQueued();
      await run(keep);
    } catch (e) {
      error = String(e);
      if (!status) choosingSource = true;
    }
  }

  /** Opens the catalog this window was started on again: after another window that held its
   *  library is closed, or whatever else made opening it fail. */
  let retrying = $state(false);
  async function retryOpen() {
    retrying = true;
    try {
      const current = (await api.sources()).current;
      if (!current) {
        choosingSource = true;
        return;
      }
      await api.openSource(current);
      location.reload();
    } catch (e) {
      error = String(e);
    } finally {
      retrying = false;
    }
  }

  /** Reads what the open source holds; at start, once it is open. */
  function loadSource() {
    loaded = true;
    refresh();
    api.autosave().then(([on, state]) => { autosaveOn = on; autosaveState = state; }).catch(() => {});
    api.historyEnabled().then(showsHistory).catch(() => {});
    api.settingsProblem().then((p) => { if (p) editError = `Settings: ${p}`; }).catch(() => {});
    api.analysisState().then((s) => (analysis = s)).catch(() => {});
    api.describeState().then((s) => (describing = s)).catch(() => {});
    api.thumbsState().then((s) => (thumbs = s)).catch(() => {});
    api.noPreviewCount().then((n) => (noPreview = n)).catch(() => {});
  }

  onMount(() => {
    const unwatch = api.watchBrokenImages();
    const off = [
      // The dialog while a source opens. The one the app started with has no session yet:
      // the window reads it when it is ready.
      listen<api.Startup | null>("startup-progress", (e) => {
        startup = e.payload;
        if (!e.payload && !loaded) loadSource();
      }),
      listen<api.ThumbsState>("thumbs", (e) => {
        thumbs = e.payload;
        // While a run makes them, tiles that showed nothing pick up their new thumbnails
        // every few seconds. (Photos that failed are not tried again until "Try again".)
        if (e.payload.running && Date.now() - thumbsRetried > 3000) {
          thumbsRetried = Date.now();
          api.retryBrokenImages();
        }
      }),
      listen("thumbs-done", () => api.retryBrokenImages()),
      listen<number | null>("no-preview", (e) => { noPreview = e.payload; }),
      // The details panel reads the photo (and its history) again: Capture One may have changed it.
      listen("library-changed", () => { syncNote = ""; syncFailed = null; version++; refresh(true); }),
      listen<api.SourceProgress | null>("source-progress", (e) => { progress = e.payload; }),
      listen<string>("sync-failed", (e) => { syncNote = "sync failed"; syncFailed = e.payload; }),
      listen<api.AutosaveState>("autosave", (e) => { autosaveState = e.payload; }),
      listen("queue-written", () => { edited(); }),
      listen<api.AnalysisState>("analysis", (e) => {
        analysis = e.payload;
        // Counts catch up now and then while photos are measured.
        if (Date.now() - countsAt > 20000) {
          countsAt = Date.now();
          run(true);
        }
      }),
      listen("analysis-done", () => { version++; analysed++; refresh(true); }),
      listen<api.DescribeState>("describe", (e) => { describing = e.payload; }),
      listen("describe-done", () => { version++; }),
    ];
    // Listening first, so the end of start-up is not missed between the question and the answer.
    Promise.all(off)
      .then(() => api.startupProgress())
      .then((p) => {
        if (!p) loadSource();
        else if (!loaded) startup = p;
      })
      .catch(() => loadSource());
    // The startup sync reports only changes; an unchanged catalog says nothing.
    const quiet = setTimeout(() => { if (syncNote === "syncing…") syncNote = ""; }, 3000);
    return () => { clearTimeout(quiet); unwatch(); off.forEach((p) => p.then((f) => f())); };
  });

  async function refreshQueued() {
    const list = await api.pending();
    const by = new Map<number, string[]>();
    for (const p of list) {
      if (p.row === null) continue;
      const field = p.key.slice(p.key.lastIndexOf("\u001f") + 1);
      by.set(p.row, [...(by.get(p.row) ?? []), field]);
    }
    queued = by;
    remapCount = (await api.remaps()).length;
    const albumChanges = await api.collectionChanges();
    queuedAlbums = new Set(albumChanges.map(([, , id]) => id));
    queuedCount = list.length + remapCount + albumChanges.length;
  }

  /** The albums, after a change here or a sync. An album picked in the filter that is
   *  gone (deleted, or written and back under Capture One's own id) is let go. */
  async function refreshCollections() {
    collections = await api.collections();
    const ids = new Set(collections.map((c) => c.id));
    for (const key of ["collections", "not_in_collections"] as const) {
      const kept = filter[key]?.filter((id) => ids.has(id));
      if (kept && kept.length !== filter[key]?.length) filter = { ...filter, [key]: kept.length ? kept : undefined };
    }
  }

  /** Queues an album change (shown at once), undoable like any edit. `fill` puts the
   *  picked photos into a new album as well. */
  async function applyCollection(change: api.CollectionChange, fill = false) {
    const [seq, queuedChange] = await api.changeCollection(change);
    undoStack.push({ collection: seq, change: queuedChange });
    redoStack = [];
    editError = null;
    await refreshCollections();
    if (fill && "Create" in queuedChange) await applyEdit({ AddToAlbum: queuedChange.Create.id });
    else await edited();
  }

  async function refreshKeywords() {
    const uses = await api.keywords();
    keywordUses = usesWithin(uses);
    keywordList = uses.sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).map(([k]) => k);
  }

  /** Counts the keyword uses again after an edit, while rare keywords are being hidden:
   *  adding or removing keywords moves a keyword across the line. */
  function recountKeywords() {
    if (keywordRare === "0") return;
    api.keywords().then((uses) => (keywordUses = usesWithin(uses))).catch(() => {});
  }

  /** Queues a keyword tree change (shown at once), undoable like any edit. */
  async function applyRemap(request: api.RemapRequest) {
    const seq = await api.remapKeywords(request);
    undoStack.push({ remap: seq, request });
    redoStack = [];
    editError = null;
    await refreshKeywords();
    await edited();
  }

  async function quickRemap(request: api.RemapRequest) {
    keywordMenu = null;
    try {
      await applyRemap(request);
    } catch (e) {
      editError = String(e);
    }
  }

  /** The photos an edit applies to: the photo active in a comparison, else the picked
   *  ones, else the focused one. */
  function targets(): number[] {
    if (culling) return culling.row === undefined ? [] : [culling.row];
    if (comparing) return [comparing.rows[comparing.active]];
    if (picked.size) return [...picked];
    const row = selected === null ? mapRow ?? undefined : focusRow;
    return row === undefined ? [] : [row];
  }

  /** What an edit changed: its photos, and the edit itself when it is one. */
  type EditDone = { rows: number[]; edit?: api.Edit };

  /** Suggestions accepted (in the AI tab, or a guess on the map): one undo step. */
  async function aiAccepted(undo: [number, api.Op][]) {
    if (undo.length) {
      undoStack.push({ ops: undo });
      redoStack = [];
      note(`Queued suggestions for ${opRows(undo).toLocaleString()} photo${opRows(undo) === 1 ? "" : "s"}`);
    }
    editError = null;
    await edited(rowsOf(undo));
  }

  async function edited(done?: EditDone) {
    const focus = selected === null ? undefined : focusRow;
    version++;
    recountKeywords();
    await refreshQueued();
    // Asked before the filter runs again, so an edit it follows shows no empty grid first.
    if (done?.rows.length && (await followEdit(done, focus))) return;
    await run(true);
  }

  /** The edit took every photo out of the filter: the filter goes where they went, with them
   *  picked, if it can (see lib/follow.ts). Says whether it did. */
  async function followEdit(done: EditDone, focus: number | undefined): Promise<boolean> {
    if (inBin) return false;
    const mine = generation;
    try {
      const now = $state.snapshot(filter);
      if ((await api.query(asking(now), { ...ordered, limit: 0 })).total) return false;
      const sel = await api.selectionSummary(done.rows);
      if (mine !== generation) return false;
      const next = followFilter(now, sel, done.rows.length, done.edit, anyJoined());
      if (!next) return false;
      // Only to a filter that shows them: one the edit left empty for another reason stays.
      const found = await api.positions(asking(next), { ...ordered }, done.rows);
      if (!found.length || mine !== generation) return false;
      for (const p of next.places_under ?? []) openPlace(p);
      filter = next;
      const ran = run(false, false, { restore: { picks: done.rows, focus: focus !== undefined && done.rows.includes(focus) ? focus : done.rows[0] } });
      const its = generation;
      await ran;
      if (its === generation) notice = { kind: "followed", lost: done.rows.length - found.length, total: done.rows.length };
      return true;
    } catch (e) {
      editError = String(e);
      return false;
    }
  }

  // Copy and paste between photos. The clipboard holds the photo as it was when copied,
  // and which fields to take from it; it survives restarts.
  type Clipboard = { from: api.Photo; fields: api.CopyField[] };
  function rememberedClip(): Clipboard | null {
    try {
      const c = JSON.parse(localStorage.getItem("clipboard") ?? "null");
      return c?.from && Array.isArray(c.fields) ? c : null;
    } catch {
      return null;
    }
  }
  let clipboard = $state<Clipboard | null>(rememberedClip());
  let copying = $state<api.Photo | null>(null);
  /** What the picked photos have, read together; null for one. A reply for the pick before
   *  stays while the new one is read, so the panel dims it rather than going blank. */
  let selection = $state.raw<{ rows: number[]; data: api.Selection } | null>(null);
  let selectionError = $state<string | null>(null);
  // Not state: one read at a time. Picks changing faster (Shift+arrow over a big range) wait
  // for it, and then the newest pick is read once.
  let selectionReading = false;
  let selectionAgain = false;
  function readSelection() {
    if (selectionReading) {
      selectionAgain = true;
      return;
    }
    if (picked.size < 2 || !showInfo) {
      selection = null;
      return;
    }
    selectionReading = true;
    const rows = [...picked];
    api.selectionSummary(rows)
      .then((data) => {
        selection = { rows, data };
        selectionError = null;
      })
      .catch((e) => (selectionError = String(e)))
      .finally(() => {
        selectionReading = false;
        if (selectionAgain) {
          selectionAgain = false;
          readSelection();
        }
      });
  }
  $effect(() => {
    void [...picked];
    void version;
    void showInfo;
    untrack(readSelection);
  });
  /** Whether `selection` is about the photos picked now. */
  let selectionNow = $derived(!!selection && sameRows(selection.rows, new Set(picked)));
  /** How many of the picked photos have edits waiting. */
  let queuedPicked = $derived(picked.size > 1 ? [...picked].filter((r) => queued.has(r)).length : 0);
  /** Sync: the focused photo, whose fields go onto the rest of the selection. */
  let syncing = $state<{ from: api.Photo; row: number } | null>(null);
  /** Paste…: the photos the clipboard goes onto, with a choice of fields and how. */
  let pasting = $state<number[] | null>(null);
  /** What was pasted last, and how: Ctrl+V does the same again. */
  function rememberedPaste(): api.CopyField[] | null {
    try {
      const f = JSON.parse(localStorage.getItem("pasteFields") ?? "null");
      return Array.isArray(f) ? f : null;
    } catch {
      return null;
    }
  }
  let pasteFields = $state<api.CopyField[] | null>(rememberedPaste());
  $effect(() => {
    try {
      localStorage.setItem("pasteFields", JSON.stringify(pasteFields));
    } catch {
      // Not remembered, that's all.
    }
  });

  $effect(() => {
    try {
      localStorage.setItem("clipboard", JSON.stringify(clipboard));
    } catch {
      // Not remembered across restarts, that's all.
    }
  });
  let clipText = $derived(
    clipboard &&
      `${clipboard.from.file.name}: ${[...new Set(clipboard.fields.map((f) => FIELD_NAMES[f] ?? f))].join(", ")}`,
  );

  /** Copy… from `from` (the photo right-clicked), else the active or focused photo. */
  async function openCopy(from?: number) {
    const row = from ?? (culling ? culling.row : comparing ? comparing.rows[comparing.active] : selected === null ? undefined : focusRow);
    if (row === undefined) return;
    copying = await api.photo(row);
  }

  async function openSync() {
    const row = selected === null ? undefined : focusRow;
    // Comparing, edits reach the active photo alone: there is no rest to copy into.
    if (comparing || culling || row === undefined || picked.size < 2) return;
    const from = await api.photo(row);
    if (from) syncing = { from, row };
  }

  /** Puts fields of `from` on the rest of the selection; they stay on the clipboard too. */
  async function sync({ from, row }: { from: api.Photo; row: number }, fields: api.CopyField[], fill: boolean) {
    clipboard = { from, fields };
    pasteFields = null;
    await pasteRows(targets().filter((r) => r !== row), from, fields, fill);
  }

  async function pasteClip(fill = false) {
    if (clipboard) await pasteRows(targets(), clipboard.from, pasteFields ?? clipboard.fields, fill);
  }

  async function pasteRows(rows: number[], from: api.Photo, fields: api.CopyField[], fill: boolean) {
    if (!rows.length) return;
    try {
      const undo = await api.paste(rows, from, fields, fill);
      if (undo.length) {
        undoStack.push({ ops: undo });
        redoStack = [];
        const n = new Set(undo.map(([r]) => r)).size;
        note(`${fill ? "Merged into" : "Pasted onto"} ${n.toLocaleString()} photo${n === 1 ? "" : "s"}`);
      } else {
        note(`Nothing to ${fill ? "merge" : "paste"}: ${rows.length === 1 ? "the photo holds" : "the photos hold"} these values already`);
      }
      editError = null;
    } catch (e) {
      editError = String(e);
    }
    await edited({ rows });
  }

  /** What runs now, for the footer: an edit on many photos takes a while. */
  let busy = $state<string | null>(null);
  let running = 0;
  async function working(note: string, run: () => Promise<void>) {
    running++;
    busy = note;
    try {
      await run();
    } finally {
      if (--running === 0) busy = null;
    }
  }
  /** How many photos an undo or redo of these ops touches. */
  const opRows = (ops: [number, api.Op][]) => new Set(ops.map(([row]) => row)).size;
  /** The photos ops touch, for `edited` to follow. */
  const rowsOf = (ops: [number, api.Op][]): EditDone => ({ rows: [...new Set(ops.map(([row]) => row))] });

  /** Edits `rows`, saying so with an Undo button. The undo step it made, if any: a caller
   *  that says more itself keeps the button with `undoOf`. */
  async function applyEdit(edit: api.Edit, rows = targets()): Promise<Done | null> {
    if (!rows.length) return null;
    let made: Done | null = null;
    await working(editingNote("edit", rows.length), async () => {
      try {
        const back = await api.edit(rows, edit);
        const album = "AddToAlbum" in edit ? edit.AddToAlbum : "RemoveFromAlbum" in edit ? edit.RemoveFromAlbum : null;
        const what = describeEdit(edit, rows.length, album === null ? undefined : byId.get(album)?.name);
        if (back.length) {
          made = { ops: back, what };
          undoStack.push(made);
          redoStack = [];
        }
        editError = null;
        await edited({ rows, edit });
        note(made ? what : `Nothing to change: ${what}`, made && undoOf(made));
        return;
      } catch (e) {
        editError = String(e);
      }
      await edited({ rows, edit });
    });
    return made;
  }

  // The footer's Undo (Redo) button is for the step it names: once another one is on top
  // of the stack, it does nothing but go, rather than undo something else.
  const undoOf = (entry: Done) => ({
    label: "Undo",
    run: () => (undoStack.at(-1) === entry ? undo() : note("That is no longer the last change: Ctrl+Z undoes the last one")),
  });
  const redoOf = (entry: Undone) => ({
    label: "Redo",
    run: () => (redoStack.at(-1) === entry ? redo() : note("Nothing to redo: another change came since")),
  });

  /** How many photos an undo or redo touches, when it is about photos. */
  const doneRows = (d: Done | Undone) =>
    "ops" in d ? opRows(d.ops) : "hidden" in d ? d.hidden.length : "binned" in d ? d.binned.length : null;

  function undo() {
    const last = undoStack.at(-1);
    if (last) return working(editingNote("undo", doneRows(last)), undoNow);
  }

  function redo() {
    const last = redoStack.at(-1);
    if (last) return working(editingNote("redo", doneRows(last)), redoNow);
  }

  /** Hides the photos edited here from every view (`on`), or shows them again. A mark of
   *  C1 Studio's own: nothing is queued for Capture One. */
  async function setHidden(on: boolean, rows = targets()) {
    if (!rows.length) return;
    await working(on ? `hiding ${rows.length.toLocaleString()}…` : `showing ${rows.length.toLocaleString()}…`, async () => {
      try {
        const changed = await api.setHidden(rows, on);
        if (changed.length) {
          undoStack.push({ hidden: changed, on });
          redoStack = [];
          syncNote = hiddenNote(changed.length, on);
        }
        editError = null;
      } catch (e) {
        editError = String(e);
      }
      await edited();
    });
  }
  /** `h`: hides the photos edited here, or shows them again when all of them are hidden. Asks
   *  the library which are hidden: the tiles' marks are only known while hidden ones are shown,
   *  and may still be on their way. */
  let hiding = false;
  async function toggleHidden() {
    if (hiding) return;
    hiding = true;
    try {
      const rows = targets();
      const hidden = new Set(await api.hiddenOf(rows));
      await setHidden(hides(rows, hidden), rows);
    } catch (e) {
      editError = String(e);
    } finally {
      hiding = false;
    }
  }
  /** Whether every photo edited here is hidden: what the Hide button offers. */
  let targetsHidden = $state(false);
  $effect(() => {
    const rows = targets();
    void version;
    if (!rows.length) {
      targetsHidden = false;
      return;
    }
    api.hiddenOf(rows).then((h) => { if (targets().join() === rows.join()) targetsHidden = h.length === rows.length; }).catch(() => {});
  });
  /** Moves the photos edited here to the trash (`on`), out of every view but the trash's, or
   *  restores them. Nothing reaches the source until the trash is emptied. */
  async function setBinned(on: boolean, rows = targets()) {
    if (!rows.length) return;
    await working(on ? `deleting ${rows.length.toLocaleString()}…` : `restoring ${rows.length.toLocaleString()}…`, async () => {
      try {
        const changed = await api.setBinned(rows, on);
        if (changed.length) {
          undoStack.push({ binned: changed, on });
          redoStack = [];
          syncNote = binNote(changed.length, on);
        }
        editError = null;
      } catch (e) {
        editError = String(e);
      }
      await binChanged();
    });
  }
  /** What the Delete keys move to the trash: in the viewer, only the photo shown (the next one
   *  takes its place), else the photos edited here. */
  const deleting = () => (viewing && focusRow !== undefined ? [focusRow] : targets());
  /** Delete while comparing: the active photo goes to the trash, or out of the album shown
   *  as in the grid, and out of the comparison, which closes when fewer than two are left. */
  async function deleteCompared(fromAlbum: boolean) {
    if (!comparing) return;
    const row = comparing.rows[comparing.active];
    const album = shownAlbum;
    if (fromAlbum && album) {
      await applyEdit({ RemoveFromAlbum: album.id }, [row]);
    } else await setBinned(true, [row]);
    // The keys stayed live meanwhile: the active photo may be another one by now.
    if (!comparing || editError) return;
    comparing = removeRow(comparing.rows, row, comparing.active);
  }
  /** After photos went into the trash or out of it: the views and its count follow. */
  async function binChanged() {
    await edited();
    api.status().then((s) => (status = s)).catch(() => {});
    if (viewing && !result?.total) viewing = false;
  }
  /** Shows the trash, or leaves it for the library. */
  function toggleBin() {
    inBin = !inBin;
    run();
  }

  /** Not remembered across starts: hidden photos are out again whenever the app opens. */
  function toggleShowHidden() {
    showHidden = !showHidden;
    run();
  }

  async function undoNow() {
    const last = undoStack.pop();
    if (!last) return;
    // An undo can empty the filter as the edit did: it follows the photos back.
    const done = "ops" in last ? rowsOf(last.ops) : undefined;
    try {
      if ("cull" in last) {
        const back: Undone = { cull: await api.cullRevert(last.cull), what: last.what, group: last.group };
        redoStack.push(back);
        editError = null;
        await cullTurned(last.group, false);
        note(`Undone: ${last.what}`, redoOf(back));
        return;
      }
      if ("grades" in last) {
        const back: Undone = { grades: await api.setAlbumGrades(last.album, last.grades), album: last.album, what: last.what };
        redoStack.push(back);
        editError = null;
        await edited();
        note(`Undone: ${last.what}`, redoOf(back));
        return;
      }
      if ("hidden" in last) {
        await api.setHidden(last.hidden, !last.on);
        redoStack.push(last);
      } else if ("binned" in last) {
        await api.setBinned(last.binned, !last.on);
        redoStack.push(last);
        await binChanged();
        return;
      } else if ("ops" in last) {
        const back: Undone = { ops: await api.editOps(last.ops), what: last.what };
        redoStack.push(back);
        if (last.what) {
          editError = null;
          await edited(done);
          note(`Undone: ${last.what}`, redoOf(back));
          return;
        }
      } else if ("collection" in last) {
        await api.undoCollection(last.collection);
        redoStack.push({ change: last.change });
        await refreshCollections();
      } else {
        // The photos it touched are read from Capture One again: a moment on a big catalog.
        syncNote = "undoing the keyword change…";
        await api.undoRemap(last.remap);
        syncNote = "";
        redoStack.push({ request: last.request });
        version++;
        await refresh(true);
        return;
      }
      editError = null;
    } catch (e) {
      editError = String(e);
      syncNote = "";
    }
    await edited(done);
  }

  async function redoNow() {
    const last = redoStack.pop();
    if (!last) return;
    const done = "ops" in last ? rowsOf(last.ops) : undefined;
    try {
      if ("cull" in last) {
        const again: Done = { cull: await api.cullRevert(last.cull), what: last.what, group: last.group };
        undoStack.push(again);
        editError = null;
        await cullTurned(last.group, true);
        note(`Redone: ${last.what}`, undoOf(again));
        return;
      }
      if ("grades" in last) {
        const again: Done = { grades: await api.setAlbumGrades(last.album, last.grades), album: last.album, what: last.what };
        undoStack.push(again);
        editError = null;
        await edited();
        note(`Redone: ${last.what}`, undoOf(again));
        return;
      }
      if ("hidden" in last) {
        await api.setHidden(last.hidden, last.on);
        undoStack.push(last);
      } else if ("binned" in last) {
        await api.setBinned(last.binned, last.on);
        undoStack.push(last);
        await binChanged();
        return;
      } else if ("ops" in last) {
        const again: Done = { ops: await api.editOps(last.ops), what: last.what };
        undoStack.push(again);
        if (last.what) {
          editError = null;
          await edited(done);
          note(`Redone: ${last.what}`, undoOf(again));
          return;
        }
      } else if ("change" in last) {
        // The same id as before, so photo edits redone after it still find the album.
        const [seq, change] = await api.changeCollection(last.change);
        undoStack.push({ collection: seq, change });
        await refreshCollections();
      } else {
        undoStack.push({ remap: await api.remapKeywords(last.request), request: last.request });
        await refreshKeywords();
      }
      editError = null;
    } catch (e) {
      editError = String(e);
    }
    await edited(done);
  }

  async function pick(i: number, how?: { add: boolean; range: boolean }) {
    const row = rowAt(i);
    notice = null;
    carried = null;
    if (how?.range && anchor !== null) {
      const [lo, hi] = rangeOf(anchor, i);
      await need(lo, hi + 1);
    }
    anchor = pickAt(picked, anchor, i, rowAt, how, selected !== null ? focusRow : undefined);
    selected = i;
    focusRow = row;
    mapRow = null;
  }

  async function pickAll() {
    if (!result) return;
    const all = await api.query(asking($state.snapshot(filter)), { ...ordered });
    picked.clear();
    for (const r of all.rows) picked.add(r);
  }
  /** Ctrl+I: the photos of the result not picked now (with none picked, all but the
   *  focused one). */
  async function invertPick() {
    if (!result) return;
    const mine = generation;
    const all = await api.query(asking($state.snapshot(filter)), { ...ordered });
    // The filter ran again meanwhile: these rows are not the result shown any more.
    if (mine !== generation) return;
    const rest = inverted(all.rows, new Set(targets()));
    if (!rest) {
      note("Every photo is picked: nothing left to pick");
      return;
    }
    picked.clear();
    for (const r of rest) picked.add(r);
    note(`${picked.size.toLocaleString()} photo${picked.size === 1 ? "" : "s"} picked`);
  }
  /** Ctrl+Shift+A: back to the focused photo alone. */
  function pickFocused() {
    picked.clear();
    const row = selected === null ? undefined : focusRow;
    if (row !== undefined) picked.add(row);
  }

  // Capture One's keys: 0-5 rate, - + * tag red, green, yellow.
  const COLOR_KEYS: Record<string, api.Color> = { "-": "Red", "+": "Green", "*": "Yellow" };

  // Typing searches after a short pause. Tokens typed (`iso:>1600`) narrow the photos as
  // they are typed; Enter, or leaving the box, takes them out of it into filters.
  let typing: ReturnType<typeof setTimeout>;
  let showSearchHelp = $state(false);
  /** The `?` panel's word on filters: what each click does, and the filter bar's words. */
  const FILTER_HELP: [string, string][] = [
    ["Click", "only this value in its section (again: let go)"],
    ["Ctrl+click", "this one too: X-T5 or X100VI"],
    ["Alt+click", "leave it out: Poland except Kraków"],
    ["Shift+click", "or with other sections: Kraków or black & white"],
    ["Right-click", "the same, from a menu (albums, places, keywords)"],
    ["Filter bar", "click a value to leave it out or show it again; × drops it"],
    ["and / or", "click one to switch: keywords or albums all or any; pills and ↔ or"],
  ];
  function onSearch() {
    clearTimeout(typing);
    typing = setTimeout(() => {
      typed = parseSearch(search);
      filter.text = typed.rest.trim() || undefined;
      run(false, false, { kind: "search" });
    }, 150);
  }
  function setSearch(text: string) {
    clearTimeout(typing);
    search = text;
    typed = parseSearch(text);
  }
  function commitSearch() {
    clearTimeout(typing);
    const p = parseSearch(search);
    if (p.keys.length) {
      filter = withSearch(filter, p);
      setSearch(p.left);
    } else {
      typed = p;
    }
    const text = typed.rest.trim() || undefined;
    if (!p.keys.length && text === filter.text) return;
    filter.text = text;
    run(false, false, { kind: "search" });
  }

  // Flat sidebar values ↔ filter fields. A click picks only the value, Ctrl+click adds it,
  // Alt+click leaves it out (see `pick`).
  const cap = (v: string) => v[0].toUpperCase() + v.slice(1);
  /** The colours picked in, or none. */
  const colorsIn = () => (typeof filter.color === "object" ? filter.color.Values : undefined);
  function pickState(dim: Dim, value: string): Pick {
    switch (dim) {
      case "rating": {
        const r = filter.rating;
        if (value === "none") return r === "None" ? "in" : r === "Any" ? "out" : null;
        return sameRating(r, ratingFor(ratingOp, +value)) ? "in" : null;
      }
      case "color": {
        const c = filter.color;
        if (value === "none") return c === "None" ? "in" : c === "Any" ? "out" : null;
        return pickOf(colorsIn(), filter.colors_not, cap(value));
      }
      // As searched for: a format: or orient: token in the box replaces these picks.
      case "camera": return pickOf(current.cameras, current.cameras_not, value);
      case "lens": return pickOf(current.lenses, current.lenses_not, value);
      case "ext": return pickOf(current.ext, current.ext_not, value);
      case "orientation": return pickOf(current.orientation, current.orientation_not, value);
      case "hue": return filter.hues?.includes(value) ? "in" : null;
      case "year": return filter.year === +value ? "in" : null;
      case "country": return filter.country === value ? "in" : null;
      default: return null;
    }
  }

  /** Sections whose values can be added together or left out; the rest hold one value. */
  const MANY: Dim[] = ["color", "camera", "lens", "ext", "orientation", "hue"];
  function toggle(dim: Dim, value: string, mode: PickMode = "only") {
    switch (dim) {
      case "hue": {
        // No "not this colour" in the index: Alt+click is a click.
        const { inc } = pickIn(filter.hues, undefined, value, mode === "out" ? "only" : mode);
        filter = { ...filter, hues: inc };
        break;
      }
      case "rating":
        if (value === "none") {
          const r = filter.rating;
          filter = { ...filter, rating: r === "None" ? "Any" : r === "Any" ? undefined : "None" };
        } else {
          filter = { ...filter, rating: pickState(dim, value) && mode !== "either" ? undefined : ratingFor(ratingOp, +value) };
        }
        break;
      case "color":
        if (value === "none") {
          const c = filter.color;
          filter = { ...filter, color: c === "None" ? "Any" : c === "Any" ? undefined : "None" };
        } else {
          const { inc, exc } = pickIn(colorsIn(), filter.colors_not, cap(value), mode);
          filter = { ...filter, color: inc && { Values: inc as api.Color[] }, colors_not: exc as api.Color[] | undefined };
        }
        break;
      case "camera": {
        const { inc, exc } = pickIn(filter.cameras, filter.cameras_not, value, mode);
        filter = { ...filter, camera: undefined, cameras: inc, cameras_not: exc };
        break;
      }
      case "lens": {
        const { inc, exc } = pickIn(filter.lenses, filter.lenses_not, value, mode);
        filter = { ...filter, lens: undefined, lenses: inc, lenses_not: exc };
        break;
      }
      case "ext": {
        const { inc, exc } = pickIn(filter.ext, filter.ext_not, value, mode);
        filter = { ...filter, ext: inc, ext_not: exc };
        break;
      }
      case "orientation": {
        const { inc, exc } = pickIn(filter.orientation, filter.orientation_not, value, mode);
        filter = { ...filter, orientation: inc, orientation_not: exc };
        break;
      }
      case "year": filter = { ...filter, year: pickState(dim, value) ? undefined : +value }; break;
      case "country": filter = { ...filter, country: pickState(dim, value) ? undefined : value }; break;
      default: return;
    }
    // A flat section's pill has its name (camera, hue, rating…).
    if (mode === "either") joinEither(dim);
    run();
  }

  let ratingOp = $state<RatingOp>("≥");
  /** Sections whose picks combine the other way than their default (keywords or albums on
   *  "any", Main colour or Light problems on "all"). */
  let combine = $state<Combine>({});
  /** Pills that are alternatives to each other ("Kraków or black & white"), by pill id;
   *  the rest narrow as ever. One alone waits for a second. */
  let either = $state<readonly string[]>([]);
  /** The filter as the index is asked: each section's picks joined its way, and the
   *  "either" group's pills as alternatives. */
  function compiled(f: Filter): Filter {
    return withBin(withHidden(eitherPicks(withSearch(f, typed), either, combine), showHidden), inBin);
  }
  function flipCombine(key: CombineKey) {
    combine = flipJoin(combine, key);
    run();
  }
  /** A pill made an alternative to the group's others (Shift+click, or an "and" clicked). */
  function joinEither(...ids: string[]) {
    const next = [...either, ...ids.filter((id, i) => !either.includes(id) && ids.indexOf(id) === i)];
    if (next.length !== either.length) either = next;
  }
  /** A pill back to narrowing with the rest; a group of one is none. */
  function leaveEither(id: string) {
    const next = either.filter((e) => e !== id);
    either = next.length > 1 ? next : [];
    run();
  }
  /** Keywords or albums asked for "any", or an "either" group: a filter an edit cannot follow. */
  const anyJoined = () =>
    joinOf(combine, "keywords") === "any" || joinOf(combine, "albums") === "any" || keptEither(filter, either).length > 0;
  // A section down to one pick goes back to its default, so the next picks are not
  // silently combined the other way; a pill let go leaves the "either" group. The fields
  // are read here, not under untrack, so edits in place (the search text) count too; the
  // state is written only when it changes.
  $effect(() => {
    const kept = keptCombine(filter, untrack(() => combine));
    const group = tidyEither(filter, untrack(() => either));
    untrack(() => {
      if (kept !== combine) combine = kept;
      if (group !== either) either = group;
    });
  });
  /** What the rest of the app asks the index: the filter with each section's join applied. */
  let eff = $derived(compiled(filter));
  // Groups stop standing for their albums when the setting goes off: a group picked then
  // could no longer be let go in the tree, so it goes from the filter.
  $effect(() => {
    if (settings.groupPhotos) return;
    untrack(() => {
      const isGroup = (id: string) => byId.get(id)?.kind === "Group";
      if (!filter.collections?.some(isGroup) && !filter.not_in_collections?.some(isGroup)) return;
      const keep = (ids?: string[]) => ids?.filter((id) => !isGroup(id));
      filter = { ...filter, collections: keep(filter.collections), not_in_collections: keep(filter.not_in_collections) };
      run();
    });
  });
  /** The grade row under the Albums tree: photos of the album shown by their grade in it
   *  (`n`, compared as Stars are), or, with 0, those not graded there, then those graded. */
  function pickGrade(n: number) {
    const album = shownAlbum;
    if (!album) return;
    const g = filter.album_grade?.album === album.id ? filter.album_grade.grade : undefined;
    const grade: api.Presence<api.Range> | undefined = n
      ? g && sameRating(g, ratingFor(ratingOp, n)) ? undefined : ratingFor(ratingOp, n)
      : g === "None" ? "Any" : g === "Any" ? undefined : "None";
    filter = { ...filter, album_grade: grade && { album: album.id, grade } };
    run();
  }
  function setRatingOp(op: RatingOp) {
    const was = ratingParts(filter.rating);
    ratingOp = op;
    if (was) filter = { ...filter, rating: ratingFor(op, was.n) };
    run();
  }
  /** "No album" / "No place" / "No location" rows: off → none → has some → off. */
  function toggleNone(key: "uncollected" | "placed" | "located", e?: MouseEvent) {
    const none = key === "uncollected";
    const v = filter[key];
    // Shift: the row as an alternative to other sections ("no place, or black & white").
    if (e?.shiftKey) {
      if (v === undefined) filter = { ...filter, [key]: none };
      joinEither(pillOf(key));
    } else filter = { ...filter, [key]: v === undefined ? none : v === none ? !none : undefined };
    run();
  }
  function toggleUnkeyworded(e?: MouseEvent) {
    if (e?.shiftKey) {
      filter = { ...filter, unkeyworded: true };
      joinEither("keywords");
    } else filter = { ...filter, unkeyworded: filter.unkeyworded ? undefined : true };
    run();
  }

  // Trees: a click picks only the node, Ctrl+click adds it, Alt+click leaves it out; a
  // click on the only pick lets go.
  function pickAlbum(value: string, mode: PickMode = "only") {
    // A smart album can only be included: the index has no "not this rule".
    if (mode === "out" && byId.get(value)?.kind === "Smart") return;
    // A group stands for the albums under it only where the settings say so.
    if (byId.get(value)?.kind === "Group" && !settings.groupPhotos) return;
    const { inc, exc } = pickIn(filter.collections, filter.not_in_collections, value, mode);
    filter = { ...filter, collections: inc, not_in_collections: exc };
    if (mode === "either") joinEither("albums");
    run();
  }
  /** A value of a many-valued filter field picked (the analysis' groups); there is no
   *  "not" for these, so leaving one out is a plain pick. */
  function toggleList(key: "shape" | "hues" | "light" | "focus", value: string, mode: PickMode = "only") {
    // Brightness and light problems are two cards on one field: a pick in one keeps the other's.
    const card = (v: string) => key !== "light" || LIGHT_PROBLEMS.includes(v) === LIGHT_PROBLEMS.includes(value);
    const { inc } = pickIn(filter[key]?.filter(card), undefined, value, mode === "out" ? "only" : mode);
    const next = [...(filter[key]?.filter((v) => !card(v)) ?? []), ...(inc ?? [])];
    filter = { ...filter, [key]: next.length ? next : undefined };
    if (mode === "either") joinEither(key === "hues" ? "hue" : key);
    run();
  }
  function toggleFlag(flag: "duplicates" | "series" | "analysed") {
    const on = flag === "analysed" ? filter.analysed === false : !!filter[flag];
    filter = { ...filter, [flag]: on ? undefined : flag === "analysed" ? false : true };
    run();
  }
  function pickFolder(n: Node) {
    filter = { ...filter, folder: filter.folder === n.value ? undefined : n.value };
    run();
  }
  /** Places are alternatives: a city's "(no location)" (`City|—`) is one of them too. */
  function onPlace(value: string, mode: PickMode = "only") {
    const { inc, exc } = pickPlace(filter.places_under, filter.places_under_not, value, mode);
    filter = { ...filter, places_under: inc, places_under_not: exc };
    if (mode === "either") joinEither("places");
    run();
  }
  /** Photos in view with a country but no ISO code (from the index's flags). */
  let missingCodes = $derived(result?.facets.flag?.find(([v]) => v === "no_country_code")?.[1] ?? 0);
  let importingGpx = $state(false);
  let fillingCodes = $state(false);
  async function codesFilled(undo: [number, api.Op][]) {
    if (undo.length) {
      undoStack.push({ ops: undo });
      redoStack = [];
    }
    await edited(rowsOf(undo));
  }
  /** Photos given positions in bulk (a track, their neighbours): offer their places too. */
  async function placedMany(undo: [number, api.Op][]) {
    await codesFilled(undo);
    const placed = undo.filter(([, op]) => "SetGeo" in op).map(([row]) => row);
    if (placed.length) void offerFill(placed);
  }
  let placingFromNeighbours = $state(false);

  /** Empty place fields that photos just given a position could have filled from it: filled
   *  at once if Settings say so, else offered. */
  let fillOffer = $state<{ groups: api.FillGroup[]; rows: number[] } | null>(null);
  async function offerFill(rows: number[]) {
    try {
      const groups = await api.fillPlan(rows);
      if (!groups.length) return;
      if (settings.fillPlaces) await fillPlaces(groups.flatMap((g) => g.rows));
      else fillOffer = { groups, rows: groups.flatMap((g) => g.rows) };
    } catch (e) {
      editError = String(e);
    }
  }
  async function fillPlaces(rows: number[]) {
    fillOffer = null;
    let undo: [number, api.Op][] = [];
    try {
      undo = await api.fillPlaces(rows);
      if (undo.length) {
        undoStack.push({ ops: undo });
        redoStack = [];
        const n = new Set(undo.map(([r]) => r)).size;
        note(`Place filled in for ${n.toLocaleString()} photo${n === 1 ? "" : "s"}`);
      }
      editError = null;
    } catch (e) {
      editError = String(e);
    }
    await edited(rowsOf(undo));
  }
  function placeLine(p: api.Photo["place"]): string {
    return [p.city, p.state, p.country].filter(Boolean).join(", ");
  }
  /** The photos edited that have no position get their place's (approximate). */
  async function geoFromPlace() {
    let undo: [number, api.Op][] = [];
    try {
      undo = await api.promoteRows(targets());
      if (undo.length) {
        undoStack.push({ ops: undo });
        redoStack = [];
        const n = new Set(undo.map(([r]) => r)).size;
        note(`${n.toLocaleString()} photo${n === 1 ? "" : "s"} given the position of ${n === 1 ? "its" : "their"} place (approximate)`);
      } else {
        note("No position to give: the photos have one already, or no place known on the map");
      }
      editError = null;
    } catch (e) {
      editError = String(e);
    }
    await edited(rowsOf(undo));
  }
  /** The photos at a place on the map (of those with no position) get its position. */
  async function promotePlace(paths: string[]) {
    let undo: [number, api.Op][] = [];
    try {
      undo = await api.promotePlaces({ ...compiled($state.snapshot(filter)), within: undefined }, paths);
      if (undo.length) {
        undoStack.push({ ops: undo });
        redoStack = [];
        const n = new Set(undo.map(([r]) => r)).size;
        note(`${n.toLocaleString()} photo${n === 1 ? "" : "s"} given the position of ${placeText(paths[0])}${paths.length > 1 ? ` and ${paths.length - 1} more places` : ""} (approximate)`);
      } else {
        note("Nothing to do: these photos have a position already");
      }
      editError = null;
    } catch (e) {
      editError = String(e);
    }
    await edited(rowsOf(undo));
  }
  function pickKeyword(value: string, mode: PickMode = "only") {
    const { inc, exc } = pickIn(filter.keywords_under, filter.keywords_under_not, value, mode);
    filter = { ...filter, keywords_under: inc, keywords_under_not: exc };
    if (mode === "either") joinEither("keywords");
    run();
  }

  // Dates: the tree of years, months and weeks, or a custom range of days. Picking one
  // lets go of the other, so the filter never asks for dates that contradict.
  let dateNodes = $derived(
    dateTree(result?.facets.year ?? [], result?.facets.month ?? [], result?.facets.week ?? []),
  );
  let dateSelected = $derived(
    filter.week ? "d:" + filter.week : filter.month ? "d:" + filter.month : filter.year ? "d:" + filter.year : undefined,
  );

  /** A year, month or week: it opens to show what is under it. Picking the one picked
   *  goes up a level. */
  function pickDate(node: Node) {
    const v = node.value;
    const at = (key: string) => ({
      year: +key.slice(0, 4),
      month: key.length >= 7 ? key.slice(0, 7) : undefined,
      week: key.length > 7 ? key : undefined,
      captured: undefined,
    });
    if (dateSelected === node.key) {
      const up = v.length > 7 ? v.slice(0, 7) : v.length > 4 ? v.slice(0, 4) : "";
      filter = { ...filter, ...(up ? at(up) : { year: undefined, month: undefined, week: undefined }) };
    } else {
      filter = { ...filter, ...at(v) };
      expanded.add(node.key);
    }
    run();
  }

  // Range ends are local days (`dayOf`, `dayStart` in lib/around.ts).
  let rangeFrom = $derived(filter.captured?.from === undefined ? "" : dayOf(filter.captured.from));
  let rangeTo = $derived(filter.captured?.to === undefined ? "" : dayOf(filter.captured.to));

  /** Days `from` to `to`, both included; "" leaves that end open. */
  function setRange(from: string, to: string) {
    // Typing a year in a date box passes through 0002, 0020…: wait for a whole one.
    if ([from, to].some((d) => d && +d.slice(0, 4) < 1800)) return;
    if (from && to && from > to) [from, to] = [to, from];
    const captured = from || to
      ? { from: from ? dayStart(from) : undefined, to: to ? dayStart(to, 1) - 1 : undefined }
      : undefined;
    filter = captured
      ? { ...filter, captured, year: undefined, month: undefined, week: undefined }
      : { ...filter, captured };
    run();
  }

  /** The custom range being typed, both ends optional; null while closed. */
  let custom = $state<{ from: string; to: string } | null>(null);
  function openCustom() {
    custom = custom ? null : { from: rangeFrom, to: rangeTo };
  }
  function closeOnEscape(e: KeyboardEvent) {
    if (e.key === "Escape") custom = null;
  }
  function applyCustom(e?: Event) {
    e?.preventDefault();
    if (!custom) return;
    setRange(custom.from, custom.to);
    custom = null;
  }

  // Ranges ending today, left open so photos taken later today join.
  const PRESETS: [string, number][] = [["7 days", 7], ["30 days", 30], ["90 days", 90], ["365 days", 365]];
  function presetFrom(days: number) {
    return dayOf(dayStart(dayOf(Date.now()), 1 - days));
  }
  const isPreset = (days: number) => rangeFrom === presetFrom(days) && rangeTo === "";

  // Trips: loaded here for both the sidebar and the timeline, counted under the filter.
  let tripList = $state.raw<api.TripList | null>(null);
  let tripsAsked = 0;
  async function refreshTrips(): Promise<api.TripList | null> {
    const mine = ++tripsAsked;
    try {
      const got = await api.trips(compiled($state.snapshot(filter)));
      if (mine === tripsAsked) tripList = got;
    } catch (e) {
      if (mine === tripsAsked) editError = String(e);
    }
    return tripList;
  }
  // The counts set the picked trip aside (see Library::trips): picking one asks nothing.
  let tripKey = $derived(JSON.stringify({ ...filter, trip: undefined }));
  $effect(() => {
    void tripKey;
    void version;
    if (status) untrack(refreshTrips);
  });
  /** The trip picked last, by id: its span may change when trips are found again. */
  let pickedTrip: number | null = null;
  /** The trip the filter picks: the one picked, else one with just that span. */
  let shownTrip = $derived.by(() => {
    const span = filter.trip;
    if (!span || !tripList) return null;
    return (
      tripList.trips.find((t) => t.id === pickedTrip) ??
      tripList.trips.find((t) => t.start === span.from && t.end === span.to) ??
      null
    );
  });
  // Found again with another span (photos added, a split): the grid follows the trip.
  $effect(() => {
    const t = shownTrip;
    if (t && filter.trip && (t.start !== filter.trip.from || t.end !== filter.trip.to)) {
      untrack(() => {
        filter = { ...filter, trip: { from: t.start, to: t.end } };
        run(true);
      });
    }
  });
  /** Picking a trip lets go of picked days, which may lie outside it. */
  function pickTrip(t: api.Trip | null) {
    pickedTrip = t?.id ?? null;
    filter = t
      ? { ...filter, trip: { from: t.start, to: t.end }, captured: undefined, year: undefined, month: undefined, week: undefined }
      : { ...filter, trip: undefined };
    run();
  }
  function pickDays(range: api.TimeRange | null) {
    filter = { ...filter, captured: range ?? undefined, year: undefined, month: undefined, week: undefined };
    run();
  }
  /** A new album at the top level, named after the trip, holding its photos. */
  async function exportTrip(t: api.Trip) {
    try {
      const rows = (await api.query({ trip: { from: t.start, to: t.end } }, { sort: "Date" })).rows;
      const name = `${tripName(t)} · ${tripDates(t, true)}`;
      const [seq, change] = await api.changeCollection({ Create: { id: "", name, kind: "Album", parent: null, rule: null } });
      undoStack.push({ collection: seq, change });
      redoStack = [];
      await refreshCollections();
      if ("Create" in change) await applyEdit({ AddToAlbum: change.Create.id }, rows);
      if (!editError) note(`Album “${name}” made with ${rows.length.toLocaleString()} photos; Write sends it to ${source.word}`);
    } catch (e) {
      editError = String(e);
    }
  }

  function clearAll() {
    mapTile = null;
    filter = {};
    either = [];
    setSearch("");
    run();
  }

  /** The values a flat group shows. */
  function values(dim: Dim): [string, number][] {
    const all = result?.facets[dim] ?? [];
    if (dim === "year" || dim === "rating") return [...all].sort((a, b) => b[0].localeCompare(a[0]));
    if (dim === "hue" || dim === "ext") return all;
    if (dim === "orientation") return [...all].sort((a, b) => ORIENTATIONS.indexOf(a[0]) - ORIENTATIONS.indexOf(b[0]));
    // The most common, and any picked further down; or all, narrowed by the find box.
    return flatValues(all, {
      all: showAll.has(dim),
      query: facetQuery[dim] ?? "",
      top: TOP_VALUES,
      picked: (v) => !!pickState(dim, v),
      label: (v) => label(dim, v),
    });
  }
  /** A flat group shows this many of its values until *Show all*. */
  const TOP_VALUES = 10;
  const showAll = new SvelteSet<Dim>();
  /** What the find box of a group showing all its values holds. */
  let facetQuery = $state<Partial<Record<Dim, string>>>({});
  /** How many values a group has beyond those it shows first; 0 when it shows them all. */
  function moreValues(dim: Dim): number {
    if (["year", "rating", "hue", "ext", "orientation"].includes(dim)) return 0;
    const n = result?.facets[dim]?.length ?? 0;
    return n > TOP_VALUES ? n : 0;
  }

  function label(dim: Dim, value: string) {
    if (dim === "rating") return value === "none" ? "unrated" : "★".repeat(+value);
    if (dim === "ext") return value.toUpperCase();
    return value;
  }

  const TITLES: Record<string, string> = {
    rating: "Rating", color: "Colour", hue: "Main colour", year: "Year", date: "Date", camera: "Camera", country: "Country",
    lens: "Lens", ext: "Format", orientation: "Orientation",
    albums: "Albums", folders: "Folders", keywords: "Keywords", places: "Location", look: "Look", trips: "Trips",
  };

  // Find boxes: while one has text, its tree shows only matches (and the branches above
  // them), opened.
  const keywordFind = treeFind(() => keywordRareView.nodes);
  const albumFind = treeFind(() => albums);
  const folderFind = treeFind(() => folders);
  const placeFind = treeFind(() => places);
  let albums = $derived(albumTree(collections, new Map(result?.facets.collection ?? []), smart, queuedAlbums, settings.groupPhotos));
  let folders = $derived(pathTree(result?.facets.folder ?? [], "/", "f:", "folder"));
  let places = $derived(placeTree(result?.facets.place_tree ?? []));
  let keywords = $derived(
    pathTree(result?.facets.keyword_tree ?? [], "|", "k:", "keyword", keywordSort === "count" ? byCount : undefined),
  );
  // Rarely used keywords (across the catalog, so the tree does not change with the filter)
  // are left out when asked, except picked ones; finding a keyword or *Show* brings them.
  let keywordRareView = $derived(
    hideRare(
      keywords,
      keywordUses,
      keywordFind.searching || showRare || !keywordUses.size ? 0 : +keywordRare,
      (n) => !!pickOf(filter.keywords_under, filter.keywords_under_not, n.value),
    ),
  );
  /** A tree this large gets a find box. */
  const FIND_FROM = 15;
  let albumCount = $derived(treeSize(albums));
  let folderCount = $derived(treeSize(folders));
  let placeCount = $derived(treeSize(places));

  let active = $derived(Object.values(current).some((v) => v !== undefined));

  // Not state: where a step still waiting for its page goes. Quick presses count from
  // it, so none is lost; only the newest step moves the viewer.
  let stepping: number | null = null;
  async function step(d: number) {
    const from = stepping ?? selected;
    if (from === null || !result) return;
    const to = from + d;
    if (to < 0 || to >= result.total) return;
    stepping = to;
    try {
      await need(to, to + 2);
    } catch {
      // The page could not be read: stay where we are.
      if (stepping === to) stepping = null;
      return;
    }
    if (stepping !== to) return;
    stepping = null;
    selected = to;
    focusRow = rowAt(to);
    if (followStep(picked, focusRow)) anchor = to;
  }

  function close() {
    if (selected !== null) grid?.reveal(selected);
    viewing = false;
  }

  /** `c` or *Compare*: the picked photos side by side, the focused one first, at most four. */
  function openCompare() {
    const { rows, left } = compareRows(picked, selected === null ? undefined : focusRow);
    if (rows.length < 2) return note(`Pick 2 to ${COMPARE_MAX} photos to compare (Ctrl+click)`);
    viewing = false;
    comparing = { rows, active: 0 };
    if (left) note(`Comparing ${COMPARE_MAX} of ${picked.size.toLocaleString()} picked: the focused one and the first picked`);
  }

  /** `b` or *Best of…*: the series (or the duplicate groups) among the photos shown, one at
   *  a time, to keep the best of each. `series` not said: the kind gone through last, or the
   *  other when there are none of it. `start`: the group to begin at; not said, the first
   *  with no pick yet. */
  let cullAsked = 0;
  /** Picks were made while the grid was covered: it is read again when the choosing closes. */
  let cullStale = false;
  async function openCull(series?: boolean, start?: string) {
    const mine = ++cullAsked;
    const f = compiled($state.snapshot(filter));
    try {
      let kind = series ?? readChoice("cullKind", ["series", "duplicates"] as const, "series") === "series";
      let list = await api.cullGroups(f, kind);
      if (!list.length && series === undefined) {
        const other = await api.cullGroups(f, !kind);
        if (other.length) [kind, list] = [!kind, other];
      }
      if (mine !== cullAsked) return;
      const ids = list.map((g) => g.id);
      if (!ids.length && !culling) return note("No series or duplicates among these photos (the Analysis tab finds them once the photos are measured)");
      viewing = false;
      comparing = null;
      const at = start === undefined ? firstUnpicked(list) : Math.max(0, ids.indexOf(start));
      const chosen = culling?.picked;
      culling = { series: kind, groups: ids, at, filter: f, done: list.filter((g) => g.picked).map((g) => g.id), picked: chosen };
      try { localStorage.setItem("cullKind", kind ? "series" : "duplicates"); } catch { /* not remembered */ }
    } catch (e) {
      editError = String(e);
    }
  }
  /** Choosing the best of the photos at `rows`, picked by hand, as one group. */
  function openCullPicked(rows: number[]) {
    if (rows.length < 2) return note("Pick two photos or more to choose the best of them");
    if (rows.length > SELECTION_MAX) return note(`Best of takes up to ${SELECTION_MAX} photos at once: pick fewer`);
    ++cullAsked;
    viewing = false;
    comparing = null;
    const series = culling?.series ?? readChoice("cullKind", ["series", "duplicates"] as const, "series") === "series";
    culling = { series, groups: [selectionId(rows)], at: 0, filter: compiled($state.snapshot(filter)), done: [], selection: true, picked: rows };
  }
  /** Best of (`b`): of the photos picked, when two or more are, else of each group. */
  function openBest() {
    if (picked.size >= 2) openCullPicked([...picked]);
    else openCull();
  }
  /** Keeps `keep` of a group and deals with `rest` as Settings › Culling say, as one step
   *  to undo, then shows the next group. */
  async function cullKeep(group: string, keep: number[], rest: number[]) {
    if (busy) return;
    const action = restAction(settings.cull, status?.removes);
    await working("keeping…", async () => {
      try {
        // Photos picked by hand: the pick is not remembered as their groups'.
        const step = await api.cullApply(keep, rest, action, keeperMark(settings.cull), !isSelection(group));
        const what = describePick(keep.length, rest.length, action, step);
        const entry: Done = { cull: step, what, group };
        undoStack.push(entry);
        redoStack = [];
        editError = null;
        const c = culling;
        if (!c) {
          await binChanged();
          return note(what, undoOf(entry));
        }
        const last = c.groups.indexOf(group) === c.groups.length - 1 && !isSelection(group);
        // The next group is shown at once, or the one gone to meanwhile is left alone. The
        // grid under this is read when the choosing closes, not after every pick.
        const next = afterPick(c, group);
        const moved = next.at !== c.at;
        c.done = next.done;
        c.at = next.at;
        // The group left need not be read again; one that stays, or a variant that went to
        // the trash with its image without being in the group, has to be.
        cullChanged(!moved || step.binned.some((row) => !rest.includes(row)));
        note(last ? `${what}. That was the last group` : what, undoOf(entry));
      } catch (e) {
        editError = String(e);
      }
    });
  }
  /** A pick changed photos while the grid is covered: the grid waits for the choosing to
   *  close. `reread`: the group shown is among what changed. */
  function cullChanged(reread: boolean) {
    cullStale = true;
    if (reread) version++;
    api.status().then((s) => (status = s)).catch(() => {});
  }
  /** A pick from `group` taken back, or made again (`picked`): the group is shown again, and
   *  marked as it is. With the choosing closed, the grid follows as after any edit. */
  async function cullTurned(group: string, picked: boolean) {
    const c = culling;
    if (!c) return binChanged();
    const next = afterTurn(c, group, picked);
    c.at = next.at;
    c.done = next.done;
    cullChanged(true);
  }
  /** The group shown has no photos left: the groups were worked out again since they were
   *  listed (a sync, new measures, other class settings) and are named otherwise, or its
   *  photos went. They are listed again, and the one `row` is in now is shown; without it,
   *  the one at the same place. */
  async function cullRegrouped(row?: number) {
    const c = culling;
    // Photos picked by hand are no group the analysis names: there is nothing to list again.
    if (!c || c.selection) return;
    const mine = ++cullAsked;
    try {
      const list = await api.cullGroups($state.snapshot(c.filter) as Filter, c.series);
      const look = row === undefined ? null : await api.look(row);
      if (mine !== cullAsked || culling !== c) return;
      const ids = list.map((g) => g.id);
      const picked = list.filter((g) => g.picked).map((g) => g.id);
      c.groups = ids;
      c.at = placeAfter(ids, (c.series ? look?.series : look?.duplicates)?.[0], c.at);
      c.done = [...new Set([...c.done.filter((g) => ids.includes(g)), ...picked])];
    } catch (e) {
      editError = String(e);
    }
  }
  /** Leaves the choosing: the grid shows what the picks left. */
  function closeCull() {
    culling = null;
    if (!cullStale) return;
    cullStale = false;
    binChanged();
  }

  /** The History tab shown or not; hidden, it is left, and a pick from it goes. */
  function showsHistory(on: boolean) {
    historyOn = on;
    if (on) return;
    if (tab === "history") showTab("photos");
    if (filter.history) {
      filter = { ...filter, history: undefined };
      run();
    }
  }
  async function toggleHistory(on: boolean) {
    try {
      await api.setHistory(on);
      showsHistory(on);
    } catch (e) {
      editError = String(e);
    }
  }

  async function toggleAutosave(on: boolean) {
    autosaveOn = on;
    try {
      await api.setAutosave(on);
    } catch (e) {
      editError = String(e);
    }
  }

  /** The footer's word on autosave, and whether clicking it should open the list. */
  function autosaveText(s: api.AutosaveState): [string, boolean] {
    switch (s.state) {
      case "pending": return [`saving to ${source.word} when you pause…`, false];
      case "waiting":
        return [waitingText(s.by, source.owner, source.noun), false];
      case "attention": {
        const parts = [s.conflicts && `${s.conflicts} conflict${s.conflicts > 1 ? "s" : ""}`, s.blocked && `${s.blocked} that cannot be written`];
        return [`autosave paused: ${parts.filter(Boolean).join(", ")}`, true];
      }
      case "saved": {
        const time = new Date(s.at).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
        return [`saved ${s.written} edit${s.written === 1 ? "" : "s"} to ${source.word} at ${time}`, false];
      }
      case "failed": return [`autosave failed: ${s.error}`, true];
      default: return ["", false];
    }
  }

  /** Ctrl+K: the details panel's keyword box, opening the panel when it is closed. */
  async function focusKeywordInput() {
    if (!showInfo) {
      showInfo = true;
      await tick();
    }
    // The panel draws the field once it has read the photo: wait up to a second for it.
    for (let i = 0; i < 60; i++) {
      const input = document.getElementById("keyword-input");
      if (input) return input.focus();
      await new Promise((r) => requestAnimationFrame(r));
    }
  }

  let menuOpen = $derived(!!(keywordMenu || placeMenu || albumMenu || sectionMenu || photoMenu || showSearchHelp));
  /** A dialog is open: its keys are its own, not the grid's or the viewer's. */
  let dialogOpen = $derived(
    !!(writing || showBackups || emptying || showSettings || showKeys || confirming || sectionMenu || pasting || keywordDialog || placeDialog || albumDialog || fillingCodes || importingGpx || placingFromNeighbours || copying || syncing || addingToProject),
  );

  function onkey(e: KeyboardEvent) {
    if (confirming) {
      // Enter on the focused button answers by itself; Esc says no.
      if (e.key === "Escape") {
        confirming = null;
        e.preventDefault();
      }
      return;
    }
    if (e.key === "Escape" && menuOpen) {
      keywordMenu = null;
      placeMenu = null;
      albumMenu = null;
      sectionMenu = null;
      photoMenu = null;
      albumQuery = null;
      showSearchHelp = false;
      // Handled: the viewer, listening after us, must not close too.
      e.preventDefault();
      return;
    }
    // Read first: stopping a cell's activation is not the key having been handled.
    const handled = e.defaultPrevented;
    if (activatesCell(e)) e.preventDefault();
    if (dialogOpen || typingIn(e) || handled) return;
    // A card's guess on its way to the map (*Show on map*) goes no further, the map not
    // open yet included.
    if (e.key === "Escape") mapGuess = null;
    if ((e.key === "?" || e.key === "F1") && !e.ctrlKey && !e.altKey && !e.metaKey) {
      showKeys = true;
      e.preventDefault();
      return;
    }
    if (e.key.toLowerCase() === "b" && (e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && !typingIn(e)) {
      toggleSide();
      e.preventDefault();
      return;
    }
    // In the Projects tab, keys are the tab's own: they act on its slots, not the grid's photos.
    // With the focus on the page body (the tile that had it went) the keys are still the
    // tab's: Ctrl+Z, Ctrl+Y go to the project, and no key acts on photos out of sight.
    const k = e.key.toLowerCase();
    if ((e.ctrlKey || e.metaKey) && !e.altKey && (k === "z" || k === "y") && projectsHistory(tab, e.target)) {
      // Anywhere but a grid cell, so a focus left on the body or a header button is covered too.
      if (!(e.target as Element | null)?.closest?.(".projects")) {
        projectsPane?.history(k === "z" && !e.shiftKey);
        e.preventDefault();
      }
      return;
    }
    if (projectsKey(tab, e.target)) return;
    /** A comparison or the choosing of a group's best covers the grid. */
    const covered = !!comparing || !!culling;
    // Choosing the best of a group: the edits and Delete reach the photo active there.
    if (culling) {
      if (e.key === "Delete" && !e.altKey && !e.shiftKey) {
        if (deleteAction({ ctrl: true, album: false, inBin, removes: status?.removes }) === "bin") trashRows(targets());
        e.preventDefault();
        return;
      }
      if (e.key === "Backspace" || e.key === "Escape" || e.key === "Enter" || e.key === "i") return;
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") return;
    }
    // Comparing: the edits and Delete reach the photo active; the picks and the grid wait.
    if (comparing) {
      const action = e.key === "Delete" && !e.altKey && !e.shiftKey ? deleteAction({ ctrl: e.ctrlKey || e.metaKey, album: !!shownAlbum, inBin, removes: status?.removes }) : "none";
      if (action !== "none") {
        deleteCompared(action === "album");
        e.preventDefault();
        return;
      }
      if (e.key === "Delete" || e.key === "Backspace" || e.key === "Escape" || e.key === "Enter" || e.key === "i") return;
      // The details panel is behind the comparison: nothing to type keywords into.
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") return;
    }
    const ctrl = e.ctrlKey || e.metaKey;
    const key = e.key.toLowerCase();
    if (ctrl && e.altKey && !e.shiftKey && key === "v") {
      pasteClip(true);
      e.preventDefault();
      return;
    }
    if (ctrl && !e.altKey) {
      if (e.key === "Delete" && deleteAction({ ctrl, album: !!shownAlbum, inBin, removes: status?.removes }) === "bin")
        trashRows(deleting());
      else if (key === "z" && !e.shiftKey) undo();
      else if (key === "y" || (key === "z" && e.shiftKey)) redo();
      else if (key === "a" && !viewing && !covered) {
        if (e.shiftKey) pickFocused();
        else pickAll();
      }
      else if (key === "i" && !viewing && !covered) invertPick();
      else if (key === "k") focusKeywordInput();
      else if (key === "f" && !viewing && !covered) {
        const box = document.getElementById("search") as HTMLInputElement | null;
        box?.focus();
        box?.select();
      }
      else if (key === "c" && (e.shiftKey || !window.getSelection()?.toString())) openCopy();
      else if (key === "v" && e.shiftKey) { if (clipboard) pasting = targets(); }
      else if (key === "v") pasteClip();
      else if (key === "s" && e.shiftKey) openSync();
      else if ((key === "=" || key === "+") && !viewing && !covered) grid?.step(true);
      else if (key === "-" && !viewing && !covered) grid?.step(false);
      else if (key === "0" && !viewing && !covered) tiles = DEFAULT_TILES;
      else return;
      e.preventDefault();
      return;
    }
    if (e.altKey && !ctrl && !covered && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
      travel(e.key === "ArrowLeft");
      e.preventDefault();
      return;
    }
    // Alt+0–5: the grade in the album shown (by the key's place: Alt changes what some
    // keyboards type).
    if (e.altKey && !ctrl && !e.shiftKey && /^(Digit|Numpad)[0-5]$/.test(e.code)) {
      if (shownAlbum) gradeRows(targets(), +e.code.slice(-1));
      else note("Album grades are given in an album: show one album first.");
      e.preventDefault();
      return;
    }
    if (e.altKey) return;
    if (/^[0-5]$/.test(e.key)) {
      const stars = +e.key;
      rateRows(targets(), stars);
    } else if (e.key in COLOR_KEYS) {
      const color = COLOR_KEYS[e.key];
      tagRows(targets(), color);
    }
    else if (e.key === "i") showInfo = !showInfo;
    else if (key === "t" && !e.repeat && !viewing && !covered) aroundFocused(e.shiftKey);
    else if (e.key === "h" && !e.repeat) toggleHidden();
    else if ((e.key === "Delete" || e.key === "Backspace") && shownAlbum && !viewing && !inBin) {
      const album = shownAlbum;
      takeOutRows(targets(), album);
    }
    else if (e.key === "Delete" && deleteAction({ ctrl: false, album: false, inBin, removes: status?.removes }) === "bin") {
      // In the viewer that is the photo shown, not the picked ones: it counts them.
      trashRows(deleting());
    }
    else if (viewing || covered) return; // the viewer, the comparison and the culling have their own keys
    else if (key === "c" && !e.repeat) openCompare();
    else if (key === "b" && !e.repeat) openBest();
    else if (e.key === "Escape" && mapOn && mapTile && picked.size <= 1) mapTilePick(null, null);
    else if (e.key === "Escape" && picked.size > 1) {
      picked.clear();
      const row = selected === null ? undefined : focusRow;
      if (row !== undefined) picked.add(row);
    } else if (e.key === "Escape" && filter.variants_of !== undefined) dropFields([["variants_of", undefined]]);
    else if (selected !== null && opensVariants(e, variantsAt(selected))) showVariants(selected);
    else if (e.key === "Enter" && selected !== null) viewing = true;
    // On Analysis, History and AI the page keys scroll the view; arrows move in the strip.
    else if ((tab === "analysis" || tab === "history" || tab === "ai") && ["PageUp", "PageDown", "Home", "End"].includes(e.key)) return;
    else if (grid?.move(e.key, e.shiftKey)) e.preventDefault();
  }

  /** `t`: the shoot of the photo focused (Shift: picked among those shown). Not in the
   *  viewer: the grid's photos would change under the photo shown. */
  function aroundFocused(select: boolean) {
    const row = selected === null ? undefined : focusRow;
    if (row === undefined) return note("Pick a photo to see its shoot");
    return showAround(row, null, "session", select);
  }

  // Links in the info panel: filter by what was clicked, only it in its section (as a click
  // in the sidebar), so nothing left out there stays.
  const LEFT_OUT: Partial<Record<keyof Filter, (keyof Filter)[]>> = {
    cameras: ["cameras_not", "camera"], lenses: ["lenses_not", "lens"], ext: ["ext_not"], orientation: ["orientation_not"],
    keywords_under: ["keywords_under_not"], collections: ["not_in_collections"], places_under: ["places_under_not"],
  };
  function only(f: Filter) {
    const next: Filter = { ...filter, ...f };
    for (const key of Object.keys(f) as (keyof Filter)[]) for (const other of LEFT_OUT[key] ?? []) delete next[other];
    filter = next;
    run();
  }
  /** A duplicate group's or a series' photos, from the Analysis tab or the panel: within the
   *  other filters, which stay. The Analysis tab shows them in its strip; elsewhere, the grid. */
  function showGroup(group: string) {
    filter = { ...filter, group };
    if (tab !== "analysis") showTab("photos");
    run();
  }
  /** The photos a part of the change log is about, from the History tab: within the other
   *  filters, which stay. The tab keeps them in its strip. */
  function showHistory(history: api.HistoryPick) {
    filter = { ...filter, history };
    run();
  }
  function showKeyword(path: string) {
    // Open the branches above it so the pick is visible in the tree.
    const parts = path.split("|");
    for (let i = 1; i < parts.length; i++) expanded.add("k:" + parts.slice(0, i).join("|"));
    only({ keywords_under: [path] });
  }
  /** Opens the Location tree's branches above a place, so its pick is in sight. */
  function openPlace(path: string) {
    const parts = path.split("|");
    for (let i = 1; i < parts.length; i++) expanded.add("p:" + parts.slice(0, i).join("|"));
  }
  /**
   * The photos taken around a photo (taken at `at`, needed for all but the shoot): its
   * shoot, a span either side, or its day. Shown as the filter's dates (the photo stays
   * picked in them), or with `select` picked among the photos shown now.
   *
   * On purpose: the span replaces a year, month, week or trip pick (as a custom range does;
   * Back returns to it) and keeps every other pick, and the shoot is worked out over the
   * whole library, not the filter: with ★ 5 picked, it is the shoot's five-star photos.
   */
  async function showAround(row: number, at: number | null, what: Around, select: boolean) {
    try {
      const range =
        what === "session" ? await api.sessionAround(row, settings.sessionGap * 60_000)
        : at === null ? null
        : aroundRange(at, what);
      if (!range) return note("No capture time for this photo");
      if (!select) {
        filter = { ...filter, captured: range, trip: undefined, year: undefined, month: undefined, week: undefined };
        return run();
      }
      const f = $state.snapshot(filter);
      const both = within(f.captured, range);
      const rows = isEmpty(both) ? [] : (await api.query(asking({ ...f, captured: both }), { ...ordered })).rows;
      // None of them shown: the photos picked stay picked.
      if (!rows.length) return note("None of the photos around it are among those shown");
      picked.clear();
      carried = null;
      for (const r of rows) picked.add(r);
      note(`${rows.length.toLocaleString()} photo${rows.length === 1 ? "" : "s"} picked around ${rows.length === 1 ? "it" : "this one"}`);
    } catch (e) {
      editError = String(e);
    }
  }
  /** Picks the photos shown that have no preview of the source's own, to have Capture One
   *  build theirs (they show blurred, or from the original, until it does). */
  async function pickWithoutPreview() {
    try {
      const rows = await api.rowsWithoutPreview(asking($state.snapshot(filter)));
      // None of them shown: the photos picked stay picked.
      if (!rows.length) return note(`None of the photos shown lacks a ${source.word} preview`);
      picked.clear();
      carried = null;
      for (const r of rows) picked.add(r);
      note(`${rows.length.toLocaleString()} photo${rows.length === 1 ? "" : "s"} without a ${source.word} preview picked`);
    } catch (e) {
      editError = String(e);
    }
  }
  function showFolder(path: string) {
    const parts = path.split("/");
    for (let i = 1; i < parts.length; i++) expanded.add("f:" + parts.slice(0, i).join("/"));
    only({ folder: path });
  }
  function showAlbum(id: string) {
    for (let c = byId.get(id); c?.parent; c = byId.get(c.parent)) expanded.add("a:" + c.parent);
    only({ collections: [id] });
  }

  let byId = $derived(new Map(collections.map((c) => [c.id, c])));
  /** An album's name in the filter bar; a group says it stands for its albums. */
  const albumText = (id: string) => {
    const c = byId.get(id);
    return c ? (c.kind === "Group" ? `${c.name || "(unnamed)"} (group)` : c.name) : id;
  };

  // Drag and drop in the Albums tree: photos onto an album put them in it; an album or
  // group onto a group (or the Albums title, for the top level) moves it there.
  function dragCell(i: number) {
    const row = rowAt(i);
    if (row === undefined) return;
    dragging = { rows: picked.has(row) && picked.size > 1 ? [...picked] : [row] };
  }
  const movable = (c: api.Collection | undefined) => !!c && !c.system && c.kind !== "Project";
  function dragAlbum(n: Node, starting: boolean) {
    const ok = movable(byId.get(n.value));
    if (ok && starting) dragging = { album: n.value };
    return ok;
  }
  /** Can the dragged thing go into `target` (undefined: the top level)? */
  function canDrop(target: api.Collection | undefined): boolean {
    const d = dragging;
    if (!d) return false;
    if ("rows" in d) return target?.kind === "Album";
    if (target && ((target.kind !== "Group" && target.kind !== "Project") || target.system)) return false;
    for (let c = target; c; c = c.parent ? byId.get(c.parent) : undefined) if (c.id === d.album) return false;
    return (byId.get(d.album)?.parent ?? undefined) !== target?.id;
  }
  async function drop(target: api.Collection | undefined) {
    const d = dragging;
    dragging = null;
    if (!d) return;
    if ("rows" in d && target) {
      await applyEdit({ AddToAlbum: target.id }, d.rows);
    } else if ("album" in d) {
      try {
        await applyCollection({ Move: { id: d.album, parent: target?.id ?? null } });
      } catch (e) {
        editError = String(e);
      }
    }
  }
  /** The album the grid shows, if it is one photos can be taken out of (and graded in). */
  let shownAlbum = $derived(
    filter.collections?.length === 1 && byId.get(filter.collections[0])?.kind === "Album" ? byId.get(filter.collections[0]) : undefined,
  );
  /** The grade the photos an edit reaches have in the album shown, for the details panel:
   *  null when not graded there or not all the same. */
  let infoGrade = $state<number | null>(null);
  // As the selection's summary is read: only with the panel open, one read at a time, the
  // newest picks read once after it.
  let gradeReading = false;
  let gradeAgain = false;
  function readGrade() {
    if (gradeReading) {
      gradeAgain = true;
      return;
    }
    const album = shownAlbum?.id;
    const rows = targets();
    if (!album || !rows.length || !showInfo) {
      infoGrade = null;
      return;
    }
    gradeReading = true;
    api.albumGrades(album, rows)
      .then((g) => (infoGrade = g.every((x) => x === g[0]) ? g[0] : null))
      .catch(() => (infoGrade = null))
      .finally(() => {
        gradeReading = false;
        if (gradeAgain) {
          gradeAgain = false;
          readGrade();
        }
      });
  }
  $effect(() => {
    void aiTargets;
    void shownAlbum;
    void version;
    void showInfo;
    untrack(readGrade);
  });
  /** How the grid is ordered, as every query asks: with the album shown, its grades come
   *  with each page and Album grade sorts by them. */
  let ordered = $derived<{ sort: api.Sort; grade_album?: string }>({ sort: sortBy, ...(shownAlbum ? { grade_album: shownAlbum.id } : {}) });

  // The filter as terms, one per value, that the filter bar groups into pills (see
  // `filterLine`); × on a term drops just that value.
  // `rest` is what the field holds without it (undefined lets go of the field).
  type TermText = { out?: boolean; what?: string; text: string; value?: string; title?: string; dot?: string; stars?: boolean; rest?: unknown };
  const without = <T,>(list: T[], v: T) => {
    const left = list.filter((x) => x !== v);
    return left.length ? left : undefined;
  };
  /** The search box's number tokens: ISO, aperture, shutter, size… */
  const rangeChips = Object.fromEntries(
    RANGES.map(({ key, field, what }) => [field, (v: api.Range) => [{ what, text: rangeChip(key, v) }]]),
  ) as { [K in "iso" | "aperture" | "focal" | "shutter" | "file_size" | "megapixels" | "width" | "height"]: (v: api.Range) => TermText[] };
  /** Every filter field, in the order its terms come. A new field needs a line here. */
  const TERMS: { [K in keyof Filter]-?: (v: NonNullable<Filter[K]>) => TermText[] } = {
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
    trip: (v) => [{ what: "Trip", text: shownTrip ? tripName(shownTrip) : rangeText(v), title: rangeText(v) }],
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
      v.map((id) => ({ what: "Album", text: albumText(id), title: byId.get(id)?.path, value: id, rest: without(v, id) })),
    not_in_collections: (v) =>
      v.map((id) => ({ what: "Album", text: albumText(id), out: true, title: byId.get(id)?.path, value: id, rest: without(v, id) })),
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
    history: (v) => [{ what: "History", text: pickText(v, (id) => (byId.get(id) ? `“${byId.get(id)?.name}”` : id)), title: "Photos the change log says changed" }],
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
    within: (v) => [{ what: "Map", text: sameBox(v, mapTile) ? "one tile" : "area" }],
  };
  function monthText(key: string) {
    const [y, m] = key.split("-").map(Number);
    return new Date(y, m - 1, 1).toLocaleDateString(undefined, { month: "long", year: "numeric" });
  }
  function rangeText(r: api.TimeRange) {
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
  /** The filter line: one pill per section, in the sidebar's order (see `filterLine`). */
  let pills = $derived(
    toPills(
      (Object.keys(TERMS) as (keyof Filter)[]).flatMap((key): Term[] => {
        const v = filter[key];
        return v === undefined ? [] : TERMS[key](v as never).map((c) => ({ ...c, key }));
      }),
      settings.sections.map((s) => s.key),
      filter,
      combine,
      either,
    ),
  );
  let eitherPills = $derived(pills.filter((p) => p.inEither));
  let restPills = $derived(pills.filter((p) => !p.inEither));

  /** Fields dropped, each to what it holds without the value (undefined: let go). */
  function dropFields(rests: [keyof Filter, unknown][]) {
    const next: Filter = { ...filter };
    for (const [key, rest] of rests) {
      // A picked tile dropped: the grid goes back to the map's view. The map's area
      // dropped: the grid stops following it, or it would come straight back.
      if (key === "within") {
        if (mapTile) mapTile = null;
        else follow = false;
      }
      (next as Record<string, unknown>)[key] = rest;
      if (key === "text") setSearch("");
    }
    filter = next;
    run();
  }
  const dropTerm = (t: Term) => dropFields([[t.key, t.rest]]);
  /** A value of the filter bar shown, or left out, as the sidebar would: leaving it out or
   *  showing it again goes through the same pick (places keep their nesting). */
  const FLIPS: Partial<Record<keyof Filter, (value: string, mode: PickMode) => void>> = {
    cameras: (v, m) => toggle("camera", v, m),
    lenses: (v, m) => toggle("lens", v, m),
    ext: (v, m) => toggle("ext", v, m),
    orientation: (v, m) => toggle("orientation", v, m),
    color: (v, m) => toggle("color", v.toLowerCase(), m),
    keywords_under: pickKeyword,
    collections: pickAlbum,
    places_under: onPlace,
    makes: (v, m) => {
      const { inc, exc } = pickIn(filter.makes, filter.makes_not, v, m);
      filter = { ...filter, makes: inc, makes_not: exc };
      run();
    },
  };
  const FLIP_OF: Partial<Record<keyof Filter, keyof Filter>> = {
    cameras_not: "cameras", lenses_not: "lenses", ext_not: "ext", orientation_not: "orientation", colors_not: "color",
    keywords_under_not: "keywords_under", not_in_collections: "collections", places_under_not: "places_under", makes_not: "makes",
  };
  /** How a value in the filter bar is flipped, if it can be: a smart album has no "not". */
  function flipper(t: Term): (() => void) | undefined {
    const flip = FLIPS[FLIP_OF[t.key] ?? t.key];
    if (!flip || t.value === undefined) return undefined;
    if (t.key === "collections" && byId.get(t.value)?.kind === "Smart") return undefined;
    const value = t.value;
    return () => flip(value, t.out ? "add" : "out");
  }
  /** A whole section let go: a date's year, month and week together. */
  const dropPill = (p: Pill) =>
    dropFields(
      p.keys.flatMap((k): [keyof Filter, unknown][] =>
        ["year", "month", "week"].includes(k) ? [["year", undefined], ["month", undefined], ["week", undefined]] : [[k, undefined]],
      ),
    );

  function fold(key: string) {
    if (folded.has(key)) folded.delete(key);
    else folded.add(key);
  }
</script>

{#snippet pillView(pill: Pill)}
  <span class="pill" role="group" aria-label={pillText(pill)} title={pillText(pill)}>
    {#if pill.label}<span class="what">{pill.label}:</span>{/if}
    {#each pill.parts as part, j}
      {#if j}<span class="join">and</span>{/if}
      {#each part.terms as term, k}
        {#if k}
          {#if part.combine}
            <button
              class="join switch"
              title="Photos with {part.join === 'all' ? 'every one' : 'any one'} of these · click for {part.join === 'all' ? 'any one' : 'every one'}"
              onclick={() => flipCombine(part.combine!)}
            >{joinWord(part.join)}</button>
          {:else}
            <span class="join">{joinWord(part.join)}</span>
          {/if}
        {/if}
        {@render termView(term)}
      {/each}
    {/each}
    {#if pill.outs.length}
      <span class="join">{pill.parts.length ? "except" : "not"}</span>
      {#each pill.outs as term, k}
        {#if k}<span class="join">,</span>{/if}
        {@render termView(term)}
      {/each}
    {/if}
    <button class="drop all" aria-label="Remove {pillText(pill)}" title="Let go of the whole section" onclick={() => dropPill(pill)}>×</button>
  </span>
{/snippet}

{#snippet termView(term: Term)}
  {@const flip = flipper(term)}
  <span class="term" class:out={term.out} title={term.title}>
    {#if term.dot}<i class="dot" style:background={term.dot}></i>{/if}
    {#if term.what}<span class="what">{term.what}</span>{/if}
    {#if flip}
      <!-- A click on the value leaves it out, or shows it again. -->
      <button class="text flip" title={term.out ? "Click to show it again" : "Click to leave it out"} onclick={flip}>{term.text}</button>
    {:else}
      <span class="text" class:stars={term.stars}>{term.text}</span>
    {/if}
    <button class="drop" aria-label="Remove {term.what ?? ''} {term.text}" onclick={() => dropTerm(term)}>×</button>
  </span>
{/snippet}

<!-- A tree node's menu: the three ways to pick it, as a click, Ctrl+click and Alt+click do. -->
{#snippet pickItems(onpick: (mode: PickMode) => void, canOut: boolean)}
  <button role="menuitem" onclick={() => onpick("only")}>Show only this</button>
  <button role="menuitem" onclick={() => onpick("add")}>Add to the filter <span class="key">Ctrl+click</span></button>
  {#if canOut}<button role="menuitem" onclick={() => onpick("out")}>Leave out <span class="key">Alt+click</span></button>{/if}
  <button role="menuitem" onclick={() => onpick("either")}>Or with other sections <span class="key">Shift+click</span></button>
{/snippet}

<!-- How a section's picks combine, once there are two: every one, or any. -->
{#snippet findBox(f: TreeFind, placeholder: string)}
  <input
    class="tree-search"
    type="search"
    {placeholder}
    spellcheck="false"
    bind:value={f.query}
    onkeydown={(e) => { if (e.key === "Escape") { f.query = ""; e.currentTarget.blur(); } }}
  />
{/snippet}

{#snippet noMatch(f: TreeFind)}
  {#if f.searching && !f.nodes.length}<p class="tree-none">No match.</p>{/if}
{/snippet}

{#snippet joinRow(key: CombineKey, noun: string)}
  {#if joined(filter, key).length > 1}
    <div class="rating-op">
      Photos with
      <span class="seg" role="group" aria-label="Picked {noun}: combine">
        <button class:on={joinOf(combine, key) === "all"} title="Photos with every picked one" onclick={() => joinOf(combine, key) !== "all" && flipCombine(key)}>all</button>
        <button class:on={joinOf(combine, key) === "any"} title="Photos with any picked one" onclick={() => joinOf(combine, key) !== "any" && flipCombine(key)}>any</button>
      </span>
      of these {noun}
    </div>
  {/if}
{/snippet}

{#snippet head(key: SectionKey)}
  <button
    class="head"
    onclick={() => fold(key)}
    oncontextmenu={(e) => { e.preventDefault(); sectionMenu = { x: e.clientX, y: e.clientY, key }; }}
  >
    <span class="chev" class:open={!folded.has(key)}>›</span>{TITLES[key]}
    {#if either.includes(key)}
      <span class="or-tag" title="Its picks are an alternative to other sections' (Shift+click picked it)">or</span>
    {/if}
  </button>
{/snippet}

{#snippet dates()}
  <section>
    {@render head("date")}
    {#if !folded.has("date")}
      <Tree nodes={dateNodes} selected={dateSelected} {expanded} onpick={pickDate} />
      <div class="custom">
        {#if filter.captured}
          <button class="range-on" class:open={custom} title="Change the range" onclick={openCustom}>
            {rangeText(filter.captured)}
          </button>
          <button class="drop" title="Any date" onclick={() => { custom = null; setRange("", ""); }}>×</button>
        {:else}
          <button class:open={custom} onclick={openCustom}>Custom range…</button>
        {/if}
      </div>
      {#if custom}
        <form class="range" onsubmit={applyCustom}>
          <label>From <input type="date" bind:value={custom.from} onkeydown={closeOnEscape} /></label>
          <label>To <input type="date" bind:value={custom.to} onkeydown={closeOnEscape} /></label>
          <p class="hint">Either end can stay empty: from a day on, or up to one.</p>
          <div class="presets">
            Last
            {#each PRESETS as [name, days]}
              <button type="button" class:on={isPreset(days)} onclick={() => { custom = null; setRange(presetFrom(days), ""); }}>
                {name}
              </button>
            {/each}
          </div>
          <div class="actions">
            <button type="button" onclick={() => (custom = null)}>Cancel</button>
            <button type="submit" class="primary">Apply</button>
          </div>
        </form>
      {/if}
    {/if}
  </section>
{/snippet}

{#snippet details()}
  {@const row = selected === null ? mapRow ?? undefined : focusRow}
  <Info
    {row}
    {version}
    {analysed}
    picked={Math.max(picked.size, row === undefined ? 0 : 1)}
    queued={(row !== undefined && queued.get(row)) || []}
    variants={selected === null || rowAt(selected) !== row ? 1 : variantsAt(selected)}
    onvariants={filter.variants_of === undefined && selected !== null ? () => selected !== null && showVariants(selected) : undefined}
    onrate={(n) => applyEdit({ Rating: n })}
    gradeAlbum={shownAlbum?.name}
    grade={infoGrade}
    ongrade={(n) => gradeRows(targets(), n ?? 0)}
    oncolor={(c) => applyEdit({ Color: c })}
    keywords={keywordList}
    onaddkeyword={(path) => {
      if (!keywordList.includes(path)) keywordList = [...keywordList, path];
      applyEdit({ AddKeywords: [path] });
    }}
    onremovekeyword={(path) => applyEdit({ RemoveKeywords: [path] })}
    onaddkeywords={(paths) => {
      const fresh = paths.filter((p) => !keywordList.includes(p));
      if (fresh.length) keywordList = [...keywordList, ...fresh];
      applyEdit({ AddKeywords: paths });
    }}
    collections={byId}
    onkeyword={showKeyword}
    onalbum={showAlbum}
    onaddalbum={(id) => applyEdit({ AddToAlbum: id })}
    onremovealbum={(id) => applyEdit({ RemoveFromAlbum: id })}
    ongroup={showGroup}
    onfolder={showFolder}
    oncamera={(camera) => only({ cameras: [camera] })}
    onpick={only}
    onaround={showAround}
    summary={selection?.data ?? null}
    stale={!selectionNow}
    summaryError={selectionError}
    {queuedPicked}
    onplace={(fields, rows) => applyEdit({ Place: fields }, rows ?? targets())}
    ongeo={async (value) => {
      const rows = targets();
      await applyEdit({ Geo: value }, rows);
      if (value && !editError) void offerFill(rows);
    }}
    onfillplace={() => fillPlaces(targets())}
    ongeofromplace={geoFromPlace}
    oniptc={(field, value) => applyEdit({ Iptc: { [field]: value } })}
    clip={clipText}
    oncopy={openCopy}
    onpaste={pasteClip}
    onpastechoose={() => { if (clipboard) pasting = targets(); }}
    onsync={openSync}
    allHidden={targetsHidden}
    onhide={toggleHidden}
    {inBin}
    ondelete={status && status.removes !== "None" ? () => setBinned(!inBin) : undefined}
  />
{/snippet}

<svelte:window onkeydown={onkey} ondragend={() => (dragging = null)} />

<div class="app" class:with-info={infoOn} class:side-off={sideOff || (tab === "projects" && projectsHide.side)} class:busy={!!busy} aria-busy={!!busy}>
  <header>
    <SourceMenu bind:open={choosingSource} onbackups={() => (showBackups = true)} onchanged={() => refresh(true)} />
    <span class="trail">
      <button aria-label="Back" title="Back to the filter before, with its photos picked (Alt+←)" disabled={!canBack} onclick={() => travel(true)}>‹</button>
      <button aria-label="Forward" title="Forward again (Alt+→)" disabled={!canForward} onclick={() => travel(false)}>›</button>
    </span>
    <input
      id="search"
      class="search"
      class:bad={typed.errors.length > 0}
      placeholder="Search words, or iso:>1600 lens:23 format:raw orient:portrait…"
      title={typed.errors.length ? typed.errors.map((e) => `${e.token}: ${e.message}`).join("\n") : "Enter makes the field tokens (iso:, lens:, size:…) filters; ? lists them"}
      bind:value={search}
      oninput={onSearch}
      onkeydown={(e) => { if (e.key === "Enter") commitSearch(); }}
      onblur={commitSearch}
    />
    <button class="search-help" aria-label="Filters and search tokens" title="How filters work, and what the search box understands" onclick={() => (showSearchHelp = !showSearchHelp)}>?</button>
    <nav class="tabs" aria-label="View">
      <button class:on={tab === "photos"} onclick={() => showTab("photos")}>Photos</button>
      <button class:on={tab === "map"} title="Where the photos were taken" onclick={() => showTab("map")}>Map</button>
      <button class:on={tab === "analysis"} title="What the photos look like: colour, light, focus, duplicates" onclick={() => showTab("analysis")}>Analysis</button>
      {#if historyOn}
        <button class:on={tab === "history"} title="The {source.noun} over time: what changed between two dates, and the change log" onclick={() => showTab("history")}>History</button>
      {/if}
      <button class:on={tab === "ai"} title="Captions, keywords and ratings suggested by a vision model, to review" onclick={() => showTab("ai")}>AI</button>
      <button class:on={tab === "projects"} title="Books, exhibitions and photo stories: photos put in order, in versions (this app's projects, not Capture One's)" onclick={() => showTab("projects")}>Projects</button>
    </nav>
    <!-- The tools give way when the window is narrow; the panels' buttons and Settings at
         the right end never do. -->
    <div class="head-tools">
      <div class="sort-slot" title="The order of the photos in the grid and in the strip under the map and the analysis">
        <SortControl
          fields={FIELDS.map((f) => ({
            key: f.key,
            label: f.label,
            disabled: (f.key === "match" && !matchAvailable(filter)) || (f.key === "grade" && !shownAlbum),
            hint: f.key === "match" ? "pick a colour, light or focus filter" : f.key === "grade" ? "show one album" : undefined,
          }))}
          field={sortShown}
          words={words(sortShown, sortShown === sortField && sortReversed)}
          label="Sort photos by"
          onfield={(key) => setSortField(key as SortField)}
          onflip={flipSort}
        />
      </div>
      <button
        class="toggle"
        class:on={stack}
        aria-pressed={stack}
        title="Show one photo per burst or duplicate group (its sharpest). With a filter on, a frame is hidden only when the sharpest frame of its group matches too; open a group to see all its frames."
        onclick={toggleStack}
      >Stack</button>
      <button
        class="toggle"
        class:on={collapse}
        aria-pressed={collapse}
        title="Show one photo per image when it has several variants: of those that match, the lowest-numbered. The number on a photo says how many variants its image has; click it, or press V, to see them all."
        onclick={toggleCollapse}
      >Variants</button>
      <button
        class="toggle cull-open"
        title="Choose the best of the picked photos (two or more), or of each series or duplicate group among the photos shown: one group at a time, side by side, with a suggestion; Enter keeps the marked photos and deals with the rest as Settings › Culling say (b)"
        onclick={openBest}
      >Best of…</button>
      <div class="tiles" title="Tile size: Ctrl+wheel over the grid, Ctrl+plus and Ctrl+minus; Ctrl+0 resets">
        <button aria-label="Smaller tiles" onclick={() => grid?.step(false)}>−</button>
        <input
          type="range"
          aria-label="Tile size"
          min={MIN_TILE}
          max={Math.max(MIN_TILE + 1, layout.room)}
          value={tiles.by === "size" ? tiles.px : layout.width}
          oninput={(e) => (tiles = { by: "size", px: +e.currentTarget.value })}
          onchange={(e) => e.currentTarget.blur()}
        />
        <button aria-label="Bigger tiles" onclick={() => grid?.step(true)}>+</button>
        <label title="Tiles per row. Typed in, the count stays as the window changes; the slider lets it follow the window again.">
          <input
            type="number"
            min="1"
            max={MAX_COUNT}
            value={layout.cols}
            class:fixed={tiles.by === "count"}
            onchange={(e) => setCount(e.currentTarget.value)}
            onkeydown={(e) => { if (e.key === "Enter" || e.key === "Escape") e.currentTarget.blur(); }}
          />
          per row
        </label>
        <button
          class="shape"
          title={shape === "1:1" ? "Square tiles: click for 3:2" : "3:2 tiles: click for square"}
          onclick={() => (shape = shape === "1:1" ? "3:2" : "1:1")}
        >{shape}</button>
        <button
          class="shape"
          class:on={tileMarks}
          aria-pressed={tileMarks}
          title={tileMarks ? "Stars and colour tags on the tiles: click to hide them" : "Show stars and colour tags on the tiles"}
          onclick={() => { tileMarks = !tileMarks; keepFlag("tileMarksOff", !tileMarks); }}
        >★</button>
      </div>
      <!-- Its own slot, there or not, so the header doesn't move as photos are picked; on a
           small window (1600px or less) the room goes, and the tools before it move left. -->
      <span class="copy-slot">
        <button
          class="copy-to"
          class:hidden={!(picked.size > 1 && selected !== null)}
          title="Copy fields of the focused photo into the other selected photos: choose which, overwrite or merge (Ctrl+Shift+S)"
          onclick={openSync}
        >⇉ Copy to {Math.max(1, picked.size - 1).toLocaleString()} selected</button>
        <button
          class="copy-to compare-open"
          class:hidden={picked.size < 2}
          title={picked.size > COMPARE_MAX
            ? `Compare ${COMPARE_MAX} of the picked photos: the focused one and the first picked (c)`
            : "Compare the picked photos side by side, in a split, an overlay or their difference (c)"}
          onclick={openCompare}
        >⧉ Compare {Math.min(picked.size, COMPARE_MAX)}</button>
      </span>
    </div>
    <div class="head-end">
      <button
        class="toggle"
        class:on={showHidden}
        aria-pressed={showHidden}
        title={showHidden ? "Hidden photos are shown, marked on their tiles: click to leave them out again" : "Show the photos hidden with Hide (h); they are left out of every view and count until then"}
        onclick={toggleShowHidden}
      >Hidden</button>
      <button class="toggle" class:on={showTimeline} title="Photos over time, with trips: drag across it to pick days" onclick={() => (showTimeline = !showTimeline)}>Timeline</button>
      <button class="toggle" class:on={!sideOff} aria-pressed={!sideOff} aria-label="Sidebar" title="Show or hide the sidebar (Ctrl+B)" onclick={toggleSide}>Sidebar</button>
      <button class="toggle" class:on={showInfo} title="Details (i)" onclick={() => (showInfo = !showInfo)}>Details</button>
      <button class="toggle settings" title="Settings: the sidebar's sections, online map services, the History tab, AI" aria-label="Settings" onclick={() => (showSettings = true)}>
        <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.3">
          <circle cx="8" cy="8" r="2.2" />
          <path d="M8 1.5v2M8 12.5v2M1.5 8h2M12.5 8h2M3.4 3.4l1.4 1.4M11.2 11.2l1.4 1.4M3.4 12.6l1.4-1.4M11.2 4.8l1.4-1.4" stroke-linecap="round" />
          <circle cx="8" cy="8" r="4.6" />
        </svg>
      </button>
    </div>
    <span class="count">
      {#if result}{result.total.toLocaleString()} photos · {(result.micros / 1000).toFixed(1)} ms{/if}
    </span>
  </header>

  <aside>
    {#each shownSections as key (key)}
      {#if key === "albums"}
        <section
          class="albums-section"
          role="group"
          aria-label="Albums"
          class:drop={dragging && "album" in dragging && canDrop(undefined)}
          ondragover={(e) => { if (canDrop(undefined)) e.preventDefault(); }}
          ondrop={(e) => { if (canDrop(undefined)) { e.preventDefault(); drop(undefined); } }}
        >
          {@render head("albums")}
          {#if !folded.has("albums")}
            <div class="album-actions">
              <button title="A new album, at the top level" onclick={() => (albumDialog = { mode: "create", kind: "Album" })}>+ Album</button>
              <button title="A new smart album: a rule, not photos" onclick={() => (albumDialog = { mode: "create", kind: "Smart" })}>+ Smart album</button>
              <button title="A new group, to hold albums" onclick={() => (albumDialog = { mode: "create", kind: "Group" })}>+ Group</button>
            </div>
            <button
              class="none-row"
              class:on={filter.uncollected === true}
              class:out={filter.uncollected === false}
              title="Photos in no album · click again for photos in some album"
              onclick={(e) => toggleNone("uncollected", e)}
            ><span class="name">{filter.uncollected === false ? "In an album" : "No album"}</span></button>
            {#if albumCount > FIND_FROM || albumFind.searching}{@render findBox(albumFind, "Find an album")}{/if}
            {@render joinRow("albums", "albums")}
            <Tree
              nodes={albumFind.nodes}
              selected={undefined}
              mark={(n) => pickOf(filter.collections, filter.not_in_collections, n.value)}
              multi
              canOut={(n) => byId.get(n.value)?.kind !== "Smart"}
              expanded={albumFind.searching ? albumFind.open : expanded}
              onpick={(n, m) => pickAlbum(n.value, m)}
              oncontext={(node, e) => (albumMenu = { x: e.clientX, y: e.clientY, node })}
              drag={dragAlbum}
              candrop={(n) => canDrop(byId.get(n.value))}
              ondropnode={(n) => drop(byId.get(n.value))}
            />
            {@render noMatch(albumFind)}
            {#if shownAlbum}
              {@const g = filter.album_grade?.album === shownAlbum.id ? filter.album_grade.grade : undefined}
              <div class="grade-row" role="group" aria-label="Grade in {shownAlbum.name}" title="Photos by their grade in “{shownAlbum.name}” ({ratingOp} the grade clicked, as Stars compare): C1 Studio's own grades, given with Alt+1–5">
                <span class="grade-label">Grade</span>
                {#each [1, 2, 3, 4, 5] as n}
                  {@const on = !!g && sameRating(g, ratingFor(ratingOp, n))}
                  {@const words = ratingOp === "≥" ? "at least" : ratingOp === "≤" ? "at most" : "exactly"}
                  <button class:on aria-pressed={on} aria-label="Grade {words} {n}" onclick={() => pickGrade(n)}
                    >{ratingOp === "=" ? "" : ratingOp}{"◆".repeat(n)}{#if gradeCounts}<span class="n">{gradeCount(gradeCounts, ratingOp, n).toLocaleString()}</span>{/if}</button
                  >
                {/each}
                <button
                  class:on={g === "None"}
                  class:out={g === "Any"}
                  aria-pressed={g === "None" ? true : g === "Any" ? "mixed" : false}
                  aria-label={g === "None" ? "Not graded (picked); click for graded" : g === "Any" ? "Graded (picked); click to let go" : "Not graded"}
                  title="Not graded in it · click again for graded"
                  onclick={() => pickGrade(0)}
                >none{#if gradeCounts}<span class="n">{gradeCounts[0].toLocaleString()}</span>{/if}</button>
              </div>
            {/if}
            <p class="tree-hint">
              {#if shownAlbum}Delete takes the selected photos out of “{shownAlbum.name}”.{:else}Drag photos onto an album to put them in; drag an album onto a group to move it.{/if}
            </p>
          {/if}
        </section>
      {:else if key === "date"}
        {@render dates()}
      {:else if key === "trips"}
        <section>
          {@render head("trips")}
          {#if !folded.has("trips")}
            <TripsSection
              list={tripList}
              selected={shownTrip?.id ?? null}
              focusRow={selected === null ? undefined : focusRow}
              onpick={pickTrip}
              onchanged={refreshTrips}
              onexport={exportTrip}
              onerror={(text) => (editError = text)}
            />
          {/if}
        </section>
      {:else if key === "places"}
        <section>
          {@render head("places")}
          {#if !folded.has("places")}
            <button
              class="none-row"
              class:on={filter.placed === false}
              class:out={filter.placed === true}
              title="Photos without a place · click again for photos with one"
              onclick={(e) => toggleNone("placed", e)}
            ><span class="name">{filter.placed === true ? "With a place" : "No place"}</span></button>
            <button
              class="none-row"
              class:on={filter.located === false}
              class:out={filter.located === true}
              title="Photos with nothing in the Location field · click again for photos with a location"
              onclick={(e) => toggleNone("located", e)}
            ><span class="name">{filter.located === true ? "With a location" : "No location"}</span></button>
            {#if placeCount > FIND_FROM || placeFind.searching}{@render findBox(placeFind, "Find a place")}{/if}
            <Tree
              nodes={placeFind.nodes}
              selected={undefined}
              mark={(n) => placePick(filter.places_under, filter.places_under_not, n.value)}
              multi
              expanded={placeFind.searching ? placeFind.open : expanded}
              onpick={(n, m) => onPlace(n.value, m)}
              oncontext={(node, e) => { if (!cityWithoutLocation(node.value)) placeMenu = { x: e.clientX, y: e.clientY, node }; }}
            />
            {@render noMatch(placeFind)}
            {#if missingCodes}
              <button class="tree-action" onclick={() => (fillingCodes = true)} title="Fill in the ISO codes of these photos' countries">
                {missingCodes.toLocaleString()} without an ISO country code · Fill in…
              </button>
            {/if}
          {/if}
        </section>
      {:else if key === "folders"}
        <section>
          {@render head("folders")}
          {#if !folded.has("folders")}
            {#if folderCount > FIND_FROM || folderFind.searching}{@render findBox(folderFind, "Find a folder")}{/if}
            <Tree
              nodes={folderFind.nodes}
              selected={filter.folder && "f:" + filter.folder}
              expanded={folderFind.searching ? folderFind.open : expanded}
              onpick={pickFolder}
            />
            {@render noMatch(folderFind)}
          {/if}
        </section>
      {:else if key === "keywords"}
        <section>
          {@render head("keywords")}
          {#if !folded.has("keywords")}
            {@render findBox(keywordFind, "Find a keyword")}
            <button
              class="none-row"
              class:on={filter.unkeyworded}
              title="Photos without any keyword"
              onclick={(e) => toggleUnkeyworded(e)}
            ><span class="name">No keywords</span></button>
            {@render joinRow("keywords", "keywords")}
            <Tree
              nodes={keywordFind.nodes}
              selected={undefined}
              mark={(n) => pickOf(filter.keywords_under, filter.keywords_under_not, n.value)}
              multi
              expanded={keywordFind.searching ? keywordFind.open : expanded}
              onpick={(n, m) => pickKeyword(n.value, m)}
              oncontext={(node, e) => (keywordMenu = { x: e.clientX, y: e.clientY, node })}
            />
            {#if keywordFind.searching && !keywordFind.nodes.length}<p class="tree-none">No keyword matches.</p>{/if}
            {#if keywordRare !== "0" && !keywordFind.searching}
              {#if showRare}
                <button class="tree-action rare" onclick={() => (showRare = false)}>Hide keywords used fewer than {keywordRare} times</button>
              {:else if keywordRareView.hidden}
                <button class="tree-action rare" title="Used fewer than {keywordRare} times in the catalog. Finding a keyword shows them too." onclick={() => (showRare = true)}>
                  {keywordRareView.hidden.toLocaleString()} rarely used hidden · Show
                </button>
              {/if}
            {/if}
          {/if}
        </section>
      {:else}
        {@const dim = key}
        {@const list = values(dim)}
        {#if list.length || showAll.has(dim)}
          <section>
            {@render head(dim)}
            {#if !folded.has(dim)}
              {#if showsFind(showAll.has(dim), moreValues(dim), facetQuery[dim] ?? "")}
                <input
                  class="tree-search"
                  type="search"
                  placeholder="Find a {TITLES[dim].toLowerCase()}"
                  spellcheck="false"
                  bind:value={facetQuery[dim]}
                  onkeydown={(e) => { if (e.key === "Escape") { facetQuery[dim] = ""; e.currentTarget.blur(); } }}
                />
              {/if}
              {#if dim === "rating"}
                <div class="rating-op">
                  Stars
                  <span class="seg" role="group" aria-label="Rating comparison">
                    {#each RATING_OPS as op}
                      <button class:on={ratingOp === op} onclick={() => setRatingOp(op)} title={op === "≥" ? "At least" : op === "≤" ? "At most" : "Exactly"}>{op}</button>
                    {/each}
                  </span>
                </div>
              {/if}
              {#each list as [value, n]}
                {@const state = pickState(dim, value)}
                <!-- Several values: a value or its "none" row; rating holds one. -->
                {@const many = MANY.includes(dim) && value !== "none"}
                <button
                  class="facet"
                  class:on={state === "in"}
                  class:out={state === "out"}
                  title={many ? pickHint(dim !== "hue") : "Click to pick · again to let go · Shift+click: or with other sections"}
                  onclick={(e) => toggle(dim, value, many ? modeOf(e) : e.shiftKey ? "either" : "only")}
                >
                  {#if dim === "color"}<i class="dot" style:background={COLORS[value]}></i>{/if}
                  {#if dim === "hue"}<i class="dot" style:background={HUES[value] ?? HUES.muted}></i>{/if}
                  <span class="name" class:stars={dim === "rating" && value !== "none"}>{label(dim, value)}</span>
                  <span class="n">{n.toLocaleString()}</span>
                </button>
              {/each}
              {#if showAll.has(dim) && !list.length}<p class="tree-none">No match.</p>{/if}
              {#if moreValues(dim)}
                <button
                  class="tree-action rare"
                  onclick={() => { if (showAll.has(dim)) { showAll.delete(dim); facetQuery[dim] = ""; } else showAll.add(dim); }}
                >{showAll.has(dim) ? "Show fewer" : `Show all ${moreValues(dim).toLocaleString()}`}</button>
              {/if}
            {/if}
          </section>
        {/if}
      {/if}
    {/each}
    {#if status && status.removes !== "None"}
      <button
        class="trash-row"
        class:on={inBin}
        aria-pressed={inBin}
        title={inBin ? "Back to the library" : "Photos deleted here (Delete): restore them, or empty the trash to delete them for good"}
        onclick={toggleBin}
      ><span class="name">Trash</span><span class="n">{status.binned.toLocaleString()}</span></button>
    {/if}
  </aside>

  {#if active || inBin}
    <div class="filters" role="group" aria-label="Filters">
      {#if inBin && status}
        <span class="bin-bar">
          <b>Trash</b>
          <span class="muted">deleted here; {status.removes === "Files" ? "their files stay" : `${source.name} keeps them`} until the trash is emptied</span>
          <button disabled={!targets().length} title="Back into every view (Ctrl+Z after a delete does too)" onclick={() => setBinned(false)}>Restore</button>
          <button disabled={!targets().length} title="Delete the picked photos for good, now" onclick={() => (emptying = { rows: targets() })}>Delete for good…</button>
          <button class="danger" disabled={!status.binned} title="Delete every photo in the trash for good" onclick={() => (emptying = {})}>Empty trash…</button>
          <button title="Back to the library" onclick={toggleBin}>Close</button>
        </span>
      {/if}
      <!-- The "either" group's pills are alternatives ("or" between them); the rest of the
           pills narrow together ("and"). Clicking a word moves a pill in or out of the group. -->
      {#if eitherPills.length}
        <span class="either" role="group" aria-label={eitherText(eitherPills)} title={eitherText(eitherPills)}>
          <span class="either-label">either</span>
          {#each eitherPills as pill, i (pill.id)}
            {#if i}
              <button class="join switch" title="Back to narrowing with the rest (and)" onclick={() => leaveEither(pill.id)}>or</button>
            {/if}
            {@render pillView(pill)}
          {/each}
        </span>
      {/if}
      {#each restPills as pill, i (pill.id)}
        {#if i || eitherPills.length}
          <button
            class="and switch"
            title="Make it an alternative instead (or)"
            onclick={() => { joinEither(...(i ? [restPills[i - 1].id] : []), pill.id); run(); }}
          >and</button>
        {/if}
        {@render pillView(pill)}
      {/each}
      {#if active}<button class="clear" onclick={clearAll}>Clear filters</button>{/if}
    </div>
  {/if}

  <div class="pane" class:strip={stripped} class:strip-off={tab === "projects" && projectsHide.strip} class:splitting bind:this={paneEl} bind:clientHeight={paneH} style:--strip="{stripShown}px">
  {#if showTimeline && tab !== "analysis" && tab !== "history" && tab !== "ai" && status}
    <Timeline
      filter={eff}
      {version}
      trips={tripList?.settings.home ? tripList.trips : []}
      trip={shownTrip}
      onrange={pickDays}
      ontrip={pickTrip}
      onerror={(text) => (editError = text)}
    />
  {/if}
  {#if mapOn}
    <!-- The map's own tools, by the map: the header has no room for them beside the rest. -->
    <div class="map-tools" role="toolbar" aria-label="Map">
      <label class="follow" title="The grid shows only the photos the map shows, and the map centres on the photo picked in the grid. Off: the grid keeps its own filter, and the map is just a place to look and to drop photos.">
        <input type="checkbox" checked={follow} onchange={toggleFollow} /> sync grid and map
      </label>
      <button class="toggle" title="Give the photos in view positions from a recorded GPX track, by when they were taken" onclick={() => (importingGpx = true)}>GPX…</button>
      <button class="toggle" title="Place the filtered photos from the photos taken just before and after them: positions from their GPS, places from theirs" onclick={() => (placingFromNeighbours = true)}>Neighbours…</button>
    </div>
    <MapPane
      filter={eff}
      geoPerAsset={status?.geo_per_asset}
      {version}
      focus={selected === null ? mapRow : (focusRow ?? null)}
      dragRows={dragging && "rows" in dragging ? dragging.rows : null}
      pickedRows={[...picked]}
      tile={mapTile}
      trip={shownTrip && { name: tripName(shownTrip) }}
      onbox={mapBox}
      onview={mapMoved}
      center={mapCenter}
      goTo={mapAim}
      guess={mapGuess}
      ontile={mapTilePick}
      onselect={mapSelect}
      onsetgeo={mapSetGeo}
      onerror={(text) => (editError = text)}
      onplace={(path) => showOffMap({ places_under: [path], places_under_not: undefined, approx: true, gps: undefined, placed: undefined })}
      onpromote={promotePlace}
      ondragrows={(rows) => (dragging = rows && { rows })}
      onneighbours={() => (placingFromNeighbours = true)}
      onunplaced={(placed) =>
        showOffMap(
          placed
            ? { placed, approx: true, gps: undefined, places_under: undefined, places_under_not: undefined }
            : { placed, gps: false, approx: undefined, places_under: undefined, places_under_not: undefined },
        )}
      onaccepted={aiAccepted}
    />
  {/if}
  {#if tab === "analysis"}
    <AnalysisPane
      filter={eff}
      facets={result?.facets ?? {}}
      total={result?.total ?? 0}
      {analysis}
      {version}
      {stack}
      allOf={allOfCards(combine)}
      picked={filter}
      ontoggle={toggleList}
      onflag={toggleFlag}
      ongroup={showGroup}
      oncull={(series) => openCull(series)}
      onshow={() => showTab("photos")}
      onstack={toggleStack}
      onclasses={() => { version++; analysed++; refresh(true); }}
      onallof={flipCombine}
    />
  {/if}
  {#if tab === "history" && historyOn}
    <HistoryPane
      filter={eff}
      {version}
      wording={source.wording}
      albumName={(id) => byId.get(id)?.name}
      picked={filter.history}
      onpick={showHistory}
      onerror={(text) => (editError = text)}
    />
  {/if}
  <!-- Once the source is open: before, there is no library to read the settings from. -->
  {#if tab === "ai" && loaded}
    <AiPane
      picked={aiTargets}
      describe={describing}
      {version}
      settingsOpen={showSettings}
      keywords={keywordList}
      onsettings={() => { settingsTab = "ai"; showSettings = true; }}
      onselect={mapSelect}
      onaccepted={aiAccepted}
      onerror={(m) => (editError = m)}
      onmap={aiOnMap}
    />
  {/if}
  {#if tab === "projects" && loaded}
    <ProjectsPane bind:this={projectsPane} dragRows={dragging && "rows" in dragging ? dragging.rows : null} {version} changed={projectsChanged} blocked={dialogOpen || menuOpen} onerror={(text) => (editError = text)} onhide={(h) => (projectsHide = h)} onqueued={async () => { await refreshCollections(); await edited(); }} onwrite={() => (writing = true)} />
  {/if}
  {#if stripped}
    <!-- A window splitter: a separator that can be focused and moved with the arrow keys. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      class="splitter"
      role="separator"
      aria-orientation="horizontal"
      aria-label="Height of the photo strip"
      aria-valuemin={STRIP_MIN}
      aria-valuenow={stripShown}
      tabindex="0"
      title="Drag to resize; arrow keys too, Home resets"
      onpointerdown={splitStart}
      onkeydown={splitKey}
      ondblclick={() => setStrip(STRIP_DEFAULT)}
    >
      {#if tab === "projects"}
        <button class="strip-fold" aria-label="Hide the photo strip" title="Hide the photo strip (Ctrl+J)" onpointerdown={(e) => e.stopPropagation()} ondblclick={(e) => e.stopPropagation()} onclick={() => projectsPane?.showStrip(false)}>⌄</button>
      {/if}
    </div>
  {/if}
  {#if tab === "projects" && (projectsHide.rail || railing)}
    <!-- The strip hidden: a bar in its place. A click brings it back as tall as it was;
         dragging it up opens it to where the pointer is. -->
    <button class="strip-rail" aria-label="Show the photo strip" title="Show the photo strip (Ctrl+J); drag up to open it to a height" onpointerdown={railStart} onclick={() => projectsPane?.showStrip(true)}>⌃</button>
  {/if}
  <Grid
    bind:this={grid}
    total={result?.total ?? 0}
    {rowAt}
    {need}
    {selected}
    picked={(i) => picked.size > 1 && picked.has(rowAt(i) ?? -1)}
    queued={(i) => queued.has(rowAt(i) ?? -1)}
    hidden={(i) => hiddenHere.has(rowAt(i) ?? -1)}
    offline={(i) => offlinePages.get(Math.floor(i / PAGE))?.has(i % PAGE) ?? false}
    variants={variantsAt}
    mark={tileMarks ? markAt : undefined}
    collapsed={collapse && filter.variants_of === undefined}
    onvariants={showVariants}
    onselect={pick}
    ondragcell={dragCell}
    oncontext={photoContext}
    onopen={(i) => { pick(i); viewing = true; }}
    {tiles}
    {shape}
    ontiles={(t) => (tiles = t)}
    bind:layout
  >
    {#if error}
      <p class="error">{isLockError(error) ? LOCK_HELP : error}</p>
      {#if isLockError(error)}<p class="error small">{error}</p>{/if}
      {#if !status}
        <p class="empty">
          <button class="link" disabled={retrying} onclick={retryOpen}>{retrying ? "Trying…" : "Try again"}</button>
          ·
          <button class="link" onclick={() => (choosingSource = true)}>Open a catalog or photo folders…</button>
        </p>
      {/if}
    {:else if syncFailed && status?.photos === 0}
      <p class="error">Nothing could be read from this source.<br />{syncFailed}</p>
    {:else if result && result.total === 0}
      <p class="empty">Nothing matches.</p>
    {/if}
  </Grid>
  </div>

  {#if infoOn && !viewing && !comparing && !culling}{@render details()}{/if}

  <footer>
    {#if status}
      <span>{status.source}</span>
      {#if status.compatibility.read !== "Tested" || status.compatibility.write !== "Tested"}
        {@const c = status.compatibility}
        <button
          class="compat"
          class:untested={c.read !== "Tested"}
          title="{c.format}. {c.note ?? ''}"
          onclick={() => (choosingSource = true)}
        >
          {c.read !== "Tested" ? "untested version" : "read-only"} · {c.format.replace(/^Capture One (\d+\.\d+).*$/, "$1")}
        </button>
      {/if}
      <span>{status.photos.toLocaleString()} in library</span>
      {#if source.owner}
        {#if typeof status.writes === "object" && ownerUnknown(status.writes.Locked.by)}
          <span title={status.writes.Locked.by}>{source.owner}: cannot tell</span>
        {:else}
          <span>{source.owner}: {typeof status.writes === "object" ? "open" : "closed"}</span>
        {/if}
      {/if}
      {#if status.offline_roots.length}
        <span class="offline-roots" title={`Not reachable at the last scan:\n${status.offline_roots.join("\n")}\nTheir photos stay, dimmed, with their edits.`}>
          {offlineText(status.offline_roots)}
        </span>
      {/if}
      {#if progress}
        <span class="sync" title={progress.note ?? ""}>{progressText(progress)}</span>
      {:else if status.can_rescan}
        <button class="rescan" title="Look at the folders again for new, moved and removed photos" onclick={() => api.rescan().catch((e) => (editError = String(e)))}>Rescan</button>
      {/if}
    {/if}
    {#if fillOffer}
      {@const first = fillOffer.groups[0]}
      <span class="fill-offer" title={fillOffer.groups.map((g) => `${placeLine(g.place)}: ${g.rows.length}`).join("\n")}>
        Fill in the place of {fillOffer.rows.length.toLocaleString()} photo{fillOffer.rows.length === 1 ? "" : "s"}:
        {placeLine(first.place)}{fillOffer.groups.length > 1 ? ` and ${fillOffer.groups.length - 1} more` : ""}?
        <button onclick={() => fillPlaces(fillOffer!.rows)}>Fill</button>
        <button title="Fill places from new positions from now on without asking (Settings)" onclick={() => { settings.fillPlaces = true; fillPlaces(fillOffer!.rows); }}>Always</button>
        <button onclick={() => (fillOffer = null)}>No</button>
      </span>
    {/if}
    {#if busy}<span class="busy">{busy}</span>{:else if editError}<button class="edit-error" title="Click to dismiss" onclick={() => (editError = null)}>{editError}</button>{:else if editNote}<span class="edit-note">{editNote}</span>{#if noteAction}{@const act = noteAction}<button class="note-action" onclick={() => { const run = act.run; noteAction = null; editNote = null; run(); }}>{act.label}</button>{/if}{/if}
    {#if notice?.kind === "followed"}
      <span class="fill-offer edit-note">
        The filter followed your edit{#if notice.lost}; {notice.lost.toLocaleString()} of the {notice.total.toLocaleString()} photos are not in it{/if}
        <button title="Back to the filter before (Alt+←)" onclick={() => { notice = null; travel(true); }}>Back</button>
      </span>
    {:else if notice}
      <span class="fill-offer edit-note">
        {notice.lost.toLocaleString()} of {notice.total.toLocaleString()} picked photos are outside this filter
        <button title="Back to the filter before, with all of them picked (Alt+←)" onclick={() => travel(true)}>Show them</button>
        <button aria-label="Dismiss" onclick={() => (notice = null)}>×</button>
      </span>
    {/if}
    {#if syncNote}<span class="sync" class:failed={!!syncFailed} title={syncFailed ?? ""}>{syncNote}</span>{/if}
    {#if thumbs?.running}
      <span class="sync" title="From each photo's preview, or its original when there is no preview">
        making thumbnails {thumbs.done.toLocaleString()} / {thumbs.total.toLocaleString()}
      </span>
    {:else if thumbs?.missing}
      {#if thumbs.failed}
        <button
          class="warn"
          title={[
            `${thumbs.failed.toLocaleString()} photo${thumbs.failed === 1 ? "" : "s"} could not get a thumbnail:`,
            ...thumbs.reasons.slice(0, 6).map(([why, n]) => `  ${n.toLocaleString()} — ${why}`),
            "",
            "Click to open the events log: each photo, where its original was looked for, and why.",
          ].join("\n")}
          onclick={() => api.openLog().catch((e) => (editError = String(e)))}
        >⚠ {thumbs.failed.toLocaleString()} failed</button>
      {/if}
      <button
        class="thumbs"
        title={thumbs.total && thumbs.failed
          ? "Try again, for instance once the drive with the originals is connected."
          : `${source.name} has no thumbnail for these. Make them from each photo's preview, or its original when there is none.`}
        onclick={() => api.fillThumbnails().catch((e) => (editError = String(e)))}
      >{thumbs.missing.toLocaleString()} photo{thumbs.missing === 1 ? "" : "s"} without a thumbnail · {thumbs.total ? "Try again" : "Make them"}</button>
    {/if}
    {#if status?.can_list_missing_previews && noPreview}
      <button
        class="thumbs"
        title={`${source.name} has no preview for these, so they show blurred, or from the original while its drive is connected.
Pick those among the photos shown, then have ${source.word} build their previews.`}
        onclick={pickWithoutPreview}
      >{noPreview.toLocaleString()} without a preview · Select</button>
    {/if}
    {#if analysis?.running && analysis.total}
      <span class="sync" title="Shape, colours, light, focus and a likeness hash, from each photo's thumbnail">
        measuring photos {analysis.done.toLocaleString()} / {analysis.total.toLocaleString()}
      </span>
    {/if}
    {#if describing?.running && describing.total}
      {@const verb = describing.task === "locate" ? "locating" : "describing"}
      <button class="sync" title="Photos {verb === "locating" ? "located" : "described"} by the vision model; the AI tab shows what it suggests" onclick={() => showTab("ai")}>
        {#if describing.units[0]?.sheet}
          {@const unit = describing.units[0]}
          {verb} photos: sheet {unit.call} / {describing.calls_total.toLocaleString()} · {unit.phase === "preparing"
            ? "making it"
            : unit.phase === "retrying" ? "trying again" : "sent"}
        {:else}
          {verb} photos {describing.done.toLocaleString()} / {describing.total.toLocaleString()}{describing.working.length ? ` · ${describing.working.length} at work` : ""}
        {/if}
      </button>
    {/if}
    <span class="autosave" class:alone={!syncNote}>
      {#if autosaveOn}
        {@const [note, attention] = autosaveText(autosaveState)}
        {#if attention}
          <button class="attention" onclick={() => (writing = true)}>{note}</button>
        {:else if note}
          <span>{note}</span>
        {/if}
      {/if}
      <label title={`Write queued edits to ${source.word} by itself, a few seconds after you pause${source.owner ? `, whenever ${source.owner} is closed` : ""}`}>
        <input type="checkbox" checked={autosaveOn} onchange={(e) => toggleAutosave(e.currentTarget.checked)} />
        Autosave
      </label>
    </span>
    {#if queuedCount}
      <button class="queue" onclick={() => (writing = true)}>
        {queuedCount.toLocaleString()} edit{queuedCount === 1 ? "" : "s"} waiting · Write to {source.word}…
      </button>
    {/if}
    {#if status}
      <button
        class="log"
        title="Events log: what was read from and written to {source.word}, thumbnails made, and what failed"
        aria-label="Open the events log"
        onclick={() => api.openLog().catch((e) => (editError = String(e)))}
      >ⓘ Log</button>
    {/if}
  </footer>
</div>

{#if showSearchHelp}
  <div class="menu-shield" role="presentation" onclick={() => (showSearchHelp = false)}></div>
  <div class="menu search-tokens" role="dialog" aria-label="Filters and search tokens">
    <div class="menu-title">Filters in the sidebar</div>
    <dl class="filter-help">
      {#each FILTER_HELP as [how, what]}<dt>{how}</dt><dd>{what}</dd>{/each}
    </dl>
    <div class="menu-title">Type these in the search box; Enter makes them filters. Click one to add it.</div>
    {#each HELP as h}
      <button
        onclick={() => {
          showSearchHelp = false;
          search = `${search.trim()} ${h.token}`.trim();
          onSearch();
        }}
      ><code>{h.token}</code><span>{h.means}</span></button>
    {/each}
  </div>
{/if}

{#if sectionMenu}
  {@const key = sectionMenu.key}
  <Menu x={sectionMenu.x} y={sectionMenu.y} onclose={() => (sectionMenu = null)}>
    <div class="menu-title">{TITLES[key]}</div>
    {#if key === "keywords"}
      {#each [["name", "Sort by name"], ["count", "Sort by most used"]] as const as [sort, text]}
        <button role="menuitemradio" aria-checked={keywordSort === sort} onclick={() => { keywordSort = sort; keepChoice("keywordSort", sort); sectionMenu = null; }}>
          {text}{#if keywordSort === sort}<span class="key">✓</span>{/if}
        </button>
      {/each}
      <div class="menu-note">Hide keywords used fewer than</div>
      {#each RARE as rare}
        <button role="menuitemradio" aria-checked={keywordRare === rare} onclick={() => { keywordRare = rare; showRare = false; keepChoice("keywordRare", rare); sectionMenu = null; }}>
          {rare === "0" ? "Hide none" : `${rare} times`}{#if keywordRare === rare}<span class="key">✓</span>{/if}
        </button>
      {/each}
      <div class="menu-sep" role="separator"></div>
    {/if}
    <button role="menuitem" onclick={() => { hideSection(key); sectionMenu = null; }}>Hide this section</button>
    <button role="menuitem" onclick={() => { showSettings = true; sectionMenu = null; }}>Sidebar settings…</button>
  </Menu>
{/if}

{#if keywordMenu}
  {@const node = keywordMenu.node}
  <Menu x={keywordMenu.x} y={keywordMenu.y} onclose={() => (keywordMenu = null)}>
    <div class="menu-title">{node.value}</div>
    {@render pickItems((mode) => { keywordMenu = null; pickKeyword(node.value, mode); }, true)}
    {#if targets().length}
      {@const n = targets().length}
      <button role="menuitem" onclick={() => { const path = node.value; keywordMenu = null; applyEdit({ AddKeywords: [path] }); }}>
        Add to {n === 1 ? "the focused photo" : `the ${n.toLocaleString()} selected photos`}
      </button>
    {/if}
    <button role="menuitem" onclick={() => { keywordDialog = { mode: "rename", start: node.value }; keywordMenu = null; }}>Rename…</button>
    <button role="menuitem" onclick={() => { keywordDialog = { mode: "join", start: node.value }; keywordMenu = null; }}>Join or replace…</button>
    <button role="menuitem" onclick={() => { keywordDialog = { mode: "group", start: node.value }; keywordMenu = null; }}>Group under…</button>
    {#if node.value.includes("|")}
      <button role="menuitem" onclick={() => quickRemap({ Group: { paths: [node.value], under: null } })}>Move to the top level</button>
    {/if}
    {#if node.children.length}
      <button role="menuitem" onclick={() => quickRemap({ Ungroup: { path: node.value } })}>Ungroup</button>
    {/if}
  </Menu>
{/if}

{#if albumMenu}
  {@const c = albumMenu.node ? byId.get(albumMenu.node.value) : undefined}
  {@const holds = !c || ((c.kind === "Group" || c.kind === "Project") && !c.system)}
  {@const beside = !!c && !holds && !(c.parent && byId.get(c.parent)?.system)}
  {@const n = targets().length}
  <Menu x={albumMenu.x} y={albumMenu.y} onclose={() => (albumMenu = null)}>
    {#if c}<div class="menu-title">{c.path}</div>{/if}
    {#if albumMenu.node && (c?.kind === "Album" || c?.kind === "Smart" || (c?.kind === "Group" && settings.groupPhotos))}
      {@const node = albumMenu.node}
      {@render pickItems((mode) => { albumMenu = null; pickAlbum(node.value, mode); }, c.kind !== "Smart")}
    {/if}
    {#if c?.kind === "Album" && n}
      <button role="menuitem" onclick={() => { const id = c.id; albumMenu = null; applyEdit({ AddToAlbum: id }); }}>
        Put the {n === 1 ? "selected photo" : `${n.toLocaleString()} selected photos`} here
      </button>
    {/if}
    {#if c?.kind === "Album" || c?.kind === "Smart"}
      {@const id = c.id}
      <button role="menuitem" onclick={() => { albumMenu = null; addingToProject = { rows: async () => (await api.query({ collections: [id] }, { sort: sortBy, grade_album: id })).rows, what: `the photos of “${c.name}”` }; }}>Add its photos to a project…</button>
    {/if}
    {#if c?.kind === "Smart" && c.rule && ruleRows(c.rule)}
      <button role="menuitem" onclick={() => { albumDialog = { mode: "rule", collection: c }; albumMenu = null; }}>Edit rule…</button>
    {/if}
    {#if holds || beside}
      {#each [["Album", "album"], ["Smart", "smart album"], ["Group", "group"]] as const as [kind, noun]}
        <button role="menuitem" onclick={() => { albumDialog = { mode: "create", kind, collection: c }; albumMenu = null; }}>
          New {noun}{c && holds ? " in it" : ""}…
        </button>
      {/each}
    {/if}
    {#if c && !c.system}
      <button role="menuitem" onclick={() => { albumDialog = { mode: "rename", collection: c }; albumMenu = null; }}>Rename…</button>
      {#if movable(c)}
        <button role="menuitem" onclick={() => { albumDialog = { mode: "move", collection: c }; albumMenu = null; }}>Move to…</button>
        {#if c.parent}
          <button role="menuitem" onclick={() => { const id = c.id; albumMenu = null; applyCollection({ Move: { id, parent: null } }).catch((e) => (editError = String(e))); }}>Move to the top level</button>
        {/if}
      {/if}
      {#if c.kind !== "Project"}
        <button role="menuitem" class="danger" onclick={() => { albumDialog = { mode: "delete", collection: c }; albumMenu = null; }}>Delete…</button>
      {/if}
    {:else if c?.system}
      <div class="menu-note">{source.owner ? `${source.owner}'s own: changed only there.` : `Made from ${source.word}: changed only on disk.`}</div>
    {/if}
  </Menu>
{/if}

{#if albumDialog}
  <AlbumDialog
    mode={albumDialog.mode}
    kind={albumDialog.kind}
    collection={albumDialog.collection}
    {collections}
    keywords={keywordList}
    picked={targets().length}
    onclose={() => (albumDialog = null)}
    ondone={applyCollection}
  />
{/if}

{#if keywordDialog}
  <KeywordDialog
    mode={keywordDialog.mode}
    start={keywordDialog.start}
    keywords={keywordList}
    onclose={() => (keywordDialog = null)}
    ondone={applyRemap}
  />
{/if}

{#if placeMenu}
  {@const node = placeMenu.node}
  <Menu x={placeMenu.x} y={placeMenu.y} onclose={() => (placeMenu = null)}>
    <div class="menu-title">{placeText(node.value)}</div>
    {@render pickItems((mode) => { placeMenu = null; onPlace(node.value, mode); }, true)}
    <button role="menuitem" onclick={() => { placeDialog = { mode: "rename", path: node.value }; placeMenu = null; }}>
      {node.value.endsWith("—") ? "Set a name…" : "Rename…"}
    </button>
    <button role="menuitem" onclick={() => { placeDialog = { mode: "join", path: node.value }; placeMenu = null; }}>Join into…</button>
  </Menu>
{/if}

{#if photoMenu}
  {@const a = photoMenu.area}
  {@const n = photoMenu.rows.length}
  {@const rows = photoMenu.rows}
  <!-- The action first: `rows` is read from the menu, gone once it closes. -->
  {@const act = (run: () => unknown) => () => { run(); photoMenu = null; albumQuery = null; }}
  <Menu x={photoMenu.x} y={photoMenu.y} class="photo-menu" onclose={() => { photoMenu = null; albumQuery = null; }}>
    <div class="menu-title">{n === 1 ? "This photo" : `${n.toLocaleString()} photos`}</div>
    <div class="menu-row" role="group" aria-label="Rating">
      {#each [1, 2, 3, 4, 5] as s}
        <button role="menuitem" title="{s} star{s === 1 ? '' : 's'} ({s})" onclick={act(() => rateRows(rows, s))}>{"★".repeat(s)}</button>
      {/each}
      <button role="menuitem" title="No rating (0)" onclick={act(() => rateRows(rows, 0))}>0</button>
    </div>
    {#if shownAlbum}
      <div class="menu-row" role="group" aria-label="Grade in {shownAlbum.name}" title="Grade in “{shownAlbum.name}”: C1 Studio's own, not written to {source.word}">
        {#each [1, 2, 3, 4, 5] as g}
          <button role="menuitem" class="grade-item" title="Album grade {g} (Alt+{g})" onclick={act(() => gradeRows(rows, g))}>{"◆".repeat(g)}</button>
        {/each}
        <button role="menuitem" title="No album grade (Alt+0)" onclick={act(() => gradeRows(rows, 0))}>0</button>
      </div>
    {/if}
    <div class="menu-row" role="group" aria-label="Colour tag">
      {#each COLOR_NAMES as c}
        {@const k = Object.keys(COLOR_KEYS).find((key) => COLOR_KEYS[key] === c)}
        <button role="menuitem" class="dot-item" title="{c}{k ? ` (${k})` : ''}" aria-label={c} onclick={act(() => tagRows(rows, c))}>
          <i class="dot" style:background={COLORS[c.toLowerCase()]}></i>
        </button>
      {/each}
      <button role="menuitem" title="No colour tag" onclick={act(() => tagRows(rows, null))}>none</button>
    </div>
    <div class="menu-sep" role="separator"></div>
    <button role="menuitem" onclick={act(() => focusKeywordInput())}>Add keywords…<span class="key">{keysFor(MENU_ITEMS.keywords)}</span></button>
    {#if albumQuery === null}
      <button role="menuitem" onclick={() => (albumQuery = "")}>Add to album…</button>
    {:else}
      {@const found = findAlbums(collections, albumQuery)}
      <!-- svelte-ignore a11y_autofocus -->
      <input
        class="tree-search menu-find"
        type="search"
        placeholder="Find an album"
        spellcheck="false"
        autofocus
        bind:value={albumQuery}
        onkeydown={(e) => {
          if (e.key === "Escape") { albumQuery = null; e.stopPropagation(); }
          else if (e.key === "Enter" && found.length) act(() => applyEdit({ AddToAlbum: found[0].id }, rows))();
        }}
      />
      {#each found as c (c.id)}
        <button role="menuitem" class="album-item" title={c.path} onclick={act(() => applyEdit({ AddToAlbum: c.id }, rows))}>{c.path}</button>
      {:else}
        <div class="menu-note">No album matches.</div>
      {/each}
    {/if}
    <button role="menuitem" onclick={act(() => (addingToProject = { rows, what: n === 1 ? "this photo" : `${n.toLocaleString()} photos` }))}>Add to project…</button>
    {#if shownAlbum && !inBin}
      {@const album = shownAlbum}
      <button role="menuitem" onclick={act(() => takeOutRows(rows, album))}>Take out of “{album.name}”<span class="key">{keysFor(MENU_ITEMS.takeOut)}</span></button>
    {/if}
    <div class="menu-sep" role="separator"></div>
    <button role="menuitem" onclick={act(() => toggleHidden())}>{targetsHidden ? "Show again" : "Hide"}<span class="key">{keysFor(MENU_ITEMS.hide)}</span></button>
    {#if n >= 2}
      <button role="menuitem" onclick={act(() => openCompare())}>Compare {Math.min(n, COMPARE_MAX)}<span class="key">{keysFor(MENU_ITEMS.compare)}</span></button>
      <button role="menuitem" onclick={act(() => openCullPicked(rows))}>Best of {n}…<span class="key">{keysFor(MENU_ITEMS.bestOf)}</span></button>
    {/if}
    <button role="menuitem" onclick={act(() => openCopy(photoMenu?.row))}>{n === 1 ? "Copy…" : "Copy from this photo…"}<span class="key">{keysFor(MENU_ITEMS.copy)}</span></button>
    {#if clipboard}
      <button role="menuitem" onclick={act(() => pasteClip())}>Paste<span class="key">{keysFor(MENU_ITEMS.paste)}</span></button>
    {/if}
    {#if !inBin}
      <button role="menuitem" class="danger" onclick={act(() => trashRows(rows))}>Move to trash<span class="key">{keysFor(shownAlbum ? MENU_ITEMS.trashInAlbum : MENU_ITEMS.trash)}</span></button>
    {/if}
    <div class="menu-sep" role="separator"></div>
    <button role="menuitem" disabled={!a?.bounds} onclick={() => a && showOnMap(a)}>Show on map</button>
    {#if a && !a.bounds}
      <div class="menu-note">{n === 1 ? "No position or known place" : "None has a position or a known place"}</div>
    {:else if a}
      {#if a.approx}
        <div class="menu-note">
          ≈ {a.approx === n
            ? n === 1 ? "Placed only by its place's name" : "All placed only by their places' names"
            : `${a.approx.toLocaleString()} of ${n.toLocaleString()} placed only by their places' names`}
        </div>
      {/if}
      {#if a.unknown}
        <div class="menu-note">{a.unknown.toLocaleString()} of {n.toLocaleString()} with no position or known place: left out</div>
      {/if}
    {/if}
  </Menu>
{/if}

{#if placeDialog}
  <PlaceDialog
    mode={placeDialog.mode}
    path={placeDialog.path}
    onclose={() => (placeDialog = null)}
    ondone={codesFilled}
  />
{/if}

{#if importingGpx}
  <GpxDialog filter={eff} onclose={() => (importingGpx = false)} ondone={placedMany} />
{/if}

{#if placingFromNeighbours}
  <NeighbourDialog filter={eff} onclose={() => (placingFromNeighbours = false)} ondone={placedMany} />
{/if}

{#if fillingCodes}
  <CountryCodesDialog filter={eff} onclose={() => (fillingCodes = false)} ondone={codesFilled} />
{/if}

{#if copying}
  <CopyDialog
    photo={copying}
    fields={clipboard?.fields ?? ["country", "country_code", "state", "city", "location", "geo"]}
    oncopy={(fields) => { if (copying) { clipboard = { from: copying, fields }; pasteFields = null; } }}
    onclose={() => (copying = null)}
  />
{/if}

{#if syncing}
  <CopyDialog
    photo={syncing.from}
    sync={picked.size - 1}
    fields={clipboard?.fields ?? ["keywords"]}
    oncopy={(fields, fill) => { if (syncing) sync(syncing, fields, fill); }}
    onclose={() => (syncing = null)}
  />
{/if}

{#if startup}
  <StartupDialog progress={startup} />
{/if}

{#if pasting && clipboard}
  {@const rows = pasting}
  <CopyDialog
    photo={clipboard.from}
    paste={rows.length}
    fields={pasteFields ?? clipboard.fields}
    oncopy={(fields, fill) => { pasteFields = fields; if (clipboard) pasteRows(rows, clipboard.from, fields, fill); }}
    onclose={() => (pasting = null)}
  />
{/if}

{#if showKeys}
  <ShortcutsDialog onclose={() => (showKeys = false)} />
{/if}

{#if addingToProject}
  <AddToProject rows={addingToProject.rows} what={addingToProject.what} onclose={() => (addingToProject = null)} onnote={(text) => (note(text), projectsChanged++)} />
{/if}

{#if confirming}
  {@const ask = confirming}
  <div class="menu-shield confirm-shade" role="presentation" onclick={() => (confirming = null)}></div>
  <div class="confirm" role="alertdialog" aria-modal="true" aria-labelledby="confirm-text">
    <p id="confirm-text">{ask.text}</p>
    <p class="muted">More than {ASK_ABOVE} photos are picked. Ctrl+Z undoes it.</p>
    <div class="buttons">
      <button onclick={() => (confirming = null)}>Cancel</button>
      <!-- svelte-ignore a11y_autofocus -->
      <button class="primary" autofocus onclick={() => { const go = ask.go; confirming = null; go(); }}>{ask.verb}</button>
    </div>
  </div>
{/if}

{#if showSettings}
  <SettingsDialog
    titles={TITLES}
    history={historyOn}
    onhistory={toggleHistory}
    initial={settingsTab}
    onclose={() => { showSettings = false; settingsTab = "sidebar"; }}
    onclasses={() => { version++; analysed++; refresh(true); }}
  />
{/if}

{#if emptying && status}
  <EmptyBinDialog
    count={status.binned}
    rows={emptying.rows}
    removes={status.removes}
    onclose={() => (emptying = null)}
    ondone={() => { picked.clear(); binChanged(); }}
  />
{/if}

{#if showBackups}
  <BackupsDialog onclose={() => (showBackups = false)} onrestored={() => { syncNote = ""; refresh(true); }} />
{/if}

{#if writing}
  <WriteDialog onclose={() => (writing = false)} onchanged={() => { refreshKeywords(); edited(); }} />
{/if}

{#if comparing}
  <Compare
    rows={comparing.rows}
    active={comparing.active}
    {version}
    blocked={dialogOpen || menuOpen}
    album={!!shownAlbum && !inBin}
    message={busy ?? editError ?? editNote}
    failed={!busy && !!editError}
    onclose={() => (comparing = null)}
    onactive={(i) => { if (comparing) comparing = { ...comparing, active: i }; }}
    onrows={(rows, active) => (comparing = { rows, active })}
  />
{/if}

{#if culling}
  <Cull
    groups={culling.groups}
    at={culling.at}
    series={culling.series}
    selection={!!culling.selection}
    canSelect={!!culling.picked && culling.picked.length >= 2}
    onselection={() => { if (culling?.picked) openCullPicked(culling.picked); }}
    filter={culling.filter}
    {version}
    blocked={dialogOpen || menuOpen}
    busy={!!busy}
    done={culling.done}
    removes={status?.removes}
    message={busy ?? editError ?? editNote}
    failed={!busy && !!editError}
    onclose={closeCull}
    onat={(i) => { if (culling) culling.at = i; }}
    onstale={cullRegrouped}
    onseries={(series) => openCull(series)}
    onactive={(row) => { if (culling) culling.row = row; }}
    onkeep={cullKeep}
    onsettings={() => { settingsTab = "ai"; showSettings = true; }}
  />
{/if}

{#if viewing && selected !== null && focusRow !== undefined}
  <Viewer row={focusRow} next={rowAt(selected + 1)} {version} blocked={dialogOpen || menuOpen} onclose={close} onstep={step}>
    {#if showInfo}{@render details()}{/if}
  </Viewer>
{/if}
