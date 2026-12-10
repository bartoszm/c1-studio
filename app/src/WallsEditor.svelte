<script lang="ts" module>
  /** The wall each exhibition showed last, by edition: its tab opens on it again. */
  const lastWall = new Map<string, string>();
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
  // (Hang ▾), or one of its own; the print list says what to frame. The tab docks the story
  // strip under it and reaches the walls through the functions this exports, as a book's.
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import * as api from "./lib/api";
  import type {
    Align, ArrangeKind, BookAction, BookPhoto, EditionInfo, EditionLayout, Hang, InsertId, LaidPrint, LaidWall, MmRect, PrintSize, Project,
    ProjectDoc, SectionId, Slot, SlotId, StoryChange, VersionId, WallId, WallStart, WallsAction,
  } from "./lib/api";
  import Menu from "./Menu.svelte";
  import { appliesToStory, chapterName, changeText } from "./lib/bookView";
  import { typingIn } from "./lib/keys";
  import { keepFlag, readFlag } from "./lib/stored";
  import { slotName } from "./lib/storyboard";
  import {
    GRID_MM, SNAP_PX, STANDARD_SIZES, clearRoom, cm, frameCounts, kindText, movedPrint, parseCm, printList, sameSize, sizeText, unplacedText,
    wallReviewText, type WallGuide,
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
  }: {
    /** The project (taken as a book's editor takes it). */
    project?: Project;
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
    /** Not used by walls (no captions yet); taken as a book's editor takes it. */
    onqueued?: () => Promise<void> | void;
    /** The story was changed from here (Apply to story): the tab reads it again. */
    onstory?: () => void;
    /** The walls were changed (`undone`: by an undo or redo; `withStory`: with the story). */
    onchanged?: (undone: boolean, withStory?: boolean) => void;
    /** A print was picked: the strip picks its tile. */
    onslot?: (slot: SlotId) => void;
  } = $props();

  const fail = (e: unknown) => onerror(String(e));
  const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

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
  /** The print picked, by its slot. */
  let sel = $state<SlotId | null>(null);
  let selPrint = $derived<LaidPrint | null>(wall?.prints.find((p) => p.slot === sel) ?? null);
  /** One wall at a time (with tabs) in place of the room's strip. */
  let oneWall = $state(readFlag("walls-one-wall"));
  let hangOpen = $state(false);
  let listOpen = $state(false);
  let menu = $state.raw<{ x: number; y: number; what: "changes" | "out" | "unplaced" } | null>(null);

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
  let ownSizes = $derived(layout?.view.doc.layout.type === "walls" ? (layout.view.doc.layout.sizes ?? {}) : {});
  /** The breaks of its own, by the slot they come after. */
  let breaksAfter = $derived.by(() => {
    const out = new Map<SlotId, InsertId>();
    const d = layout?.view.doc.layout;
    for (const i of d?.type === "walls" ? (d.inserts ?? []) : []) {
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
  onMount(() => void relayout());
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
  /** Makes `actions` on the walls, one revision called `label`; `text`, said once done. A
   *  book's action the walls have no like of is refused, and said. */
  export function perform(actions: (BookAction | WallsAction)[], label: string, text?: string): Promise<boolean> {
    const out: WallsAction[] = [];
    for (const a of actions) {
      if (a.action === "break_after" && "near" in a) {
        if (a.near.type !== "slot") return refuse("A wall's break comes after a print");
        out.push({ action: "break_after", slot: a.near.slot });
      } else if (a.action === "insert_page" || a.action === "delete_page" || a.action === "set_page_text") {
        return refuse("An exhibition takes breaks, not pages");
      } else if (["move_local", "follow_story", "leave_out", "bring_back", "choose", "set_version", "remove_break", "break_after"].includes(a.action)) {
        out.push(a as WallsAction);
      } else return refuse("That is a book's change");
    }
    return act(out, label, () => text?.replace(/this book/g, "these walls"));
  }
  function refuse(text: string): Promise<boolean> {
    say(text);
    return Promise.resolve(false);
  }
  /** Shows the wall holding the slot `id`, its print picked; false when no wall has it. */
  export function show(id: SlotId): boolean {
    const at = walls.findIndex((w) => w.prints.some((p) => p.slot === id));
    if (at < 0) return false;
    go(at);
    sel = id;
    return true;
  }
  /** Shows the wall a break of its own starts (the one after its slot's). */
  export function showInsert(id: InsertId): boolean {
    const d = layout?.view.doc.layout;
    const b = d?.type === "walls" ? (d.inserts ?? []).find((i) => i.id === id) : undefined;
    if (!b) return false;
    const at = walls.findIndex((w) => w.prints.some((p) => p.slot === b.anchor));
    if (at < 0) return false;
    go(Math.min(walls.length - 1, at + (b.place === "after" ? 1 : 0)));
    return true;
  }
  export function removeBreaks(ids: InsertId[]) {
    void act(ids.map((insert) => ({ action: "remove_break" as const, insert })), "Remove break", () => (ids.length === 1 ? "Break removed: the walls run on" : `${ids.length} breaks removed`));
  }
  export function deletePage(insert: InsertId) {
    removeBreaks([insert]);
  }
  export function leaveOut(ids: SlotId[]) {
    if (!ids.length) return;
    if (sel && ids.includes(sel)) sel = null;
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
    flushNudge();
    cancelDrag();
    if (curId) lastWall.set(info.id, curId);
  });

  // Walls.
  function go(to: number) {
    if (!walls.length) return;
    flushNudge();
    const at = Math.max(0, Math.min(walls.length - 1, to));
    curAt = at;
    curId = walls[at].id;
    if (sel && !walls[at].prints.some((p) => p.slot === sel)) sel = null;
  }
  function setOneWall(on: boolean) {
    oneWall = on;
    keepFlag("walls-one-wall", on);
  }

  // The wall drawn big: as large as the stage allows, to scale.
  let stageW = $state(0);
  let stageH = $state(0);
  let scale = $derived(wall ? Math.max(0.02, Math.min((stageW - 48) / wall.width_mm, (stageH - 40) / wall.height_mm)) : 0.1);
  const px = (mm: number) => mm * scale;
  let wallEl = $state<HTMLElement>();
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
      sel = null;
      return;
    }
    sel = p.slot;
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
      const others = d.wall.prints.filter((x) => x.slot !== d.p.slot).map(frameOf);
      const got = movedPrint(d.wall, d.p.base, d.start, dx / scale, dy / scale, others, d.wall.height_mm - hang.centre_mm, SNAP_PX / scale);
      d.offset = got.offset;
      paint(() => {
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

  /** The keys of the walls: true when one was taken. */
  export function key(e: KeyboardEvent): boolean {
    if (drag && e.key === "Escape") {
      cancelDrag();
      say("Drag cancelled");
      return true;
    }
    // Keys typed in a field (a size, the arrangement's list) are the field's.
    if (typingIn(e)) return false;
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
    if ((e.key === "Delete" || e.key === "Backspace") && selPrint && !readOnly) {
      leaveOut([selPrint.slot]);
      return true;
    }
    if (e.key === "Escape" && sel) {
      sel = null;
      return true;
    }
    return false;
  }

  // The wall's own settings, and the room's walls.
  let wallName = $state("");
  let wallW = $state("");
  let wallH = $state("");
  let wallGap = $state("");
  let seenWall = "";
  $effect(() => {
    const w = wall;
    const now = w ? `${w.id}|${w.name}|${w.width_mm}|${w.height_mm}|${w.arrange.gap_mm}` : "";
    if (now === seenWall) return;
    seenWall = now;
    if (!w) return;
    wallName = w.name;
    wallW = cm(w.width_mm);
    wallH = cm(w.height_mm);
    wallGap = cm(w.arrange.gap_mm);
  });
  function setWall(change: { kind?: ArrangeKind; align?: Align } = {}) {
    const w = wall;
    if (!w || readOnly) return;
    const width = parseCm(wallW);
    const height = parseCm(wallH);
    const gap = wallGap.trim() === "0" ? 0 : parseCm(wallGap);
    if (width == null || height == null || gap == null) {
      say("Width, height and gap are in cm");
      return;
    }
    const arrange = { kind: change.kind ?? w.arrange.kind, align: change.align ?? w.arrange.align, gap_mm: gap };
    const name = wallName.trim() || w.name;
    if (name === w.name && width === w.width_mm && height === w.height_mm && JSON.stringify(arrange) === JSON.stringify(w.arrange)) return;
    void act([{ action: "set_wall", wall: w.id, name, width_mm: width, height_mm: height, arrange }], "Wall", () => `${name}: ${cm(width)} × ${cm(height)} cm, ${kindText(arrange.kind).toLowerCase()}`);
  }
  const enter = (e: KeyboardEvent) => {
    if (e.key === "Enter") (e.currentTarget as HTMLElement).blur();
    e.stopPropagation();
  };
  function setKind(type: string) {
    const w = wall;
    if (!w) return;
    const k = w.arrange.kind;
    const kind: ArrangeKind =
      type === "rows" ? { type: "rows", n: k.type === "rows" ? k.n : 2 } : type === "grid" ? { type: "grid", cols: k.type === "grid" ? k.cols : 3 } : type === "symmetric" ? { type: "symmetric" } : { type: "row" };
    setWall({ kind });
  }
  function setCount(n: number) {
    const k = wall?.arrange.kind;
    if (!k || !Number.isFinite(n) || n < 1) return;
    if (k.type === "rows") setWall({ kind: { type: "rows", n: Math.min(10, n) } });
    else if (k.type === "grid") setWall({ kind: { type: "grid", cols: Math.min(20, n) } });
  }
  function addWall() {
    const w = wall;
    const before = w ? (walls[cur + 1]?.id ?? null) : null;
    const name = `Wall ${walls.length + 1}`;
    void act([{ action: "add_wall", before, name, width_mm: w?.width_mm ?? 5000, height_mm: w?.height_mm ?? 3000 }], "Add wall", () => `${name} added after ${w?.name ?? "the last wall"}: the story flows onto it`).then((ok) => {
      if (ok) go(cur + 1);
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

  // A print's own frame.
  let customW = $state("");
  let customH = $state("");
  function setSize(size: PrintSize | null) {
    const p = selPrint;
    if (!p) return;
    void act([{ action: "set_print_size", slots: [p.slot], size }], "Print size", () => (size ? `Print ${p.number}: ${sizeText(size)}` : `Print ${p.number} takes the show's frame again`));
  }
  function setCustom() {
    const [w, h] = [parseCm(customW), parseCm(customH)];
    if (w == null || h == null) return void say("A custom frame is width × height in cm");
    setSize({ type: "custom", w_mm: w, h_mm: h });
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

  // How the show is hung.
  let hangForm = $state<{ centre: string; mat: string; face: string; side: string; top: string; floor: string; start: WallStart; frame: PrintSize; fw: string; fh: string } | null>(null);
  function openHang() {
    listOpen = false;
    if (hangOpen) return void (hangOpen = false);
    if (!hang) return;
    const f = hang.frame;
    hangForm = {
      centre: cm(hang.centre_mm),
      mat: cm(hang.mat_mm),
      face: cm(hang.face_mm),
      side: cm(hang.side_mm),
      top: cm(hang.top_mm),
      floor: cm(hang.floor_mm),
      start: hang.chapter_start,
      frame: f,
      fw: f.type !== "unknown" ? cm(f.w_mm) : "",
      fh: f.type !== "unknown" ? cm(f.h_mm) : "",
    };
    hangOpen = true;
  }
  function applyHang() {
    const f = hangForm;
    if (!f || readOnly) return;
    const mm = (t: string) => (t.trim() === "0" ? 0 : parseCm(t));
    const v = { centre: mm(f.centre), mat: mm(f.mat), face: mm(f.face), side: mm(f.side), top: mm(f.top), floor: mm(f.floor) };
    if (Object.values(v).some((x) => x == null)) return void say("The hang's sizes are in cm");
    let frame = f.frame;
    if (frame.type === "custom") {
      const [w, h] = [parseCm(f.fw), parseCm(f.fh)];
      if (w == null || h == null) return void say("The show's frame is width × height in cm");
      frame = { type: "custom", w_mm: w, h_mm: h };
    }
    const next: Hang = { centre_mm: v.centre!, mat_mm: v.mat!, face_mm: v.face!, side_mm: v.side!, top_mm: v.top!, floor_mm: v.floor!, chapter_start: f.start, frame };
    void act([{ action: "set_hang", hang: next }], "Hang", () => `Hung on a line ${cm(next.centre_mm)} cm from the floor, in ${sizeText(frame)} frames`).then((ok) => {
      if (ok) hangOpen = false;
    });
  }

  async function copyList() {
    if (!hung) return;
    try {
      await navigator.clipboard.writeText(printList(hung, nameOf));
      say("The print list is copied: it pastes into a spreadsheet");
    } catch (e) {
      fail(e);
    }
  }
  const openAt = (e: MouseEvent, what: "changes" | "out" | "unplaced") => {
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
        <span class="chip ok" title="No changes of its own: the walls hang the story as it is">✓ follows the story</span>
      {/if}
      {#if leftOut.length}
        <button class="chip out" aria-haspopup="menu" title="Slots of the story these walls leave out: restore them here" onclick={(e) => openAt(e, "out")}>{leftOut.length} left out ▾</button>
      {/if}
      {#if hung.unplaced.length}
        <button class="chip out" aria-haspopup="menu" title="Prints no wall has room for: add a wall, make one wider, or let a pinned wall go" onclick={(e) => openAt(e, "unplaced")}>{hung.unplaced.length} without a wall ▾</button>
      {/if}
      <span class="tools">
        <span class="seg" role="group" aria-label="View">
          <button class="toggle" class:on={!oneWall} aria-pressed={!oneWall} title="The room's walls in a strip on top, the wall picked big below" onclick={() => setOneWall(false)}>Room</button>
          <button class="toggle" class:on={oneWall} aria-pressed={oneWall} title="One wall at a time, with tabs (← → or Page Up/Down go between walls)" onclick={() => setOneWall(true)}>One wall</button>
        </span>
        <button class="toggle" class:on={hangOpen} aria-expanded={hangOpen} aria-haspopup="dialog" title="The centre line, the show's frame, mats, and how chapters start" onclick={openHang}>Hang ▾</button>
        <button class="toggle" class:on={listOpen} aria-expanded={listOpen} aria-haspopup="dialog" title="What to frame: every print with its frame and mat opening" onclick={() => { hangOpen = false; listOpen = !listOpen; }}>Print list ▾</button>
      </span>
    </div>
    {#if layout.version_gone}<p class="note">The version these walls hung was deleted: they hang “{names.get(layout.version) ?? "?"}” now.</p>{/if}
    {#if layout.view.read_only}<p class="note">These walls cannot be changed here: they {layout.view.read_only}.</p>{/if}

    {#if hangOpen && hangForm}
      {@const f = hangForm}
      <div class="panel" role="dialog" aria-label="Hang">
        <b>Hang <span class="muted">· {info.meta.name}</span></b>
        <div class="grid">
          <label>Centre line <input bind:value={f.centre} onkeydown={enter} disabled={readOnly} /> cm from the floor</label>
          <span class="row">
            <span class="muted">Frame</span>
            {#each STANDARD_SIZES as [w, h] (`${w}x${h}`)}
              {@const s = { type: "standard", w_mm: w, h_mm: h } as PrintSize}
              <button class="toggle" class:on={sameSize(f.frame, s)} disabled={readOnly} onclick={() => (f.frame = s)}>{cm(w)}×{cm(h)}</button>
            {/each}
            <button class="toggle" class:on={f.frame.type === "custom"} disabled={readOnly} onclick={() => (f.frame = { type: "custom", w_mm: parseCm(f.fw) ?? 500, h_mm: parseCm(f.fh) ?? 700 })}>Custom</button>
            {#if f.frame.type === "custom"}
              <input class="n" bind:value={f.fw} onkeydown={enter} aria-label="Frame width, cm" /> × <input class="n" bind:value={f.fh} onkeydown={enter} aria-label="Frame height, cm" /> cm
            {/if}
          </span>
          <label>Mat at least <input bind:value={f.mat} onkeydown={enter} disabled={readOnly} /> cm</label>
          <label>Frame face <input bind:value={f.face} onkeydown={enter} disabled={readOnly} /> cm</label>
          <label>Clear at the sides <input bind:value={f.side} onkeydown={enter} disabled={readOnly} /> cm, under the ceiling <input bind:value={f.top} onkeydown={enter} disabled={readOnly} /> cm, above the floor <input bind:value={f.floor} onkeydown={enter} disabled={readOnly} /> cm</label>
          <span class="row">
            <span class="muted">Chapters</span>
            <button class="toggle" class:on={f.start === "new_wall"} disabled={readOnly} onclick={() => (f.start = "new_wall")}>Start a new wall</button>
            <button class="toggle" class:on={f.start === "continue"} disabled={readOnly} onclick={() => (f.start = "continue")}>Run on</button>
          </span>
        </div>
        <p class="muted small">A standard frame turns with the photo; a custom one hangs as given. The mat's opening is cut to the photo, the mat at least as wide as set.</p>
        <span class="row end">
          <button onclick={() => (hangOpen = false)}>Cancel</button>
          <button class="primary" disabled={readOnly} onclick={applyHang}>Apply</button>
        </span>
      </div>
    {/if}
    {#if listOpen}
      <div class="panel list" role="dialog" aria-label="Print list">
        <b>Print list <span class="muted">· {frameCounts(hung).join(", ") || "nothing hung"}</span></b>
        <div class="table" role="table">
          <div class="tr th" role="row"><span role="columnheader">Wall</span><span role="columnheader">No.</span><span role="columnheader">Photo</span><span role="columnheader">Frame</span><span role="columnheader">Opening</span></div>
          {#each walls as w (w.id)}
            {#each w.prints as p (p.slot)}
              <div class="tr" role="row">
                <span role="cell">{w.name}</span><span role="cell">{p.number}</span><span role="cell">{p.key ? nameOf(p.key) : "(wanted)"}</span>
                <span role="cell">{cm(p.glass[0])} × {cm(p.glass[1])} cm{#if p.own_size}<i class="own"> own</i>{/if}</span>
                <span role="cell" class:bad={p.too_small}>{cm(p.opening.w)} × {cm(p.opening.h)} cm</span>
              </div>
            {/each}
          {/each}
        </div>
        <span class="row end">
          <button onclick={() => (listOpen = false)}>Close</button>
          <button class="primary" onclick={copyList}>Copy</button>
        </span>
      </div>
    {/if}

    {#if oneWall}
      <div class="tabs" role="tablist" aria-label="Walls">
        <button class="mini" aria-label="Wall before" disabled={cur <= 0} onclick={() => go(cur - 1)}>‹</button>
        {#each walls as w, i (w.id)}
          <button class="wtab" class:on={i === cur} role="tab" aria-selected={i === cur} onclick={() => go(i)}>{w.name}{#if w.pinned}<i class="pin" title="Pinned"> •</i>{/if}</button>
        {/each}
        <button class="mini" aria-label="Wall after" disabled={cur >= walls.length - 1} onclick={() => go(cur + 1)}>›</button>
        {#if !readOnly}<button class="mini" title="A new wall after this one" onclick={addWall}>+ Wall</button>{/if}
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
        {#if !readOnly}<button class="radd" title="A new wall after the one picked" onclick={addWall}>+ Wall</button>{/if}
      </div>
    {/if}

    {#if wall}
      {@const w = wall}
      {@const k = w.arrange.kind}
      {@const room = clearRoom(w, hang)}
      <div class="ebar" aria-label="Wall">
        <input class="wname" bind:value={wallName} onblur={() => setWall()} onkeydown={enter} disabled={readOnly} aria-label="Wall name" />
        <label class="muted">W <input class="n" bind:value={wallW} onblur={() => setWall()} onkeydown={enter} disabled={readOnly} aria-label="Wall width, cm" /></label>
        <label class="muted">H <input class="n" bind:value={wallH} onblur={() => setWall()} onkeydown={enter} disabled={readOnly} aria-label="Wall height, cm" /> cm</label>
        <span class="sep" aria-hidden="true"></span>
        <select aria-label="Arrangement" value={k.type} disabled={readOnly} onchange={(e) => setKind(e.currentTarget.value)}>
          <option value="row">One row</option>
          <option value="rows">Rows</option>
          <option value="grid">Grid</option>
          <option value="symmetric">Symmetric</option>
        </select>
        {#if k.type === "rows" || k.type === "grid"}
          <input class="n" type="number" min="1" max={k.type === "rows" ? 10 : 20} value={k.type === "rows" ? k.n : k.cols} disabled={readOnly} aria-label={k.type === "rows" ? "Rows" : "Columns"} onkeydown={(e) => e.stopPropagation()} onchange={(e) => setCount(Number(e.currentTarget.value))} />
          <span class="muted">{k.type === "rows" ? "rows" : "across"}</span>
        {/if}
        <span class="seg" role="group" aria-label="Align">
          {#each [["top", "Tops"], ["centre", "Centres"], ["bottom", "Bottoms"]] as [a, label] (a)}
            <button class="toggle" class:on={w.arrange.align === a} disabled={readOnly} onclick={() => setWall({ align: a as Align })}>{label}</button>
          {/each}
        </span>
        <label class="muted">gap <input class="n" bind:value={wallGap} onblur={() => setWall()} onkeydown={enter} disabled={readOnly} aria-label="Gap, cm" /> cm</label>
        {#if w.pinned}
          <span class="chip pin" title="Keeps its prints whatever the story does: Reset wall lets it follow again">pinned</span>
          {#if !readOnly}<button class="toggle" onclick={() => resetWall()}>Reset wall</button>{/if}
        {/if}
        {#each w.review as why (why)}<span class="chip review">{wallReviewText(why)}</span>{/each}
        {#if w.over_w > 0 || w.over_h > 0}
          <span class="chip out" title="The prints reach past the wall's clear room">{w.over_w > 0 ? `${cm(w.over_w)} cm too wide` : ""}{w.over_w > 0 && w.over_h > 0 ? ", " : ""}{w.over_h > 0 ? `${cm(w.over_h)} cm too high` : ""}</span>
        {/if}
        {#if !readOnly}
          <span class="tools">
            <button class="mini" title="Move this wall back in the room" disabled={cur <= 0} onclick={() => moveWall(-1)}>← Move</button>
            <button class="mini" title="Move this wall on in the room" disabled={cur >= walls.length - 1} onclick={() => moveWall(1)}>Move →</button>
            <button class="mini danger" title="Take this wall away: its prints flow onto the walls after it" disabled={walls.length < 2} onclick={removeWall}>Remove</button>
          </span>
        {/if}
      </div>

      <div class="stage" bind:clientWidth={stageW} bind:clientHeight={stageH}>
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (the wall takes the keys: arrows, Delete) -->
        <div
          class="wall"
          role="application"
          aria-label="{w.name}, {cm(w.width_mm)} by {cm(w.height_mm)} cm: drag a print to move it, Alt and drag to trade places"
          tabindex="0"
          bind:this={wallEl}
          style="width:{px(w.width_mm)}px;height:{px(w.height_mm)}px"
          onpointerdown={down}
          onpointermove={moveTo}
          onpointerup={up}
          onpointercancel={() => cancelDrag()}
          onlostpointercapture={() => drag && cancelDrag()}
        >
          <span class="clear" style="left:{px(room.x)}px;top:{px(room.y)}px;width:{px(room.w)}px;height:{px(room.h)}px"></span>
          <span class="centre" style="top:{px(w.height_mm - hang.centre_mm)}px" title="Centre line, {cm(hang.centre_mm)} cm from the floor"></span>
          <span class="floor-label muted">{cm(hang.centre_mm)} cm</span>
          {#each w.prints as p (p.slot)}
            {@const s = shift(p)}
            {@const ph = photoOf(p)}
            {@const face = (p.frame.w - p.glass[0]) / 2}
            <div
              class="print"
              class:sel={sel === p.slot}
              class:swap={swapTo === p.slot}
              class:moving={live?.slot === p.slot}
              class:bad={p.off_wall || p.too_small}
              data-slot={p.slot}
              style="left:{px(p.frame.x + s.dx)}px;top:{px(p.frame.y + s.dy)}px;width:{px(p.frame.w)}px;height:{px(p.frame.h)}px;border-width:{Math.max(1, px(face))}px"
              title="{p.number}. {p.key ? nameOf(p.key) : 'Wanted photo'} · {cm(p.glass[0])} × {cm(p.glass[1])} cm{p.own_size ? ' (its own)' : ''}{p.shape_known ? '' : ' · shape not known, taken as 3:2'}{p.off_wall ? ' · off the clear room' : ''}{p.too_small ? ' · the mat leaves no room for the photo' : ''}"
            >
              <span class="opening" style="left:{px(p.opening.x - p.frame.x - face)}px;top:{px(p.opening.y - p.frame.y - face)}px;width:{px(p.opening.w)}px;height:{px(p.opening.h)}px">
                {#if ph?.row != null}
                  <img src={px(p.opening.w) > 220 ? api.previewUrl(ph.row) : api.thumbUrl(ph.row)} alt="" decoding="async" draggable="false" />
                {:else if !p.key}
                  <span class="wanted">?</span>
                {/if}
              </span>
              <span class="num">{p.number}</span>
              {#if breaksAfter.has(p.slot)}<span class="brk" title="A break after it: the next print starts a new wall">⏎</span>{/if}
            </div>
          {/each}
          {#each guides as g, i (i)}
            {#if "x" in g}<span class="guide v" style="left:{px(g.x)}px"></span>{:else}<span class="guide h" style="top:{px(g.y)}px"></span>{/if}
          {/each}
          {#if !w.prints.length}
            <span class="empty muted">{w.pinned ? "Pinned, and nothing left on it: Reset wall lets the story flow onto it again" : "Nothing hangs here: the story ends before this wall"}</span>
          {/if}
        </div>
      </div>

      {#if selPrint}
        {@const p = selPrint}
        {@const own = ownSizes[p.slot] ?? null}
        <div class="ebar pbar" aria-label="Print">
          <b>{p.number}. {p.key ? nameOf(p.key) : "Wanted photo"}</b>
          <span class="muted">{cm(p.glass[0])} × {cm(p.glass[1])} cm, opening {cm(p.opening.w)} × {cm(p.opening.h)}</span>
          <span class="sep" aria-hidden="true"></span>
          <span class="muted">Frame</span>
          <button class="toggle" class:on={!own} disabled={readOnly} title="The show's frame ({sizeText(hang.frame)})" onclick={() => setSize(null)}>Show's</button>
          {#each STANDARD_SIZES as [sw, sh] (`${sw}x${sh}`)}
            {@const s = { type: "standard", w_mm: sw, h_mm: sh } as PrintSize}
            <button class="toggle" class:on={sameSize(own, s)} disabled={readOnly} onclick={() => setSize(s)}>{cm(sw)}×{cm(sh)}</button>
          {/each}
          <input class="n" placeholder="w" bind:value={customW} onkeydown={(e) => { e.stopPropagation(); if (e.key === "Enter") setCustom(); }} disabled={readOnly} aria-label="Custom width, cm" />×<input class="n" placeholder="h" bind:value={customH} onkeydown={(e) => { e.stopPropagation(); if (e.key === "Enter") setCustom(); }} disabled={readOnly} aria-label="Custom height, cm" />
          <button class="toggle" class:on={own?.type === "custom"} disabled={readOnly} title="A frame of this size, as given (not turned)" onclick={setCustom}>Custom</button>
          {#if !readOnly}
            <span class="tools">
              {#if p.offset[0] !== 0 || p.offset[1] !== 0}<button class="mini" onclick={resetPrint}>Reset print</button>{/if}
              <button class="mini" class:on={breaksAfter.has(p.slot)} title="The next print starts a new wall, on these walls only" onclick={() => breakAfter(p)}>{breaksAfter.has(p.slot) ? "Remove break" : "Break after"}</button>
              <button class="mini" title="Out of these walls only: the story keeps it" onclick={() => leaveOut([p.slot])}>Leave out</button>
            </span>
          {/if}
        </div>
      {:else}
        <!-- Always there, so picking a print does not shrink the wall under the pointer. -->
        <div class="ebar pbar" aria-label="Print">
          <span class="muted">{w.prints.length ? "Pick a print: drag to move it, Alt+drag onto another to trade places, the arrows nudge it" : ""}</span>
        </div>
      {/if}
    {/if}
  {:else if layout}
    <p class="note">These walls cannot be shown: {layout.view.read_only ?? "they were laid out by a newer C1 Studio"}.</p>
  {/if}
</div>

{#if menu?.what === "changes" && layout}
  <Menu x={menu.x} y={menu.y} class="changes" title="“{info.meta.name}”: {plural(changes.length, 'change')} vs story" onclose={() => (menu = null)}>
    {#each changes as c, i (i)}
      <div class="menu-note">{changeText(c, slotLabel, (s: SectionId) => titles.get(s) ?? "")}</div>
      {#if appliesToStory(c)}
        <button role="menuitem" disabled={readOnly} title="Make it the story's: every book and exhibition that follows the story gets it" onclick={() => { menu = null; applyToStory(c); }}>Apply to story</button>
      {/if}
      <button role="menuitem" disabled={readOnly} title="Drop it from these walls: they show the story there again" onclick={() => { menu = null; followStory([c]); }}>Follow story</button>
    {/each}
    {#if changes.length > 1}
      <div class="menu-sep" role="separator"></div>
      <button role="menuitem" disabled={readOnly} onclick={() => { menu = null; followStory(changes); }}>Follow story everywhere ({changes.length})</button>
    {/if}
  </Menu>
{:else if menu?.what === "out"}
  <Menu x={menu.x} y={menu.y} title="Left out of these walls" onclose={() => (menu = null)}>
    {#each leftOut as id (id)}
      <button role="menuitem" disabled={readOnly} onclick={() => { menu = null; bringBack([id]); }}>Restore {slotLabel(id)}</button>
    {/each}
    {#if leftOut.length > 1}
      <div class="menu-sep" role="separator"></div>
      <button role="menuitem" disabled={readOnly} onclick={() => { menu = null; bringBack(leftOut); }}>Restore all ({leftOut.length})</button>
    {/if}
  </Menu>
{:else if menu?.what === "unplaced" && hung}
  <Menu x={menu.x} y={menu.y} title="{plural(hung.unplaced.length, 'print')} without a wall" onclose={() => (menu = null)}>
    {#each hung.unplaced as u (u.slot)}
      <div class="menu-note">{slotLabel(u.slot)}: {unplacedText(u.why)}</div>
    {/each}
    {#if !readOnly}
      <div class="menu-sep" role="separator"></div>
      <button role="menuitem" onclick={() => { menu = null; go(walls.length - 1); addWall(); }}>Add a wall at the end</button>
      {#each walls.filter((w) => w.pinned) as w (w.id)}
        <button role="menuitem" onclick={() => { menu = null; resetWall(w); }}>Reset {w.name} (let it follow the story)</button>
      {/each}
    {/if}
  </Menu>
{/if}

<style>
  .walls-ed { flex: 1 1 auto; min-width: 0; min-height: min-content; display: flex; flex-direction: column; position: relative; }
  .muted { color: var(--muted); }
  .small { font-size: 11px; margin: 0; }
  .top, .ebar, .tabs { flex: none; display: flex; align-items: center; flex-wrap: wrap; gap: 6px 8px; padding: 5px 12px; border-bottom: 1px solid var(--line); }
  .ebar { min-height: 37px; font-size: 12px; }
  .top .tools, .ebar .tools { margin-left: auto; display: flex; gap: 6px; }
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
  .toggle:focus-visible, .mini:focus-visible, .chip:focus-visible, .wtab:focus-visible, .rwall:focus-visible { outline: 2px solid var(--queued); outline-offset: 1px; }
  .seg { display: inline-flex; gap: 2px; }
  .danger { color: #ff9b9b; }
  input.n { width: 46px; }
  input.wname { width: 120px; }
  select { font-size: 12px; }

  .panel { flex: none; display: flex; flex-direction: column; gap: 8px; padding: 10px 14px; border-bottom: 1px solid var(--line); background: #1c1c1c; font-size: 12px; }
  .panel .grid { display: flex; flex-direction: column; gap: 6px; }
  .panel input { width: 52px; }
  .row { display: flex; align-items: center; flex-wrap: wrap; gap: 6px; }
  .row.end { justify-content: flex-end; }
  .list .table { max-height: 220px; overflow: auto; border: 1px solid var(--line); }
  .list .tr { display: grid; grid-template-columns: 1fr 44px 2fr 1.3fr 1.3fr; gap: 8px; padding: 2px 8px; }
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

  .stage { flex: 1 1 auto; min-height: 220px; display: grid; place-items: center; overflow: hidden; background: #141414; position: relative; }
  .wall { position: relative; background: #ece8e1; box-shadow: 0 10px 30px #000a; user-select: none; touch-action: none; outline: none; }
  .wall:focus-visible { box-shadow: 0 0 0 2px var(--queued), 0 10px 30px #000a; }
  .clear { position: absolute; border: 1px dashed #9a948a88; pointer-events: none; }
  .centre { position: absolute; left: 0; right: 0; border-top: 1px dashed #6ea8ffaa; pointer-events: none; }
  .floor-label { position: absolute; right: 4px; bottom: 2px; font-size: 10px; }
  .print { position: absolute; box-sizing: border-box; border: solid #2b2926; background: #fbfaf7; cursor: move; box-shadow: 0 2px 6px #0005; }
  .print.sel { outline: 2px solid var(--queued); outline-offset: 2px; z-index: 5; }
  .print.swap { outline: 2px dashed #ffc46b; outline-offset: 2px; }
  .print.moving { z-index: 6; opacity: 0.92; }
  .print.bad { box-shadow: 0 0 0 2px #ff6b6b; }
  .opening { position: absolute; overflow: hidden; background: #ddd8cf; pointer-events: none; }
  .opening img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .wanted { position: absolute; inset: 0; display: grid; place-items: center; color: #8d867b; border: 1px dashed #a39c90; }
  .num { position: absolute; left: 2px; top: 1px; font-size: 9px; color: #bbb; pointer-events: none; }
  .brk { position: absolute; right: -14px; top: 50%; margin-top: -7px; font-size: 11px; color: #ffc46b; pointer-events: none; }
  .guide { position: absolute; pointer-events: none; z-index: 7; }
  .guide.v { top: 0; bottom: 0; border-left: 1px solid #ff5fa2; }
  .guide.h { left: 0; right: 0; border-top: 1px solid #ff5fa2; }
  .empty { position: absolute; inset: 0; display: grid; place-items: center; font-size: 12px; padding: 12px; text-align: center; }
  /* One line whatever is picked: the wall keeps its size. */
  .pbar { flex-wrap: nowrap; overflow-x: auto; white-space: nowrap; height: 37px; box-sizing: border-box; }
  .pbar b { max-width: 260px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
