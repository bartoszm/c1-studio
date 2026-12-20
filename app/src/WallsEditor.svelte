<script lang="ts" module>
  import type { Place as DropPlace, SlotId as DropSlot, WallId as DropWall } from "./lib/api";
  /** The wall each exhibition showed last, by edition: its tab opens on it again. */
  const lastWall = new Map<string, string>();
  /** The frame each exhibition's prints were given last: first in its Frame menus. */
  const lastFrames = new Map<string, string>();
  /** Photos dropped on a wall: where in the story they go, and whether the wall keeps them. */
  export type WallDrop = { wall: DropWall; name: string; pinned: boolean; anchor: DropSlot | null; place: DropPlace };
</script>

<script lang="ts">
  // A walls tab of the Projects tab: an exhibition (edition) hanging the version's story on
  // the walls of a room, drawn to scale. The story flows across the walls as it does across
  // a book's pages: each wall takes what its arrangement fits (one row, rows as even as can
  // be, a grid, symmetric) on the centre line, and the next wall goes on; a break or a new
  // chapter starts a wall. The room's strip on top picks the wall drawn big below (or *One
  // wall* shows them one at a time). Gestures are the book's: a drag moves a print (snapping
  // to the centre line, the wall's middle and the other prints), Alt and a drag onto another
  // print trades their places, the arrows nudge it 1 cm (Shift 5 cm), Alt or Ctrl+← → step it
  // one place in the order. Moving a print by hand, or trading, pins its wall: it keeps its
  // prints whatever the story does, until *Reset wall*. Each print takes the show's frame
  // (Room settings ▾), or another of the show's frames (Frames ▾: copies of the library's, or its
  // own), and may fit or fill it its own way; the print list says what to frame. Ctrl+click
  // and Shift+click pick several prints (Ctrl+A every print of the wall): the print bar
  // frames them all. The bars hold the little that is always wanted; the rest is in the
  // print's right-click menu, the wall's settings (⚙) and View ▾. Photos dragged from
  // the pool onto a wall go into the story where they are
  // dropped (a pinned wall keeps them). The tab docks the story strip under it and reaches
  // the walls through the functions this exports, as a book's.
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import * as api from "./lib/api";
  import { plural } from "./lib/format";
  import type {
    BookPhoto, EditionInfo, EditionLayout, FrameLibrary, PrintOwn, FrameType, FrameTypeId, Hang, InsertId, LaidPrint, LaidWall, MmRect, ShowFrame,
    Place, ProjectDoc, SectionId, Slot, SlotId, StoryChange, VersionId, WallId, WallStart, WallsAction,
  } from "./lib/api";
  import Menu from "./Menu.svelte";
  import FramesPanel from "./FramesPanel.svelte";
  import PrintFraming from "./PrintFraming.svelte";
  import Submenu from "./Submenu.svelte";
  import WallPopover from "./WallPopover.svelte";
  import { appliesToStory, chapterName, changeText } from "./lib/bookView";
  import { typingIn } from "./lib/keys";
  import { settings } from "./lib/settings.svelte";
  import { keepFlag, readFlag } from "./lib/stored";
  import { dropHint } from "./lib/drag";
  import { pickAt } from "./lib/selection";
  import { newId, slotName, type Dragged } from "./lib/storyboard";
  import {
    GRID_MM, LAYOUTS, SNAP_PX, arrangeHint, clearRoom, cm, copyOf, fitNote, frameCounts, frameMenu, frameText, frameUsed, frameWords, kindOf, kindText, movedPrint, parseCm0, printList,
    printRows, reassignedPrints, unplacedText, wallDims, wallReviewText, type WallChange, type WallGuide,
  } from "./lib/walls";

  let {
    info,
    doc,
    docVersion,
    names,
    libVersion,
    layout = $bindable(null),
    canUndo = $bindable(false),
    canRedo = $bindable(false),
    say,
    onerror,
    onstory,
    onchanged,
    onslot,
    dragged,
    onadd,
  }: {
    /** The exhibition shown (the tab's). */
    info: EditionInfo;
    /** The version open in the tab. */
    doc: ProjectDoc | null;
    docVersion: VersionId | null;
    names: Map<VersionId, string>;
    /** Bumped after edits in the library: photos are read again. */
    libVersion: number;
    /** The walls as hung last: the tab's story strip draws their order and changes. */
    layout?: EditionLayout | null;
    canUndo?: boolean;
    canRedo?: boolean;
    say: (text: string) => void;
    onerror: (text: string) => void;
    /** The story was changed from here (Apply to story): the tab reads it again. */
    onstory?: () => void;
    /** The walls were changed (`undone`: by an undo or redo; `withStory`: with the story). */
    onchanged?: (undone: boolean, withStory?: boolean) => void;
    /** A print was picked: the strip picks its tile. */
    onslot?: (slot: SlotId, showOrder?: boolean) => void;
    /** What is being dragged in the window (photos from the pool drop on a wall). */
    dragged?: () => Dragged | null;
    /** Photos dropped on a wall: into the story `place`d by `anchor` (none: at its end),
     *  and kept by the wall when it is pinned. */
    onadd?: (keys: string[], at: WallDrop) => void;
  } = $props();

  const fail = (e: unknown) => onerror(String(e));

  let edition = $derived<string>(info.id);
  let ownDoc = $state.raw<{ version: VersionId; doc: ProjectDoc } | null>(null);
  let photos = $state.raw(new Map<string, BookPhoto>());
  let hung = $derived(layout?.walls ?? null);
  let walls = $derived<LaidWall[]>(hung?.walls ?? []);
  let hang = $derived<Hang | null>(hung?.hang ?? null);
  /** The wall drawn big, by id (kept through a relayout), and its place when the id is gone. */
  let curId = $state<WallId | null>(null);
  let curAt = $state(0);
  let cur = $derived.by(() => {
    if (!walls.length) return -1;
    const at = curId ? walls.findIndex((w) => w.id === curId) : -1;
    return at >= 0 ? at : Math.min(curAt, walls.length - 1);
  });
  let wall = $derived<LaidWall | null>(cur >= 0 ? walls[cur] : null);
  // The wall shown is kept by id and by place: one removed gives way to the wall now in its
  // place, one moved is followed.
  $effect(() => {
    const at = cur;
    if (at < 0) return;
    untrack(() => {
      curAt = at;
      if (curId !== walls[at].id) curId = walls[at].id;
    });
  });
  /** The print focused (the keys move it), by its slot, and the prints picked with it
   *  (Ctrl+click, Shift+click, Ctrl+A): the print bar sizes them all. */
  let sel = $state<SlotId | null>(null);
  const picked = new SvelteSet<SlotId>();
  /** Where a Shift+click's range starts: a place on the wall shown. */
  let anchor: number | null = null;
  /** The prints of the wall shown the print bar acts on: those picked, else the focused one. */
  let chosen = $derived<LaidPrint[]>(wall ? wall.prints.filter((p) => (picked.size ? picked.has(p.slot) : p.slot === sel)) : []);
  /** The one print the keys move and the bar describes: none while several are picked. */
  let selPrint = $derived<LaidPrint | null>(chosen.length === 1 ? chosen[0] : null);
  /** Just this print picked (none: nothing). */
  function pickOnly(id: SlotId | null) {
    picked.clear();
    if (id) picked.add(id);
    sel = id;
    const at = id && wall ? wall.prints.findIndex((p) => p.slot === id) : -1;
    anchor = at >= 0 ? at : null;
  }
  /** One wall at a time (with tabs) in place of the room's strip. */
  let oneWall = $state(readFlag("walls-one-wall"));
  let roomButton = $state<HTMLButtonElement>();
  let framesButton = $state<HTMLButtonElement>();
  let helpButton = $state<HTMLButtonElement>();
  let hangOpen = $state(false);
  let listButton = $state<HTMLButtonElement>();
  let listDialog = $state<HTMLDialogElement>();
  let listOpen = $state(false);

  async function reviewPrints() {
    hangOpen = framesOpen = false;
    listOpen = true;
    await tick();
    listDialog?.showModal();
  }
  let framesPanel = $state<FramesPanel>();
  let framesOpen = $state(false);
  /** Frames ▾ opened on a new frame for these prints. */
  let framesStart = $state<{ assign: SlotId[] } | null>(null);
  /** Prints marked where a frame of another shape fits or crops their photo. */
  let fitMarks = $state(readFlag("walls-fit-marks"));
  /** The wall's measurements drawn: its size, the hang's rules, the picked print's. */
  let dimsOn = $state(readFlag("walls-dims"));
  /** The picked prints' framing card (Adjust). */
  let adjustOpen = $state(false);
  /** The wall's settings, over the wall. */
  let helpOpen = $state(false);
  let wallOpen = $state(false);
  let wallOpener: HTMLButtonElement | null = null;
  /** The user's library of frames (read once a tab opens). */
  let library = $state<FrameLibrary | null>(null);
  type MenuOf = "changes" | "out" | "unplaced" | "view" | "layout" | "frame" | "print";
  let menu = $state.raw<{ x: number; y: number; what: MenuOf; byKey?: boolean } | null>(null);
  /** The wall has the keys again: what had them is going, and with the focus on nothing
   *  they would be the photo grid's (a Ctrl+Z, a Delete). */
  const toWall = () => wallEl?.focus({ preventScroll: true });
  function closeMenu() {
    menu = null;
    toWall();
  }
  /** A menu item's click: the menu goes, and `run` is done. */
  const item = (run: () => void) => () => {
    closeMenu();
    run();
  };

  let edoc = $derived(layout ? (layout.version === docVersion ? doc : ownDoc?.version === layout.version ? ownDoc.doc : null) : null);
  let slots = $derived(new Map<SlotId, Slot>((edoc?.sequence.sections ?? []).flatMap((s) => s.slots.map((x) => [x.id, x] as const))));
  let titles = $derived(new Map((edoc?.sequence.sections ?? []).map((s, i) => [s.id, chapterName(s.title, i)])));
  let storyAt = $derived(new Map((edoc?.sequence.sections ?? []).flatMap((s) => s.slots).map((x, i) => [x.id, i + 1] as const)));
  let keptNames = $derived(new Map((edoc?.pool ?? []).map((e) => [e.photo.key, e.photo.name])));
  const nameOf = (key: string) => keptNames.get(key) ?? key;
  const slotLabel = (id: SlotId) => {
    const s = slots.get(id);
    return s ? `${storyAt.get(id)}. ${slotName(s, nameOf)}` : "a slot";
  };
  let readOnly = $derived(!!layout?.view.read_only);
  let leftOut = $derived((layout?.changes ?? []).flatMap((c) => (c.type === "left_out" ? [c.slot] : [])));
  let changes = $derived(layout?.changes ?? []);
  let wallsDoc = $derived(layout?.view.doc.layout.type === "walls" ? layout.view.doc.layout : null);
  let showFrames = $derived<ShowFrame[]>(wallsDoc?.frames ?? []);
  let ownPrints = $derived(wallsDoc?.prints ?? {});
  let frameById = $derived(new Map(showFrames.map((f) => [f.frame.id, f.frame] as const)));
  const frameName = (id: FrameTypeId) => frameById.get(id)?.name ?? "a frame";
  /** How many prints hang in each of the show's frames. */
  let uses = $derived.by(() => {
    const n = new Map<FrameTypeId, number>();
    for (const p of hung?.walls.flatMap((w) => w.prints) ?? []) n.set(p.frame_id, (n.get(p.frame_id) ?? 0) + 1);
    return n;
  });
  /** The breaks of its own, by the slot they come after. */
  let breaksAfter = $derived.by(() => {
    const out = new Map<SlotId, InsertId>();
    for (const i of wallsDoc?.inserts ?? []) {
      if (i.kind === "break") out.set(i.anchor, i.id);
    }
    return out;
  });
  $effect(() => {
    canUndo = !!layout?.view.can_undo && !readOnly;
    canRedo = !!layout?.view.can_redo && !readOnly;
  });

  // The walls: hung when the tab opens, on the wall shown last; again when the story or the
  // version laid out changes, or the library does (photos' shapes).
  curId = untrack(() => lastWall.get(info.id) ?? null);
  layout = null;
  let seenLaysOut = untrack(() => info.lays_out);
  onMount(() => {
    // The library after the walls: it is not needed to draw them.
    void relayout().then(() => api.libraryGet()).then(
      (lib) => {
        library = lib;
        if (lib.problem) onerror(lib.problem);
      },
      (e) => fail(e),
    );
  });
  $effect(() => {
    const v = info.lays_out;
    if (v === seenLaysOut) return;
    seenLaysOut = v;
    untrack(() => relayout());
  });
  let reading = 0;
  let laying: Promise<void> = Promise.resolve();
  function relayout(): Promise<void> {
    return (laying = readLayout());
  }
  async function readLayout() {
    const id = edition;
    if (!id) return;
    const n = ++reading;
    try {
      const next = await api.projectEditionLayout(id);
      if (n !== reading || edition !== id) return;
      if (next.version !== docVersion && ownDoc?.version !== next.version) {
        ownDoc = { version: next.version, doc: (await api.projectDoc(next.version)).doc };
        if (n !== reading) return;
      }
      const ws = next.walls?.walls ?? [];
      const at = curId ? ws.findIndex((w) => w.id === curId) : -1;
      const shown = ws[at >= 0 ? at : Math.min(curAt, ws.length - 1)];
      await readPhotos(keysOf(shown ? [shown] : []));
      if (n !== reading) return;
      layout = next;
      if (!curId && shown) curId = shown.id;
      void readPhotos(keysOf(ws));
    } catch (e) {
      fail(e);
    }
  }
  const keysOf = (ws: readonly LaidWall[]) => [...new Set(ws.flatMap((w) => w.prints.flatMap((p) => (p.key ? [p.key] : []))))];
  async function readPhotos(keys: string[], all = false) {
    const want = keys.filter((k) => all || !photos.has(k));
    if (!want.length) return;
    try {
      const read = await api.projectBookPhotos(want);
      const next = new Map(photos);
      for (const p of read) next.set(p.key, p);
      photos = next;
    } catch (e) {
      fail(e);
    }
  }
  let seenDoc = untrack(() => doc);
  $effect(() => {
    const d = doc;
    if (d === seenDoc) return;
    seenDoc = d;
    ownDoc = null;
    untrack(() => relayout());
  });
  let seenLib = untrack(() => libVersion);
  $effect(() => {
    const v = libVersion;
    if (v === seenLib) return;
    seenLib = v;
    untrack(async () => {
      await readPhotos([...photos.keys()], true);
      await relayout();
    });
  });

  // Changes: one at a time, in order; the walls are read again after each.
  let chain: Promise<unknown> = Promise.resolve();
  function act(actions: WallsAction[], label: string, done?: (before: LaidWall | null) => string | void, on: string | null = edition): Promise<boolean> {
    flushNudge();
    const id = on;
    if (!id || id !== edition || readOnly || !actions.length) return Promise.resolve(false);
    const before = wall;
    const made = chain.then(async () => {
      try {
        const was = layout?.view.rev;
        const view = await api.projectEditionAct(id, actions, label);
        await relayout();
        if (view.rev !== was) onchanged?.(false);
        const used = hang && frameUsed(actions, hang.frame);
        if (used) {
          lastFrames.set(id, used);
          lastFrame = used;
        }
        const text = done?.(before);
        if (text) say(text);
        return true;
      } catch (e) {
        fail(e);
        await relayout();
        return false;
      }
    });
    chain = made;
    return made;
  }
  /** The frame this show's prints were given last. */
  let lastFrame = $state<FrameTypeId | undefined>(untrack(() => lastFrames.get(info.id)));
  const pinNote = (before: LaidWall | null) => (before && !before.pinned ? "; the wall is pinned now" : "");

  export function undo(): Promise<boolean> {
    return step(api.projectEditionUndo, "Undone", "Nothing to undo on these walls");
  }
  export function redo(): Promise<boolean> {
    return step(api.projectEditionRedo, "Redone", "Nothing to redo on these walls");
  }
  function step(call: (id: string) => Promise<api.EditionView>, did: string, none: string): Promise<boolean> {
    const id = edition;
    if (!id || readOnly) return Promise.resolve(false);
    flushNudge();
    cancelDrag();
    const made = chain.then(async () => {
      if (edition !== id) return false;
      try {
        const was = layout?.view.rev;
        const view = await call(id);
        await relayout();
        say(view.rev === was ? none : did);
        if (view.rev === was) return false;
        onchanged?.(true);
        return true;
      } catch (e) {
        fail(e);
        return false;
      }
    });
    chain = made;
    return made;
  }
  /** Sends a nudge still waiting; resolves once the walls have every change made so far. */
  export function settle(): Promise<unknown> {
    flushNudge();
    return chain;
  }
  export async function laidOut(): Promise<void> {
    await tick();
    await chain;
    await laying;
  }

  // The tab's ways in (the story strip's changes of these walls only, its tile menu).
  /** Makes `actions` on the walls, one revision called `label`; `text`, said once done. */
  export function perform(actions: WallsAction[], label: string, text?: string): Promise<boolean> {
    return act(actions, label, () => text);
  }
  /** Shows the wall holding the slot `id`, its print picked; false when no wall has it. */
  export function show(id: SlotId): boolean {
    const at = walls.findIndex((w) => w.prints.some((p) => p.slot === id));
    if (at < 0) return false;
    go(at);
    pickOnly(id);
    return true;
  }
  /** Shows the wall a break of its own starts (the one after its slot's). */
  export function showInsert(id: InsertId): boolean {
    const b = wallsDoc?.inserts?.find((i) => i.id === id);
    if (!b) return false;
    const at = walls.findIndex((w) => w.prints.some((p) => p.slot === b.anchor));
    if (at < 0) return false;
    go(Math.min(walls.length - 1, at + (b.place === "after" ? 1 : 0)));
    return true;
  }
  export function removeBreaks(ids: InsertId[]) {
    void act(ids.map((insert) => ({ action: "remove_break" as const, insert })), "Remove break", () => (ids.length === 1 ? "Break removed: the walls run on" : `${ids.length} breaks removed`));
  }
  export function leaveOut(ids: SlotId[]) {
    if (!ids.length) return;
    if (sel && ids.includes(sel)) pickOnly(null);
    for (const id of ids) picked.delete(id);
    void act([{ action: "leave_out", slots: ids }], "Leave out", () => `${plural(ids.length, "slot")} left out of these walls; the story keeps ${ids.length === 1 ? "it" : "them"}`);
  }
  export function bringBack(ids: SlotId[]) {
    if (!ids.length) return;
    void act([{ action: "bring_back", slots: ids }], "Restore", () => `${plural(ids.length, "slot")} back on the walls`);
  }
  export function followStory(cs: StoryChange[]) {
    if (readOnly || !cs.length) return;
    void act(cs.map((change) => ({ action: "follow_story" as const, change })), "Follow story", () =>
      cs.length === 1 ? "The walls follow the story there again" : `${plural(cs.length, "change")} dropped: the walls follow the story`,
    );
  }
  export function applyToStory(c: StoryChange) {
    const id = edition;
    if (!id || readOnly || !appliesToStory(c)) return;
    flushNudge();
    const what = changeText(c, slotLabel, (s: SectionId) => titles.get(s) ?? "");
    chain = chain.then(async () => {
      if (edition !== id) return;
      try {
        await api.projectEditionApplyToStory(id, c, "Apply to story");
        ownDoc = null;
        onstory?.();
        await relayout();
        onchanged?.(false, true);
        say(`${what}: in the story now, so in every book and exhibition that follows it (Ctrl+Z in the Story tab undoes it there)`);
      } catch (e) {
        fail(e);
        await relayout();
      }
    });
  }

  onDestroy(() => {
    dropWords.hide();
    flushNudge();
    cancelDrag();
    if (curId) lastWall.set(info.id, curId);
  });

  // Walls.
  function go(to: number) {
    if (!walls.length) return;
    flushNudge();
    const at = Math.max(0, Math.min(walls.length - 1, to));
    // What is picked is on the wall shown: another wall picks nothing.
    if (walls[at].id !== wall?.id) pickOnly(null);
    curAt = at;
    curId = walls[at].id;
  }
  function setOneWall(on: boolean) {
    oneWall = on;
    keepFlag("walls-one-wall", on);
  }
  function closeHelp() {
    helpOpen = false;
    if (helpButton?.isConnected) helpButton.focus({ preventScroll: true });
    else toWall();
  }

  // The wall drawn big: as large as the stage allows, to scale.
  let stageW = $state(0);
  let stageH = $state(0);
  /** Room round the wall for the measurements drawn outside it, px. */
  const DIMS_PX = 30;
  /** Room the Adjust card takes at the stage's right, px. */
  const ADJUST_PX = 336;
  /** Multiplier over the wall's fitted size in the stage. */
  let wallZoom = $state(1);
  function zoomWall(next: number) {
    wallZoom = Math.max(1, Math.min(3, Math.round(next * 100) / 100));
  }
  const zoomWallStep = (by: -1 | 1) => zoomWall(wallZoom + by * 0.25);
  let scale = $derived(
    wall ? Math.max(0.02, Math.min((stageW - 48 - (dimsOn ? 2 * DIMS_PX : 0) - (adjustOpen && chosen.length ? ADJUST_PX : 0)) / wall.width_mm, (stageH - 40 - (dimsOn ? 2 * DIMS_PX : 0)) / wall.height_mm)) * wallZoom : 0.1,
  );
  function zoomWheel(e: WheelEvent) {
    if (!e.ctrlKey) return;
    e.preventDefault();
    e.stopPropagation();
    const delta = e.deltaY * (e.deltaMode === WheelEvent.DOM_DELTA_LINE ? 16 : e.deltaMode === WheelEvent.DOM_DELTA_PAGE ? 800 : 1);
    zoomWall(wallZoom * Math.exp(-delta * 0.0006));
  }
  const px = (mm: number) => mm * scale;
  let wallEl = $state<HTMLElement>();
  let stageEl = $state<HTMLDivElement>();
  let pan: { pointer: number; x: number; y: number; left: number; top: number } | null = null;
  let panning = $state(false);
  function startPan(e: PointerEvent) {
    if (wallZoom <= 1 || (e.button !== 0 && e.button !== 1)) return;
    const target = e.target as Element;
    if (target.closest(".print, .wall-pop, [aria-label='Adjust framing']") || (target !== e.currentTarget && !target.closest(".wall"))) return;
    const stage = e.currentTarget as HTMLDivElement;
    pan = { pointer: e.pointerId, x: e.clientX, y: e.clientY, left: stage.scrollLeft, top: stage.scrollTop };
    panning = false;
    stage.setPointerCapture(e.pointerId);
    e.preventDefault();
  }
  function movePan(e: PointerEvent) {
    if (!pan || pan.pointer !== e.pointerId || !stageEl) return;
    const dx = e.clientX - pan.x;
    const dy = e.clientY - pan.y;
    if (Math.abs(dx) + Math.abs(dy) > 3) panning = true;
    if (!panning) return;
    stageEl.scrollLeft = pan.left - dx;
    stageEl.scrollTop = pan.top - dy;
    e.preventDefault();
  }
  function endPan(e: PointerEvent) {
    if (!pan || pan.pointer !== e.pointerId) return;
    pan = null;
    panning = false;
    if (stageEl?.hasPointerCapture(e.pointerId)) stageEl.releasePointerCapture(e.pointerId);
  }
  // The room's strip: every wall at one scale, as high as it allows.
  let roomW = $state(0);
  let roomScale = $derived.by(() => {
    if (!walls.length) return 0.01;
    const high = Math.max(...walls.map((w) => w.height_mm));
    const wide = walls.reduce((n, w) => n + w.width_mm, 0);
    return Math.min(64 / high, Math.max(0.001, (roomW - 16 - 10 * walls.length - 60) / wide));
  });

  // A print being dragged: drawn where it goes until let go, then sent once.
  let live = $state.raw<{ slot: SlotId; rect: MmRect } | null>(null);
  /** A print's place sent and not read back yet (or nudged by keys, not sent yet). */
  let held = $state.raw<{ slot: SlotId; offset: [number, number]; rect: MmRect } | null>(null);
  let guides = $state.raw<WallGuide[]>([]);
  let swapTo = $state<SlotId | null>(null);
  const frameOf = (p: LaidPrint): MmRect => (live?.slot === p.slot ? live.rect : held?.slot === p.slot ? held.rect : p.frame);
  /** How far the print is drawn from where the layout put it (a drag, a nudge). */
  const shift = (p: LaidPrint) => {
    const f = frameOf(p);
    return { dx: f.x - p.frame.x, dy: f.y - p.frame.y };
  };
  type Drag =
    | { kind: "move"; p: LaidPrint; wall: LaidWall; start: MmRect; x0: number; y0: number; on: boolean; offset: [number, number] }
    | { kind: "swap"; p: LaidPrint; wall: LaidWall; x0: number; y0: number; on: boolean };
  let drag: Drag | null = null;
  let raf = 0;
  let pending: (() => void) | null = null;
  function paint(fn: () => void) {
    pending = fn;
    raf ||= requestAnimationFrame(() => {
      raf = 0;
      const run = pending;
      pending = null;
      run?.();
    });
  }
  let pid = -1;
  function down(e: PointerEvent) {
    if (e.button !== 0 || !wall || !wallEl) return;
    flushNudge();
    wallEl.focus({ preventScroll: true });
    const t = (e.target as HTMLElement).closest<HTMLElement>("[data-slot]");
    const p = t ? wall.prints.find((x) => x.slot === t.dataset.slot) : undefined;
    if (!p) {
      pickOnly(null);
      return;
    }
    // Ctrl+click adds a print to those picked (or takes it off), Shift+click the prints
    // between: no drag.
    const add = (e.ctrlKey || e.metaKey) && !e.altKey;
    if (add || (e.shiftKey && !e.altKey)) {
      const ps = wall.prints;
      const i = ps.indexOf(p);
      anchor = pickAt(picked, anchor, i, (k) => ps[k]?.slot, { add, range: e.shiftKey }, sel ?? undefined);
      sel = picked.has(p.slot) ? p.slot : ([...picked].at(-1) ?? null);
      if (sel) onslot?.(sel);
      e.preventDefault();
      return;
    }
    pickOnly(p.slot);
    onslot?.(p.slot);
    if (readOnly) return;
    drag = e.altKey
      ? { kind: "swap", p, wall, x0: e.clientX, y0: e.clientY, on: false }
      : { kind: "move", p, wall, start: frameOf(p), x0: e.clientX, y0: e.clientY, on: false, offset: p.offset };
    e.preventDefault();
    pid = e.pointerId;
    wallEl.setPointerCapture(e.pointerId);
  }
  function cancelDrag(): boolean {
    const d = drag;
    drag = null;
    if (!d) return false;
    if (pid >= 0 && wallEl?.hasPointerCapture?.(pid)) wallEl.releasePointerCapture(pid);
    cancelAnimationFrame(raf);
    raf = 0;
    pending = null;
    live = null;
    guides = [];
    swapTo = null;
    return d.on;
  }
  function moveTo(e: PointerEvent) {
    const d = drag;
    if (!d) return;
    const [dx, dy] = [e.clientX - d.x0, e.clientY - d.y0];
    if (!d.on && Math.hypot(dx, dy) < 3) return;
    d.on = true;
    if (d.kind === "move" && hang) {
      const line = d.wall.height_mm - hang.centre_mm;
      // Worked out once a frame, however often the pointer moves.
      paint(() => {
        const others = d.wall.prints.filter((x) => x.slot !== d.p.slot).map(frameOf);
        const got = movedPrint(d.wall, d.p.base, d.start, dx / scale, dy / scale, others, line, SNAP_PX / scale);
        d.offset = got.offset;
        live = { slot: d.p.slot, rect: got.rect };
        guides = got.guides;
      });
    } else if (d.kind === "swap" && wallEl) {
      const r = wallEl.getBoundingClientRect();
      const [x, y] = [(e.clientX - r.left) / scale, (e.clientY - r.top) / scale];
      const t = d.wall.prints.find((p) => p.slot !== d.p.slot && x >= p.frame.x && x <= p.frame.x + p.frame.w && y >= p.frame.y && y <= p.frame.y + p.frame.h);
      swapTo = t?.slot ?? null;
    }
  }
  function up(e: PointerEvent) {
    const d = drag;
    drag = null;
    if (!d) return;
    wallEl?.releasePointerCapture?.(e.pointerId);
    cancelAnimationFrame(raf);
    raf = 0;
    pending?.();
    pending = null;
    guides = [];
    if (!d.on) {
      live = null;
      swapTo = null;
      return;
    }
    if (d.kind === "move") {
      const rect = live?.slot === d.p.slot ? live.rect : null;
      live = null;
      if (!rect) return;
      const offset = d.offset;
      held = { slot: d.p.slot, offset, rect };
      void act([{ action: "move_print", wall: d.wall.id, slot: d.p.slot, offset }], "Move print", (before) => `Moved print ${d.p.number}${pinNote(before)}`).then(() => {
        if (held?.slot === d.p.slot && held.rect === rect) held = null;
      });
    } else {
      const to = swapTo;
      swapTo = null;
      if (to) swap(d.p.slot, to);
    }
  }
  function swap(a: SlotId, b: SlotId) {
    void act([{ action: "swap_prints", a, b }], "Trade places", () => "Traded places: the walls are pinned, and the order is these walls' own");
  }

  // Nudges: the arrows move the picked print (1 cm, Shift 5 cm), sent once they stop.
  let nudgeTimer = 0;
  let nudging: { wall: WallId; slot: SlotId; offset: [number, number]; pinned: boolean; number: number } | null = null;
  function flushNudge() {
    clearTimeout(nudgeTimer);
    const n = nudging;
    nudging = null;
    if (!n) return;
    const rect = held?.slot === n.slot ? held.rect : null;
    void act([{ action: "move_print", wall: n.wall, slot: n.slot, offset: n.offset }], "Move print", () => `Moved print ${n.number}${n.pinned ? "" : "; the wall is pinned now"}`).then(() => {
      if (held?.slot === n.slot && held.rect === rect) held = null;
    });
  }
  function nudge(p: LaidPrint, w: LaidWall, dx: number, dy: number) {
    const base = nudging?.slot === p.slot ? nudging.offset : held?.slot === p.slot ? held.offset : p.offset;
    const offset: [number, number] = [base[0] + dx, base[1] + dy];
    const rect = { ...p.base, x: p.base.x + offset[0], y: p.base.y + offset[1] };
    held = { slot: p.slot, offset, rect };
    nudging = { wall: w.id, slot: p.slot, offset, pinned: nudging?.pinned ?? w.pinned, number: p.number };
    clearTimeout(nudgeTimer);
    nudgeTimer = window.setTimeout(flushNudge, 450);
  }

  // Photos from the pool dropped on the wall shown: into the story by the print nearest the
  // pointer (before it on its left, after it on its right), or by the prints of the walls
  // around for an empty one. Marked while dragging, sent once dropped.
  let dropMark = $state.raw<{ slot: SlotId | null; place: Place } | null>(null);
  const dropWords = dropHint();
  function dropAt(e: DragEvent): WallDrop | null {
    const w = wall;
    if (!w || !wallEl) return null;
    const at = (anchor: SlotId | null, place: Place): WallDrop => ({ wall: w.id, name: w.name, pinned: w.pinned, anchor, place });
    if (!w.prints.length) {
      const before = walls.slice(0, cur).flatMap((x) => x.prints).at(-1);
      if (before) return at(before.slot, "after");
      const after = walls.slice(cur + 1).flatMap((x) => x.prints)[0];
      return at(after?.slot ?? null, after ? "before" : "after");
    }
    const r = wallEl.getBoundingClientRect();
    const [x, y] = [(e.clientX - r.left) / scale, (e.clientY - r.top) / scale];
    let best = w.prints[0];
    let far = Infinity;
    for (const p of w.prints) {
      const d = Math.hypot(p.frame.x + p.frame.w / 2 - x, p.frame.y + p.frame.h / 2 - y);
      if (d < far) [best, far] = [p, d];
    }
    return at(best.slot, x < best.frame.x + best.frame.w / 2 ? "before" : "after");
  }
  function dragOver(e: DragEvent) {
    const what = dragged?.();
    if (!what || what.type !== "photos" || readOnly || !onadd) return;
    const d = dropAt(e);
    if (!d) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "copy";
    const onWall = d.anchor && wall?.prints.some((p) => p.slot === d.anchor) ? d.anchor : null;
    if (dropMark?.slot !== onWall || dropMark?.place !== d.place) dropMark = { slot: onWall, place: d.place };
    const p = onWall ? wall?.prints.find((x) => x.slot === onWall) : undefined;
    const n = what.keys.length;
    dropWords.show(
      `Add ${n === 1 ? "the photo" : `${n} photos`} to the story${p ? ` ${d.place} print ${p.number}` : ""}${d.pinned ? `; ${d.name} keeps ${n === 1 ? "it" : "them"}` : ""}`,
      e.clientX,
      e.clientY,
      false,
    );
  }
  function dragLeave(e: DragEvent) {
    if ((e.currentTarget as Element).contains(e.relatedTarget as Node | null)) return;
    dropMark = null;
    dropWords.hide();
  }
  function dropped(e: DragEvent) {
    const what = dragged?.();
    const marked = dropMark;
    dropMark = null;
    dropWords.hide();
    if (!what || what.type !== "photos" || !marked || readOnly || !onadd) return;
    e.preventDefault();
    const d = dropAt(e);
    if (d) onadd(what.keys, d);
  }

  /** The keys of the walls: true when one was taken. */
  export function key(e: KeyboardEvent): boolean {
    if (drag && e.key === "Escape") {
      cancelDrag();
      say("Drag cancelled");
      return true;
    }
    // The innermost editor or menu handles Escape before the surrounding workspace.
    if (e.key === "Escape" && !menu) {
      if (framesOpen && framesPanel?.cancelEdit()) return true;
      if (helpOpen) closeHelp();
      else if (wallOpen) closeWall();
      else if (adjusting) { adjustOpen = false; toWall(); }
      else if (framesOpen) { framesOpen = false; framesButton?.focus(); }
      else if (hangOpen) { hangOpen = false; roomButton?.focus(); }
      else if (sel || picked.size) pickOnly(null);
      else return false;
      return true;
    }
    // Keys typed in a field (a size, the layout's list) are the field's.
    if (typingIn(e)) return false;
    // A menu open: Esc closes it, the browser's keys work its items, and no other key acts
    // under it.
    if (menu) {
      if (e.key === "Escape") closeMenu();
      return !["Enter", " ", "Tab"].includes(e.key);
    }
    const arrow = e.key.startsWith("Arrow");
    if (selPrint && wall && !readOnly && arrow && (e.altKey || e.ctrlKey || e.metaKey) && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
      const p = selPrint;
      void act([{ action: "step", slot: p.slot, by: e.key === "ArrowLeft" ? -1 : 1 }], "Move in the order", () => `Print ${p.number} moved one place ${e.key === "ArrowLeft" ? "back" : "on"}; the walls are pinned`);
      return true;
    }
    if (selPrint && wall && !readOnly && arrow && !e.altKey && !e.ctrlKey && !e.metaKey) {
      const d = e.shiftKey ? 50 : GRID_MM;
      const [dx, dy] = e.key === "ArrowLeft" ? [-d, 0] : e.key === "ArrowRight" ? [d, 0] : e.key === "ArrowUp" ? [0, -d] : [0, d];
      nudge(selPrint, wall, dx, dy);
      return true;
    }
    if (!selPrint && (e.key === "ArrowLeft" || e.key === "ArrowRight") && !e.altKey && !e.ctrlKey) {
      go(cur + (e.key === "ArrowLeft" ? -1 : 1));
      return true;
    }
    if (e.key === "PageUp" || e.key === "PageDown") {
      go(cur + (e.key === "PageUp" ? -1 : 1));
      return true;
    }
    if (e.key === "Home" || e.key === "End") {
      go(e.key === "Home" ? 0 : walls.length - 1);
      return true;
    }
    if ((e.key === "Delete" || e.key === "Backspace") && chosen.length && !readOnly) {
      leaveOut(chosen.map((p) => p.slot));
      return true;
    }
    if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "a" && wall?.prints.length) {
      pickAll();
      return true;
    }
    return false;
  }

  /** Every print of the wall shown, picked. */
  function pickAll() {
    if (!wall?.prints.length) return;
    picked.clear();
    for (const p of wall.prints) picked.add(p.slot);
    sel ??= wall.prints[0].slot;
    anchor = 0;
    say(`${plural(picked.size, "print")} of ${wall.name} picked: the print bar frames them all`);
  }

  // The wall's own settings, and the room's walls.
  function setWall(change: WallChange) {
    const w = wall;
    if (!w || readOnly) return;
    const { name = w.name, width_mm = w.width_mm, height_mm = w.height_mm, ...of } = change;
    const arrange = { ...w.arrange, ...of };
    if (name === w.name && width_mm === w.width_mm && height_mm === w.height_mm && JSON.stringify(arrange) === JSON.stringify(w.arrange)) return;
    void act([{ action: "set_wall", wall: w.id, name, width_mm, height_mm, arrange }], "Wall", () =>
      `${name}: ${cm(width_mm)} × ${cm(height_mm)} cm, ${kindText(arrange.kind).toLowerCase()}${w.pinned ? `; pinned, it keeps its ${plural(w.prints.length, "print")} (Reset wall lets the story fill it)` : ""}`,
    );
  }
  /** Closes the wall's settings, once what was being typed is taken (a field left sets it). */
  function closeWall() {
    if (document.activeElement?.closest(".wall-pop")) (wallOpener?.isConnected ? wallOpener : wallEl)?.focus({ preventScroll: true });
    wallOpen = false;
  }
  function toggleWall(e: MouseEvent) {
    if (wallOpen) wallOpen = false;
    else {
      wallOpener = e.currentTarget as HTMLButtonElement;
      wallOpen = true;
    }
  }
  const enter = (e: KeyboardEvent) => {
    if (e.key === "Escape") return;
    if (e.key === "Enter") (e.currentTarget as HTMLElement).blur();
    e.stopPropagation();
  };
  function addWall(at: number) {
    const before = walls[at]?.id ?? null;
    const name = `Wall ${walls.length + 1}`;
    const like = $state.snapshot(settings.newWall);
    const previous = walls;
    void act([{ action: "add_wall", before, name, like }], "Add wall", () => {
      const moved = reassignedPrints(previous, walls);
      const summary = moved.length ? ` · ${moved.length <= 5 ? (moved.length === 1 ? "Moved print " : "Moved prints ") + moved.join(", ") : plural(moved.length, "print") + " moved"}` : "";
      return `${name} added at position ${at + 1}${summary} · Ctrl+Z to undo`;
    }).then((ok) => {
      if (ok) go(at);
    });
  }
  function moveWall(by: -1 | 1) {
    const w = wall;
    if (!w) return;
    const to = cur + by;
    if (to < 0 || to >= walls.length) return;
    const before = by < 0 ? walls[to].id : (walls[to + 1]?.id ?? null);
    void act([{ action: "move_wall", wall: w.id, before }], "Move wall", () => `${w.name} moved ${by < 0 ? "back" : "on"} in the room`);
  }
  function removeWall() {
    const w = wall;
    if (!w) return;
    if (walls.length < 2) return void say("An exhibition keeps a wall at least");
    void act([{ action: "remove_wall", wall: w.id }], "Remove wall", () => `${w.name} removed: its prints flow onto the walls after it`);
  }
  function resetWall(w: LaidWall | null = wall) {
    if (!w?.pinned) return;
    void act([{ action: "reset_wall", wall: w.id }], "Reset wall", () => `${w.name} follows the story again`);
  }

  // The frame prints hang in, and how it takes a photo of another shape.
  const whoChosen = (ps: LaidPrint[]) => (ps.length === 1 ? `Print ${ps[0].number}` : plural(ps.length, "print"));
  function setFrame(frame: FrameTypeId, ps: LaidPrint[] = chosen) {
    if (!hang || !ps.length) return;
    const own = frame === hang.frame ? null : frame;
    void act([{ action: "set_print_frame", slots: ps.map((p) => p.slot), frame: own }], "Print frame", () =>
      own ? `${whoChosen(ps)} in “${frameName(own)}”` : `${whoChosen(ps)} in the show's frame again`,
    );
  }
  /** A library frame for the chosen prints (`slots`), or as the show's (null): copied into
   *  the show first, unless it has a copy. One step to undo. */
  function useLibrary(f: FrameType, slots: SlotId[] | null) {
    if (!hang) return;
    const { id, add } = copyOf(f, showFrames, newId());
    const use: WallsAction = slots
      ? { action: "set_print_frame", slots, frame: id === hang.frame ? null : id }
      : { action: "set_hang", hang: { ...hang, frame: id } };
    return act([...add, use], "Frame from library", () =>
      `${slots ? `${slots.length === 1 ? "The print hangs" : `${plural(slots.length, "print")} hang`} in` : "The show's frame is"} “${f.name}”${add.length ? " (copied into the show)" : ""}`,
    );
  }
  /** The frame every print chosen hangs in (undefined: they differ). */
  let chosenFrame = $derived.by<FrameTypeId | undefined>(() => {
    const ids = new Set(chosen.map((p) => p.frame_id));
    return ids.size === 1 ? [...ids][0] : undefined;
  });
  /** A part of the picked prints' frame made their own (or their frame's again). */
  function setOwn(own: PrintOwn): Promise<boolean> {
    const ps = chosen;
    // A field left because the pick went: nothing to change.
    if (!ps.length) return Promise.resolve(false);
    const value =
      own.value == null
        ? null
        : own.part === "mat" || own.part === "face"
          ? `${cm(own.value)} cm`
          : own.part === "fit"
            ? own.value === "fill" ? "fills (cropped)" : "fits"
            : own.value.type === "long_edge" ? `long edge ${cm(own.value.long_mm)} cm` : own.value.type === "exact" ? `${cm(own.value.w_mm)} × ${cm(own.value.h_mm)} cm` : "";
    return act([{ action: "set_print_own", slots: ps.map((p) => p.slot), own }], "Print framing", () =>
      value == null ? `${whoChosen(ps)}: the ${own.part} of ${ps.length === 1 ? "its frame" : "their frames"} again` : `${whoChosen(ps)}: ${own.part} ${value} (${ps.length === 1 ? "its" : "their"} own)`,
    );
  }
  function resetOwn() {
    const ps = chosen;
    void act([{ action: "reset_print_own", slots: ps.map((p) => p.slot) }], "Print framing", () => `${whoChosen(ps)} framed as ${ps.length === 1 ? "its frame is" : "their frames are"} again`);
  }
  async function saveAsFrame(frame: FrameType, toLibrary: boolean) {
    const ps = chosen;
    const id = newId();
    let from: string | null = null;
    if (toLibrary) {
      try {
        from = newId();
        library = await api.librarySaveFrame({ ...frame, id: from });
      } catch (e) {
        return fail(e);
      }
    }
    await act([{ action: "save_as_frame", slots: ps.map((p) => p.slot), frame: { frame: { ...frame, id }, from } }], "Save as frame", () =>
      `“${frame.name}” is the show's${toLibrary ? " and the library's" : ""}: ${whoChosen(ps)} ${ps.length === 1 ? "hangs" : "hang"} in it`,
    );
  }
  /** The picked prints as the Adjust card takes them: their frame, what of it is theirs. */
  let framingOf = $derived(
    chosen.flatMap((p) => {
      const frame = frameById.get(p.frame_id);
      return frame ? [{ number: p.number, frame, own: ownPrints[p.slot] ?? {} }] : [];
    }),
  );
  let adjusting = $derived(adjustOpen && framingOf.length > 0);
  let ownCount = $derived(chosen.filter((p) => p.own.length).length);
  function setDims(on: boolean) {
    dimsOn = on;
    keepFlag("walls-dims", on);
  }
  function openFrames(start: { assign: SlotId[] } | null = null) {
    hangOpen = false;
    framesStart = start;
    framesOpen = true;
  }
  let frames = $derived(frameMenu(showFrames, library?.frames ?? [], lastFrame));
  /** A right-click on the wall, or its menu key: a print's menu. One of several picked keeps
   *  them all, another is picked alone. */
  function printMenu(e: MouseEvent) {
    e.preventDefault();
    cancelDrag();
    const byKey = e.button !== 2;
    const slot = byKey ? chosen[0]?.slot : (e.target as Element).closest<HTMLElement>("[data-slot]")?.dataset.slot;
    if (!slot) return;
    if (!chosen.some((p) => p.slot === slot)) {
      pickOnly(slot);
      onslot?.(slot);
    }
    const r = byKey ? wallEl?.querySelector(`[data-slot="${slot}"]`)?.getBoundingClientRect() : null;
    menu = { x: r ? r.left + 12 : e.clientX, y: r ? r.top + 12 : e.clientY, what: "print", byKey };
  }
  function setFitMarks(on: boolean) {
    fitMarks = on;
    keepFlag("walls-fit-marks", on);
  }
  function resetPrint() {
    const p = selPrint;
    const w = wall;
    if (!p || !w || (p.offset[0] === 0 && p.offset[1] === 0)) return;
    void act([{ action: "reset_print", wall: w.id, slot: p.slot }], "Reset print", () => `Print ${p.number} back where the wall puts it`);
  }
  function breakAfter(p: LaidPrint) {
    const own = breaksAfter.get(p.slot);
    if (own) removeBreaks([own]);
    else void act([{ action: "break_after", slot: p.slot }], "Break", () => "Break: the next print starts a new wall, on these walls only");
  }

  // How the show is hung: the wall's requirements, and which of its frames is the show's.
  // `frame`: one of the show's frames, or `lib:` and a library frame (copied in on Apply).
  let hangForm = $state<{ centre: string; side: string; top: string; floor: string; start: WallStart; frame: string } | null>(null);
  function openHang() {
    framesOpen = false;
    if (hangOpen) return void (hangOpen = false);
    if (!hang) return;
    hangForm = {
      centre: cm(hang.centre_mm),
      side: cm(hang.side_mm),
      top: cm(hang.top_mm),
      floor: cm(hang.floor_mm),
      start: hang.chapter_start,
      frame: hang.frame,
    };
    hangOpen = true;
  }
  async function applyHang() {
    const f = hangForm;
    if (!f || readOnly || !hang) return;
    const v = { centre: parseCm0(f.centre), side: parseCm0(f.side), top: parseCm0(f.top), floor: parseCm0(f.floor) };
    if (Object.values(v).some((x) => x == null)) return void say("The hang's sizes are in cm");
    const lib = f.frame.startsWith("lib:") ? library?.frames.find((x) => x.id === f.frame.slice(4)) : undefined;
    const { id: frame, add } = lib ? copyOf(lib, showFrames, newId()) : { id: f.frame, add: [] };
    const next: Hang = { centre_mm: v.centre!, side_mm: v.side!, top_mm: v.top!, floor_mm: v.floor!, chapter_start: f.start, frame };
    const name = lib?.name ?? frameName(frame);
    if (await act([...add, { action: "set_hang", hang: next }], "Hang", () => `Hung on a line ${cm(next.centre_mm)} cm from the floor; the show's frame is “${name}”`)) {
      hangOpen = false;
      roomButton?.focus({ preventScroll: true });
    }
  }

  async function copyList() {
    if (!hung) return;
    try {
      await navigator.clipboard.writeText(printList(printRows(hung, nameOf, frameName)));
      say("The print list is copied: it pastes into a spreadsheet");
    } catch (e) {
      fail(e);
    }
  }
  // What an open menu is about can go (an undo under it takes the print off the wall): the
  // menu goes too, so the keys are the wall's again.
  $effect(() => {
    if (menu && ((["frame", "print"].includes(menu.what) && !chosen.length) || (menu.what === "layout" && !wall))) closeMenu();
  });
  const openAt = (e: MouseEvent, what: MenuOf) => {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menu = { x: r.left, y: r.bottom + 2, what };
  };
  const photoOf = (p: LaidPrint) => (p.key ? photos.get(p.key) : undefined);
