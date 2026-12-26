<script lang="ts">
  // The Projects tab: a project's version as tabs over one set of data: the Story (its
  // sequence) and each book laying it out (spreads over a strip of the story in the book's
  // order), with its pool docked beside it. A project here is the app's own (a
  // book, an exhibition, a story), not one of Capture One's projects, and nothing here
  // changes the catalog. Every change is one edit of the version (one step for Ctrl+Z);
  // the pool's changes can reach the other versions too (see `projectPoolEdit`). Only an
  // export (a version as a Capture One album, `ExportAlbum`) is written to the catalog.
  import { onMount, tick, untrack } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import * as api from "./lib/api";
  import { plural } from "./lib/format";
  import { settings } from "./lib/settings.svelte";
  import type { Comparison, DocView, EditionId, EditionInfo, EditionLayout, InsertId, PhotoUsage, PoolEdited, PoolScope, Project, ProjectOp, ProjectPhoto, Scope, Section, SlotId, VersionId } from "./lib/api";
  import Ask from "./Ask.svelte";
  import NewBookFields from "./NewBookFields.svelte";
  import { newBookChoice, newBookOf, type NewBookChoice } from "./lib/bookView";
  import ExportAlbum from "./ExportAlbum.svelte";
  import ExportEdition from "./ExportEdition.svelte";
  import Menu from "./Menu.svelte";
  import ProjectBar from "./ProjectBar.svelte";
  import Storyboard from "./Storyboard.svelte";
  import PoolPanel from "./PoolPanel.svelte";
  import HistoryTimeline from "./HistoryTimeline.svelte";
  import VersionsPopover from "./VersionsPopover.svelte";
  import SlotThumb from "./SlotThumb.svelte";
  import CompareView from "./CompareView.svelte";
  import PromotePanel from "./PromotePanel.svelte";
  import BookEditor from "./BookEditor.svelte";
  import WallsEditor, { type WallDrop } from "./WallsEditor.svelte";
  import EditionTabs from "./EditionTabs.svelte";
  import StoryStrip from "./StoryStrip.svelte";
  import Viewer from "./Viewer.svelte";
  import { latestOnly, variantName } from "./lib/versions";
  import { leftToControl, typingIn } from "./lib/keys";
  import { inOrder, pickAt, type PickHow } from "./lib/selection";
  import { keepChoice, keepFlag, readChoice, readFlag, readKept } from "./lib/stored";
  import { MARK_SIGN, dateTime, legend, lookMarks, restoreLabel, whenLong, type LookMode, type PastState, type Target as Looked, type TimelineSource } from "./lib/timeline";
  import { tileZoom } from "./lib/tiles.svelte";
  import { conflicted, copyName, outcomeText, reachedCount, scopeText, statusLabel, versionNames } from "./lib/projects";
  import {
    PLACEHOLDERS, cycled, fills, fitSize, flatten, isMissing, movedText, movesNothing, neighbourOf, newId, nextUnused, otherUses, placeAt, placeholderSlot, positionOf,
    photoSlot, pos, slotName, stackOp, stepPlace, textSlot, maxTile, unstackOp, usageOf, type Dragged, type Place, type Target,
  } from "./lib/storyboard";
  import { editionInserts, stripStep, type StripDrop } from "./lib/strip";
  import { inProjectsCanvas, poolAfterShow, poolAfterToggle } from "./lib/projectsUx";
  import { EMPTY, moved, record, replay, type Kind, type Trail } from "./lib/trail";

  let { librarySelection, onbrowse, dragRows, version: libVersion, changed, blocked, onerror, onhide, onqueued, onwrite }: {
    librarySelection: number[];
    onbrowse: () => void;
    /** Grid photos being dragged, by row. */
    dragRows: number[] | null;
    /** Bumped after edits in the library: the photos' states are read again. */
    version: number;
    /** Bumped after projects were changed elsewhere (Add to project…): read again. */
    changed: number;
    /** A dialog or menu of the window is open: its keys are its own. */
    blocked: boolean;
    onerror: (text: string) => void;
    /** What of the window around the tab to hide: the strip, its rail, and canvas mode. */
    onhide: (hide: { strip: boolean; rail: boolean; canvas: boolean }) => void;
    /** Edits were queued for the source (an export): the window reads the queue again. */
    onqueued: () => Promise<void> | void;
    /** Opens the Write window. */
    onwrite: () => void;
  } = $props();

  let projects = $state.raw<Project[]>([]);
  let project = $state.raw<Project | null>(null);
  let view = $state.raw<DocView | null>(null);
  let usage = $state.raw<PhotoUsage[]>([]);
  let loaded = $state(false);
  /** Replaced whole when read: 500 tiles then follow one change, not one per photo. */
  let photos = $state.raw(new Map<string, ProjectPhoto>());
  const picked = new SvelteSet<SlotId>();
  let anchor: number | null = null;
  let focus = $state<SlotId | null>(null);
  /** The workspace's tab (kept per project): the Story, or a book laying out the version. */
  let tab = $state<"story" | EditionId>("story");
  /** Every book of the project, with how many changes of its own each has. */
  let editions = $state.raw<EditionInfo[]>([]);
  /** The books laying out the version shown: a tab each. */
  let here = $derived(view ? editions.filter((e) => e.lays_out === view!.version) : []);
  let bookInfo = $derived(tab === "story" ? null : (here.find((e) => e.id === tab) ?? null));
  /** The Story tab is shown (a book's tab whose book is gone shows the story). */
  let story = $derived(!bookInfo);
  let bookEd = $state<BookEditor>();
  let wallsEd = $state<WallsEditor>();
  /** The edition open is walls (an exhibition), not a book. */
  let isWalls = $derived(bookInfo?.kind === "walls");
  /** The editor of the edition open: a book's or the walls'; the tab reaches either the same way. */
  let book = $derived<BookEditor | WallsEditor | undefined>(isWalls ? wallsEd : bookEd);
  /** "this book" or "these walls", for the tab's words about the edition open. */
  let here1 = $derived(isWalls ? "these walls" : "this book");
  let strip = $state<StoryStrip>();
  // Each edition keeps its own drag target for this session. Alt always requests a local move.
  const localOrders = new SvelteSet<EditionId>();
  let localOrder = $derived(!!bookInfo && localOrders.has(bookInfo.id));
  /** The book open, as laid out last: the strip draws its order and changes. */
  let layout = $state.raw<EditionLayout | null>(null);
  let bookUndo = $state(false);
  let bookRedo = $state(false);
  function setTab(next: "story" | EditionId) {
    if (next === tab) return;
    if (next !== "story") {
      comparing = false;
      promoting = false;
      look = null;
      looking.drop();
    }
    tab = next;
    layout = null;
    anchor = null;
    trail = EMPTY;
    if (project) keepChoice(`project-tab:${project.id}`, next);
    const b = next === "story" ? null : editions.find((e) => e.id === next);
    say(b ? `Editing “${b.meta.name}” · Alt+drag always reorders here only` : "Shared Story · Linked layouts follow this order");
  }
  /** Counts the reads of the books: an older one answering late is dropped. */
  let listing = 0;
  async function readEditions() {
    if (!project) return;
    clearTimeout(countLater);
    const id = project.id;
    const n = ++listing;
    try {
      // Only the books of the version shown have their changes counted: theirs are the tabs.
      const all = await api.projectEditions(id, view?.version);
      if (n === listing && project?.id === id) editions = all;
    } catch (e) {
      fail(e);
    }
  }
  /** After a change (a drop, a nudge, a key held down): the tabs' counts read once things
   *  calm down, not after each. */
  let countLater: ReturnType<typeof setTimeout> | undefined;
  function recount() {
    clearTimeout(countLater);
    countLater = setTimeout(() => void readEditions(), 400);
  }
  /** The tab's book or walls changed (`undone`: by an undo or redo; `withStory`: with the story). */
  function onchanged(undone: boolean, withStory?: boolean) {
    if (!undone && withStory) {
      did("story");
      did("book", true);
    } else if (!undone) did("book", joining);
    joining = false;
    recount();
    // A change made from the strip (a drop, a key) keeps the keys on its tile.
    if (fromStrip) void refocus();
  }
  // A book tab's own Ctrl+Z and Ctrl+Y (see lib/trail.ts): the changes made from the tab,
  // the story's, the book's or both as one step. With none of its own, Ctrl+Z goes through
  // the book's history.
  let trail = $state.raw<Trail>(EMPTY);
  /** The next change of the book joins the last step (made by the same drop or key). */
  let joining = false;
  function did(kind: Kind, join = false) {
    if (story) return;
    trail = record(trail, kind, join);
  }
  const PAST = "Looking at a past revision, read-only: Esc goes back to the version as it is now, Restore makes this one it";
  /** An undo or redo on its way: another (a key held down) waits for none and does nothing. */
  let travelling = false;
  /** Undo or redo from outside the tab (App.svelte: the focus on the page body). */
  export function history(back: boolean) {
    if (stopped() || menu) return;
    if (!story && !book) return;
    if (story && preview) say(PAST);
    else if (story && (comparing || promoting)) void (back ? undo() : redo());
    else void travel(back);
  }
  const undoHere = () => travel(true);
  const redoHere = () => travel(false);
  async function travel(back: boolean) {
    // The story busy with another change: this undo waits for none, and says nothing.
    if (travelling || busy) return;
    travelling = true;
    try {
      if (story || preview) {
        await (back ? undo() : redo());
        return;
      }
      const step = (back ? trail.done : trail.undone).at(-1);
      if (!step) {
        await (back ? book?.undo() : book?.redo());
        return;
      }
      const run = (k: Kind) =>
        k === "story" ? (back ? undo() : redo()) : book ? (back ? book.undo() : book.redo()) : Promise.resolve(false);
      const n = await replay(step, back, run);
      trail = moved(trail, step, n, back);
      if (n < step.length) say(back ? "Not all of it could be undone now: Ctrl+Z again undoes the rest" : "Not all of it could be redone now");
    } finally {
      travelling = false;
    }
  }
  /** The tile size (kept), within what the board can hold. */
  const zoom = tileZoom("project-tiles", { fallback: 120, max: () => maxSize, fit: () => fit });
  /** Room for the sequence: the photo strip below and the pool folded away (kept), or
   *  everything but the sequence hidden at once (focus, `F`; for the moment only). */
  let storyStripOff = $state(readFlag("project-strip-off"));
  let browseEdition = $state(readFlag("project-edition-browse"));
  let editionPool = $state(readFlag("project-edition-pool"));
  const stripOff = $derived(story ? storyStripOff : !browseEdition);
  let poolOff = $state(readFlag("project-pool-off"));
  const hidePool = $derived(story ? poolOff : !editionPool);
  let focused = $state(false);
  /** The History panel at the left (kept, under the key the versions panel before it had);
   *  the versions popover; two versions compared in place of the sequence (`compareWith`: B
   *  at first); alternates being promoted into a new version; a past state looked at,
   *  read-only (`look`: the row, how it is marked, and the comparison it is shown from). */
  let historyOn = $state(readFlag("project-versions"));
  let versionsAt = $state<{ x: number; y: number } | null>(null);
  let comparing = $state(false);
  let compareWith = $state<VersionId | null>(null);
  /** B at first as it was at a past revision: changes picked from the History. */
  let comparePast = $state<PastState | null>(null);
  /** Bumped each time the comparison is opened: asked again for the same B, it starts afresh. */
  let compareOpened = $state(0);
  /** A photo of the comparison is open in the viewer: the keys are the viewer's. */
  let compareViewing = $state(false);
  let promoting = $state(false);
  let look = $state.raw<{ target: Looked; mode: LookMode; cmp: Comparison } | null>(null);
  /** The state looked at: "since then" compares it (A) with now, "within" its start with it (B). */
  let preview = $derived<DocView | null>(look ? (look.mode === "since" ? look.cmp.a : look.cmp.b) : null);
  let lookMarked = $derived(look ? lookMarks(look.cmp.changes, look.mode, look.target.unit) : null);
  /** The slots the state looked at does not show, for the legend: added since (now's), or
   *  removed within (its start's). */
  let lookExtra = $derived.by(() => {
    if (!look || !lookMarked?.extra.length) return [];
    const other = look.mode === "since" ? look.cmp.b.doc : look.cmp.a.doc;
    const want = new Set(lookMarked.extra);
    return flatten(other).filter((p) => want.has(p.slot.id)).slice(0, 12);
  });
  /** Bumped with each change of the version shown (an edit joined to the last keeps its
   *  revision): the History reads again. */
  let edits = $state(0);
  /** Bumped when a revision may be named anew (a checkpoint, a status): the History reads
   *  all it shows again, not only its newest sessions. */
  let renamed = $state(0);
  /** A pause this long ends a session (a check sets a short one, in localStorage). */
  const gapMs = Number(readKept("history-gap-ms")) || undefined;
  let timeline = $derived.by<TimelineSource | null>(() => {
    if (!view) return null;
    const v = view.version;
    return {
      doc: v,
      stamp: `${view.rev}:${edits}`,
      deep: String(renamed),
      head: view.rev,
      read: (q) => api.projectTimeline(v, { ...q, gap_ms: q.gap_ms ?? gapMs }),
      glances: (revs, tiles) => api.projectGlances(v, revs, tiles),
      edits: (ranges) => api.projectSessionRevisions(v, ranges),
    };
  });
  $effect(() => onhide({ strip: focused || stripOff, rail: story && stripOff && !focused, canvas: inProjectsCanvas(focused, story) }));
  /** Shows or hides the photo strip (kept); the window's splitter and the bar left in its
   *  place call this too. Showing it ends focus. */
  export function showStrip(on: boolean) {
    if (on && focused) focused = false;
    if (story) keepFlag("project-strip-off", (storyStripOff = !on));
    else keepFlag("project-edition-browse", (browseEdition = on));
  }
  const toggleStrip = () => showStrip(stripOff || focused);
  // Ctrl+J (the strip) and Ctrl+Alt+B (the pool) act from anywhere in the tab, the grid
  // under it and its fields included; not while a dialog or menu of the window is open, or
  // a key App or a field has handled already.
  function roomKey(e: KeyboardEvent) {
    if (blocked || e.defaultPrevented || asking || exporting || exportingBook || viewing || poolViewing || (comparing && compareViewing) || !(e.ctrlKey || e.metaKey) || e.shiftKey || e.repeat) return;
    const k = e.key.toLowerCase();
    if ((k === "j" || e.code === "KeyJ") && !e.altKey) toggleStrip();
    else if ((k === "b" || e.code === "KeyB") && e.altKey && doc) togglePool();
    else return;
    e.preventDefault();
  }
  function togglePool() {
    applyPoolState(poolAfterToggle({ focused, story, poolOff, editionPool }));
  }
  function showPool() {
    applyPoolState(poolAfterShow({ focused, story, poolOff, editionPool }));
  }
  function applyPoolState(next: { focused: boolean; story: boolean; poolOff: boolean; editionPool: boolean }) {
    focused = next.focused;
    if (story) keepFlag("project-pool-off", (poolOff = next.poolOff));
    else keepFlag("project-edition-pool", (editionPool = next.editionPool));
    void keepKeys();
  }
  /** The keys stay the tab's when what had the focus (the pool, its rail) is gone. */
  async function keepKeys() {
    await tick();
    const at = document.activeElement;
    if (focus && (!at || at === document.body)) reveal(focus);
  }
  let seqEl = $state<HTMLElement>();
  // Ctrl+wheel over the sequence scales its tiles.
  $effect(() => (seqEl ? zoom.wheel(seqEl) : undefined));
  function toggleFocus() {
    focused = !focused;
    say(
      !focused ? "Returned to your workspace"
      : comparing ? "Focus: only the comparison (F brings the rest back)"
      : !story ? `Focus on ${here1} · F or Esc to return`
      : "Focus: only the sequence (F or Esc brings the rest back)",
    );
    void keepKeys();
  }
  /** The last thing done, said in the status line and to a screen reader. */
  let said = $state("");
  /** Slots cut (Ctrl+X), waiting for Ctrl+V. */
  let clip = $state.raw<SlotId[]>([]);
  let viewing = $state<SlotId | null>(null);
  /** A photo of the pool is open in the viewer: the keys are the viewer's. */
  let poolViewing = $state(false);
  let poolPanel = $state<PoolPanel>();
  let boardW = $state(0);
  let boardH = $state(0);
  let storyboard = $state<Storyboard>();
  /** What is dragged from here; grid photos come as `dragRows`. */
  let drag: Dragged | null = null;
  /** An edit is on its way: a key held down or a drop meanwhile does nothing, rather than
   *  act on the version as it was before the edit. */
  let busy = $state(false);

  type SlotMenu = { kind: "slot"; x: number; y: number; id: SlotId; page: "main" | "chapters" | "insert" };
  type PoolMenu = { kind: "pool"; x: number; y: number; keys: string[] };
  type ChapterMenu = { kind: "chapter"; x: number; y: number; section: Section };
  type StripMenu = { kind: "strip"; x: number; y: number; id: SlotId };
  type InsertMenu = { kind: "insert"; x: number; y: number; id: InsertId };
  type TabMenu = { kind: "tab"; x: number; y: number; id: EditionId; page?: "versions" };
  type OthersMenu = { kind: "others"; x: number; y: number };
  let menu = $state.raw<SlotMenu | PoolMenu | ChapterMenu | StripMenu | InsertMenu | TabMenu | OthersMenu | null>(null);
  type Asking = { text: string; note?: string; value?: string; verb: string; danger?: boolean; scope?: boolean; book?: boolean; ok: (value: string) => unknown };
  let asking = $state.raw<Asking | null>(null);
  /** The version being exported as an album, with the name the album starts from. */
  let exporting = $state.raw<{ version: VersionId; name: string } | null>(null);
  /** The book being exported ("Export…" in its bar and its tab's menu). */
  let exportingBook = $state.raw<{ edition: EditionId; name: string } | null>(null);
  let askValue = $state<string | undefined>(undefined);
  let askScope = $state<"this" | "all">("all");
  /** What the book being asked for starts as; kept in the settings once it is made. */
  let askBook = $state<NewBookChoice>(newBookChoice(null));

  let doc = $derived((preview ?? view)?.doc ?? null);
  let flat = $derived(doc ? flatten(doc) : []);
  let byId = $derived(new Map(flat.map((p) => [p.slot.id, p])));
  let ids = $derived(flat.map((p) => p.slot.id));
  let names = $derived(project ? versionNames(project) : new Map<VersionId, string>());
  let used = $derived(doc ? usageOf(doc) : new Map<string, "chosen" | "alternate">());
  let others = $derived(view ? otherUses(usage, view.version, names) : new Map<string, string[]>());
  let readOnly = $derived(!!view?.read_only || !!preview);
  let stored = $derived(new Map(doc?.pool.map((e) => [e.photo.key, e.photo.name]) ?? []));
  /** The biggest tile: one as big as the board. */
  let maxSize = $derived(maxTile(boardW, boardH));
  let size = $derived(zoom.size);
  let fit = $derived(doc ? fitSize(doc.sequence.sections.map((s) => s.slots.length), boardW - 40, boardH - 40, { max: maxSize }) : 120);
  let poolScope = $derived<PoolScope>(project?.meta.pool_scope ?? "all");

  const photo = (key: string) => photos.get(key);
  /** A photo's file name now, or the one kept with it when the library no longer has it. */
  const nameOf = (key: string) => photos.get(key)?.name ?? stored.get(key) ?? key;
  /** The slots an action takes: those picked, in order, else the focused one. */
  const targets = (): SlotId[] => (picked.size ? inOrder(ids, picked) : focus ? [focus] : []);
  function say(text: string) {
    // Said again when the same: a screen reader repeats only a change.
    said = said === text ? `${text}​` : text;
  }
  const fail = (e: unknown) => onerror(String(e));

  onMount(async () => {
    try {
      projects = await api.projectList();
      const last = readChoice("project", projects.map((p) => p.id), projects[0]?.id ?? "");
      if (last) await open(last);
    } catch (e) {
      fail(e);
    }
    loaded = true;
  });

  // Edits in the library (a photo trashed, hidden) change what the tiles say of it.
  $effect(() => {
    void libVersion;
    untrack(() => readPhotos(true));
  });
  // Photos added from another tab's menu: the list, the project and its version again.
  let seen = untrack(() => changed);
  $effect(() => {
    if (changed === seen) return;
    seen = changed;
    untrack(async () => {
      try {
        projects = await api.projectList();
        if (!project) return;
        project = projects.find((p) => p.id === project!.id) ?? null;
        if (view && project?.versions.some((v) => v.id === view!.version)) await shown(await api.projectDoc(view.version));
        readUsage();
      } catch (e) {
        fail(e);
      }
    });
  });

  async function open(id: string) {
    const opened = ++opening;
    const p = await api.projectGet(id);
    if (opened !== opening) return;
    project = p;
    keepChoice("project", id);
    editions = [];
    tab = "story";
    await openVersion(p.current);
    await readEditions();
    tab = readChoice(`project-tab:${id}`, ["story", ...here.map((e) => e.id)], "story");
  }
  /** Counts the projects and versions opened: one opened later wins over one still read. */
  let opening = 0;
  async function openVersion(v: VersionId) {
    const opened = ++opening;
    const next = await api.projectDoc(v);
    if (opened !== opening) return;
    view = next;
    look = null;
    looking.drop();
    promoting = false;
    picked.clear();
    focus = null;
    anchor = null;
    clip = [];
    trail = EMPTY;
    layout = null;
    // A book tab of a book not of this version: the Story (its tab comes back with its version).
    if (tab !== "story" && !editions.some((e) => e.id === tab && e.lays_out === v)) tab = "story";
    // The books' tabs of this version: their changes counted against this story (those
    // read before were counted for the version left, and these said none).
    if (editions.length) await readEditions();
    if (opened !== opening) return;
    // What the other versions use: the one left may have changed since it was read. Edits
    // here need not read it again, as the pool reads this version's own use from its doc.
    readUsage();
    await readPhotos();
  }
  /** Counts the reads of `usage`: an older one answering late is dropped. */
  let reading = 0;
  async function readUsage() {
    if (!project) return;
    const read = ++reading;
    const next = await api.projectUsage(project.id).catch(() => null);
    if (next && read === reading) usage = next;
  }
  /** Reads the state of the pool's photos: those not read yet, or all. */
  async function readPhotos(all = false) {
    if (!doc) return;
    const pool = look ? [...look.cmp.a.doc.pool, ...look.cmp.b.doc.pool] : doc.pool;
    const keys = [...new Set(pool.map((e) => e.photo.key))].filter((k) => all || !photos.has(k));
    if (!keys.length) return;
    try {
      const read = await api.projectPhotos(keys);
      const next = new Map(photos);
      for (const p of read) next.set(p.key, p);
      photos = next;
    } catch (e) {
      fail(e);
    }
  }
  /** Shows the version as an edit left it, keeps the picks that are still there, and brings
   *  the focus back to its tile. An edit of a version no longer shown (another was opened
   *  while it was on its way) is not shown: false then. */
  async function shown(next: DocView): Promise<boolean> {
    if (view?.version !== next.version) return false;
    const before = flat.map((p) => p.slot.id);
    view = next;
    look = null;
    looking.drop();
    edits++;
    const there = new Set(flatten(next.doc).map((p) => p.slot.id));
    for (const id of [...picked]) if (!there.has(id)) picked.delete(id);
    if (focus && !there.has(focus)) focus = neighbourOf(before, focus, there);
    readPhotos();
    // The books' changes against the story are counted again (their tabs say how many).
    if (editions.length) recount();
    await refocus();
    return true;
  }
  /** The focused slot's tile takes the keyboard focus again, when an edit took the tile
   *  that had it (the keys would go nowhere), but not from a field being typed in. */
  async function refocus() {
    await tick();
    const at = document.activeElement;
    if (focus && (!at || at === document.body || at.closest("[data-slot]"))) reveal(focus);
    // Nothing left to focus: the board has the keys, not the page body (the grid's).
    else if (!focus && (!at || at === document.body)) (story ? storyboard : bookEd)?.home();
  }
  // The strip drawn in a new order (the book laid out again after a story change): a tile
  // that went to another chapter is drawn anew, and the keys stay on it.
  $effect(() => {
    if (!layout) return;
    untrack(() => {
      if (fromStrip && !story) void refocus();
    });
  });
  /** Brings the focused slot's tile into view: the Story's, or the book tab's strip's. */
  function reveal(id: SlotId) {
    if (story) storyboard?.reveal(id);
    else strip?.reveal(id);
  }

  /** Edits the version shown; resolves to whether it changed (false: refused, another edit
   *  on its way, or the version no longer shown). */
  async function edit(ops: ProjectOp[], label: string, then?: (v: DocView) => void, coalesce?: string): Promise<boolean> {
    if (!view || readOnly || busy || !ops.length) return false;
    busy = true;
    try {
      const was = view.rev;
      const next = await api.projectEdit(view.version, ops, label, coalesce);
      if (!(await shown(next))) return false;
      if (next.rev === was) return false;
      did("story");
      if (then) {
        then(next);
        await refocus();
      }
      return true;
    } catch (e) {
      fail(e);
      return false;
    } finally {
      busy = false;
    }
  }
  /** A change to the pool, made here and in the versions `scope` reaches. */
  async function poolEdit(ops: ProjectOp[], label: string, scope: Scope, overwrite = false): Promise<PoolEdited | null> {
    if (!view || readOnly || busy) return null;
    busy = true;
    try {
      const done = await api.projectPoolEdit(view.version, scope, ops, label, overwrite);
      // Pools are not sequences: what the other versions use is as it was.
      if (!(await shown(done.view))) return null;
      did("story");
      return done;
    } catch (e) {
      fail(e);
      return null;
    } finally {
      busy = false;
    }
  }
  /** Grid photos into the pool (and the other pools the project's default reaches), and to
   *  `to` in the sequence. */
  async function addRows(rows: number[], to: api.RowsPlace | null) {
    if (!view || readOnly || busy || !rows.length) return;
    busy = true;
    try {
      const before = to && story ? new Set(ids) : null;
      const done = await api.projectAddRows(view.version, rows, to);
      if (!(await shown(done.view))) return;
      did("story");
      if (before && story && !to?.onto) {
        const added = ids.filter((id) => !before.has(id));
        if (added.length) {
          picked.clear();
          for (const id of added) picked.add(id);
          focus = added[0];
          anchor = ids.indexOf(focus);
          reveal(focus);
        }
      }
      const also = reachedCount(done.versions);
      say(`Added ${plural(rows.length, "photo")}${to ? "" : " to the pool"}${also ? `, and to the pools of ${plural(also, "other version")}` : ""}`);
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }

  /** Resolve to whether a change was undone (redone): the book tab's trail moves only then. */
  async function undo(): Promise<boolean> {
    if (!view?.can_undo || busy || preview) return false;
    busy = true;
    try {
      const was = view.rev;
      const next = await api.projectUndo(view.version);
      if (!(await shown(next)) || next.rev === was) return false;
      say("Undone");
      return true;
    } catch (e) {
      fail(e);
      return false;
    } finally {
      busy = false;
    }
  }
  async function redo(): Promise<boolean> {
    if (!view?.can_redo || busy || preview) return false;
    busy = true;
    try {
      const was = view.rev;
      const next = await api.projectRedo(view.version);
      if (!(await shown(next)) || next.rev === was) return false;
      say("Redone");
      return true;
    } catch (e) {
      fail(e);
      return false;
    } finally {
      busy = false;
    }
  }

  // Projects and versions.
  function ask(a: Asking) {
    askValue = a.value;
    askScope = poolScope;
    asking = a;
  }
  function createProject() {
    ask({
      text: "Name of the new project",
      note: "A book, an exhibition, a photo story: this app's own, not a Capture One project. Nothing in it changes the catalog.",
      value: "",
      verb: "Create",
      ok: async (name) => {
        try {
          const made = await api.projectCreate(name.trim() || "Untitled project");
          projects = await api.projectList();
          await open(made.id);
          say(`Made “${made.meta.name}”`);
        } catch (e) {
          fail(e);
        }
      },
    });
  }
  async function update(change: api.ProjectUpdate) {
    if (!project) return;
    try {
      project = await api.projectUpdate(project.id, change);
      projects = projects.map((p) => (p.id === project!.id ? project! : p));
    } catch (e) {
      fail(e);
    }
  }
  function renameProject() {
    if (project) ask({ text: "New name of the project", value: project.meta.name, verb: "Rename", ok: (name) => name.trim() && update({ name: name.trim() }) });
  }
  function deleteProject() {
    const p = project;
    if (!p) return;
    ask({
      text: `Delete “${p.meta.name}”, with its ${plural(p.versions.length, "version")} and all their history?`,
      note: "This cannot be undone. The photos stay in the catalog.",
      verb: "Delete",
      danger: true,
      ok: async () => {
        try {
          await api.projectDelete(p.id);
          projects = await api.projectList();
          project = null;
          view = null;
          if (projects[0]) await open(projects[0].id);
          say(`Deleted “${p.meta.name}”`);
        } catch (e) {
          fail(e);
        }
      },
    });
  }
  async function switchVersion(id: VersionId) {
    await update({ current: id });
    await openVersion(id).catch(fail);
  }
  function forkVersion(id = view?.version) {
    const v = project?.versions.find((x) => x.id === id);
    if (!project || !v || !view) return;
    const from = v.id;
    ask({
      text: "New version, a copy of this one as it is now",
      note: "It starts with this version's pool and sequence, and changes on its own from there.",
      value: copyName(project, v.meta.name),
      verb: "Make the copy",
      ok: async (name) => {
        try {
          const called = name.trim() || copyName(project!, v.meta.name);
          const made = await api.projectFork(from, called);
          project = made.project;
          projects = projects.map((p) => (p.id === made.project.id ? made.project : p));
          await openVersion(made.version);
          say(`Made “${called}”, a copy of “${v.meta.name}”`);
        } catch (e) {
          fail(e);
        }
      },
    });
  }
  /** Opens "Export to Capture One album…" on the version shown: the album named after the
   *  project, and the version when it has others. */
  function exportVersion() {
    if (!project || !view) return;
    const v = project.versions.find((x) => x.id === view!.version);
    const name = project.meta.name + (project.versions.length > 1 && v ? ` – ${v.meta.name}` : "");
    exporting = { version: view.version, name };
  }

  function renameVersion(id = view?.version) {
    const v = project?.versions.find((x) => x.id === id);
    if (v) ask({ text: "New name of the version", value: v.meta.name, verb: "Rename", ok: (name) => name.trim() && update({ version: { id: v.id, name: name.trim() } }) });
  }

  // Versions: their tree and history, alternates promoted, two compared.
  /** A version made of another: the project, opening on it. */
  async function made(done: api.Forked, text: string) {
    project = done.project;
    projects = projects.map((p) => (p.id === done.project.id ? done.project : p));
    await openVersion(done.version);
    say(text);
  }
  async function setStatus(id: VersionId, status: api.VersionStatus) {
    const v = project?.versions.find((x) => x.id === id);
    if (!v || v.meta.status === status) return;
    await update({ version: { id, status } });
    renamed++;
    const named = status === "review" || status === "final";
    say(`“${v.meta.name}” is ${statusLabel(status).toLowerCase()}${named ? `: its history names the revision it stands at “${statusLabel(status)}”, if it had no name` : ""}`);
  }
  function deleteVersion(id = view?.version) {
    const v = project?.versions.find((x) => x.id === id);
    if (!project || !v) return;
    if (project.versions.length <= 1) return say("A project keeps one version at least");
    ask({
      text: `Delete the version “${v.meta.name}” and all its history?`,
      note: "This cannot be undone. Versions made from it stay, and the photos stay in the catalog.",
      verb: "Delete",
      danger: true,
      ok: async () => {
        try {
          const left = await api.projectDeleteVersion(v.id);
          project = left;
          projects = projects.map((p) => (p.id === left.id ? left : p));
          if (view?.version === v.id) await openVersion(left.current);
          say(`Deleted the version “${v.meta.name}”`);
        } catch (e) {
          fail(e);
        }
      },
    });
  }
  function startPromote() {
    if (readOnly && !preview) return;
    setTab("story");
    look = null;
    comparing = false;
    promoting = true;
  }
  async function promote(name: string, picks: { slot: SlotId; key: string }[]) {
    if (!view) return;
    const from = names.get(view.version) ?? "";
    try {
      const done = await api.projectPromote(view.version, name, picks);
      await made(done, `Made “${name}”: ${plural(picks.length, "slot")} of “${from}” show${picks.length === 1 ? "s" : ""} another photo. Ctrl+Z there shows those of “${from}”`);
    } catch (e) {
      fail(e);
    }
  }
  /** Makes the state looked at the version's, as a new revision on its head (one Ctrl+Z
   *  goes back): nothing is deleted. */
  async function restore(t: Looked) {
    if (!view || busy || view.read_only) return;
    busy = true;
    try {
      const label = restoreLabel(t.name, t.at);
      const was = view.rev;
      const next = await api.projectRestore(view.version, t.rev, label);
      if (await shown(next)) say(next.rev === was ? "The version is like that already" : `${label}: a new step, Ctrl+Z goes back`);
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }
  function branchFrom(rev: number, at: number) {
    const v = project?.versions.find((x) => x.id === view?.version);
    if (!project || !v || !view) return;
    const from = view.version;
    const when = whenLong(at);
    // Kept as its name: a date, not "Today".
    const value = variantName(project, v.meta.name, dateTime(at));
    ask({
      text: `New version from “${v.meta.name}” as it was ${when}`,
      note: "It starts with the pool and sequence of then, and changes on its own from there. This version stays as it is.",
      value,
      verb: "Make the version",
      ok: async (name) => {
        try {
          const called = name.trim() || value;
          await made(await api.projectFork(from, called, rev), `Made “${called}”, from “${v.meta.name}” as it was ${when}`);
        } catch (e) {
          fail(e);
        }
      },
    });
  }
  /** Names a revision (a checkpoint), or renames it; a blank name takes it off. */
  function nameRevision(rev: number, name: string | null) {
    if (!view || view.read_only) return;
    const v = view.version;
    ask({
      text: name ? `Rename the checkpoint “${name}”` : "Name this state, as a checkpoint",
      note: "A checkpoint ends its session in the History, to find it again. A blank name takes the name off.",
      value: name ?? "",
      verb: name ? "Rename" : "Save checkpoint",
      ok: async (text) => {
        try {
          const called = text.trim() || null;
          await api.projectNameRevision(v, rev, called);
          renamed++;
          say(called ? `Saved the checkpoint “${called}”` : "The checkpoint has no name now");
        } catch (e) {
          fail(e);
        }
      },
    });
  }
  /** Reads of a past state: only the last asked counts; Esc, an edit, another version drop
   *  one still on its way. */
  const looking = latestOnly(api.projectCompareAt);
  /** Shows a past state, read-only, marked against now ("since") or against where its
   *  session began ("within"); null: the version as it is now again. */
  async function lookAt(t: Looked | null, mode: LookMode = look?.mode ?? "since") {
    if (!view) return;
    if (t === null) {
      looking.drop();
      if (look) say("Back to the version as it is now");
      look = null;
      void keepKeys();
      return;
    }
    if (t.base === null) mode = "since";
    setTab("story");
    const v = view.version;
    try {
      const cmp = await looking.run(
        mode === "since" ? { version: v, rev: t.rev } : { version: v, rev: t.base },
        mode === "since" ? { version: v } : { version: v, rev: t.rev },
      );
      if (!cmp || v !== view?.version) return;
      look = { target: t, mode, cmp };
      promoting = false;
      comparing = false;
      readPhotos();
      say(`Looking at ${t.what}, read-only: Restore makes it the version's, Esc goes back`);
      // The tile that had the focus may be gone: the keys (Esc, Ctrl+Z) stay the tab's.
      await tick();
      const at = document.activeElement;
      if (!at || at === document.body) document.querySelector<HTMLElement>(".projects .past .back")?.focus();
    } catch (e) {
      fail(e);
    }
  }
  function toggleHistory() {
    keepFlag("project-versions", (historyOn = !historyOn));
    if (!historyOn && look) lookAt(null);
  }
  function toggleCompare(with_: VersionId | null = null, past: PastState | null = null) {
    if (comparing && !with_ && !past) {
      comparing = false;
      void keepKeys();
      return;
    }
    setTab("story");
    if (look) looking.drop();
    look = null;
    promoting = false;
    compareWith = with_;
    comparePast = past;
    compareOpened++;
    comparing = true;
  }
  /** Compares now with the state a History row stands for, to bring some of it back. */
  function pickFrom(t: Looked) {
    if (!view) return;
    toggleCompare(null, { version: view.version, rev: t.rev, at: t.at, name: t.name });
    say(`Comparing with ${t.what}: tick what to bring back, then Apply`);
  }

  // The sequence.
  function pick(n: number, how?: PickHow) {
    anchor = pickAt(picked, anchor, n, (k) => ids[k], how, focus ?? undefined);
    focus = ids[n] ?? null;
  }
  function focusAt(n: number, range = false) {
    if (!ids.length) return;
    const to = Math.max(0, Math.min(ids.length - 1, n));
    if (range && anchor !== null) pickAt(picked, anchor, to, (k) => ids[k], { add: false, range: true });
    else pick(to);
    focus = ids[to];
    reveal(ids[to]);
  }
  /** The place right after the focused slot; the end of the sequence when none is. */
  function afterFocus(): Place | null {
    const p = focus ? byId.get(focus) : undefined;
    if (p) return { section: p.section.id, after: p.slot.id };
    const last = doc?.sequence.sections.at(-1);
    return last ? { section: last.id, after: last.slots.at(-1)?.id ?? null } : null;
  }

  function move(moving: SlotId[], place: Place | null, label = "Move"): Promise<boolean> {
    if (!doc || !place || !moving.length || movesNothing(doc, moving, place)) return Promise.resolve(false);
    const before = doc;
    return edit([{ op: "move_slots", ids: moving, section: place.section, after: place.after }], `${label} ${plural(moving.length, "slot")}`, (v) =>
      say(`${movedText(before, v.doc, moving)} · Shared Story`),
    );
  }
  function step(dir: -1 | 1) {
    if (!doc) return;
    const moving = targets();
    move(moving, stepPlace(doc, moving, dir));
  }
  function insert(slots: api.Slot[], label: string, place = afterFocus()) {
    if (!place || !slots.length) return;
    edit([{ op: "insert_slots", section: place.section, after: place.after, slots }], label, () => {
      picked.clear();
      picked.add(slots[0].id);
      focus = slots[0].id;
      reveal(slots[0].id);
      say(`${label}: now ${pos(byId.get(slots[0].id)?.n ?? 0)}`);
    });
  }
  function insertNext() {
    const key = doc && nextUnused(doc);
    if (!key) return say("Every photo of the pool is in the sequence");
    insert([photoSlot(key)], `Insert ${nameOf(key)}`);
  }
  function takeOut(moving = targets()) {
    if (!moving.length) return;
    const last = byId.get(moving.at(-1)!);
    const next = last ? ids.slice(last.n + 1).find((id) => !moving.includes(id)) : undefined;
    edit([{ op: "remove_slots", ids: moving }], `Take ${plural(moving.length, "slot")} out of the sequence`, () => {
      picked.clear();
      focus = next ?? null;
      if (next) picked.add(next);
      say(`Took ${plural(moving.length, "slot")} out of the sequence; ${moving.length === 1 ? "its photo stays" : "their photos stay"} in the pool`);
    });
  }
  function stack() {
    if (!doc) return;
    const op = stackOp(doc, targets());
    if (!op) return say("Pick two photo slots or more to stack them");
    edit([op], `Stack ${plural(op.from.length + 1, "slot")}`, () => {
      picked.clear();
      picked.add(op.into);
      focus = op.into;
      say(`Stacked ${op.from.length + 1} photos onto ${pos(byId.get(op.into)?.n ?? 0)}`);
    });
  }
  function unstack(id: SlotId) {
    const p = byId.get(id);
    const op = p && unstackOp(p.slot);
    if (op) edit([op], "Unstack", () => say(`Unstacked ${pos(p.n)} into ${plural(op.new.length + 1, "slot")}`));
  }
  function choose(id: SlotId, key: string) {
    const p = byId.get(id);
    if (p?.slot.kind.type !== "photo" || p.slot.kind.chosen === key) return;
    const stackOf = p.slot.kind.stack;
    edit([{ op: "choose", id, key }], "Choose an alternate", () => say(`${pos(p.n)} shows ${stackOf.indexOf(key) + 1} of ${stackOf.length}: ${nameOf(key)}`));
  }
  function cycle(dir: -1 | 1) {
    const p = focus ? byId.get(focus) : undefined;
    const key = p && cycled(p.slot, dir);
    if (p && key) choose(p.slot.id, key);
  }
  function cut() {
    clip = targets();
    if (clip.length) say(`Cut ${plural(clip.length, "slot")}: Ctrl+V puts them after the focused slot`);
  }
  function paste() {
    const moving = clip.filter((id) => byId.has(id));
    clip = [];
    move(moving, afterFocus(), "Paste");
  }
  function splitHere(id: SlotId) {
    const p = byId.get(id);
    if (!p || p.i === 0) return;
    const section = newId();
    const moving = p.section.slots.slice(p.i).map((s) => s.id);
    edit(
      [
        { op: "add_section", id: section, title: "New chapter", after: p.section.id },
        { op: "move_slots", ids: moving, section, after: null },
      ],
      "New chapter",
      () => say(`A new chapter starts at ${pos(p.n)}`),
    );
  }
  function openViewer(id: SlotId | null) {
    const p = id ? byId.get(id) : undefined;
    if (p?.slot.kind.type !== "photo") return;
    if (photos.get(p.slot.kind.chosen)?.row == null) return say("This photo is not in the library");
    viewing = p.slot.id;
  }
  /** The photo slots, for the viewer to step through. */
  let photoSlots = $derived(flat.filter((p) => p.slot.kind.type === "photo" && photos.get(p.slot.kind.chosen)?.row != null));
  const rowOf = (id: SlotId | undefined) => {
    const k = id ? byId.get(id)?.slot.kind : undefined;
    return k?.type === "photo" ? (photos.get(k.chosen)?.row ?? undefined) : undefined;
  };

  // Drops.
  const dragged = (): Dragged | null => drag ?? (dragRows?.length ? { type: "rows", rows: dragRows } : null);
  function dropped(what: Dragged, to: Target) {
    if (!doc) return;
    if ("onto" in to) {
      const target = byId.get(to.onto);
      if (target && fills(what, target.slot)) return fill(target.slot.id, what.type === "photos" ? what.keys : []);
      if (target?.slot.kind.type !== "photo") return;
      const label = target ? pos(target.n) : "";
      if (what.type === "slots") {
        const from = what.ids.filter((id) => id !== to.onto);
        if (from.length) edit([{ op: "stack", into: to.onto, from }], "Stack as alternates", () => say(`Stacked ${plural(from.length, "slot")} onto ${label}`));
      } else if (what.type === "photos") {
        const stackKeys = target.slot.kind.stack;
        const keys = what.keys.filter((k) => !stackKeys.includes(k));
        edit(keys.map((key) => ({ op: "add_alternate" as const, id: to.onto, key })), "Add alternates", () => say(`Added ${plural(keys.length, "alternate")} to ${label}`));
      } else addRows(what.rows, { section: target.section.id, after: null, onto: to.onto });
      return;
    }
    if (what.type === "slots") move(what.ids, to);
    else if (what.type === "photos") insert(what.keys.map(photoSlot), `Add ${plural(what.keys.length, "photo")} to the sequence`, to);
    else addRows(what.rows, to);
  }
  function droppedOnPool(what: Dragged) {
    if (what.type === "slots") takeOut(what.ids);
    else if (what.type === "rows") addRows(what.rows, null);
  }

  // The pool.
  function removeFromPool(keys: string[]) {
    ask({
      text: keys.length === 1 ? `Remove ${nameOf(keys[0])} from the pool?` : `Remove ${keys.length} photos from the pool?`,
      note: "A photo a version's sequence uses stays in that version's pool, and you are told where. Ctrl+Z undoes it here.",
      verb: "Remove",
      scope: true,
      ok: async () => {
        const done = await poolEdit([{ op: "remove_photos", keys }], `Remove ${plural(keys.length, "photo")} from the pool`, askScope);
        if (!done) return;
        const told = outcomeText(done.versions, names);
        say(told || `Removed ${plural(keys.length, "photo")} from the pool of ${project ? scopeText(project, done.view.version, askScope) : "this version"}`);
      },
    });
  }
  function notePool(key: string) {
    const entry = doc?.pool.find((e) => e.photo.key === key);
    ask({
      text: `Note on ${nameOf(key)}`,
      value: entry?.note ?? "",
      verb: "Keep the note",
      scope: true,
      ok: async (note) => {
        const op = { op: "note_photo" as const, key, note };
        const done = await poolEdit([op], "Note on a photo", askScope);
        // Not made (an edit on its way, an error said already): nothing to tell.
        if (!done) return;
        const theirs = conflicted(done.versions);
        if (!theirs.length) return say("Note kept");
        ask({
          text: `${theirs.map((v) => names.get(v)).join(", ")} ${theirs.length === 1 ? "has" : "have"} a note of ${theirs.length === 1 ? "its" : "their"} own on this photo. Replace it with this one?`,
          verb: "Replace",
          ok: async () => {
            if (await poolEdit([op], "Note on a photo", { some: theirs }, true)) say("Note kept in every version");
          },
        });
      },
    });
  }
  /** Pool photos as alternates of the focused slot: the drop on a tile's middle, from the
   *  keyboard (Shift+Enter) or the pool's menu. */
  function alternateFromPool(keys: string[]) {
    const p = focus ? byId.get(focus) : undefined;
    if (p && isMissing(p.slot)) return fill(p.slot.id, keys);
    if (p?.slot.kind.type !== "photo") return say("Focus a photo slot first: the photos become its alternates");
    const stackKeys = p.slot.kind.stack;
    if (keys.every((k) => stackKeys.includes(k))) return say(`${keys.length === 1 ? "It is" : "They are"} in ${pos(p.n)} already`);
    dropped({ type: "photos", keys }, { onto: p.slot.id });
  }
  /** A missing photo filled from the pool, in the story: the first photo shown, any others
   *  its alternates. Every book of the version shows it. */
  function fill(id: SlotId, keys: string[]) {
    const p = byId.get(id);
    if (!p || !isMissing(p.slot) || !keys.length) return;
    const kind = { type: "photo" as const, stack: keys, chosen: keys[0] };
    edit([{ op: "set_kind", id, kind }], "Fill a missing photo", () =>
      say(`${pos(p.n)} filled with ${nameOf(keys[0])}${keys.length > 1 ? ` and ${plural(keys.length - 1, "alternate")}` : ""}: in Shared Story and following layouts`),
    );
  }
  /** "Fill from pool…": the slot focused and the pool open; Shift+Enter there (or its menu)
   *  fills it. */
  function fillFromPool(id: SlotId) {
    focus = id;
    if (hidePool || focused) showPool();
    say("Pick a photo in the pool, then Shift+Enter (or its menu: Fill) fills the missing photo; or drop one on it");
  }
  function insertFromPool(keys: string[], end = false) {
    const last = doc?.sequence.sections.at(-1);
    const place = end && last ? { section: last.id, after: last.slots.at(-1)?.id ?? null } : afterFocus();
    insert(keys.map(photoSlot), `Add ${plural(keys.length, "photo")} to the sequence`, place);
  }

  // A book's tab: the strip of the story in the book's order under its spreads. A drop or a
  // key there changes the story (every book follows), or with Alt (Shift with the keys) this
  // book only.
  let stripIds = $derived(layout ? layout.order.map(([id]) => id) : []);
  let stripAt = $derived(new Map(stripIds.map((id, i) => [id, i] as const)));
  /** What the book does of its own to a slot: left out, moved (the change, to follow or apply). */
  let leftOut = $derived(new Set((layout?.changes ?? []).flatMap((c) => (c.type === "left_out" ? [c.slot] : []))));
  let movedHere = $derived(new Map((layout?.changes ?? []).flatMap((c) => (c.type === "moved" ? [[c.slot, c] as const] : []))));
  /** A slot named for what is said: its place in the story and its name. */
  const slotText = (id: SlotId) => {
    const p = byId.get(id);
    return p ? `${pos(p.n)} “${slotName(p.slot, nameOf)}”` : "a slot";
  };
  /** The tiles an action of the strip takes: those picked, in the book's order, else the
   *  focused one. */
  const stripTargets = (): SlotId[] => (picked.size ? stripIds.filter((id) => picked.has(id)) : focus ? [focus] : []);
  /** A tile of the strip picked: the spreads show its page. */
  function stripPick(id: SlotId, how?: PickHow, show = true) {
    const n = stripAt.get(id);
    if (n === undefined) return;
    anchor = pickAt(picked, anchor, n, (k) => stripIds[k], how, focus ?? undefined);
    focus = id;
    if (show) book?.show(id);
  }
  function stripFocusAt(n: number, range = false) {
    if (!stripIds.length) return;
    const to = Math.max(0, Math.min(stripIds.length - 1, n));
    if (range && anchor !== null) pickAt(picked, anchor, to, (k) => stripIds[k], { add: false, range: true });
    else stripPick(stripIds[to], undefined, false);
    focus = stripIds[to];
    book?.show(stripIds[to]);
    strip?.reveal(stripIds[to]);
  }
  /** Slots moved in the story from a book's tab: the book's own moves of them dropped with
   *  it (one step for the tab's Ctrl+Z), so the book shows them where the story has them.
   *  The book's moves are dropped only once the story has them (or had them there already):
   *  a story move refused or failed leaves the book as it was. */
  async function storyMove(chosen: SlotId[], place: Place | null): Promise<boolean> {
    // In the story's order, as a move in the Story tab: the book's own order of them is its own.
    const moving = inOrder(ids, new Set(chosen));
    if (!doc || !place || !moving.length || busy) return false;
    const own = moving.flatMap((id) => {
      const c = movedHere.get(id);
      return c ? [c] : [];
    });
    const nothing = movesNothing(doc, moving, place);
    if (nothing && !own.length) return false;
    if (!nothing && !(await move(moving, place))) return false;
    if (!own.length || !book) return true;
    joining = !nothing;
    try {
      await book.perform(own.map((change) => ({ action: "follow_story" as const, change })), "Follow story", nothing ? `${isWalls ? "The walls follow" : "The book follows"} the story's order there again` : undefined);
    } finally {
      joining = false;
    }
    return true;
  }
  /** A Ctrl+arrow on its way: the next (a key held down) waits for the book laid out again,
   *  so it steps from the order the strip shows. */
  let stripStepping = false;
  /** Ctrl+← → one place in the story (by the story's order, as Alt+← → in the Story tab);
   *  with Shift, one place in this book (by the book's order). */
  async function stripStepMove(dir: -1 | 1, local: boolean) {
    const moving = stripTargets();
    if (stripStepping || !moving.length || !doc || readOnly || !book) return;
    stripStepping = true;
    try {
      if (local) {
        const to = stripStep(stripIds, moving, dir);
        if (!to) return say(`At the ${dir < 0 ? "start" : "end"} of ${isWalls ? "the walls" : "the book"}`);
        await book.perform([{ action: "move_local", slots: moving, anchor: to.anchor, place: to.place }], `Move in ${here1}`,
          `${moving.length === 1 ? slotText(moving[0]) : plural(moving.length, "slot")} ${to.place} ${slotText(to.anchor)}, in ${here1} only; the story stays`);
      } else {
        const place = stepPlace(doc, moving, dir);
        if (!place) return say(dir < 0 ? "At the start of the story" : "At the end of the story");
        await storyMove(moving, place);
      }
      await book.laidOut();
      if (focus) strip?.reveal(focus);
    } finally {
      stripStepping = false;
    }
  }
  /** Delete in the strip: the tiles left out of this book (those all out already: back in). */
  function stripLeaveOut() {
    const ids = stripTargets();
    if (!ids.length || !book) return;
    const keep = ids.filter((id) => !leftOut.has(id));
    if (keep.length) book.leaveOut(keep);
    else book.bringBack(ids);
  }
  /** Alt was held for a drop: its release opens no menu of the window. */
  let altDropped = false;
  /** The last change of the book was asked from the strip (not the spreads): the keys go
   *  back to its tile once it is made. */
  let fromStrip = false;
  function altUp(e: KeyboardEvent) {
    if (e.key === "Alt" && altDropped) {
      altDropped = false;
      e.preventDefault();
    }
  }
  /** Alt held for a drop: its release, here, opens no menu of the window; released elsewhere
   *  (the window left), it is forgotten soon. */
  function heldAlt() {
    altDropped = true;
    clearTimeout(altForget);
    altForget = setTimeout(() => (altDropped = false), 2000);
  }
  let altForget: ReturnType<typeof setTimeout> | undefined;
  function stripDropped(d: StripDrop) {
    fromStrip = true;
    if (readOnly) return;
    if (d.local) heldAlt();
    switch (d.do) {
      case "story-move":
        return void storyMove(d.ids, d.place);
      case "local-move":
        return void book?.perform([{ action: "move_local", slots: d.ids, anchor: d.anchor, place: d.place }], `Move in ${here1}`,
          `${d.ids.length === 1 ? slotText(d.ids[0]) : plural(d.ids.length, "slot")} ${d.place} ${slotText(d.anchor)}, in ${here1} only; the story stays`);
      case "story-add":
        if (d.what.type === "photos") return insert(d.what.keys.map(photoSlot), `Add ${plural(d.what.keys.length, "photo")} to the story`, d.place);
        return void addRows(d.what.rows, d.place);
      case "fill":
        return fill(d.id, d.keys);
      case "remove":
        return takeOut(d.ids);
      case "leave-out":
        return book?.leaveOut(d.ids);
    }
  }
  /** Photos from the pool dropped on a wall: into the story by the print they were dropped
   *  at (every book and exhibition gets them), and kept by the wall when it is pinned, both
   *  one step for the tab's Ctrl+Z. */
  async function wallAdd(keys: string[], at: WallDrop) {
    if (!doc || readOnly || !keys.length || busy) return;
    const slots = keys.map(photoSlot);
    let place: Place | null = null;
    const p = at.anchor ? byId.get(at.anchor) : undefined;
    if (p) {
      const i = p.section.slots.findIndex((x) => x.id === p.slot.id);
      place = { section: p.section.id, after: at.place === "after" ? p.slot.id : (p.section.slots[i - 1]?.id ?? null) };
    } else {
      const last = doc.sequence.sections.at(-1);
      if (last) place = { section: last.id, after: last.slots.at(-1)?.id ?? null };
    }
    if (!place) return say("The story has no chapter to add them to");
    const n = plural(keys.length, "photo");
    const added = await edit([{ op: "insert_slots", section: place.section, after: place.after, slots }], `Add ${n} to the story`, () => {
      picked.clear();
      picked.add(slots[0].id);
      focus = slots[0].id;
      if (!at.pinned) say(`${n} added to the story by ${at.name}: every book and exhibition that follows the story gets ${keys.length === 1 ? "it" : "them"}`);
    });
    if (!added || !at.pinned || !wallsEd) return;
    joining = true;
    try {
      await wallsEd.perform([{ action: "hang_on", wall: at.wall, slots: slots.map((s) => s.id), anchor: at.anchor, place: at.place }], "Hang on the wall",
        `${n} added to the story, and on ${at.name} (pinned, it keeps ${keys.length === 1 ? "it" : "them"})`);
    } finally {
      joining = false;
    }
  }
  /** A drop on the pool: Alt held in a book's tab leaves the tiles out of this book only. */
  function poolDropped(what: Dragged, alt: boolean) {
    if (!story && (alt || localOrder) && what.type === "slots") {
      fromStrip = true;
      heldAlt();
      return book?.leaveOut(what.ids);
    }
    droppedOnPool(what);
  }
  const poolHint = (what: Dragged, alt: boolean) =>
    what.type !== "slots" ? null
    : alt || localOrder ? { text: `Leave out — ${here1} only; the story stays`, local: true }
    : { text: "Remove from Shared Story and following layouts · Keep in project photos", local: false };
  /** The story was changed from the book (Apply to story): read again, one step with the
   *  book's change that comes with it. */
  async function storyChanged() {
    if (!view) return;
    try {
      await shown(await api.projectDoc(view.version));
    } catch (e) {
      fail(e);
    }
  }
  /** A frame of the spreads picked: its tile in the strip too. */
  function framePicked(id: SlotId, showOrder = false) {
    fromStrip = false;
    picked.clear();
    picked.add(id);
    focus = id;
    anchor = stripAt.get(id) ?? null;
    if (showOrder) strip?.showTile(id);
    else strip?.reveal(id, false);
  }
  function stripKey(e: KeyboardEvent): boolean {
    fromStrip = true;
    if (leftToControl(e)) return false;
    const ctrl = e.ctrlKey || e.metaKey;
    const at = focus ? (stripAt.get(focus) ?? -1) : -1;
    if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
      const dir = e.key === "ArrowLeft" ? -1 : 1;
      if (e.altKey) return false;
      if (ctrl) {
        if (!readOnly) void stripStepMove(dir, e.shiftKey);
      } else stripFocusAt(at < 0 ? 0 : at + dir, e.shiftKey);
      return true;
    }
    if (e.altKey) return false;
    if (ctrl) {
      if (e.key.toLowerCase() !== "a") return false;
      picked.clear();
      for (const id of stripIds) picked.add(id);
      return true;
    }
    if (e.key === "Home") stripFocusAt(0, e.shiftKey);
    else if (e.key === "End") stripFocusAt(stripIds.length - 1, e.shiftKey);
    else if (e.key === "[" || e.key === "]") {
      if (!readOnly) cycle(e.key === "]" ? 1 : -1);
    } else if (e.key === "Delete" || e.key === "Backspace") {
      if (!readOnly) stripLeaveOut();
    } else if (e.key === "Enter") openViewer(focus);
    else if (e.key === "Escape" && !focused) {
      picked.clear();
      if (focus) picked.add(focus);
    } else return false;
    return true;
  }

  // Books: a tab each; made, duplicated, renamed, deleted from the tabs.
  function newBook(kind: "book" | "walls" = "book") {
    const v = view?.version;
    if (!project || !v) return;
    const walls = kind === "walls";
    askBook = $state.snapshot(settings.newBook);
    ask({
      book: !walls,
      text: walls ? "Name of the new exhibition" : "Name of the new book",
      note: walls
        ? `It hangs “${names.get(v) ?? ""}” on the walls of a room, following its story: what you change on the walls alone stays theirs.`
        : `It lays out “${names.get(v) ?? ""}” as spreads, following its story: what you change in the book alone stays the book's.`,
      value: "",
      verb: "Create",
      ok: async (name) => {
        const start = $state.snapshot(askBook);
        try {
          const made = await api.projectEditionCreate(project!.id, name.trim() || (walls ? "Exhibition" : "Book"), v, kind, walls ? $state.snapshot(settings.newWall) : undefined, walls ? undefined : newBookOf(start));
          if (!walls) settings.newBook = start;
          await readEditions();
          setTab(made.edition);
          say(`Made ${walls ? "the exhibition" : "the book"} “${made.meta.name}”, ${walls ? "hanging" : "laying out"} “${names.get(v) ?? ""}”`);
        } catch (e) {
          fail(e);
        }
      },
    });
  }
  async function duplicateBook(b: EditionInfo) {
    try {
      // A nudge not sent yet, a crop being made: in the copy too.
      if (b.id === bookInfo?.id) await book?.settle();
      const made = await api.projectEditionDuplicate(b.id, `${b.meta.name} (copy)`);
      await readEditions();
      if (here.some((e) => e.id === made.edition)) setTab(made.edition);
      say(`Made “${made.meta.name}”, a copy of “${b.meta.name}” with its changes; it goes its own way from here`);
    } catch (e) {
      fail(e);
    }
  }
  function renameBook(b: EditionInfo) {
    ask({
      text: b.kind === "walls" ? "New name of the exhibition" : "New name of the book",
      value: b.meta.name,
      verb: "Rename",
      ok: async (name) => {
        if (!name.trim()) return;
        try {
          await api.projectEditionRename(b.id, name.trim());
          await readEditions();
        } catch (e) {
          fail(e);
        }
      },
    });
  }
  function deleteBook(b: EditionInfo) {
    ask({
      text: `Delete the book “${b.meta.name}” and all its history?`,
      note: "This cannot be undone. The story and its photos stay as they are.",
      verb: "Delete",
      danger: true,
      ok: async () => {
        try {
          await api.projectEditionDelete(b.id);
          if (tab === b.id) setTab("story");
          await readEditions();
          say(`Deleted the book “${b.meta.name}”`);
        } catch (e) {
          fail(e);
        }
      },
    });
  }
  /** The book lays out another version: its tab moves there, and the tab goes with it. */
  async function layOut(b: EditionInfo, v: VersionId) {
    if (b.lays_out === v) return;
    try {
      await api.projectEditionAct(b.id, [{ action: "set_version", version: v }], "Lay out another version");
      // Its tab goes with it at once; the books are read (and counted) for the version it
      // lays out now by the switch, or here.
      editions = editions.map((e) => (e.id === b.id ? { ...e, lays_out: v } : e));
      if (v !== view?.version) await switchVersion(v);
      else await readEditions();
      setTab(b.id);
      say(`“${b.meta.name}” lays out “${names.get(v) ?? ""}” now`);
    } catch (e) {
      fail(e);
    }
  }
  /** A book of another version opened: that version, and the book's tab. */
  async function openBook(b: EditionInfo) {
    if (b.lays_out !== view?.version) await switchVersion(b.lays_out);
    setTab(b.id);
  }

  /** Something covers the sequence or the book (a viewer, a dialog, the versions popover): no key edits. */
  const stopped = () => !view || viewing || poolViewing || (comparing && compareViewing) || asking || exporting || exportingBook || versionsAt;

  function key(e: KeyboardEvent) {
    if (stopped()) return;
    // The History's tree and its menu have their own keys (Esc in the menu closes it and no
    // more); only Ctrl+Z, Ctrl+Y reach the version from the tree.
    if (e.target instanceof Element && e.target.closest(".history, .history-menu") && !((e.ctrlKey || e.metaKey) && "zy".includes(e.key.toLowerCase()))) return;
    if (menu) {
      if (e.key === "Escape") {
        menu = null;
        e.preventDefault();
      }
      return;
    }
    const inPool = !!(e.target as Element | null)?.closest?.(".pool");
    const ctrl = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    // A book's tab: Ctrl+Z, Ctrl+Y the tab's own; the strip's keys on its tiles, the book's
    // elsewhere, and `f` for focus; the pool's keys stay the pool's.
    if (!story && !inPool) {
      const inStrip = !!(e.target as Element | null)?.closest?.(".story-strip");
      if (ctrl && !e.altKey && (k === "z" || k === "y") && !typingIn(e)) {
        if (k === "y" || e.shiftKey) void redoHere();
        else void undoHere();
        e.preventDefault();
        return;
      }
      if (inStrip ? !typingIn(e) && stripKey(e) : book?.key(e)) {
        e.preventDefault();
        return;
      }
      if (!typingIn(e) && !ctrl && !e.altKey && !e.repeat && (k === "f" || (e.key === "Escape" && focused))) {
        toggleFocus();
        e.preventDefault();
      }
      return;
    }
    // Enter on the tile's counter, the bar's buttons or a chapter's ⋯ presses that button;
    // Delete there takes nothing out of the sequence.
    if (typingIn(e) || leftToControl(e)) return;
    // Comparing or alternates picked: undo and redo, and Esc back to the sequence. A past
    // revision looked at: Esc back to the version as it is now; the arrows still move.
    if (e.key === "Escape" && !ctrl && (comparing || promoting || preview)) {
      if (comparing) toggleCompare();
      else if (promoting) promoting = false;
      else lookAt(null);
      e.preventDefault();
      return;
    }
    // A past revision looked at is read-only: undo, redo and every key that edits do
    // nothing (the head is not moved under another picture), as the bar's ↶ ↷ do; the keys
    // that look (arrows, zoom, the viewer) still work.
    if (preview) {
      const edits = ctrl
        ? !e.altKey && ["z", "y", "x", "v"].includes(k)
        : e.altKey
          ? e.key.startsWith("Arrow")
          : ["[", "]", "s", "n", "delete", "backspace"].includes(k);
      if (edits) {
        say(PAST);
        e.preventDefault();
        return;
      }
    }
    if (comparing || promoting) {
      // Focus gives the comparison the whole window too.
      if (comparing && !ctrl && !e.altKey && !e.repeat && k === "f") {
        toggleFocus();
        e.preventDefault();
        return;
      }
      if (!ctrl || e.altKey) return;
      if (k === "z" && !e.shiftKey) undo();
      else if (k === "y" || (k === "z" && e.shiftKey)) redo();
      else return;
      e.preventDefault();
      return;
    }
    if (ctrl && !e.altKey) {
      if (k === "z" && !e.shiftKey) void undoHere();
      else if (k === "y" || (k === "z" && e.shiftKey)) void redoHere();
      else if (zoom.byKey(e)) {
        // Ctrl+plus, Ctrl+minus, Ctrl+0: zoomed.
      } else if (inPool) return;
      else if (k === "x") cut();
      else if (k === "v") paste();
      else if (k === "a") {
        picked.clear();
        for (const id of ids) picked.add(id);
      } else return;
      e.preventDefault();
      return;
    }
    if (!e.altKey && !e.repeat && (k === "f" || (e.key === "Escape" && focused))) {
      toggleFocus();
      e.preventDefault();
      return;
    }
    if (inPool) return;
    if (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
      if (!readOnly) step(e.key === "ArrowLeft" ? -1 : 1);
      e.preventDefault();
      return;
    }
    if (e.altKey) return;
    const at = focus ? (byId.get(focus)?.n ?? -1) : -1;
    if (e.key === "ArrowLeft" || e.key === "ArrowRight") focusAt(at < 0 ? 0 : at + (e.key === "ArrowLeft" ? -1 : 1), e.shiftKey);
    else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
      const to = focus ? storyboard?.vertical(focus, e.key === "ArrowUp" ? -1 : 1) : ids[0];
      if (to) focusAt(byId.get(to)?.n ?? 0, e.shiftKey);
    } else if (e.key === "Home") focusAt(0, e.shiftKey);
    else if (e.key === "End") focusAt(ids.length - 1, e.shiftKey);
    else if (e.key === "[" || e.key === "]") cycle(e.key === "]" ? 1 : -1);
    else if (k === "s" && !e.repeat) stack();
    else if (k === "n") insertNext();
    else if (e.key === "Delete" || e.key === "Backspace") takeOut();
    else if (e.key === "Enter") openViewer(focus);
    else if (e.key === "Escape") {
      picked.clear();
      if (focus) picked.add(focus);
    } else return;
    e.preventDefault();
  }
  const atMenu = (e: MouseEvent) => ({ x: e.clientX, y: e.clientY });
  // The menu's item runs before the menu closes: what the menu shows is read from `menu`,
  // and is gone once it is null. A question it asks gets plain values (below), for the same
  // reason.
  const closeAnd = (run: () => unknown) => () => {
    run();
    menu = null;
  };
  function askPosition(moving: SlotId[], at: number) {
    ask({
      text: `Move to position (1–${ids.length})`,
      value: String(at + 1),
      verb: "Move",
      ok: (v) => {
        const to = positionOf(v, ids.length);
        if (to === null) return say("No position given: nothing moved");
        if (doc) move(moving, placeAt(doc, moving, to));
      },
    });
  }
  function askText(id: SlotId, text: string) {
    ask({ text: "Text", value: text, verb: "Keep", ok: (t) => edit([{ op: "set_kind", id, kind: { type: "text", text: t } }], "Edit text") });
  }
  function askLabel(id: SlotId, kind: api.PlaceholderKind, label: string) {
    ask({
      text: "What the placeholder keeps room for",
      value: label,
      verb: "Keep",
      ok: (t) => edit([{ op: "set_kind", id, kind: { type: "placeholder", kind, label: t } }], "Edit placeholder"),
    });
  }
  function askNote(id: SlotId, note: string) {
    ask({ text: "Note on this slot", value: note, verb: "Keep", ok: (t) => edit([{ op: "note_slot", id, note: t }], "Note on a slot") });
  }
  function deleteChapter(section: Section) {
    const go = () => edit([{ op: "remove_section", id: section.id }], "Delete a chapter");
    if (!section.slots.length) go();
    else ask({ text: `Delete this chapter and its ${plural(section.slots.length, "slot")}?`, note: "Their photos stay in the pool. Ctrl+Z brings it back.", verb: "Delete", danger: true, ok: go });
  }