</script>

<div class="walls-ed">
  {#if layout && hung && hang}
    <div class="top" role="toolbar" aria-label="Walls">
      <b class="name" title="Exhibition “{info.meta.name}”: its tab's menu (right-click) duplicates, renames or deletes it">Walls: {info.meta.name || "Untitled"}</b>
      <span class="muted">{plural(walls.length, "wall")}, {plural(walls.reduce((n, w) => n + w.prints.length, 0), "print")}</span>
      <span class="sep" aria-hidden="true"></span>
      {#if changes.length}
        <button class="chip removed" aria-haspopup="menu" title="How these walls differ from the story: apply a change to the story, or follow it again" onclick={(e) => openAt(e, "changes")}>{plural(changes.length, "change")} vs story ▾</button>
      {:else}
        <span class="chip ok" title="No changes of its own: the walls hang the story as it is">✓ Order follows Story</span>
      {/if}
      {#if leftOut.length}
        <button class="chip out" aria-haspopup="menu" title="Slots of the story these walls leave out: restore them here" onclick={(e) => openAt(e, "out")}>{leftOut.length} left out ▾</button>
      {/if}
      {#if hung.unplaced.length}
        <button class="chip out" aria-haspopup="menu" title="Prints no wall has room for: add a wall, make one wider, or let a pinned wall go" onclick={(e) => openAt(e, "unplaced")}>{hung.unplaced.length} without a wall ▾</button>
      {/if}
      <span class="tools">
        <button class="toggle" aria-haspopup="menu" title="The whole room or one wall, the measurements, and marks where a frame is of another shape than its photo" onclick={(e) => openAt(e, "view")}>View ▾</button>
        <button class="toggle" class:on={hangOpen} aria-expanded={hangOpen} aria-haspopup="dialog" title="The centre line, the room kept clear, the show's frame, and how chapters start" bind:this={roomButton} onclick={openHang}>Room settings ▾</button>
        <button class="toggle" class:on={framesOpen} aria-expanded={framesOpen} aria-haspopup="dialog" title="The show's frames and your library of frames: sizes, mats, faces, fit or fill" bind:this={framesButton} onclick={() => (framesOpen ? (framesOpen = false) : openFrames())}>Frames ▾</button>
        <button class="toggle" class:on={listOpen} aria-expanded={listOpen} aria-haspopup="dialog" title="What to frame: every print with its frame and mat opening" bind:this={listButton} onclick={reviewPrints}>Print list…</button>
      </span>
    </div>
    {#if layout.version_gone}<p class="note">The version these walls hung was deleted: they hang “{names.get(layout.version) ?? "?"}” now.</p>{/if}
    {#if layout.view.read_only}<p class="note">These walls cannot be changed here: they {layout.view.read_only}.</p>{/if}

    {#if hangOpen && hangForm}
      {@const f = hangForm}
      <div class="panel" role="dialog" aria-label="Room settings">
        <b>Room settings <span class="muted">· {info.meta.name}</span></b>
        <div class="grid">
          <label>Centre line <input bind:value={f.centre} onkeydown={enter} disabled={readOnly} /> cm from the floor</label>
          <label>Clear at the sides <input bind:value={f.side} onkeydown={enter} disabled={readOnly} /> cm, under the ceiling <input bind:value={f.top} onkeydown={enter} disabled={readOnly} /> cm, above the floor <input bind:value={f.floor} onkeydown={enter} disabled={readOnly} /> cm</label>
          <span class="row">
            <span class="muted">Chapters</span>
            <button class="toggle" class:on={f.start === "new_wall"} disabled={readOnly} onclick={() => (f.start = "new_wall")}>Start a new wall</button>
            <button class="toggle" class:on={f.start === "continue"} disabled={readOnly} onclick={() => (f.start = "continue")}>Run on</button>
          </span>
          <label>The show's frame
            <select bind:value={f.frame} disabled={readOnly} aria-label="The show's frame">
              {#each showFrames as sf (sf.frame.id)}<option value={sf.frame.id}>{sf.frame.name}</option>{/each}
              {#if library?.frames.some((x) => !showFrames.some((sf) => sf.from === x.id))}
                <optgroup label="From the library (copied in)">
                  {#each library.frames.filter((x) => !showFrames.some((sf) => sf.from === x.id)) as x (x.id)}<option value="lib:{x.id}">{x.name}</option>{/each}
                </optgroup>
              {/if}
            </select>
          </label>
        </div>
        <p class="muted small">Every print not given another frame hangs in the show's frame. Frames (their size, mat and face) are set in Frames ▾.</p>
        <span class="row end">
          <button onclick={() => { hangOpen = false; roomButton?.focus(); }}>Cancel</button>
          <button class="primary" disabled={readOnly} onclick={applyHang}>Apply</button>
        </span>
      </div>
    {/if}
    {#if framesOpen && hang}
      <FramesPanel
        bind:this={framesPanel}
        frames={showFrames}
        defaultId={hang.frame}
        {uses}
        bind:library
        {readOnly}
        start={framesStart}
        {act}
        {say}
        {onerror}
        onclose={() => { framesOpen = false; framesButton?.focus(); }}
      />
    {/if}
    <dialog bind:this={listDialog} aria-label="Print list" onclose={() => { listOpen = false; listButton?.focus(); }} onkeydown={(e) => e.stopPropagation()}>
      {#if listOpen}
      {@const empty = walls.filter((w) => !w.prints.length)}
      <div class="panel list">
        <b>Print list <span class="muted">· {frameCounts(hung).join(", ") || "nothing hung"}</span></b>
        {#if empty.length}<div class="muted">Empty walls · {empty.map((w) => w.name).join(", ")}</div>{/if}
        {#if hung.unplaced.length}<div class="note">{plural(hung.unplaced.length, "print")} without a wall excluded from this list</div>{/if}
        <div class="table" role="table">
          <div class="tr th" role="row"><span role="columnheader">Wall</span><span role="columnheader">No.</span><span role="columnheader">Photo</span><span role="columnheader">Frame</span><span role="columnheader">Outer</span><span role="columnheader">Glass</span><span role="columnheader">Opening</span><span role="columnheader">Fit</span></div>
          {#each printRows(hung, nameOf, frameName) as r (r.slot)}
            <div class="tr" role="row">
              <span role="cell">{r.wall}</span><span role="cell">{r.number}</span><span role="cell">{r.photo}</span>
              <span role="cell" class:own={r.own}>{r.frame}</span>
              <span role="cell">{r.outer} cm</span>
              <span role="cell">{r.glass} cm</span>
              <span role="cell" class:bad={r.bad}>{r.opening} cm</span>
              <span role="cell" class:own={!!r.fit}>{r.fit || "—"}</span>
            </div>
          {/each}
        </div>
        <span class="row end">
          <button onclick={() => listDialog?.close()}>Close</button>
          <button class="primary" onclick={copyList}>Copy</button>
        </span>
      </div>
      {/if}
    </dialog>

    {#if oneWall}
      <div class="tabs" role="tablist" aria-label="Walls">
        <button class="mini" aria-label="Wall before" disabled={cur <= 0} onclick={() => go(cur - 1)}>‹</button>
        {#each walls as w, i (w.id)}
          <button class="wtab" class:on={i === cur} role="tab" aria-selected={i === cur} onclick={() => go(i)}>{w.name}{#if w.pinned}<i class="pin" title="Pinned"> •</i>{/if}</button>
        {/each}
        <button class="mini" aria-label="Wall after" disabled={cur >= walls.length - 1} onclick={() => go(cur + 1)}>›</button>
        {#if !readOnly}<button class="mini" title="Append at the end. Automatic walls may redistribute prints." onclick={() => addWall(walls.length)}>+ Wall at end</button>{/if}
      </div>
    {:else}
      <div class="room" bind:clientWidth={roomW} aria-label="The room's walls">
        {#each walls as w, i (w.id)}
          <button
            class="rwall"
            class:on={i === cur}
            class:over={w.over_w > 0 || w.over_h > 0}
            style="width:{w.width_mm * roomScale}px;height:{w.height_mm * roomScale}px"
            title="{w.name}: {cm(w.width_mm)} × {cm(w.height_mm)} cm, {plural(w.prints.length, 'print')}{w.pinned ? ', pinned' : ''}"
            onclick={() => go(i)}
          >
            {#each w.prints as p (p.slot)}
              <span class="rp" style="left:{p.frame.x * roomScale}px;top:{p.frame.y * roomScale}px;width:{p.frame.w * roomScale}px;height:{p.frame.h * roomScale}px"></span>
            {/each}
            <span class="rname">{w.name}{w.pinned ? " •" : ""}</span>
          </button>
        {/each}
        {#if !readOnly}<button class="radd" title="Append at the end. Automatic walls may redistribute prints." onclick={() => addWall(walls.length)}>+ Wall at end</button>{/if}
      </div>
    {/if}

    {#if wall}
      {@const w = wall}
      {@const k = w.arrange.kind}
      {@const room = clearRoom(w, hang)}
      <div class="ebar" aria-label="Wall">
        <span class="muted">{cur + 1} of {walls.length}</span>
        <button class="wlink" aria-expanded={wallOpen} aria-haspopup="dialog" title="Wall settings: its name, size, layout, gap, and its place in the room" onclick={toggleWall}>{w.name}</button>
        <span class="muted">· {cm(w.width_mm)} × {cm(w.height_mm)} cm ·</span>
        <button class="toggle" aria-haspopup="menu" disabled={readOnly} title={arrangeHint(k) || "How the wall arranges its prints"} onclick={(e) => openAt(e, "layout")}>{kindText(k)} ▾</button>
        <button class="toggle" class:on={wallOpen} aria-expanded={wallOpen} aria-haspopup="dialog" aria-label="Wall settings" title="Wall settings: its name, size, layout, gap, and its place in the room" onclick={toggleWall}>Wall settings</button>
        {#if !readOnly && cur < walls.length - 1}
          <button class="toggle insert-wall" title="Insert after {w.name}. Prints on automatic walls may move." onclick={() => addWall(cur + 1)}>Insert after {w.name}</button>
        {/if}
        {#if w.pinned}
          <span class="chip pin" title="Keeps its prints whatever the story does: Reset wall lets it follow again">Pinned · manual</span>
          {#if !readOnly}<button class="toggle" onclick={() => resetWall()}>Reset wall</button>{/if}
        {/if}
        {#each w.review as why (why)}<span class="chip review">{wallReviewText(why)}</span>{/each}
        {#if w.over_w > 0 || w.over_h > 0}
          <span class="chip out" title="The prints reach past the wall's clear room">{w.over_w > 0 ? `${cm(w.over_w)} cm too wide` : ""}{w.over_w > 0 && w.over_h > 0 ? ", " : ""}{w.over_h > 0 ? `${cm(w.over_h)} cm too high` : ""}</span>
        {/if}
      </div>

      <div class="stage" class:adjusting class:zoomed={wallZoom > 1} class:panning role="region" aria-label="The wall" onwheel={zoomWheel} onpointerdown={(e) => { if (wallOpen && !(e.target as Element).closest(".wall-pop")) closeWall(); startPan(e); }} onpointermove={movePan} onpointerup={endPan} onpointercancel={endPan} bind:this={stageEl} bind:clientWidth={stageW} bind:clientHeight={stageH} ondragover={dragOver} ondragleave={dragLeave} ondrop={dropped}>
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (the wall takes the keys: arrows, Delete) -->
        <div
          class="wall"
          role="application"
          aria-label="{w.name}, {cm(w.width_mm)} by {cm(w.height_mm)} cm: drag a print to move it, Alt and drag to trade places, Ctrl+click to pick several, double-click to adjust one's framing, right-click for more"
          tabindex="0"
          bind:this={wallEl}
          class:drop-on={dropMark && !dropMark.slot}
          style="width:{px(w.width_mm)}px;height:{px(w.height_mm)}px"
          onpointerdown={down}
          onpointermove={moveTo}
          onpointerup={up}
          onpointercancel={() => cancelDrag()}
          onlostpointercapture={() => drag && cancelDrag()}
          oncontextmenu={printMenu}
          ondblclick={(e) => { if (selPrint && !e.ctrlKey && !e.metaKey && !e.shiftKey && !e.altKey) adjustOpen = true; }}
        >
          <span class="clear" style="left:{px(room.x)}px;top:{px(room.y)}px;width:{px(room.w)}px;height:{px(room.h)}px"></span>
          <span class="centre" style="top:{px(w.height_mm - hang.centre_mm)}px" title="Centre line, {cm(hang.centre_mm)} cm above the floor"></span>
          {#if !dimsOn}<span class="centre-label" style="top:{px(w.height_mm - hang.centre_mm)}px">centre line · {cm(hang.centre_mm)} cm above the floor</span>{/if}
          {#each w.prints as p (p.slot)}
            {@const s = shift(p)}
            {@const ph = photoOf(p)}
            {@const face = (p.frame.w - p.glass[0]) / 2}
            <div
              class="print"
              class:sel={picked.size ? picked.has(p.slot) : sel === p.slot}
              class:drop-before={dropMark?.slot === p.slot && dropMark.place === "before"}
              class:drop-after={dropMark?.slot === p.slot && dropMark.place === "after"}
              class:swap={swapTo === p.slot}
              class:moving={live?.slot === p.slot}
              class:bad={p.off_wall || p.too_small}
              data-slot={p.slot}
              style="left:{px(p.frame.x + s.dx)}px;top:{px(p.frame.y + s.dy)}px;width:{px(p.frame.w)}px;height:{px(p.frame.h)}px;border-width:{Math.max(1, px(face))}px"
              title="{p.number}. {p.key ? nameOf(p.key) : 'Wanted photo'} · {frameWords(frameName(p.frame_id), p.own)}, {cm(p.glass[0])} × {cm(p.glass[1])} cm{fitNote(p) ? ` · ${fitNote(p)}` : ''}{p.shape_known ? '' : ' · shape not known, taken as 3:2'}{p.off_wall ? ' · off the clear room' : ''}{p.too_small ? ' · the mat leaves no room for the photo' : ''}"
            >
              <span class="opening" style="left:{px(p.opening.x - p.frame.x - face)}px;top:{px(p.opening.y - p.frame.y - face)}px;width:{px(p.opening.w)}px;height:{px(p.opening.h)}px">
                {#if ph?.row != null}
                  <img src={px(p.opening.w) > 220 ? api.previewUrl(ph.row) : api.thumbUrl(ph.row)} alt="" decoding="async" draggable="false" />
                {:else if !p.key}
                  <span class="wanted">?</span>
                {/if}
              </span>
              <span class="num">{p.number}</span>
              {#if fitMarks && fitNote(p)}<span class="fitmark" class:crop={p.crop > 0.005}>{p.crop > 0.005 ? "✂" : "↔"} {fitNote(p)}</span>{/if}
              {#if breaksAfter.has(p.slot)}<span class="brk" title="A break after it: the next print starts a new wall">⏎</span>{/if}
            </div>
          {/each}
          {#if dimsOn}
            {@const pk = selPrint ? frameOf(selPrint) : null}
            {@const out = DIMS_PX / 2 / scale}
            <svg class="dims" width={px(w.width_mm)} height={px(w.height_mm)} aria-hidden="true">
              {#each wallDims(w, hang, pk, w.prints.filter((x) => x.slot !== selPrint?.slot).map(frameOf), out) as d, i (i)}
                {@const vert = Math.abs(d.x1 - d.x2) < 1e-6}
                {@const [mx, my] = [px((d.x1 + d.x2) / 2), px((d.y1 + d.y2) / 2)]}
                {@const left = vert && (d.x1 < 0 || d.x1 > w.width_mm / 2)}
                <g class="dim {d.kind}">
                  <line x1={px(d.x1)} y1={px(d.y1)} x2={px(d.x2)} y2={px(d.y2)} />
                  {#if vert}
                    <line x1={px(d.x1) - 4} y1={px(d.y1)} x2={px(d.x1) + 4} y2={px(d.y1)} /><line x1={px(d.x2) - 4} y1={px(d.y2)} x2={px(d.x2) + 4} y2={px(d.y2)} />
                  {:else}
                    <line x1={px(d.x1)} y1={px(d.y1) - 4} x2={px(d.x1)} y2={px(d.y1) + 4} /><line x1={px(d.x2)} y1={px(d.y2) - 4} x2={px(d.x2)} y2={px(d.y2) + 4} />
                  {/if}
                  {#if vert || px(Math.abs(d.x2 - d.x1)) >= d.label.length * 5.5}
                    <text x={mx} y={my} dy={vert ? 4 : -4} text-anchor={vert ? (left ? "end" : "start") : "middle"} dx={vert ? (left ? -5 : 5) : 0}>{d.label}</text>
                  {/if}
                  <title>{d.label}</title>
                </g>
              {/each}
            </svg>
          {/if}
          {#each guides as g, i (i)}
            {#if "x" in g}<span class="guide v" style="left:{px(g.x)}px"></span>{:else}<span class="guide h" style="top:{px(g.y)}px"></span>{/if}
          {/each}
          {#if !w.prints.length}
            <span class="empty muted">{w.pinned ? "Pinned, and nothing left on it: Reset wall lets the story flow onto it again" : "Nothing hangs here: the story ends before this wall"}</span>
          {/if}
        </div>
        {#if wallOpen}
          <WallPopover wall={w} at={cur} count={walls.length} {readOnly} onset={setWall} onmove={moveWall} onremove={removeWall} onclose={closeWall} {say} />
        {/if}
        {#if adjusting}
          <PrintFraming prints={framingOf} {readOnly} onown={setOwn} onreset={resetOwn} onsave={(f, lib) => void saveAsFrame(f, lib)} onclose={() => { adjustOpen = false; toWall(); }} {say} />
        {/if}
      </div>

      <!-- Always there, so picking a print does not shrink the wall under the pointer. -->
      <div class="ebar pbar" aria-label={chosen.length > 1 ? "Prints" : "Print"}>
        {#if chosen.length}
          {#if selPrint}
            {@const p = selPrint}
            <b>{p.number}. {p.key ? nameOf(p.key) : "Wanted photo"}</b>
            <span class="muted" title="{frameWords(frameName(p.frame_id), p.own)}: glass {cm(p.glass[0])} × {cm(p.glass[1])} cm, opening {cm(p.opening.w)} × {cm(p.opening.h)} cm{fitNote(p) ? `, ${fitNote(p)}` : ''}">{cm(p.frame.w)}×{cm(p.frame.h)}</span>
          {:else}
            <b>{plural(chosen.length, "print")} picked</b>
          {/if}
          <span class="sep" aria-hidden="true"></span>
          <button class="toggle" aria-haspopup="menu" disabled={readOnly} title={chosenFrame ? `Now in “${frameName(chosenFrame)}”` : "The prints picked are in different frames"} onclick={(e) => openAt(e, "frame")}>Frame ▾</button>
          <button class="toggle" class:on={adjustOpen} aria-expanded={adjustOpen} title="Change the size, mat, face or fit of {selPrint ? 'this print' : 'these prints'} only, without a new frame (or double-click a print)" onclick={() => (adjustOpen = !adjustOpen)}>Adjust{ownCount ? ` · ${ownCount} own` : ""}</button>
          <button class="toggle" aria-pressed={dimsOn} onclick={() => setDims(!dimsOn)}>Measurements</button>
          <span class="more muted">{selPrint ? `Left ${cm(selPrint.frame.x)} cm · Top ${cm(selPrint.frame.y)} cm` : "Right-click for more actions"}</span>
        {:else}
          <span class="more muted">{w.prints.length ? "Select a print to adjust it" : "Drag project photos here to add them to Story"}</span>
          <button class="toggle" bind:this={helpButton} aria-expanded={helpOpen} onclick={() => (helpOpen ? closeHelp() : (helpOpen = true))}>How to arrange</button>
        {/if}
      </div>
    {/if}
    {#if helpOpen}
      <p class="note">Drag or use arrows to position a print. This pins the wall. Reset wall restores automatic placement. Alt+drag swaps prints. Ctrl+click selects several. Right-click for more actions. Adding a wall can redistribute prints on automatic walls. <button onclick={closeHelp}>Close</button></p>
    {/if}
  {:else if layout}
    <p class="note">These walls cannot be shown: {layout.view.read_only ?? "they were laid out by a newer C1 Studio"}.</p>
  {/if}
</div>

{#snippet frameItems()}
  {#if hang && wall}
    {@const others = chosenFrame ? wall.prints.filter((p) => p.frame_id !== chosenFrame) : []}
    <div class="menu-note">This show</div>
    {#each frames.show as sf (sf.frame.id)}
      {@const f = sf.frame}
      <button role="menuitemradio" aria-checked={chosenFrame === f.id} title="{frameText(f)}{f.id === hang.frame ? ' · the show\'s frame' : ''}" onclick={item(() => setFrame(f.id))}>
        {f.name}{f.id === hang.frame ? " ★" : ""}<span class="key">{f.id === lastFrame ? "last used" : ""}{chosenFrame === f.id ? " ✓" : ""}</span>
      </button>
    {/each}
    {#if frames.library.length}
      <div class="menu-note">Library (copied in on use)</div>
      {#each frames.library as f (f.id)}
        <button role="menuitem" title={frameText(f)} onclick={item(() => void useLibrary(f, chosen.map((p) => p.slot)))}>{f.name}</button>
      {/each}
    {/if}
    <div class="menu-sep" role="separator"></div>
    {#if chosenFrame && others.length}
      {@const id = chosenFrame}
      <button role="menuitem" title="The {plural(others.length, 'print')} of this wall in another frame: {others.length === 1 ? 'it hangs' : 'they hang'} in this one too" onclick={item(() => setFrame(id, others))}>Apply “{frameName(id)}” to every print on this wall</button>
    {/if}
    <button role="menuitem" title="A frame of the show's own, for {selPrint ? 'this print' : 'these prints'}" onclick={item(() => openFrames({ assign: chosen.map((p) => p.slot) }))}>New frame…</button>
    <button role="menuitem" title="The show's frames and your library's" onclick={item(() => openFrames())}>Edit frames…</button>
  {/if}
{/snippet}

{#if menu?.what === "changes" && layout}
  <Menu x={menu.x} y={menu.y} class="changes" title="“{info.meta.name}”: {plural(changes.length, 'change')} vs story" onclose={closeMenu}>
    {#each changes as c, i (i)}
      <div class="menu-note">{changeText(c, slotLabel, (s: SectionId) => titles.get(s) ?? "")}</div>
      {#if appliesToStory(c)}
        <button role="menuitem" disabled={readOnly} title="Make it the story's: every book and exhibition that follows the story gets it" onclick={item(() => applyToStory(c))}>Apply to story</button>
      {/if}
      <button role="menuitem" disabled={readOnly} title="Drop it from these walls: they show the story there again" onclick={item(() => followStory([c]))}>Follow story</button>
    {/each}
    {#if changes.length > 1}
      <div class="menu-sep" role="separator"></div>
      <button role="menuitem" disabled={readOnly} onclick={item(() => followStory(changes))}>Follow story everywhere ({changes.length})</button>
    {/if}
  </Menu>
{:else if menu?.what === "out"}
  <Menu x={menu.x} y={menu.y} title="Left out of these walls" onclose={closeMenu}>
    {#each leftOut as id (id)}
      <button role="menuitem" disabled={readOnly} onclick={item(() => bringBack([id]))}>Restore {slotLabel(id)}</button>
    {/each}
    {#if leftOut.length > 1}
      <div class="menu-sep" role="separator"></div>
      <button role="menuitem" disabled={readOnly} onclick={item(() => bringBack(leftOut))}>Restore all ({leftOut.length})</button>
    {/if}
  </Menu>
{:else if menu?.what === "unplaced" && hung}
  <Menu x={menu.x} y={menu.y} title="{plural(hung.unplaced.length, 'print')} without a wall" onclose={closeMenu}>
    {#each hung.unplaced as u (u.slot)}
      <button role="menuitem" title="Show in Story order" onclick={item(() => onslot?.(u.slot, true))}>{slotLabel(u.slot)} · {unplacedText(u.why)}</button>
    {/each}
    {#if !readOnly}
      <div class="menu-sep" role="separator"></div>
      <button role="menuitem" onclick={item(() => { addWall(walls.length); })}>Add a wall at the end</button>
      {#each walls.filter((w) => w.pinned) as w (w.id)}
        <button role="menuitem" onclick={item(() => resetWall(w))}>Reset {w.name} (let it follow the story)</button>
      {/each}
    {/if}
  </Menu>
{:else if menu?.what === "view"}
  <Menu x={menu.x} y={menu.y} onclose={closeMenu}>
    <button role="menuitemradio" aria-checked={!oneWall} title="The room's walls in a strip on top, the wall picked big below" onclick={item(() => setOneWall(false))}>Room<span class="key">{oneWall ? "" : "✓"}</span></button>
    <button role="menuitemradio" aria-checked={oneWall} title="One wall at a time, with tabs (← → or Page Up/Down go between walls)" onclick={item(() => setOneWall(true))}>One wall<span class="key">{oneWall ? "✓" : ""}</span></button>
    <div class="menu-sep" role="separator"></div>
    <button role="menuitem" disabled={wallZoom >= 3} title="Ctrl+wheel over the wall also zooms" onclick={item(() => zoomWallStep(1))}>Zoom in<span class="key">+</span></button>
    <button role="menuitem" disabled={wallZoom <= 1} title="Return the wall to the available space" onclick={item(() => zoomWall(1))}>Fit wall<span class="key">{Math.round(wallZoom * 100)}%</span></button>
    <button role="menuitem" disabled={wallZoom <= 1} title="Ctrl+wheel over the wall also zooms" onclick={item(() => zoomWallStep(-1))}>Zoom out<span class="key">−</span></button>
    {#if wallZoom > 1}<div class="menu-note">Drag the wall background to move the view.</div>{/if}
    <div class="menu-sep" role="separator"></div>
    <button role="menuitemcheckbox" aria-checked={dimsOn} title="Measurements on the wall: its size, the centre line above the floor, the room kept clear, and the picked print's distances" onclick={item(() => setDims(!dimsOn))}>Dimensions<span class="key">{dimsOn ? "✓" : ""}</span></button>
    <button role="menuitemcheckbox" aria-checked={fitMarks} title="Mark prints whose frame is of another shape than the photo: ↔ fitted (the mat wider on a side), ✂ cropped to fill" onclick={item(() => setFitMarks(!fitMarks))}>Fit marks<span class="key">{fitMarks ? "✓" : ""}</span></button>
  </Menu>
{:else if menu?.what === "layout" && wall}
  {@const k = wall.arrange.kind}
  <Menu x={menu.x} y={menu.y} onclose={closeMenu}>
    {#each LAYOUTS as [type, name] (type)}
      <button role="menuitemradio" aria-checked={k.type === type} title={arrangeHint(kindOf(type, k))} onclick={item(() => setWall({ kind: kindOf(type, k) }))}>{name}<span class="key">{k.type === type ? "✓" : ""}</span></button>
    {/each}
  </Menu>
{:else if menu?.what === "frame" && chosen.length}
  <Menu x={menu.x} y={menu.y} class="long" title="Frame for {selPrint ? `print ${selPrint.number}` : plural(chosen.length, 'print')}" onclose={closeMenu}>
    {@render frameItems()}
  </Menu>
{:else if menu?.what === "print" && chosen.length}
  {@const p = selPrint}
  <Menu x={menu.x} y={menu.y} byKey={menu.byKey} title={p ? `${p.number}. ${p.key ? nameOf(p.key) : "Wanted photo"}` : plural(chosen.length, "print")} onclose={closeMenu}>
    <Submenu label="Frame" disabled={readOnly}>{@render frameItems()}</Submenu>
    <button role="menuitem" title="The size, mat, face or fit of {p ? 'this print' : 'these prints'} only, without a new frame" onclick={item(() => (adjustOpen = true))}>Adjust…<span class="key">Double-click</span></button>
    <div class="menu-sep" role="separator"></div>
    <button role="menuitem" disabled={readOnly || !p} title="The next print starts a new wall, on these walls only" onclick={item(() => p && breakAfter(p))}>{p && breaksAfter.has(p.slot) ? "Remove break" : "Break after"}</button>
    <button role="menuitem" disabled={readOnly} title="Out of these walls only: the story keeps {p ? 'it' : 'them'}" onclick={item(() => leaveOut(chosen.map((x) => x.slot)))}>Leave out<span class="key">Delete</span></button>
    {#if p && (p.offset[0] !== 0 || p.offset[1] !== 0)}
      <button role="menuitem" disabled={readOnly} title="Back where the wall's layout puts it" onclick={item(resetPrint)}>Reset print</button>
    {/if}
    <div class="menu-sep" role="separator"></div>
    <button role="menuitem" onclick={item(pickAll)}>Pick all on this wall<span class="key">Ctrl+A</span></button>
  </Menu>
{/if}

<style>
  .walls-ed { flex: 1 1 auto; min-width: 0; min-height: min-content; display: flex; flex-direction: column; position: relative; }
  .muted { color: var(--muted); }
  .small { font-size: 11px; margin: 0; }
  .top, .ebar, .tabs { flex: none; display: flex; align-items: center; flex-wrap: wrap; gap: 6px 8px; padding: 5px 12px; border-bottom: 1px solid var(--line); }
  .ebar { min-height: 37px; font-size: 12px; }
  .insert-wall { max-width: 22ch; text-overflow: ellipsis; overflow: hidden; white-space: nowrap; }
  .top .tools { margin-left: auto; display: flex; gap: 6px; }
  .name { font-size: 13px; max-width: 280px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sep { width: 1px; height: 18px; background: var(--line); }
  .chip { display: inline-flex; align-items: center; gap: 4px; padding: 1px 8px; border: 1px solid var(--line); border-radius: 99px; font-size: 11px; color: var(--muted); white-space: nowrap; }
  .chip.pin { color: var(--queued); border-color: var(--queued); }
  .chip.review { color: #ffc46b; border-color: #ffc46b; }
  .chip.removed { color: #ffc46b; border-color: #ffc46b; cursor: pointer; }
  .chip.out { color: #ff9b9b; border-color: #ff9b9b88; }
  button.chip.out { cursor: pointer; }
  .chip.ok { color: #5fcf8e; border-color: #5fcf8e66; }
  button.chip:hover { background: var(--hover); }
  .note { margin: 0; padding: 4px 12px; color: #f0c674; background: #2a2618; font-size: 12px; }
  .toggle, .mini { padding: 2px 9px; font-size: 12px; }
  .toggle:disabled, .mini:disabled { opacity: 0.45; cursor: default; }
  .toggle:focus-visible, .mini:focus-visible, .chip:focus-visible, .wtab:focus-visible, .rwall:focus-visible, .wlink:focus-visible { outline: 2px solid var(--queued); outline-offset: 1px; }
  .wlink { padding: 2px 0; background: none; border: 0; font-size: 13px; font-weight: 600; max-width: 260px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; cursor: pointer; }
  .wlink:hover { text-decoration: underline; }
  select { font-size: 12px; }

  .panel { flex: none; display: flex; flex-direction: column; gap: 8px; padding: 10px 14px; border-bottom: 1px solid var(--line); background: #1c1c1c; font-size: 12px; }
  .panel .grid { display: flex; flex-direction: column; gap: 6px; }
  .panel input { width: 52px; }
  .row { display: flex; align-items: center; flex-wrap: wrap; gap: 6px; }
  .row.end { justify-content: flex-end; }
  dialog { width: min(1120px, 92vw); max-height: 85vh; padding: 0; border: 1px solid var(--line); color: var(--text); background: var(--panel); border-radius: 6px; }
  dialog::backdrop { background: #0009; }
  .list .table { max-height: 60vh; overflow: auto; border: 1px solid var(--line); }
  .list .tr { display: grid; grid-template-columns: 1fr 44px 2fr 1.4fr 1fr 1fr 1.2fr 1fr; min-width: 760px; overflow-wrap: anywhere; gap: 8px; padding: 2px 8px; }
  .list .th { position: sticky; top: 0; background: #262626; color: var(--muted); }
  .list .own { color: #ffc46b; font-style: normal; }
  .bad { color: #ff9b9b; }

  .room { flex: none; display: flex; align-items: flex-end; gap: 10px; padding: 8px 12px; border-bottom: 1px solid var(--line); overflow-x: auto; background: #181818; }
  .rwall { flex: none; position: relative; padding: 0; background: #e9e5de; border: 2px solid transparent; border-radius: 2px; cursor: pointer; }
  .rwall.on { border-color: var(--queued); }
  .rwall.over { box-shadow: 0 0 0 1px #ff6b6b; }
  .rp { position: absolute; background: #3a3836; pointer-events: none; }
  .rname { position: absolute; left: 0; right: 0; bottom: -15px; font-size: 10px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; text-align: center; }
  .rwall { margin-bottom: 14px; }
  .radd { flex: none; align-self: center; font-size: 12px; color: var(--muted); }
  .tabs { gap: 2px; }
  .wtab { padding: 2px 10px; font-size: 12px; color: var(--muted); border-radius: 4px; }
  .wtab.on { color: var(--text); background: var(--hover); }
  .pin { color: var(--queued); font-style: normal; }

  .stage.adjusting { padding-right: 336px; box-sizing: border-box; }
  .stage { flex: 1 1 auto; min-height: 220px; display: grid; place-items: center; overflow: hidden; background: #141414; position: relative; }
  .stage.zoomed { display: block; overflow: auto; touch-action: none; cursor: grab; }
  .stage.zoomed.panning { cursor: grabbing; user-select: none; }
  .stage.zoomed > .wall { margin: 20px auto; }
  .wall { position: relative; background: #ece8e1; box-shadow: 0 10px 30px #000a; user-select: none; touch-action: none; outline: none; }
  .wall:focus-visible { box-shadow: 0 0 0 2px var(--queued), 0 10px 30px #000a; }
  .clear { position: absolute; border: 1px dashed #9a948a88; pointer-events: none; }
  .centre { position: absolute; left: 0; right: 0; border-top: 1px dashed #6ea8ffaa; pointer-events: none; }
  .centre-label { position: absolute; left: 4px; margin-top: -15px; font-size: 10px; color: #4f7fc4; pointer-events: none; white-space: nowrap; }
  .dims { position: absolute; left: 0; top: 0; overflow: visible; pointer-events: none; z-index: 8; }
  .dim line { stroke-width: 1; }
  .dim text { font-size: 10px; paint-order: stroke; stroke: #ece8e1; stroke-width: 3px; }
  .dim.wall line { stroke: #b9b3a8; }
  .dim.wall text { fill: #d8d3ca; stroke: #141414; }
  .dim.rule line { stroke: #4f7fc4; }
  .dim.rule text { fill: #2f5c9e; }
  .dim.print line { stroke: #d6457f; }
  .dim.print text { fill: #b0235c; }
  .print { position: absolute; box-sizing: border-box; border: solid #2b2926; background: #fbfaf7; cursor: move; box-shadow: 0 2px 6px #0005; }
  .print.sel { outline: 2px solid var(--queued); outline-offset: 2px; z-index: 5; }
  .print.swap { outline: 2px dashed #ffc46b; outline-offset: 2px; }
  .print.drop-before { box-shadow: -6px 0 0 #4f8fe0; }
  .print.drop-after { box-shadow: 6px 0 0 #4f8fe0; }
  .wall.drop-on { box-shadow: 0 0 0 3px #4f8fe0, 0 10px 30px #000a; }
  .print.moving { z-index: 6; opacity: 0.92; }
  .print.bad { box-shadow: 0 0 0 2px #ff6b6b; }
  .opening { position: absolute; overflow: hidden; background: #ddd8cf; pointer-events: none; }
  .opening img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .wanted { position: absolute; inset: 0; display: grid; place-items: center; color: #8d867b; border: 1px dashed #a39c90; }
  .num { position: absolute; left: 2px; top: 1px; font-size: 9px; color: #bbb; pointer-events: none; }
  .fitmark { position: absolute; right: 2px; bottom: 2px; padding: 0 4px; border-radius: 3px; font-size: 10px; background: #2b2926dd; color: #9fd0ff; pointer-events: none; white-space: nowrap; z-index: 2; }
  .fitmark.crop { color: #ffc46b; }
  .brk { position: absolute; right: -14px; top: 50%; margin-top: -7px; font-size: 11px; color: #ffc46b; pointer-events: none; }
  .guide { position: absolute; pointer-events: none; z-index: 7; }
  .guide.v { top: 0; bottom: 0; border-left: 1px solid #ff5fa2; }
  .guide.h { left: 0; right: 0; border-top: 1px solid #ff5fa2; }
  .empty { position: absolute; inset: 0; display: grid; place-items: center; font-size: 12px; padding: 12px; text-align: center; }
  /* One line whatever is picked: the wall keeps its size. */
  .pbar { flex-wrap: nowrap; overflow-x: auto; white-space: nowrap; height: 37px; box-sizing: border-box; }
  /* Given way to when there is no room for all. */
  .pbar .more { margin-left: auto; flex: 0 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .pbar b { flex: none; max-width: 260px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