</script>

<svelte:window onkeydown={roomKey} onkeyup={altUp} />

<!-- svelte-ignore a11y_no_noninteractive_element_interactions (the keys of the focused tile or field inside) -->
<section class="projects" aria-label="Projects" onkeydown={key}>
  <ProjectBar
    {projects}
    {project}
    version={view?.version ?? null}
    {story}
    {size}
    max={maxSize}
    {fit}
    undoScope={story ? "Story" : trail.done.at(-1)?.includes("story") ? "Shared Story" : here1}
    canUndo={story ? !!view?.can_undo && !readOnly : trail.done.length > 0 || bookUndo}
    canRedo={story ? !!view?.can_redo && !preview : trail.undone.length > 0 || bookRedo}
    readOnly={view?.read_only ?? null}
    onopen={(id) => open(id).catch(fail)}
    oncreate={createProject}
    onrename={renameProject}
    ondelete={deleteProject}
    {historyOn}
    versionsOpen={!!versionsAt}
    {comparing}
    onversions={(at) => (versionsAt = versionsAt ? null : at)}
    onhistory={toggleHistory}
    oncompare={() => toggleCompare()}
    onsize={zoom.set}
    onundo={() => void undoHere()}
    onredo={() => void redoHere()}
  />
  {#if project && doc && view}
    <EditionTabs
      editions={here}
      tab={bookInfo ? bookInfo.id : "story"}
      others={editions.length - here.length}
      onselect={setTab}
      onmenu={(id, at) => (menu = { kind: "tab", ...at, id })}
      onnew={(kind) => newBook(kind)}
      onothers={(at) => (menu = { kind: "others", ...at })}
    />
  {/if}
  {#if view?.read_only}<p class="read-only">This version cannot be changed here: it {view.read_only}.</p>{/if}
  {#if !project || !doc}
    {#if loaded}
      <div class="intro">
        <p><b>Projects</b> put photos in order: a book, an exhibition, a photo story. Each has a pool of candidate photos and versions of their sequence, with chapters, alternates and placeholders.</p>
        <p class="muted">They are this app's own, not Capture One's projects, and nothing in them changes the catalog until a version is exported as an album.</p>
        <button class="toggle on" onclick={createProject}>New project…</button>
      </div>
    {/if}
  {:else}
    <div class="body">
      {#if historyOn && !focused && view && timeline && story}
        <HistoryTimeline
          source={timeline}
          title={names.get(view.version) ?? ""}
          photos={flatten(view.doc).filter((p) => p.slot.kind.type === "photo").length}
          looking={look?.target.key ?? null}
          readOnly={view.read_only}
          onlook={(t) => lookAt(t)}
          onrestore={(t) => restore(t)}
          onname={(rev, name) => nameRevision(rev, name)}
          onbranch={branchFrom}
          onpick={(t) => pickFrom(t)}
          onsave={(name) => view && nameRevision(view.rev, name)}
          onclose={toggleHistory}
          {onerror}
        />
      {/if}
      {#if bookInfo && view}
        <div class="main book-tab">
          {#key bookInfo.id}
            {#if bookInfo.kind === "walls"}
            <WallsEditor
              bind:this={wallsEd}
              bind:canUndo={bookUndo}
              bind:canRedo={bookRedo}
              bind:layout
              info={bookInfo}
              doc={view.doc}
              docVersion={view.version}
              {names}
              {libVersion}
              {say}
              {onerror}
              onstory={storyChanged}
              {dragged}
              onadd={wallAdd}
              {onchanged}
              onslot={framePicked}
            />
            {:else}
            <BookEditor
              bind:this={bookEd}
              bind:canUndo={bookUndo}
              bind:canRedo={bookRedo}
              bind:layout
              {project}
              info={bookInfo}
              doc={view.doc}
              docVersion={view.version}
              {names}
              {libVersion}
              {say}
              {onerror}
              {onqueued}
              onexport={() => bookInfo && (exportingBook = { edition: bookInfo.id, name: bookInfo.meta.name })}
              onstory={storyChanged}
              onstoryedit={(ops, label) => edit(ops, label)}
              {onchanged}
              onslot={framePicked}
            />
            {/if}
          {/key}
          {#if layout && layout.version === view.version}
            <StoryStrip
              bind:this={strip}
              walls={isWalls}
              {localOrder}
              onlocal={(local) => {
                if (!bookInfo) return;
                if (local) localOrders.add(bookInfo.id);
                else localOrders.delete(bookInfo.id);
                say(local ? `Reorder and leave out in ${here1} only` : "Reorder and remove from Shared Story");
              }}
              doc={view.doc}
              {layout}
              {photo}
              {nameOf}
              {picked}
              {focus}
              readOnly={readOnly || !!layout.view.read_only}
              {dragged}
              ondrag={(what) => (drag = what)}
              onpick={(id, how) => stripPick(id, how)}
              ondrop={stripDropped}
              onmenu={(id, e) => {
                if (!picked.has(id)) stripPick(id, undefined, false);
                focus = id;
                fromStrip = true;
                menu = { kind: "strip", ...atMenu(e), id };
              }}
              oninsert={(id) => book?.showInsert(id)}
              oninsertmenu={(id, e) => (menu = { kind: "insert", ...atMenu(e), id })}
              onopen={openViewer}
            />
          {/if}
        </div>
      {:else if comparing && view}
        {#key compareOpened}
          <CompareView
            {project}
            {view}
            first={compareWith}
            past={comparePast}
            {photo}
            {nameOf}
            readOnly={!!view.read_only}
            version={libVersion}
            bind:viewing={compareViewing}
            onopen={(id) => switchVersion(id)}
            onapplied={(next) => shown(next)}
            {say}
            {onerror}
          />
        {/key}
      {:else}
      <div class="main">
      {#if look && view && lookMarked}
        {@const t = look.target}
        {@const head = t.rev === view.rev}
        {@const leg = legend(lookMarked.counts, look.mode, t.unit)}
        <div class="past" role="region" aria-label="Looking at a past state">
          <p class="past-what" role="status">
            <b>Looking at {t.what}</b> <span class="muted">· {whenLong(t.at)}{t.undone ? " · undone" : ""} · read-only</span>
          </p>
          <div class="past-row">
            <span class="seg" role="radiogroup" aria-label="Marked against">
              <button role="radio" aria-checked={look.mode === "since"} class:on={look.mode === "since"} title="What is different now: gone, moved, another alternate, a note changed" onclick={() => look && lookAt(look.target, "since")}>Since then → now</button>
              <button role="radio" aria-checked={look.mode === "within"} class:on={look.mode === "within"} disabled={t.base === null} title={t.base === null ? "Nothing came before it" : `What this ${t.unit} changed`} onclick={() => look && lookAt(look.target, "within")}>Within this {t.unit}</button>
            </span>
            <span class="legend">
              {#each leg as l (l.kind)}<span class="lg"><i class="mk {l.kind}" aria-hidden="true">{MARK_SIGN[l.kind]}</i>{l.n} {l.text}</span>{:else}<span class="muted">{look.mode === "since" ? "No difference from now" : "No net change"}</span>{/each}
              {#each [...lookMarked.chapters] as [, text], i (i)}{#if i === 0}<span class="lg muted">chapters: {text}{lookMarked.chapters.size > 1 ? ` (+${lookMarked.chapters.size - 1})` : ""}</span>{/if}{/each}
            </span>
          </div>
          {#if lookExtra.length}
            <div class="past-extra" aria-label={look.mode === "since" ? "Added since" : `Removed in this ${t.unit}`}>
              <span class="muted">{look.mode === "since" ? "Added since:" : "Removed in it:"}</span>
              {#each lookExtra as p (p.slot.id)}
                <span class="xt" title={slotName(p.slot, nameOf)}><SlotThumb slot={p.slot} {photo} {nameOf} /></span>
              {/each}
              {#if lookMarked.extra.length > lookExtra.length}<span class="muted">+{lookMarked.extra.length - lookExtra.length}</span>{/if}
            </div>
          {/if}
          <div class="past-row">
            <button class="toggle on" disabled={!!view.read_only || head} title={view.read_only ? `Read-only: it ${view.read_only}` : head ? "This is the state now" : "Make it the version's state, as a new step: Ctrl+Z goes back"} onclick={() => look && restore(look.target)}>Restore this</button>
            <button class="toggle" disabled={!!view.read_only || head} title={view.read_only ? `Read-only: it ${view.read_only}` : head ? "This is the state now" : "Compare now with this state, and bring back only what you tick, as a new step"} onclick={() => look && pickFrom(look.target)}>Pick changes…</button>
            <button class="toggle" title="A new version starting from this state; this one stays as it is" onclick={() => look && branchFrom(look.target.rev, look.target.at)}>Save as new version…</button>
            <button class="toggle" disabled={!!view.read_only} title={view.read_only ? `Read-only: it ${view.read_only}` : "Name this state, to find it again"} onclick={() => look && nameRevision(look.target.rev, look.target.name)}>{t.name ? "Rename…" : "Name…"}</button>
            <button class="toggle back" onclick={() => lookAt(null)}>Back to now (Esc)</button>
          </div>
        </div>
      {/if}
      {#if promoting && view && !preview}
        {@const from = names.get(view.version) ?? ""}
        <PromotePanel
          doc={view.doc}
          {photo}
          {nameOf}
          from={from}
          name={project ? variantName(project, from, "alternates") : from}
          oncreate={(name, picks) => promote(name, picks)}
          oncancel={() => (promoting = false)}
        />
      {/if}
      {#if !flat.length && !readOnly && doc.sequence.sections.length}
        {@const first = doc.sequence.sections[0]}
        <div class="start-story">
          <b>Arrange photos in Story. Books and exhibitions start from this order.</b>
          {#if librarySelection.length}
            <button class="primary" disabled={busy} onclick={() => addRows(librarySelection, { section: first.id, after: null })}>Add {plural(librarySelection.length, "selected photo")} to {first.title || "Part 1"}</button>
            <button class="toggle" disabled={busy} onclick={() => addRows(librarySelection, null)}>Keep as candidates</button>
          {:else}
            <button class="primary" onclick={async () => { showStrip(true); await tick(); onbrowse(); }}>Choose photos</button>
          {/if}
        </div>
      {/if}
      <div class="seq" bind:this={seqEl} bind:clientWidth={boardW} bind:clientHeight={boardH}>
        <Storyboard
          bind:this={storyboard}
          {doc}
          {flat}
          {photo}
          {nameOf}
          {picked}
          {focus}
          {size}
          {readOnly}
          marks={lookMarked?.tiles}
          chapterMarks={lookMarked?.chapters}
          cut={clip}
          {dragged}
          ondrag={(what) => (drag = what)}
          onpick={pick}
          onmenu={(id, e) => {
            if (!picked.has(id)) pick(byId.get(id)?.n ?? 0);
            focus = id;
            menu = { kind: "slot", ...atMenu(e), id, page: "main" };
          }}
          ondrop={dropped}
          onchoose={choose}
          onunalternate={(id, k) => edit([{ op: "remove_alternate", id, key: k }], "Take out an alternate", () => say(`Took ${nameOf(k)} out of the slot`))}
          onunstack={unstack}
          onsection={(ops, label) => edit(ops, label)}
          onsectionmenu={(section, e) => (menu = { kind: "chapter", ...atMenu(e), section })}
          onopen={openViewer}
        />
      </div>
      </div>
      {/if}
      {#if focused || comparing}
        <!-- Focus: the sequence alone. -->
      {:else if hidePool && story}
        <button class="rail" aria-label="Show the pool ({doc.pool.length} photos)" title="Show the pool (Ctrl+Alt+B)" onclick={togglePool}>
          <span aria-hidden="true">«</span><b>Pool</b><span class="muted">{doc.pool.length}</span>
        </button>
      {:else if !hidePool}
      <PoolPanel
        multipleVersions={project.versions.length > 1}
        bind:this={poolPanel}
        bind:viewing={poolViewing}
        version={libVersion}
        onsay={say}
        {doc}
        {photo}
        {nameOf}
        {used}
        {others}
        {readOnly}
        scope={poolScope}
        {dragged}
        ondrag={(what) => (drag = what)}
        hint={story ? undefined : poolHint}
        ondrop={poolDropped}
        onmenu={(keys, e) => (menu = { kind: "pool", ...atMenu(e), keys })}
        oninsert={(keys) => insertFromPool(keys)}
        onalternate={alternateFromPool}
        onremove={removeFromPool}
        onscope={(scope) => update({ pool_scope: scope })}
        onfold={togglePool}
      />
      {/if}
    </div>
  {/if}
  <footer class="hints">
    {#if !story}
    <span><kbd>←</kbd><kbd>→</kbd> {isWalls ? "walls" : "spreads"}</span>
    <span>double-click {isWalls ? "adjust" : "crop"}</span>
    <span><kbd>Del</kbd> leave out</span>
    <span><kbd>F</kbd> focus</span>
    {:else}
    <span><kbd>Alt</kbd>+<kbd>←</kbd><kbd>→</kbd> move</span>
    <span><kbd>[</kbd><kbd>]</kbd> alternate</span>
    <span><kbd>S</kbd> stack</span>
    <span><kbd>N</kbd> next unused</span>
    <span><kbd>F</kbd> focus</span>
    <span><kbd>Del</kbd> out of the sequence</span>
    {/if}
    <span class="said" role="status" aria-live="polite">{said}</span>
    <span class="room">
      <button class="toggle" class:on={!stripOff && !focused} aria-pressed={!stripOff && !focused} title="Show or hide the photo strip below (Ctrl+J)" onclick={toggleStrip}>Browse library</button>
      {#if !story}
        <button class="toggle" class:on={!hidePool && !focused} aria-pressed={!hidePool && !focused} title="Show project photos (Ctrl+Alt+B)" onclick={togglePool}>Project photos</button>
      {/if}
      <button class="toggle" class:on={focused} aria-pressed={focused} title="Hide surrounding panels (F or Esc to return)" onclick={toggleFocus}>Focus</button>
    </span>
  </footer>
</section>

{#if versionsAt && project && view}
  <VersionsPopover
    {project}
    current={view.version}
    x={versionsAt.x}
    y={versionsAt.y}
    readOnly={view.read_only}
    onopen={(id) => switchVersion(id)}
    oncompare={(id) => toggleCompare(id)}
    onduplicate={(id) => forkVersion(id)}
    onrename={(id) => renameVersion(id)}
    onstatus={(id, status) => setStatus(id, status)}
    ondelete={(id) => deleteVersion(id)}
    onnew={() => forkVersion()}
    onpromote={startPromote}
    onexport={exportVersion}
    onreceives={(on) => view && update({ version: { id: view.version, receives_pool_updates: on } })}
    onclose={(back) => {
      versionsAt = null;
      if (back) tick().then(() => document.querySelector<HTMLElement>(".projects .bar .pick.version")?.focus());
    }}
    {onerror}
  />
{/if}

{#if menu?.kind === "slot" && doc}
  {@const m = menu}
  {@const p = byId.get(m.id)}
  {@const k = p?.slot.kind}
  {@const many = targets()}
  {#if p && k}
    <Menu x={m.x} y={m.y} title={many.length > 1 ? `${many.length} slots` : `${pos(p.n)}. ${slotName(p.slot, nameOf)}`} onclose={() => (menu = null)}>
      {#if m.page === "chapters"}
        {#each doc.sequence.sections as section, s (section.id)}
          <button role="menuitem" onclick={closeAnd(() => move(many, { section: section.id, after: section.slots.filter((x) => !many.includes(x.id)).at(-1)?.id ?? null }))}>
            {section.title || `Part ${s + 1}`}<span class="key">{plural(section.slots.length, "slot")}</span>
          </button>
        {/each}
      {:else if m.page === "insert"}
        <button role="menuitem" onclick={closeAnd(insertNext)}>Next unused photo<span class="key">N</span></button>
        <button role="menuitem" title="Room for a photo still to be found or taken: fill it from the pool later" onclick={closeAnd(() => insert([placeholderSlot("wanted")], "Insert a missing photo"))}>{PLACEHOLDERS.wanted}</button>
        <button role="menuitem" onclick={closeAnd(() => ask({ text: "Text to put in the sequence", value: "", verb: "Insert", ok: (t) => insert([textSlot(t)], "Insert text") }))}>Text…</button>
      {:else}
        {#if k.type === "photo"}
          <button role="menuitem" onclick={closeAnd(() => openViewer(p.slot.id))}>Open in the viewer<span class="key">Enter</span></button>
        {/if}
        {#if !readOnly}
          {#if many.length > 1}
            <button role="menuitem" onclick={closeAnd(stack)}>Stack as alternates<span class="key">S</span></button>
          {/if}
          {#if k.type === "photo" && k.stack.length > 1}
            <button role="menuitem" onclick={closeAnd(() => unstack(p.slot.id))}>Unstack ({k.stack.length})</button>
          {/if}
          <div class="menu-sep" role="separator"></div>
          <button role="menuitem" onclick={closeAnd(() => askPosition(many, p.n))}>Move to position…</button>
          <button role="menuitem" onclick={() => (menu = { ...m, page: "chapters" })}>Move to chapter ▸</button>
          <button role="menuitem" onclick={closeAnd(cut)}>Cut<span class="key">Ctrl+X</span></button>
          {#if clip.length}
            <button role="menuitem" onclick={closeAnd(paste)}>Paste after this<span class="key">Ctrl+V</span></button>
          {/if}
          <div class="menu-sep" role="separator"></div>
          <button role="menuitem" onclick={() => (menu = { ...m, page: "insert" })}>Insert after this ▸</button>
          {#if k.type === "text"}
            <button role="menuitem" onclick={closeAnd(() => askText(p.slot.id, k.text))}>Edit text…</button>
          {:else if k.type === "placeholder" && k.kind !== "unknown"}
            {#if k.kind === "wanted"}
              <button role="menuitem" onclick={closeAnd(() => fillFromPool(p.slot.id))}>Fill from pool…<span class="key">drop a photo on it</span></button>
            {/if}
            <button role="menuitem" onclick={closeAnd(() => askLabel(p.slot.id, k.kind, k.label))}>{k.kind === "wanted" ? "Describe the photo…" : "Edit label…"}</button>
          {/if}
          <button role="menuitem" onclick={closeAnd(() => askNote(p.slot.id, p.slot.note))}>Note…</button>
          {#if p.i > 0}
            <button role="menuitem" onclick={closeAnd(() => splitHere(p.slot.id))}>New chapter from here</button>
          {/if}
          <div class="menu-sep" role="separator"></div>
          <button role="menuitem" class="danger" onclick={closeAnd(() => takeOut(many))}>Take out of the sequence<span class="key">Del</span></button>
        {/if}
      {/if}
    </Menu>
  {/if}
{:else if menu?.kind === "pool"}
  {@const m = menu}
  <Menu x={m.x} y={m.y} title={m.keys.length === 1 ? nameOf(m.keys[0]) : `${m.keys.length} photos`} onclose={() => (menu = null)}>
    {#if m.keys.length === 1}
      <button role="menuitem" onclick={closeAnd(() => poolPanel?.open(m.keys[0]))}>Open in the viewer<span class="key">Enter</span></button>
    {/if}
    {#if !readOnly}
      <button role="menuitem" onclick={closeAnd(() => insertFromPool(m.keys))}>Add after the focused slot<span class="key">Ctrl+Enter</span></button>
      <button role="menuitem" onclick={closeAnd(() => insertFromPool(m.keys, true))}>Add at the end of the sequence</button>
      {@const target = focus ? byId.get(focus) : undefined}
      {#if target && isMissing(target.slot)}
        <button role="menuitem" onclick={closeAnd(() => alternateFromPool(m.keys))}>Fill missing photo {pos(target.n)}<span class="key">Shift+Enter</span></button>
      {:else}
        <button
          role="menuitem"
          disabled={target?.slot.kind.type !== "photo"}
          title={target?.slot.kind.type === "photo" ? "" : "Focus a photo slot in the sequence first"}
          onclick={closeAnd(() => alternateFromPool(m.keys))}
        >Add as alternates of {target ? pos(target.n) : "the focused slot"}<span class="key">Shift+Enter</span></button>
      {/if}
      {#if m.keys.length === 1}
        <button role="menuitem" onclick={closeAnd(() => notePool(m.keys[0]))}>Note…</button>
      {/if}
      <div class="menu-sep" role="separator"></div>
      <button role="menuitem" class="danger" onclick={closeAnd(() => removeFromPool(m.keys))}>Remove from the pool…<span class="key">Del</span></button>
    {:else}
      <div class="menu-note">This version cannot be changed here.</div>
    {/if}
  </Menu>
{:else if menu?.kind === "chapter" && doc}
  {@const m = menu}
  {@const s = doc.sequence.sections.findIndex((x) => x.id === m.section.id)}
  {@const sections = doc.sequence.sections}
  <Menu x={m.x} y={m.y} title={m.section.title || `Part ${s + 1}`} onclose={() => (menu = null)}>
    {#if !readOnly}
      <button role="menuitem" disabled={s <= 0} onclick={closeAnd(() => edit([{ op: "move_section", id: m.section.id, after: s >= 2 ? sections[s - 2].id : null }], "Move a chapter"))}>Move up</button>
      <button role="menuitem" disabled={s < 0 || s >= sections.length - 1} onclick={closeAnd(() => edit([{ op: "move_section", id: m.section.id, after: sections[s + 1].id }], "Move a chapter"))}>Move down</button>
      <button role="menuitem" onclick={closeAnd(() => edit([{ op: "add_section", id: newId(), title: "New chapter", after: m.section.id }], "New chapter"))}>New chapter after it</button>
      <button
        role="menuitem"
        class="danger"
        disabled={sections.length <= 1}
        onclick={closeAnd(() => deleteChapter(m.section))}
      >Delete chapter…</button>
    {/if}
  </Menu>
{:else if menu?.kind === "strip" && doc && layout}
  {@const m = menu}
  {@const p = byId.get(m.id)}
  {@const k = p?.slot.kind}
  {@const many = stripTargets()}
  {@const outs = many.filter((id) => leftOut.has(id))}
  {@const ins = many.filter((id) => !leftOut.has(id))}
  {@const moves = many.flatMap((id) => { const c = movedHere.get(id); return c ? [c] : []; })}
  {@const near = { type: "slot" as const, slot: m.id }}
  {@const bookRO = readOnly || !!layout.view.read_only}
  {#if p && k}
    <Menu x={m.x} y={m.y} title={many.length > 1 ? `${many.length} slots` : `${pos(p.n)}. ${slotName(p.slot, nameOf)}`} onclose={() => (menu = null)}>
      {#if k.type === "photo"}
        <button role="menuitem" onclick={closeAnd(() => openViewer(p.slot.id))}>Open in the viewer<span class="key">Enter</span></button>
      {/if}
      {#if bookRO}
        <div class="menu-note">{isWalls ? "These walls" : "This book"} cannot be changed here.</div>
      {:else}
        <div class="menu-sep" role="separator"></div>
        {#each ([-1, 1] as const) as dir}
          {@const direction = dir < 0 ? "earlier" : "later"}
          <button role="menuitem" disabled={!stripStep(stripIds, many, dir)} onclick={closeAnd(() => stripStepMove(dir, true))}>Move {direction} in {here1} only<span class="key">Ctrl+Shift+{dir < 0 ? "←" : "→"}</span></button>
          <button role="menuitem" disabled={!doc || !stepPlace(doc, many, dir)} onclick={closeAnd(() => stripStepMove(dir, false))}>Move {direction} in Shared Story<span class="key">Ctrl+{dir < 0 ? "←" : "→"}</span></button>
        {/each}
        {#if ins.length}
          <button role="menuitem" title="Out of {here1} only: the story and other layouts keep {ins.length === 1 ? 'it' : 'them'}" onclick={closeAnd(() => book?.leaveOut(ins))}>Leave out of {here1}{ins.length > 1 ? ` (${ins.length})` : ""}<span class="scope own">{here1}</span></button>
        {/if}
        {#if outs.length}
          <button role="menuitem" onclick={closeAnd(() => book?.bringBack(outs))}>Restore in {here1}{outs.length > 1 ? ` (${outs.length})` : ""}<span class="scope own">{here1}</span></button>
        {/if}
        {#if moves.length}
          <button role="menuitem" title="Drop {isWalls ? "the walls'" : "this book's"} own order here: {isWalls ? "they show" : "it shows"} the story's" onclick={closeAnd(() => book?.followStory(moves))}>Follow story order<span class="scope own">{here1}</span></button>
          {#if moves.length === 1 && !readOnly}
            <button role="menuitem" title="Make {isWalls ? "the walls'" : "the book's"} order the story's: every book and exhibition that follows the story gets it" onclick={closeAnd(() => book?.applyToStory(moves[0]))}>Apply order to story<span class="scope">story</span></button>
          {/if}
        {/if}
        {#if !leftOut.has(m.id) && isWalls}
          <button role="menuitem" title="The next print starts a new wall, on these walls only" onclick={closeAnd(() => wallsEd?.perform([{ action: "break_after", slot: m.id }], "Break", "Break: the next print starts a new wall, on these walls only"))}>Break after<span class="scope own">{here1}</span></button>
        {:else if !leftOut.has(m.id)}
          <button role="menuitem" onclick={closeAnd(() => bookEd?.perform([{ action: "insert_page", near, place: "after", kind: "blank" }], "Insert a blank page", "Blank page after it, in this book only"))}>Insert blank page after<span class="scope own">{here1}</span></button>
          <button role="menuitem" onclick={closeAnd(() => bookEd?.perform([{ action: "insert_page", near, place: "after", kind: "text" }], "Insert a text page", "Text page after it, in this book only: double-click it on its spread to type"))}>Insert text page after<span class="scope own">{here1}</span></button>
          <button role="menuitem" title="The next page starts a new spread, in this book only" onclick={closeAnd(() => bookEd?.perform([{ action: "break_after", near }], "Break", "Break: the next page starts a new spread, in this book only"))}>Break after<span class="scope own">{here1}</span></button>
        {/if}
      {/if}
      {#if !readOnly}
        <div class="menu-sep" role="separator"></div>
        {#if isMissing(p.slot)}
          <button role="menuitem" onclick={closeAnd(() => fillFromPool(p.slot.id))}>Fill from pool…<span class="scope">story</span></button>
        {/if}
        {#if k.type === "photo" && k.stack.length > 1}
          <button role="menuitem" onclick={closeAnd(() => cycle(1))}>Next alternate<span class="key">]</span><span class="scope">story</span></button>
        {/if}
        <button role="menuitem" class="danger" title="Remove from Shared Story and following layouts. Keep in project photos." onclick={closeAnd(() => takeOut(many))}>Remove from story<span class="scope">story</span></button>
      {/if}
    </Menu>
  {/if}
{:else if menu?.kind === "insert" && layout}
  {@const m = menu}
  {@const own = editionInserts(layout.view.doc).find((i) => i.id === m.id)}
  {#if own}
    <Menu x={m.x} y={m.y} title={own.kind === "break" ? "Break" : own.kind === "text" ? "Text page" : "Blank page"} onclose={() => (menu = null)}>
      <button role="menuitem" onclick={closeAnd(() => book?.showInsert(own.id))}>{isWalls ? "Show its wall" : "Show it in the spreads"}</button>
      {#if !layout.view.read_only}
        {#if own.kind === "break"}
          <button role="menuitem" class="danger" onclick={closeAnd(() => book?.removeBreaks([own.id]))}>Remove break<span class="scope own">{here1}</span></button>
        {:else}
          <button role="menuitem" class="danger" onclick={closeAnd(() => bookEd?.deletePage(own.id))}>Delete page<span class="scope own">this book</span></button>
        {/if}
      {/if}
    </Menu>
  {/if}
{:else if menu?.kind === "tab" && project}
  {@const m = menu}
  {@const b = editions.find((e) => e.id === m.id)}
  {#if b}
    <Menu x={m.x} y={m.y} title="{b.kind === 'walls' ? 'Walls' : 'Book'} “{b.meta.name}”" onclose={() => (menu = null)}>
      {#if m.page === "versions"}
        {#each project.versions as v (v.id)}
          <button role="menuitemradio" aria-checked={b.lays_out === v.id} onclick={closeAnd(() => layOut(b, v.id))}>
            {b.lays_out === v.id ? "● " : "○ "}{v.meta.name}
          </button>
        {/each}
      {:else}
        <button role="menuitem" title="A copy of the book with its changes, going its own way from here" onclick={closeAnd(() => duplicateBook(b))}>Duplicate</button>
        <button role="menuitem" onclick={closeAnd(() => renameBook(b))}>Rename…</button>
        <button role="menuitem" title="The version whose story the book lays out" onclick={() => (menu = { ...m, page: "versions" })}>Lays out “{names.get(b.lays_out) ?? "?"}” ▸</button>
        {#if b.kind === "book"}
          <button role="menuitem" title="The book as a file, from the photos' previews: to read on a screen, to print on paper (also as a booklet), or for a print shop" onclick={closeAnd(() => (exportingBook = { edition: b.id, name: b.meta.name }))}>Export…</button>
        {/if}
        <div class="menu-sep" role="separator"></div>
        <button role="menuitem" class="danger" onclick={closeAnd(() => deleteBook(b))}>Delete…</button>
      {/if}
    </Menu>
  {/if}
{:else if menu?.kind === "others" && view}
  {@const m = menu}
  <Menu x={m.x} y={m.y} title="Books of the other versions" onclose={() => (menu = null)}>
    {#each editions.filter((e) => e.lays_out !== view!.version) as b (b.id)}
      <button role="menuitem" onclick={closeAnd(() => openBook(b))}>{b.meta.name}<span class="key">{names.get(b.lays_out) ?? ""}</span></button>
    {/each}
  </Menu>
{/if}

{#if exporting}
  <ExportAlbum version={exporting.version} name={exporting.name} onclose={() => (exporting = null)} {onqueued} {onwrite} />
{/if}
{#if exportingBook}
  <ExportEdition
    onpage={exportingBook.edition === bookInfo?.id && bookEd ? (page) => { exportingBook = null; bookEd?.showPage(page); } : undefined}
    edition={exportingBook.edition} name={exportingBook.name} onclose={() => (exportingBook = null)} />
{/if}

{#if asking}
  {@const a = asking}
  <Ask text={a.text} note={a.note} bind:value={askValue} verb={a.verb} danger={a.danger} onok={a.ok} onclose={() => (asking = null)}>
    {#if a.scope}{@render scopeChoice()}{/if}
    {#if a.book}<NewBookFields bind:choice={askBook} />{/if}
  </Ask>
{/if}

{#snippet scopeChoice()}
  {#if project && project.versions.length > 1 && view}
    <fieldset class="scope">
      <legend>In</legend>
      <label><input type="radio" bind:group={askScope} value="this" /> this version only</label>
      <label><input type="radio" bind:group={askScope} value="all" /> every version taking pool updates ({scopeText(project, view.version, "all")})</label>
    </fieldset>
  {/if}
{/snippet}

{#if viewing}
  {@const row = rowOf(viewing)}
  {@const at = photoSlots.findIndex((p) => p.slot.id === viewing)}
  {#if row !== undefined}
    <Viewer
      {row}
      next={rowOf(photoSlots[at + 1]?.slot.id)}
      version={libVersion}
      blocked={false}
      onclose={() => {
        const id = viewing;
        viewing = null;
        if (id) tick().then(() => reveal(id));
      }}
      onstep={(d) => {
        const p = photoSlots[at + d];
        if (p) {
          viewing = p.slot.id;
          focus = p.slot.id;
          picked.clear();
          picked.add(p.slot.id);
        }
      }}
    />
  {/if}
{/if}

<style>
  .projects { flex: 1 1 auto; display: flex; flex-direction: column; min-height: 0; }
  .body { flex: 1 1 auto; display: flex; min-height: 0; }
  .main { flex: 1 1 auto; min-width: 0; min-height: 0; display: flex; flex-direction: column; }
  /* A book tab short of room (the photo strip open, a small window) scrolls: its spreads
     and the story strip never overlap. */
  .main.book-tab { overflow-y: auto; }
  .start-story { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; padding: 12px; background: var(--panel); font-size: 13px; }
  .start-story b { flex-basis: 100%; }
  .start-story button { padding: 6px 12px; border-radius: 4px; }
  .start-story .primary { background: var(--queued); color: #101820; font-weight: 600; }
  .start-story .primary:hover { filter: brightness(1.12); }
  .start-story button:focus-visible { outline: 2px solid var(--text); outline-offset: 2px; }
  .seq { flex: 1 1 auto; min-width: 0; min-height: 0; display: flex; }
  .past { margin: 0; padding: 5px 12px; display: flex; flex-direction: column; gap: 5px; background: #1d2533; border-bottom: 1px solid var(--queued); font-size: 12px; }
  .past .toggle { padding: 1px 8px; font-size: 11px; }
  .past-what { margin: 0; }
  .past-row, .past-extra { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .seg { display: inline-flex; border: 1px solid var(--line); border-radius: 5px; overflow: hidden; }
  .seg button { padding: 1px 9px; font-size: 11px; }
  .seg button.on { background: var(--queued); color: #0b1220; font-weight: 600; }
  .seg button:disabled { opacity: 0.45; }
  .legend { display: flex; gap: 10px; flex-wrap: wrap; }
  .lg { display: inline-flex; align-items: center; gap: 4px; }
  .mk { font-style: normal; min-width: 16px; height: 16px; padding: 0 3px; border-radius: 8px; font-size: 11px; font-weight: 700; line-height: 16px; text-align: center; color: #111; }
  .mk.rm { background: #ff7b7b; }
  .mk.mv { background: #ffc46b; }
  .mk.ad { background: #5fcf8e; }
  .mk.ch { background: #9fc2ff; }
  .mk.nt { background: #d7b8ff; }
  .xt { width: 44px; height: 30px; display: inline-flex; align-items: center; justify-content: center; overflow: hidden; border-radius: 3px; background: #2a2d33; }
  .read-only { margin: 0; padding: 4px 12px; color: #f0c674; background: #2a2618; font-size: 12px; }
  .intro { padding: 24px; max-width: 560px; }
  .intro p { margin: 0 0 10px; }
  .muted { color: var(--muted); }
  .hints { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 14px; padding: 4px 12px; border-top: 1px solid var(--line); font-size: 11px; color: var(--muted); }
  kbd { font: inherit; padding: 0 4px; border: 1px solid var(--line); border-radius: 3px; color: var(--text); }
  .said { margin-left: auto; color: var(--text); }
  .room { display: flex; gap: 4px; }
  .room .toggle { padding: 1px 8px; font-size: 11px; }
  .rail { flex: none; width: 30px; display: flex; flex-direction: column; align-items: center; gap: 6px; padding: 8px 0; border-left: 1px solid var(--line); background: #222; color: var(--text); font-size: 12px; }
  .rail b { writing-mode: vertical-rl; }
  .rail:hover { background: var(--hover); }
  .scope { margin: 4px 0 0; padding: 4px 8px; border: 1px solid var(--line); border-radius: 4px; font-size: 12px; }
  .scope label { display: block; padding: 2px 0; }
</style>
