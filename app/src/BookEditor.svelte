<script lang="ts" module>
  /** The spread each book showed last, by book: its tab opens on it again. */
  const lastSpread = new Map<string, string>();
</script>

<script lang="ts">
  // A book tab of the Projects tab: one book (edition) laying out the version's story as
  // spreads, and the spread editor; the tab docks the story strip under it (StoryStrip) and
  // reaches the book through the functions this exports. Spreads follow the sequence until changed:
  // a template, a frame moved or resized, two photos swapped, a caption moved pin the spread
  // (the strip shows a pin), and "Reset to template" lets it follow again. A crop, a caption's
  // words and an alternate chosen pin nothing. Every change is one revision of the book
  // (Ctrl+Z); drags change only the page while they last and send one change when let go.
  // A book follows its story (the version's sequence) live, with changes of its own: slots
  // left out or put elsewhere, pages of its own (blank, text) and breaks, chapter pages taken
  // out (a page's menu, right-click). The book bar's "changes vs story" chip lists them, each
  // to Apply to story (a move, a slot left out) or Follow story (drop it); the "left out"
  // chip brings slots left out back. How chapters open (Chapter start), the first page and
  // how photos pair on spreads (Pairs) are the book's, in Book setup.
  // Each photo page takes the book's Default layout (Book setup) or one of its own, kept
  // by its page number: the layout bar under the spreads gives it to the page shown, or to
  // the pages picked (Ctrl+click, Shift+click, the page menu), all in one change.
  import { MediaQuery } from "svelte/reactivity";
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import * as api from "./lib/api";
  import { plural } from "./lib/format";
  import type {
    BookAction, BookCrop, BookFormat, BookPhoto, BookRect, BookTemplate, ChapterOpening, EditionInfo, EditionLayout, FrameId, LaidFrame, LaidSpread,
    CaptionMode, CoverKey, FirstPage, InsertId, PageDefault, PageInfo, Pairing, Place, Project, ProjectDoc, SectionId, Slot, SlotId, StoryChange, VersionId,
  } from "./lib/api";
  import Menu from "./Menu.svelte";
  import TextStylesWindow from "./TextStyles.svelte";
  import TextBar from "./TextBar.svelte";
  import { CAPTION_FIT_MIN_PT, FIT_MIN_PT, FOLIO_IN, cqwOf, folioNumber, fitMaxCqw, folioAlign, fontsIn, frameLook, hidesItself, largestFitting, lookVars, ownOf, textOf } from "./lib/textStyle";
  import { MIN_FRAME_MM, MIN_TEXT_MM, SOFT_PPI, frameShape, moved, nearCut, pageMargins, resized, type Guide, type Handle } from "./lib/book";
  import { centred, clamped, fitZoom, panned, placement, ppi, scaled } from "./lib/bookCrop";
  import {
    CAPTION_SOURCE, CHAPTER_START, FORMAT_PRESETS, INSERT_NAMES, appliesToStory, changeText, nearOf, PAGE_TEMPLATES, aspectOf, captionSource, captionText, chapterName, chapterPageOn, chooseKey,
    cornerScale, cropOf, cycledKey, formatProblem, formatText, frameAt, heavyCut, isPhoto, isText, needsSharp, nudged, offeredLayouts, pagesText, removedChapterPages,
    reviewTitle, sameCrop, sameFormat, sideOf, slotOf, stripWindow, takesPhoto, templateFrames, templateName,
    anchorsOf, chapterKeys, defaultLayoutName, droppedLayouts, droppedText, keysBetween, keysLeading, layoutEffect, layoutPages,
    leadOf, ownLayouts, pageCount, shiftedLayouts, shiftedText, type LayoutPage,
    FASTENINGS, pageCountText, pageFit, withPreset,
  } from "./lib/bookView";
  import { keepFlag, readFlag } from "./lib/stored";
  import { typingIn } from "./lib/keys";
  import { editable, trimEnd } from "./lib/editable";
  import TextTool from "./TextTool.svelte";
  import CoverBar from "./CoverBar.svelte";
  import CoverPageView from "./CoverPageView.svelte";
  import { COVER_LAYOUTS, MAIN, changedPage, changedText, coverIndex, coverName, coverSide, newCover, asShown, onPage, textsOf, stopAt, stopsOf, textAt, tightBox, type Stop } from "./lib/cover";
  import { leaveHiddenReview, previewKeyAction, revealForReview, type HiddenReview } from "./lib/projectsUx";
  import { slotName } from "./lib/storyboard";

  let {
    project,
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
    onqueued,
    onexport,
    onstory,
    onstoryedit,
    onchanged,
    onslot,
  }: {
    project: Project;
    /** The book shown (the tab's). */
    info: EditionInfo;
    /** The version open in the tab (its pool is docked beside the book). */
    doc: ProjectDoc | null;
    docVersion: VersionId | null;
    names: Map<VersionId, string>;
    /** Bumped after edits in the library: captions and photos are read again. */
    libVersion: number;
    /** The book as laid out last: the tab's story strip draws its order and changes. */
    layout?: EditionLayout | null;
    /** Whether the book shown can be undone, redone now: the tab's ↶ ↷ read them. */
    canUndo?: boolean;
    canRedo?: boolean;
    say: (text: string) => void;
    onerror: (text: string) => void;
    /** A caption was queued for the source ("Save to C1"). */
    onqueued: () => Promise<void> | void;
    /** Opens "Export…" for this book. */
    onexport?: () => void;
    /** The story (the version's sequence) was changed from the book (Apply to story): the
     *  tab reads it again. */
    onstory?: () => void;
    /** A change to the story made from the book (a missing photo's note): the tab makes it
     *  on the version it shows, as its own change (its Ctrl+Z undoes it). */
    onstoryedit?: (ops: api.ProjectOp[], label: string) => Promise<boolean>;
    /** The book was changed (`undone`: by an undo or redo; `withStory`: with the story, by
     *  Apply to story): the tab counts its changes again and keeps the change for its own
     *  Ctrl+Z. */
    onchanged?: (undone: boolean, withStory?: boolean) => void;
    /** A frame showing a slot of the story was picked: the strip picks its tile. */
    onslot?: (slot: SlotId) => void;
  } = $props();

  const fail = (e: unknown) => onerror(String(e));

  let edition = $derived<string>(info.id);
  /** The doc of the version the book lays out, when it is not the one open in the tab. */
  let ownDoc = $state.raw<{ version: VersionId; doc: ProjectDoc } | null>(null);
  let photos = $state.raw(new Map<string, BookPhoto>());
  /** The spread shown, by id (kept through a relayout), and its place when the id is gone. */
  let curId = $state<string | null>(null);
  let curAt = $state(0);
  let sel = $state<FrameId | null>(null);
  /** The page the template strip sets: left or right. */
  let side = $state<0 | 1>(1);
  let guidesOn = $state(!readFlag("book-guides-off"));
  /** Hidden texts and page numbers drawn faintly (else not at all). */
  let showHidden = $state(false);
  /** Hidden frames temporarily revealed for an export warning, restored after leaving that spread. */
  let hiddenReview: HiddenReview | null = null;
  function toggleHidden() {
    hiddenReview = null;
    showHidden = !showHidden;
  }
  let previewing = $state(false);
  let previewButton = $state<HTMLButtonElement>();
  let setupButton = $state<HTMLButtonElement>();
  let formatButton = $state<HTMLButtonElement>();
  let backToSetupButton = $state<HTMLButtonElement>();
  function togglePreview() {
    if (cropping) done();
    if (coverCrop) keepCoverCrop();
    flushNudge();
    sel = capSel = null;
    previewing = !previewing;
    textTool = null;
    settingsOpen = formatOpen = false;
    previewButton?.focus({ preventScroll: true });
  }

  let formatOpen = $state(false);
  let textStylesOpen = $state(false);
  /** Book setup (First page, Chapter start, Pairs) open. */
  let settingsOpen = $state(false);
  /** A menu open: the changes against the story ("changes"), the slots left out ("out"), or
   *  a page's (right-click on it: `page` is its side). */
  let menu = $state.raw<{ x: number; y: number; changes?: boolean; out?: boolean; count?: boolean; page?: 0 | 1; layouts?: 0 | 1; at?: { x: number; y: number }; cover?: CoverKey } | null>(null);

  let book = $derived(layout?.book ?? null);
  let format = $derived(book?.format ?? null);
  let spreads = $derived(book?.spreads ?? []);
  let cur = $derived.by(() => {
    if (!spreads.length) return -1;
    const at = curId ? spreads.findIndex((s) => s.id === curId) : -1;
    return at >= 0 ? at : Math.min(curAt, spreads.length - 1);
  });
  // The cover: its pages stand before and after the book's spreads, the inner two on the
  // first and the last where those have an empty page for them. A page of it picked is
  // `onCover`; by itself on the stage, no spread is shown (`spread` is null).
  let cover = $derived(book?.cover ?? null);
  let coverDoc = $derived(layout?.view.doc.layout.type === "book" ? (layout.view.doc.layout.cover ?? null) : null);
  let onCover = $state<CoverKey | null>(null);
  /** Which text of the page picked is picked itself: `MAIN`, an added one's number, or none. */
  let coverText = $state<number | null>(null);
  /** Where a text is being moved to, until the book has it there. */
  let coverPlace = $state.raw<{ key: CoverKey; n: number; rect: BookRect } | null>(null);
  /** The text of the cover being typed in its place, if one is. */
  let coverEditing = $state(false);
  /** The text tool is on (T): the next click on a page types there; `at`: it types there now. */
  let textTool = $state.raw<{ at: { x: number; y: number } | null } | null>(null);
  /** A nudge by the arrows not sent yet. */
  let coverNudge = 0;
  let coverCrop = $state.raw<BookCrop | null>(null);
  /** The photo `coverCrop` is of. */
  let coverCropOf: string | null = null;
  let stops = $derived(stopsOf(spreads.length, !!cover, !!spreads[0]?.cover, !!book && (spreads.at(-1)?.pages[1] ?? 0) > book.page_count));
  /** The pages drawn for a stop of the cover: the back and the front together where one photo
   *  goes round them. */
  const drawn = (pages: [CoverKey | null, CoverKey | null]): [CoverKey | null, CoverKey | null] =>
    cover?.pages[0].layout === "around" && (pages.includes("front") || pages.includes("back")) ? ["back", "front"] : pages;
  /** The cover page whose stop is shown, while the one picked is drawn there beside it. */
  let onStop = $state<CoverKey | null>(null);
  let stop = $derived(stopAt(stops, !cover || !onCover ? null : onStop && drawn([onCover, null]).includes(onStop) ? onStop : onCover, cur));
  let alone = $derived.by(() => {
    const s = stops[stop];
    return s && "cover" in s ? s.cover : null;
  });
  let sheet = $derived(alone && drawn(alone));
  let spread = $derived<LaidSpread | null>(cur >= 0 && !alone ? spreads[cur] : null);
  /** The page of the cover on the page `s` of the spread `i`, if one is. */
  const insideOn = (i: number, s: 0 | 1): CoverKey | null =>
    !cover ? null : s === 0 ? (i === 0 && spreads[0]?.cover ? "inside_front" : null) : i === spreads.length - 1 && (spreads[i].pages[1] ?? 0) > (book?.page_count ?? 0) ? "inside_back" : null;
  let edoc = $derived(layout ? (layout.version === docVersion ? doc : ownDoc?.version === layout.version ? ownDoc.doc : null) : null);
  let slots = $derived(new Map<SlotId, Slot>((edoc?.sequence.sections ?? []).flatMap((s) => s.slots.map((x) => [x.id, x] as const))));
  let titles = $derived(new Map((edoc?.sequence.sections ?? []).map((s, i) => [s.id, chapterName(s.title, i)])));
  /** How the book opens its chapters, and the chapter pages taken out of it. */
  let chapterStart = $derived<ChapterOpening | null>(layout?.book.chapter_start ?? null);
  let firstPage = $derived<FirstPage | null>(layout?.book.first_page ?? null);
  let pairing = $derived<Pairing | null>(layout?.book.pairing ?? null);
  let fastening = $derived(layout?.book.fastening ?? null);
  /** How its pages come out in its binding; null for a book that does not say. */
  let fit = $derived(layout && fastening && fastening !== "unknown" ? pageFit(layout.book.page_count, layout.book.first_page, fastening) : null);
  /** The story's slots this book leaves out, in its order. */
  let leftOut = $derived((layout?.changes ?? []).flatMap((c) => (c.type === "left_out" ? [c.slot] : [])));
  let removed = $derived(layout && edoc ? removedChapterPages(layout.view.doc, layout.book.spreads, edoc.sequence.sections, layout.book.chapter_start) : []);
  /** How the book differs from its story: the chapter pages out of it are `removed`. */
  let changes = $derived((layout?.changes ?? []).filter((c) => c.type !== "chapter_page"));
  let changeCount = $derived(changes.length + removed.length);
  const onlyLayouts = $derived(!removed.length && changes.every(c => c.type === "slot_layout" || c.type === "page_layout"));
  /** The book's own pages and breaks, by id. */
  let inserts = $derived(new Map((layout?.view.doc.layout.type === "book" ? (layout.view.doc.layout.inserts ?? []) : []).map((i) => [i.id, i])));
  /** Where each slot is in the story, from 1. */
  let storyAt = $derived(new Map((edoc?.sequence.sections ?? []).flatMap((s) => s.slots).map((x, i) => [x.id, i + 1] as const)));
  const slotLabel = (id: SlotId) => {
    const s = slots.get(id);
    return s ? `${storyAt.get(id)}. ${slotName(s, nameOf)}` : "a slot";
  };
  let keptNames = $derived(new Map((edoc?.pool ?? []).map((e) => [e.photo.key, e.photo.name])));
  let readOnly = $derived(!!layout?.view.read_only);

  /** The pages that take layouts, in the book's order, and the book's default layout. */
  let lpages = $derived<LayoutPage[]>(layoutPages(spreads));
  let captionMode = $derived<CaptionMode | null>(layout?.book.captions ?? null);
  let defaultLayout = $derived<PageDefault | null>(layout?.book.default_layout ?? null);
  /** Pages picked for a layout (Ctrl+click, Shift+click, the page menu), by their keys, in
   *  the book's order; `pickFrom`: where a Shift+click's range starts. */
  let picked = $state.raw<number[]>([]);
  let pickFrom = $state<number | null>(null);
  // Keys the book has no more drop out of the pick.
  $effect(() => {
    const have = new Set(lpages.map((p) => p.key));
    const kept = untrack(() => picked).filter((k) => have.has(k));
    if (kept.length !== untrack(() => picked).length) picked = kept;
  });
  let pickedSet = $derived(new Set(picked));
  /** The page shown (the side picked) when it takes a layout. */
  let shownPage = $derived.by<LayoutPage | null>(() => {
    if (!spread) return null;
    const s = spread.cover ? 1 : side;
    return lpages.find((p) => p.at === cur && (p.side === s || p.template === "spread")) ?? null;
  });
  /** The pages the layout bar changes: those picked, else the page shown. */
  let targets = $derived<number[]>(picked.length ? picked : shownPage ? [shownPage.key] : []);
  /** The slot → chapter of the story. */
  let sectionOf = $derived(new Map((edoc?.sequence.sections ?? []).flatMap((s) => s.slots.map((x) => [x.id, s.id] as const))));
  let selFrame = $derived(spread?.frames.find((f) => f.id === sel) ?? null);
  /** Why each caption, grown to hold its words, is not safe from the cut (measured on the page). */
  let capCut = $state<Record<string, string>>({});
  /** Whether a frame holds a story's text. */
  const storyText = (f: LaidFrame) => f.content.type === "slot" && slots.get(f.content.slot)?.kind.type === "text";
  /** The text picked, if a text is: what the text bar styles. */
  let selText = $derived.by(() => {
    if (!spread || !selFrame?.look) return null;
    const of = textOf(spread.id, selFrame.id, selFrame.content, storyText(selFrame));
    if (!of) return null;
    const label =
      of.type === "caption" ? `Caption${selFrame.number ? ` of photo ${selFrame.number}` : ""}` : of.type === "section" ? "Chapter title" : of.type === "slot" ? "Story text" : of.type === "insert" ? "Text page" : addedText(selFrame) ? "Added text" : "Text";
    // The box behind it with none of its own: its kind's, or for a caption on a photo, the
    // light one every caption on a photo gets.
    const kind = of.type === "caption" ? "caption" : of.type === "section" ? "title" : addedText(selFrame) ? "added" : "text";
    const under = book?.looks[kind].back ?? (of.type === "caption" && overPhoto(rectOf(selFrame), spread) ? "#ffffffcc" : null);
    return { of, frame: selFrame, look: selFrame.look, label, under };
  });
  /** Why a text frame is not safe from the cut; "" for one that prints nothing (hidden, a
   *  missing photo's place, an empty frame) or is safe. */
  function cutOf(fr: LaidFrame, r: BookRect, f: BookFormat): string {
    if (fr.hidden || !fr.look || fr.content.type === "empty" || fr.content.type === "slot") return "";
    return nearCut(r, f);
  }
  /** Whether a box `r` lies over one of the photos of `s` (as c1export's `place` asks it). */
  function overPhoto(r: BookRect, s: LaidSpread): boolean {
    return s.frames.some((g) => {
      if (g.content.type !== "slot") return false;
      const q = rectOf(g);
      return r.x < q.x + q.w && q.x < r.x + r.w && r.y < q.y + q.h && q.y < r.y + r.h;
    });
  }
  /** The chapter whose title page is picked: its title's frame, or with no frame picked, the
   *  page the template strip sets. */
  let pageChapter = $derived.by<SectionId | null>(() => {
    if (!spread) return null;
    if (selFrame) return selFrame.content.type === "section" ? selFrame.content.section : null;
    return chapterPageOn(spread, spread.cover ? 1 : side);
  });
  $effect(() => {
    canUndo = !!layout?.view.can_undo && !readOnly;
    canRedo = !!layout?.view.can_redo && !readOnly;
  });

  const nameOf = (key: string) => keptNames.get(key) ?? key;

  // The book: laid out when its tab opens (the tab makes one editor a book), on the spread it
  // showed last; read again when the story changes (the doc, below) or the book lays out
  // another version.
  curId = untrack(() => lastSpread.get(info.id) ?? null);
  layout = null;
  let seenLaysOut = untrack(() => info.lays_out);
  onMount(() => void relayout());
  $effect(() => {
    const v = info.lays_out;
    if (v === seenLaysOut) return;
    seenLaysOut = v;
    untrack(() => relayout());
  });

  /** Counts the reads of the layout: an older one answering late is dropped. */
  let reading = 0;
  /** The layout being read now, if any. */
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
      // The photos of the spread shown first, so it is drawn in place; the rest after.
      const at = curId ? next.book.spreads.findIndex((s) => s.id === curId) : -1;
      const shown = next.book.spreads[at >= 0 ? at : Math.min(curAt, next.book.spreads.length - 1)];
      const onIt = (next.book.cover?.pages ?? []).flatMap((p) => (p.photo?.key ? [p.photo.key] : []));
      await readPhotos([...onIt, ...keysOf(shown ? [shown] : [])]);
      if (n !== reading) return;
      layout = next;
      if (!curId && shown) curId = shown.id;
      if (!next.book.cover) onCover = coverCrop = null;
      if (!coverNudge) coverPlace = null;
      if (onCover && coverText != null && !textAt(next.book.cover!.pages[coverIndex(onCover)], coverText)) coverText = null;
      if (sel && !spread?.frames.some((f) => f.id === sel)) sel = null;
      void readPhotos(keysOf(next.book.spreads));
    } catch (e) {
      fail(e);
    }
  }
  const keysOf = (ss: readonly LaidSpread[]) => [...new Set(ss.flatMap((s) => s.frames.map((f) => f.key).filter((k): k is string => !!k)))];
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
  // The version laid out changed (an edit in the sequence, the pool): laid out again.
  let seenDoc = untrack(() => doc);
  $effect(() => {
    const d = doc;
    if (d === seenDoc) return;
    seenDoc = d;
    // The other version's doc may have changed too while this one was open: read it again.
    ownDoc = null;
    untrack(() => relayout());
  });
  // The project's settings for pairs (the first page, where chapters start) lay it out too.
  const pairsOf = (p: Project) => `${p.meta.first_page ?? "right"}/${p.meta.chapter_start ?? "new_spread"}`;
  let seenPairs = untrack(() => pairsOf(project));
  $effect(() => {
    const now = pairsOf(project);
    if (now === seenPairs) return;
    seenPairs = now;
    untrack(() => relayout());
  });
  // Edits in the library (a caption written to the catalog): captions and photos again.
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

  // Changes: one at a time, in order; the book is read again after each.
  let chain: Promise<unknown> = Promise.resolve();
  /** Makes `actions` in the book, after the changes still on their way; resolves to whether
   *  the book took them (false: refused, or nothing to do). */
  function act(actions: BookAction[], label: string, done?: (before: LaidSpread | null) => string | void, on: string | null = edition): Promise<boolean> {
    // A nudge still waiting goes first: changes reach the book in the order they were made.
    flushNudge();
    const id = on;
    if (!id || id !== edition || readOnly || !actions.length) return Promise.resolve(false);
    const before = spread;
    const made = chain.then(async () => {
      try {
        const was = layout?.view.rev;
        // The pages' own layouts before, and where they were: one the change dropped by
        // itself (its page holds no photo page now) is said.
        const owned = layout ? [...ownLayouts(layout.view.doc).keys()] : [];
        const wasSpreads = spreads;
        const wasPages = lpages;
        const view = await api.projectEditionAct(id, actions, label);
        await relayout();
        // A change joined to the last one (or one that changed nothing) is no step of its own.
        if (view.rev !== was) onchanged?.(false);
        let text = done?.(before);
        if (layout && owned.length) {
          const named = actions.flatMap((a) =>
            a.action === "set_layout" ? a.pages : a.action === "follow_story" && a.change.type === "page_layout" ? [a.change.page] : [],
          );
          const pinned = new Set(spreads.filter((s) => s.pinned).map((s) => s.id));
          const absorbed = wasSpreads.filter((s) => !s.pinned && pinned.has(s.id)).flatMap((s) => s.sides.flatMap((p) => (p.key != null ? [p.key] : [])));
          const dropped = droppedLayouts(owned, ownLayouts(layout.view.doc).keys(), named, absorbed);
          // Those kept by their page numbers, now on another photo (a page before them
          // took more photos, or fewer).
          const shifted = shiftedLayouts(wasPages, lpages, named);
          for (const more of [dropped.length ? droppedText(dropped) : "", shifted.length ? shiftedText(shifted) : ""]) {
            if (more) text = text ? `${text}; ${more}` : more.replace(/^t/, "T");
          }
        }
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
  /** The spread takes the keyboard focus (no strip tile left to give it to). */
  export function home() {
    (spreadEl ?? aloneEl)?.focus({ preventScroll: true });
  }
  // Undo and redo go after the changes still on their way (a drop, a nudge), and ask the
  // book itself: what the window last read may not know of them yet.
  /** Resolve to whether a change was undone (redone): the tab's own Ctrl+Z moves its step
   *  only then. */
  export function undo(): Promise<boolean> {
    return step(api.projectEditionUndo, "Undone", "Nothing to undo in this book");
  }
  export function redo(): Promise<boolean> {
    return step(api.projectEditionRedo, "Redone", "Nothing to redo in this book");
  }
  function step(call: (id: string) => Promise<api.EditionView>, did: string, none: string): Promise<boolean> {
    const id = edition;
    if (!id || readOnly) return Promise.resolve(false);
    flushNudge();
    cancelDrag();
    cropping = coverCrop = null;
    flushCoverNudge();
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
  /** Sends a nudge still waiting and keeps a crop being made; resolves once the book has
   *  every change made so far (before it is copied, say). */
  export function settle(): Promise<unknown> {
    flushNudge();
    if (cropping) done();
    keepWords();
    if (coverCrop) keepCoverCrop();
    return chain;
  }
  /** Resolves once the book is laid out for the story as it is now: the strip's order is
   *  then the book's (a story change lays it out again, after a moment). */
  export async function laidOut(): Promise<void> {
    await tick();
    await chain;
    await laying;
  }

  // The tab's own ways into the book: the story strip's changes of this book only, and
  // what it shows when a tile of the strip is picked.
  /** Makes `actions` in this book, one revision called `label`; `text`, said once done. */
  export function perform(actions: BookAction[], label: string, text?: string): Promise<boolean> {
    return act(actions, label, () => text);
  }
  /** Shows the spread holding the slot `id` (its frame picked); false when the book does not
   *  show it (left out). */
  export function show(id: SlotId): boolean {
    const at = spreads.findIndex((s) => s.slots.includes(id));
    if (at < 0) return false;
    if (at !== cur || onCover) go(at);
    const f = spreads[at].frames.find((x) => x.content.type === "slot" && x.content.slot === id);
    sel = f?.id ?? null;
    if (f) side = spreads[at].cover ? 1 : sideOf(f.rect);
    return true;
  }
  /** Shows the spread holding the book's own page or break `id`. */
  export function showInsert(id: InsertId): boolean {
    const at = spreads.findIndex((s) => s.inserts.includes(id) || s.sides.some((p) => p.insert === id || p.breaks.includes(id)));
    if (at < 0) return false;
    go(at);
    const f = spreads[at].frames.find((x) => x.content.type === "insert" && x.content.insert === id);
    sel = f?.id ?? null;
    return true;
  }

  // Leaving the book's tab: a nudge not sent yet and a crop being made are kept, and the
  // spread shown is where the tab opens again.
  onDestroy(() => {
    flushNudge();
    cancelDrag();
    if (cropping) done();
    if (coverCrop) keepCoverCrop();
    flushCoverNudge();
    if (curId) lastSpread.set(info.id, curId);
  });

  /** Export diagnostics refer to physical pages, including inserts and blanks. */
  export function showPage(page: number) {
    const at = spreads.findIndex((s) => s.pages.includes(page));
    if (at < 0) return say("This page is no longer in the book");
    const target = spreads[at];
    const reveal = revealForReview(showHidden, hiddenReview, target.id, target.frames.some((f) => f.hidden));
    showHidden = reveal.showHidden;
    hiddenReview = reveal.review;
    previewing = settingsOpen = formatOpen = false;
    go(at);
    side = target.pages[0] === page ? 0 : 1;
    say(`Reviewing page ${page}. Reopen Export to check warnings again.`);
    void tick().then(() => spreadEl?.focus());
  }

  // The cover's pages.
  /** The cover sent and not read back yet: the next change is made to it. */
  let sentCover: api.BookCover | null = null;
  function setCover(next: api.BookCover | null, label: string, text: string): Promise<boolean> {
    if (readOnly) return Promise.resolve(false);
    clearTimeout(coverNudge);
    coverNudge = 0;
    sentCover = next;
    return act([{ action: "set_cover", cover: next }], label, () => text).then((ok) => {
      if (sentCover === next) sentCover = null;
      // The button pressed may have gone with the change (Put back, Remove text).
      holdFocus();
      return ok;
    });
  }
  function changeCover(key: CoverKey, change: Partial<api.CoverPage>, text: string) {
    // A crop being made is of the page as it is before this change.
    if (coverCrop) keepCoverCrop();
    // A move by the arrows not sent yet was made before it.
    flushCoverNudge();
    const now = sentCover ?? ($state.snapshot(coverDoc) as api.BookCover | null);
    if (now) void setCover(changedPage(now, key, change), coverName(key), text);
  }
  /** The words being typed are sent while the page they are for is still the one picked. */
  function keepWords() {
    flushCoverNudge();
    const el = document.activeElement as HTMLElement | null;
    if (el?.isContentEditable && el.closest("[data-cover]")) el.blur();
  }
  function pickCover(key: CoverKey, what: "page" | number = "page") {
    keepWords();
    flushNudge();
    if (cropping) done();
    if (coverCrop && key !== onCover) keepCoverCrop();
    sel = capSel = null;
    if (!sheet?.includes(key)) onStop = key;
    onCover = key;
    coverText = typeof what === "number" && !readOnly ? what : null;
    coverEditing = false;
    holdFocus();
  }
  /** The stage takes the focus if what had it is gone: the book's keys go on working. */
  function holdFocus() {
    void tick().then(() => {
      if (document.activeElement === document.body) home();
    });
  }
  function leaveCover() {
    if (!onCover) return;
    keepWords();
    if (coverCrop) keepCoverCrop();
    holdFocus();
    onCover = null;
    coverText = null;
  }
  const pageNow = (key: CoverKey) => (sentCover ?? ($state.snapshot(coverDoc) as api.BookCover))[key];
  function changeCoverText(key: CoverKey, n: number, change: Partial<api.CoverText> | null, text: string) {
    // Before `n` is read: a move not sent yet is of the texts as they are numbered now.
    flushCoverNudge();
    if (coverDoc) changeCover(key, changedText(pageNow(key), n, change), text);
  }
  function placeText(key: CoverKey, n: number, rect: BookRect) {
    changeCoverText(key, n, { at: onPage(rect, coverSide(key)) }, "Text moved");
  }
  function flushCoverNudge() {
    if (!coverNudge) return;
    clearTimeout(coverNudge);
    coverNudge = 0;
    if (coverPlace) placeText(coverPlace.key, coverPlace.n, coverPlace.rect);
  }
  /** The picked text moved by the arrows, `dx`, `dy` mm. */
  function nudgeText(dx: number, dy: number) {
    const [key, n, f] = [onCover, coverText, format];
    if (!key || n == null || !cover || !f || readOnly) return;
    const laid = textAt(cover.pages[coverIndex(key)], n);
    if (!laid) return;
    const side = coverSide(key);
    const el = aloneEl ?? spreadEl;
    const words = el?.querySelector<HTMLElement>(`[data-cover="${key}"] [data-text="${n}"]`);
    const start = coverPlace?.key === key && coverPlace.n === n ? coverPlace.rect : laid.placed || !words || laid.look.size === "auto" ? laid.rect : (tightBox(words, laid.look, side) ?? laid.rect);
    const at = onPage({ ...start, x: start.x + dx / f.width, y: start.y + dy / f.height }, side);
    coverPlace = { key, n, rect: { ...at, x: at.x + side } };
    clearTimeout(coverNudge);
    coverNudge = window.setTimeout(flushCoverNudge, 500);
  }
  /** The words of the text `n` typed: none gives the front the book's name, and takes an
   *  added text away. `rect`: the box they need, where theirs only held the words before. */
  function typedOnCover(key: CoverKey, n: number, words: string, rect: BookRect | null) {
    const at = rect && words ? { at: onPage(rect, coverSide(key)) } : {};
    if (n !== MAIN) return words ? changeCoverText(key, n, { text: words, ...at }, "Text kept") : removeCoverText(key, n);
    changeCover(key, { text: words || undefined, ...at }, words ? "Words of the cover kept" : key === "front" ? "The front shows the book's name again" : "No words on this page");
  }
  function removeCoverText(key: CoverKey, n: number) {
    coverText = null;
    changeCoverText(key, n, null, "Text removed (Ctrl+Z puts it back)");
  }
  /** The text of the cover picked is typed in its place. */
  function editWords() {
    if (!readOnly && coverText != null) coverEditing = true;
  }

  // Text put anywhere on a page, the book's or its cover's (TextTool).
  function startText(at: { x: number; y: number } | null = null) {
    if (readOnly || previewing || !layout || (at && !newLook(at.x < 1 ? 0 : 1))) return;
    flushNudge();
    if (cropping) done();
    if (coverCrop) keepCoverCrop();
    keepWords();
    sel = capSel = null;
    textTool = { at };
  }
  /** The page of the cover on the side `s` of the stage, if one is. */
  const coverOn = (s: 0 | 1): CoverKey | null => (sheet ? sheet[s] : insideOn(cur, s));
  /** The look of a text put on the side `s`; null: no page is there. */
  function newLook(s: 0 | 1): api.Look | null {
    const key = coverOn(s);
    if (key) return cover?.pages[coverIndex(key)].added ?? null;
    return !spread || (spread.cover && s === 0) ? null : (book?.looks.added ?? null);
  }
  /** A text put on a photo of the book is white, as one on the cover is: ink would not read. */
  function newInk(r: BookRect): string | null {
    // By where its words start: its box can be wider than they are.
    const align = book?.looks.added.align;
    const x = align === "centre" ? r.x + r.w / 2 : align === "end" ? r.x + r.w - Math.min(0.1, r.w / 2) : r.x + Math.min(0.1, r.w / 2);
    const on = !coverOn(r.x < 1 ? 0 : 1) && spread ? frameAt(spread.frames, x, r.y + r.h / 2, isPhoto) : null;
    return on ? "#ffffff" : null;
  }
  async function placeNewText(s: 0 | 1, rect: BookRect, text: string) {
    const key = coverOn(s);
    if (key) {
      if (!coverDoc) return;
      pickCover(key);
      const more = pageNow(key).more ?? [];
      changeCover(key, { more: [...more, { text, at: onPage(rect, s), style: {} }] }, "Text added: drag it, or change its look above");
      await chain;
      if (onCover === key && cover && textAt(cover.pages[coverIndex(key)], more.length)) coverText = more.length;
      return;
    }
    if (!spread) return;
    const on = spread.id;
    const frame = crypto.randomUUID() as FrameId;
    leaveCover();
    side = s;
    const colour = newInk(rect);
    const ok = await act(
      [
        { action: "add_text", spread: on, side: s ? "right" : "left", frame, rect },
        { action: "set_text", spread: on, frame, text },
        ...(colour ? [{ action: "set_text_own" as const, own: { of: { type: "frame" as const, spread: on, frame }, style: { colour } } }] : []),
      ],
      "Add text",
      (before) => `Text added: drag it, or change its look above${pinNote(before)}`,
    );
    if (!ok || curId !== on) return;
    sel = frame;
    holdFocus();
  }
  let coverPhoto = $derived(cover && onCover ? cover.pages[coverIndex(onCover)].photo : null);
  /** Whether the crop being made shows on the page `key`: both halves of one round the cover. */
  const cropsOn = (key: CoverKey) => onCover === key || (!!sheet?.[0] && !!sheet[1] && cover?.pages[0].layout === "around");
  function startCoverCrop() {
    if (!coverPhoto?.key || !format || readOnly) return;
    coverCropOf = coverPhoto.key;
    coverCrop = cropOf(coverPhoto, photos.get(coverPhoto.key), frameShape(format, coverPhoto.rect));
  }
  function keepCoverCrop() {
    const [key, now, p] = [onCover, coverCrop, coverPhoto];
    coverCrop = null;
    holdFocus();
    if (!key || !now || !p?.key || p.key !== coverCropOf || !format) return;
    const info = photos.get(p.key);
    if (sameCrop(now, cropOf(p, info, frameShape(format, p.rect)))) return;
    changeCover(key, { crop: { key: p.key, crop: $state.snapshot(now) } }, `Cropped on the ${coverName(key).toLowerCase()}`);
  }
  function scaleCover(by: number) {
    if (coverCrop && coverPhoto?.key && format) coverCrop = scaled(coverCrop, aspectOf(photos.get(coverPhoto.key)), frameShape(format, coverPhoto.rect), by);
  }
  /** The project's photos to choose from, those the book shows first. */
  let coverKeys = $derived([...new Set([...keysOf(spreads), ...(edoc?.pool ?? []).map((e) => e.photo.key)])]);
  /** Goes to the stop `to` of the strip. */
  function goStop(to: number) {
    textTool = null;
    const s = stops[Math.max(0, Math.min(stops.length - 1, to))];
    if (!s) return;
    if ("spread" in s) return go(s.spread);
    const key = (s.cover[0] ?? s.cover[1])!;
    pickCover(key);
    onStop = key;
  }

  // Spreads.
  function go(to: number) {
    textTool = null;
    leaveCover();
    if (!spreads.length) return;
    flushNudge();
    if (cropping) done();
    const at = Math.max(0, Math.min(spreads.length - 1, to));
    const hidden = leaveHiddenReview(showHidden, hiddenReview, spreads[at]?.id ?? "");
    showHidden = hidden.showHidden;
    hiddenReview = hidden.review;
    curAt = at;
    curId = spreads[at].id;
    sel = null;
    capSel = null;
    side = spreads[at].cover ? 1 : side;
  }
  const pinNote = (before: LaidSpread | null) => (before && !before.pinned ? "; the spread is pinned now" : "");

  // The stage: the spread as big as the room allows.
  let stageW = $state(0);
  let stageH = $state(0);
  let ar = $derived(format ? (2 * format.width) / format.height : 1.6);
  let spreadW = $derived(Math.max(200, Math.min(stageW - 48, (stageH - 48) * ar)));
  let spreadEl = $state<HTMLElement>();
  /** The stage's own page of the cover, in the spread's place. */
  let aloneEl = $state<HTMLElement>();

  // Frames being dragged: their place on the page only, until let go.
  let live = $state.raw<{ id: FrameId; rect: BookRect } | null>(null);
  /** A frame's place sent and not read back yet (or nudged by keys, not sent yet). */
  let held = $state.raw<{ id: FrameId; rect: BookRect } | null>(null);
  let guides = $state.raw<Guide[]>([]);
  let swapTo = $state<FrameId | null>(null);
  const rectOf = (f: LaidFrame) => (live?.id === f.id ? live.rect : held?.id === f.id ? held.rect : f.rect);
  /** Why the text picked is not safe from the cut. */
  let selCut = $derived(
    !selFrame || !format ? "" : selFrame.content.type === "caption" ? (capCut[selFrame.id] ?? "") : cutOf(selFrame, rectOf(selFrame), format),
  );

  type Drag =
    | { kind: "move" | "resize"; id: FrameId; handle?: Handle; start: BookRect; x0: number; y0: number; r: DOMRect; others: BookRect[]; on: boolean; caption: boolean }
    | { kind: "swap"; id: FrameId; x0: number; y0: number; r: DOMRect; on: boolean }
    | { kind: "pan"; start: BookCrop; x0: number; y0: number; fw: number; fh: number; on: boolean }
    | { kind: "scale"; start: BookCrop; x0: number; y0: number; cx: number; cy: number; on: boolean };
  let drag: Drag | null = null;
  let frame = 0;
  let pending: (() => void) | null = null;
  /** Runs `fn` at the next frame, the last one asked: the page changes at most once a frame. */
  function paint(fn: () => void) {
    pending = fn;
    frame ||= requestAnimationFrame(() => {
      frame = 0;
      const run = pending;
      pending = null;
      run?.();
    });
  }
  const at = (e: { clientX: number; clientY: number }, r: DOMRect) => ({ x: ((e.clientX - r.left) / r.width) * 2, y: (e.clientY - r.top) / r.height });

  function down(e: PointerEvent) {
    if (e.button !== 0 || !spread || !format || !spreadEl) return;
    flushNudge();
    const t = e.target as HTMLElement;
    // An inner page of the cover picks itself.
    if (t.closest("[data-cover]")) return;
    if (t.closest("[contenteditable]")) return;
    leaveCover();
    const r = spreadEl.getBoundingClientRect();
    const fe = t.closest<HTMLElement>("[data-frame]");
    const f = fe ? spread.frames.find((x) => x.id === fe.dataset.frame) : undefined;
    if (cropping && f?.id === cropping.frame && fe) {
      const box = fe.getBoundingClientRect();
      const corner = t.closest("[data-corner]");
      drag = corner
        ? { kind: "scale", start: cropping.now, x0: e.clientX, y0: e.clientY, cx: box.left + box.width / 2, cy: box.top + box.height / 2, on: false }
        : { kind: "pan", start: cropping.now, x0: e.clientX, y0: e.clientY, fw: box.width, fh: box.height, on: false };
      capture(e);
      return;
    }
    // Ctrl+click picks a page for a layout (or lets go of it), Shift+click a range of them.
    if ((e.ctrlKey || e.metaKey || e.shiftKey) && !e.altKey && !cropping && !t.closest(".capf")) {
      const s: 0 | 1 = spread.cover || at(e, r).x >= 1 ? 1 : 0;
      const page = lpages.find((p) => p.at === cur && (p.side === s || p.template === "spread"));
      spreadEl.focus({ preventScroll: true });
      if (page && !readOnly) pickPage(page.key, e.shiftKey);
      else if (!readOnly) say(spread.pinned ? "A pinned spread keeps its templates: it takes no page layout (Reset to template lets it follow the book's layouts)" : "Only photo pages take a page layout");
      return;
    }
    if (readOnly && !f) return;
    const grip = t.closest<HTMLElement>("[data-grip]");
    if (grip) {
      const c = spread.frames.find((x) => x.id === grip.dataset.grip);
      if (!c) return;
      sel = c.id;
      if (readOnly) return;
      startMove(e, c, r, true);
      return;
    }
    const handle = t.closest<HTMLElement>("[data-handle]");
    if (handle && selFrame && !readOnly) {
      drag = { kind: "resize", id: selFrame.id, handle: handle.dataset.handle as Handle, start: shownRect(selFrame), x0: e.clientX, y0: e.clientY, r, others: othersOf(selFrame), on: false, caption: false };
      capture(e);
      return;
    }
    spreadEl.focus({ preventScroll: true });
    if (!f || f.content.type === "caption") {
      sel = null;
      const p = at(e, r);
      side = spread.cover ? 1 : p.x < 1 ? 0 : 1;
      return;
    }
    sel = f.id;
    side = spread.cover ? 1 : sideOf(f.rect);
    if (f.content.type === "slot") onslot?.(f.content.slot);
    if (readOnly) return;
    if (e.altKey && isPhoto(f)) {
      drag = { kind: "swap", id: f.id, x0: e.clientX, y0: e.clientY, r, on: false };
      capture(e);
      return;
    }
    startMove(e, f, r, false);
  }
  /** How tall a caption's words make its box (px): the words and the box's padding, not the
   *  grip and number beside them, which are the window's own and a fixed size on screen. */
  function captionPx(el: HTMLElement): number {
    const words = el.querySelector<HTMLElement>(".words");
    if (!words) return el.offsetHeight;
    const cs = getComputedStyle(el);
    const px = (v: string) => parseFloat(v) || 0;
    return words.offsetHeight + px(cs.paddingTop) + px(cs.paddingBottom) + px(cs.borderTopWidth) + px(cs.borderBottomWidth);
  }
  /** A frame as it is drawn: a caption's box as tall as its words have grown it, so a
   *  corner dragged starts from where it shows. */
  function shownRect(f: LaidFrame): BookRect {
    const r = rectOf(f);
    if (f.content.type !== "caption") return r;
    const el = spreadEl?.querySelector<HTMLElement>(`.capf[data-frame="${f.id}"]`);
    const page = (el?.offsetParent as HTMLElement | null)?.clientHeight;
    return el && page ? { ...r, h: Math.max(r.h, captionPx(el) / page) } : r;
  }
  /** Where a frame's edges snap: the other frames, captions apart (a caption snaps to all). */
  const othersOf = (f: LaidFrame, caption = false) =>
    (spread?.frames ?? []).filter((x) => x.id !== f.id && (caption || x.content.type !== "caption")).map(rectOf);
  function startMove(e: PointerEvent, f: LaidFrame, r: DOMRect, caption: boolean) {
    drag = { kind: "move", id: f.id, start: rectOf(f), x0: e.clientX, y0: e.clientY, r, others: othersOf(f, caption), on: false, caption };
    capture(e);
  }
  let pid = -1;
  function capture(e: PointerEvent) {
    e.preventDefault();
    pid = e.pointerId;
    spreadEl?.setPointerCapture(e.pointerId);
  }
  /** Ends a drag with nothing sent: the pointer taken away (pointercancel, the capture
   *  lost) or Esc. The frame goes back to where it was; a crop to where the press found it. */
  function cancelDrag(): boolean {
    const d = drag;
    drag = null;
    if (!d) return false;
    if (pid >= 0 && spreadEl?.hasPointerCapture?.(pid)) spreadEl.releasePointerCapture(pid);
    cancelAnimationFrame(frame);
    frame = 0;
    pending = null;
    live = null;
    guides = [];
    swapTo = null;
    if ((d.kind === "pan" || d.kind === "scale") && cropping) cropping = { ...cropping, now: d.start };
    return d.on;
  }
  function moveTo(e: PointerEvent) {
    const d = drag;
    if (!d || !format || !spread) return;
    const [dx, dy] = [e.clientX - d.x0, e.clientY - d.y0];
    if (!d.on && Math.hypot(dx, dy) < 3) return;
    d.on = true;
    const f = format;
    if (d.kind === "move" || d.kind === "resize") {
      const fx = (dx / d.r.width) * 2;
      const fy = dy / d.r.height;
      const got = d.kind === "move" ? moved(f, d.start, fx, fy, d.others) : resized(f, d.start, d.handle!, fx, fy, d.others, leastMm(spread.frames.find((x) => x.id === d.id)));
      paint(() => {
        live = { id: d.id, rect: got.rect };
        guides = got.guides;
      });
    } else if (d.kind === "swap") {
      const p = at(e, d.r);
      const t = frameAt(spread.frames, p.x, p.y, (x) => x.id !== d.id && takesPhoto(x));
      swapTo = t?.id ?? null;
    } else if (cropping && (d.kind === "pan" || d.kind === "scale")) {
      const c = cropping;
      const s0 = d.start;
      const next =
        d.kind === "pan"
          ? panned(s0, c.aspect, c.shape, dx / d.fw, dy / d.fh)
          : scaled(s0, c.aspect, c.shape, cornerScale(d.cx, d.cy, d.x0, d.y0, e.clientX, e.clientY));
      paint(() => {
        if (cropping === c) cropping = { ...c, now: next };
      });
    }
  }
  function up(e: PointerEvent) {
    const d = drag;
    drag = null;
    if (!d) return;
    spreadEl?.releasePointerCapture?.(e.pointerId);
    cancelAnimationFrame(frame);
    frame = 0;
    pending?.();
    pending = null;
    guides = [];
    if (!d.on || !spread) {
      live = null;
      swapTo = null;
      return;
    }
    const s = spread;
    if (d.kind === "move" || d.kind === "resize") {
      const rect = live?.id === d.id ? live.rect : null;
      live = null;
      if (!rect) return;
      held = { id: d.id, rect };
      const what = d.caption ? "caption" : "frame";
      void act([{ action: "move_frame", spread: s.id, frame: d.id, rect }], d.kind === "move" ? `Move a ${what}` : "Resize a frame", (before) =>
        `${d.kind === "move" ? `Moved the ${what}` : "Resized the frame"}${pinNote(before)}`,
      ).then(() => {
        if (held?.id === d.id && held.rect === rect) held = null;
      });
    } else if (d.kind === "swap") {
      const to = swapTo;
      swapTo = null;
      if (to) swap(d.id, to);
    }
  }
  function swap(a: FrameId, b: FrameId) {
    if (!spread) return;
    void act([{ action: "swap_frames", spread: spread.id, a, b }], "Swap photos", (before) => `Swapped the photos${pinNote(before)}`);
  }

  // Crop mode: a double-click on a photo; the photo drawn whole, faint outside its frame.
  type Cropping = { frame: FrameId; slot: SlotId; key: string; aspect: number; shape: number; subject: [number, number] | null; orig: BookCrop; now: BookCrop };
  let cropping = $state.raw<Cropping | null>(null);
  function startCrop(f: LaidFrame) {
    if (!format || !isPhoto(f) || readOnly) return;
    flushNudge();
    const p = photos.get(f.key!);
    const shape = frameShape(format, rectOf(f));
    const c = cropOf(f, p, shape);
    sel = f.id;
    cropping = { frame: f.id, slot: slotOf(f)!, key: f.key!, aspect: aspectOf(p), shape, subject: p?.subject ?? null, orig: c, now: c };
    say("Cropping: drag the photo to move it in its frame, a corner to scale it; Enter keeps it, Esc leaves it as it was");
  }
  /** Keeps the crop: sent only when changed; the subject's own centring is sent as none. */
  function done() {
    const c = cropping;
    cropping = null;
    if (!c || sameCrop(c.now, c.orig)) return;
    const auto = clamped(centred(c.subject), c.aspect, c.shape);
    const crop = sameCrop(c.now, auto) ? null : c.now;
    void act([{ action: "set_crop", slot: c.slot, crop }], "Crop", () => `Cropped ${nameOf(c.key)} (${Math.round(c.now.zoom * 100)}%)`);
  }
  function cancelCrop() {
    if (!cropping) return;
    cropping = null;
    say("Crop left as it was");
  }
  function cropTo(how: "fill" | "fit" | "subject") {
    const c = cropping;
    if (!c) return;
    const next =
      how === "fill" ? { ...c.now, zoom: 1 }
      : how === "fit" ? { ...c.now, zoom: fitZoom(c.aspect, c.shape) }
      : { ...c.now, cx: c.subject?.[0] ?? 0.5, cy: c.subject?.[1] ?? 0.5 };
    cropping = { ...c, now: clamped(next, c.aspect, c.shape) };
    // The spread has the keys again: Enter keeps the crop, as the bar says, and does not
    // press the button once more.
    spreadEl?.focus({ preventScroll: true });
  }
  // A click outside the frame (and the bar) keeps the crop.
  $effect(() => {
    if (!cropping) return;
    const id = cropping.frame;
    const outside = (e: PointerEvent) => {
      const t = e.target as Element;
      if (t.closest(`[data-frame="${id}"]`) || t.closest(".book .ebar")) return;
      done();
    };
    addEventListener("pointerdown", outside, true);
    return () => removeEventListener("pointerdown", outside, true);
  });
  function wheel(e: WheelEvent) {
    const c = cropping;
    if (!c || !e.deltaY || !(e.target as Element).closest(`[data-frame="${c.frame}"]`)) return;
    e.preventDefault();
    cropping = { ...c, now: scaled(c.now, c.aspect, c.shape, Math.exp(-e.deltaY * 0.0015)) };
  }
  $effect(() => {
    const el = spreadEl;
    if (!el) return;
    el.addEventListener("wheel", wheel, { passive: false });
    return () => el.removeEventListener("wheel", wheel);
  });

  function dbl(e: MouseEvent) {
    if (!spread || !spreadEl) return;
    const t = e.target as HTMLElement;
    if (t.closest("[contenteditable]") || t.closest("[data-grip]") || t.closest("[data-cover]") || t.closest("button")) return;
    // By the point, not the target: the press captured the pointer, so the click's target is
    // the spread itself.
    const p = at(e, spreadEl.getBoundingClientRect());
    const f = frameAt(spread.frames, p.x, p.y, (x) => x.content.type !== "caption");
    if (!f) {
      // An empty place: typed in there.
      if (!frameAt(spread.frames, p.x, p.y)) startText(p);
      return;
    }
    if (isPhoto(f)) startCrop(f);
    else if (isText(f) || ownText(f) || noteable(f)) editText(f);
    else if (f.content.type === "section") say("A chapter's title is the sequence's: rename the chapter in the Story tab. Remove chapter page (or Delete) takes the page out of this book");
  }

  /** A text is picked, the book's or its cover's: the bar above the page is the text's. */
  let textPicked = $derived(!readOnly && !previewing && !cropping && !coverCrop && (onCover && cover ? coverText != null && !!textAt(cover.pages[coverIndex(onCover)], coverText) : !!selText));

  // Words: the book's own text frames and the photos' captions, typed in place.
  let editing = $state<FrameId | null>(null);
  async function editText(f: LaidFrame) {
    if (readOnly) return;
    editing = f.id;
    sel = f.id;
    await tick();
    const el = spreadEl?.querySelector<HTMLElement>(`[data-frame="${f.id}"] [contenteditable]`);
    el?.focus();
    if (el) getSelection()?.selectAllChildren(el);
  }
  /** The slot whose caption is being typed: the bar shows where it comes from. */
  let capSel = $state<SlotId | null>(null);
  /** A caption frame whose words do not fit it is marked (`over`): the page would show them
   *  cut off. Measured on the element, again as it is resized, typed in or its words change. */
  /** Whether a text frame's words run past it: the words (not the grip and number beside
   *  a caption, which keep their size at any zoom) against the frame inside its padding;
   *  across, a word too long for its line. */
  function runsOver(node: HTMLElement): boolean {
    const words = node.querySelector<HTMLElement>(".text, .words");
    if (!words) return node.scrollHeight > node.clientHeight + 1;
    const css = getComputedStyle(node);
    const inside = boxHeight(node) - parseFloat(css.paddingTop) - parseFloat(css.paddingBottom);
    return words.scrollHeight > inside + 1 || words.scrollWidth > words.clientWidth + 1;
  }
  /** A frame's height inside its border: for a caption, its box as set (`data-h`, a fraction
   *  of the page's height), which its words may grow it past. */
  function boxHeight(node: HTMLElement): number {
    const h = Number(node.dataset.h);
    const page = (node.offsetParent as HTMLElement | null)?.clientHeight;
    if (!h || !page) return node.clientHeight;
    return h * page - (node.offsetHeight - node.clientHeight);
  }
  /** A text set to fit its frame (Auto): the largest size at which its words fit, growing
   *  or shrinking, measured on the element again as it is resized, typed in or changed
   *  (as `fit` in c1export-pdf measures it for an export). */
  //
  // The size goes on the words (`.text`, `.words`), not on the frame: the frame's style is
  // the window's to rewrite whenever it moves or changes. A frame resized with the whole
  // spread (the window, the zoom) keeps its size in cqw, so is not measured again.
  function autofit(node: HTMLElement, o: { auto: boolean; min: number; max: number; key: string }) {
    let opts = o;
    let queued = 0;
    let shape = "";
    const words = () => node.querySelector<HTMLElement>(".text, .words");
    const shapeNow = () => {
      const across = node.closest<HTMLElement>(".spread")?.clientWidth || 1;
      return `${(node.clientWidth / across).toFixed(3)}:${(node.clientHeight / across).toFixed(3)}`;
    };
    const later = () => {
      cancelAnimationFrame(queued);
      queued = requestAnimationFrame(fit);
    };
    const fit = () => {
      const inner = words();
      if (!inner) return;
      if (!opts.auto) {
        inner.style.removeProperty("font-size");
        return;
      }
      shape = shapeNow();
      // Measured with words kept whole (a word too long for its line does not fit), then
      // set as every text is, a word too long broken (as `fit` in c1export-pdf).
      inner.style.overflowWrap = "normal";
      const best = largestFitting(opts.min, opts.max, (v) => {
        inner.style.fontSize = `${v}cqw`;
        return !runsOver(node);
      });
      inner.style.removeProperty("overflow-wrap");
      inner.style.fontSize = `${best}cqw`;
      // Its overflow mark (`overflows`) measures again, at the size found.
      node.dispatchEvent(new Event("fitted"));
    };
    const ro = new ResizeObserver(() => {
      if (opts.auto && shapeNow() !== shape) later();
    });
    ro.observe(node);
    node.addEventListener("input", later);
    later();
    return {
      update(n: typeof o) {
        opts = n;
        // The words may be new (typing begun or ended), or have lost their size: measured again
        // when anything about them changed, and given their size back otherwise.
        later();
      },
      destroy() {
        ro.disconnect();
        node.removeEventListener("input", later);
        cancelAnimationFrame(queued);
      },
    };
  }
  /** A caption's box (`rect`) and the photo frames of its spread: what it may not grow over. */
  type CaptionAt = { rect: BookRect; photos: BookRect[]; id: string; format: BookFormat };
  /** Why a caption's box, grown down to hold its words, does not do: off the page, or over
   *  a photo it was clear of. */
  function captionOver(node: HTMLElement, c: CaptionAt): string {
    const page = (node.offsetParent as HTMLElement | null)?.clientHeight;
    if (!page) return "";
    const grown = captionPx(node) / page;
    if (grown <= c.rect.h + 0.002) return "";
    if (c.rect.y + grown > 1.001) return "The caption runs off the page: make its box wider, or its words fewer";
    const r = c.rect;
    const meets = (q: BookRect, h: number) => r.x < q.x + q.w && q.x < r.x + r.w && r.y < q.y + q.h && q.y < r.y + h;
    if (c.photos.some((q) => meets(q, grown) && !meets(q, r.h))) return "The caption has grown over a photo: make its box wider, or its words fewer";
    return "";
  }
  function overflows(node: HTMLElement, o: { h: number; text: string; caption?: CaptionAt }) {
    // One measure a frame, however many captions change at once.
    let opts = o;
    let queued = 0;
    const later = () => {
      cancelAnimationFrame(queued);
      queued = requestAnimationFrame(check);
    };
    const check = () => {
      // A caption is never cut: its box grows with its words, and is marked only where that
      // cannot be.
      const why = opts.caption ? captionOver(node, opts.caption) : runsOver(node) ? "The text does not fit this frame: shorten it, or make the frame bigger" : "";
      node.classList.toggle("over", !!why);
      let cut = "";
      if (opts.caption) {
        const page = (node.offsetParent as HTMLElement | null)?.clientHeight;
        const c = opts.caption;
        // An empty caption prints nothing; one running off the page is told so already.
        if (page && !why && node.querySelector(".words")?.textContent?.trim()) cut = nearCut({ ...c.rect, h: Math.max(c.rect.h, captionPx(node) / page) }, c.format);
        if ((capCut[c.id] ?? "") !== cut) capCut[c.id] = cut;
      }
      node.classList.toggle("edge", !!cut);
      node.title = why || cut;
    };
    const ro = new ResizeObserver(later);
    ro.observe(node);
    node.addEventListener("input", check);
    node.addEventListener("fitted", check);
    check();
    return {
      update(n: typeof o) {
        opts = n;
        later();
      },
      destroy() {
        ro.disconnect();
        cancelAnimationFrame(queued);
        node.removeEventListener("input", check);
        node.removeEventListener("fitted", check);
      },
    };
  }
  function setCaption(slot: SlotId, text: string | null) {
    void act([{ action: "set_caption", slot, text }], "Caption", () =>
      text === null ? "The caption is Capture One's again" : "Caption kept in this book; Save to C1 writes it to the catalog",
    );
  }
  /** The caption being typed is kept first (its field left), the bar staying on it: what
   *  the bar's buttons then do is done to the words as typed. */
  let holdCap = false;
  function commitTyping() {
    const el = document.activeElement as HTMLElement | null;
    if (!el?.isContentEditable || !spreadEl?.contains(el)) return;
    holdCap = true;
    el.blur();
    setTimeout(() => (holdCap = false), 0);
  }
  function restoreCaption(slot: SlotId) {
    commitTyping();
    setCaption(slot, null);
  }
  async function captionToSource(slot: SlotId) {
    const id = edition;
    if (!id || readOnly) return;
    commitTyping();
    await chain;
    if (edition !== id) return;
    try {
      await api.projectEditionCaptionToSource(id, slot);
      await onqueued();
      await relayout();
      say("Caption queued for Capture One: Write saves it to the catalog, and the book keeps its own words until then");
    } catch (e) {
      fail(e);
    }
  }

  // Alternates of the slot a photo frame shows, chosen for this book only.
  function stackOf(f: LaidFrame | null): string[] {
    const s = f ? slots.get(slotOf(f) ?? "") : undefined;
    return s?.kind.type === "photo" ? s.kind.stack : [];
  }
  function cycle(dir: -1 | 1) {
    const f = selFrame;
    if (!f || !isPhoto(f)) return;
    const slot = slots.get(slotOf(f)!);
    if (slot?.kind.type !== "photo") return;
    const stack = slot.kind.stack;
    const next = cycledKey(stack, f.key!, dir);
    if (!next) return say("This slot has no alternates");
    void act([{ action: "choose", slot: slot.id, key: chooseKey(next, slot.kind.chosen) }], "Choose an alternate", () =>
      `Photo ${f.number ?? ""} shows ${stack.indexOf(next) + 1} of ${stack.length} in this book: ${nameOf(next)}`,
    );
  }

  // Templates.
  function setTemplate(t: BookTemplate) {
    if (!spread || readOnly) return;
    const s = spread;
    const pageSide = t === "spread" ? "left" : side === 0 ? "left" : "right";
    const had = new Set(s.slots);
    sel = null;
    void act([{ action: "set_template", spread: s.id, side: pageSide, template: t }], "Template", () => {
      const now = new Set(spreads.find((x) => x.id === s.id)?.slots ?? []);
      const gone = [...had].filter((x) => !now.has(x) && slots.get(x)?.kind.type === "photo").length;
      const where = t === "spread" ? "across the spread" : `on the ${pageSide} page`;
      return `Template “${templateName(t)}” ${where}${s.pinned ? "" : "; the spread is pinned now"}${gone ? `; ${plural(gone, "photo")} go${gone === 1 ? "es" : ""} on to the next spreads` : ""}`;
    });
  }
  // Page layouts: the page shown, or the pages picked, take one (null: the book's default
  // again), in one change; each page follows the photo it started with. A page that takes
  // none (a pinned spread's, a title page, a page of the book's own) takes a template.
  function setLayout(t: BookTemplate | null) {
    if (!spread || readOnly) return;
    const keys = targets;
    if (!keys.length) {
      if (t) setTemplate(t);
      return;
    }
    const many = picked.length > 0;
    const was = lpages;
    const count = pageCount(spreads);
    const anchors = anchorsOf(was, keys);
    const shown = shownPage ? (shownPage.info.slots[0] ?? shownPage.info.lead) : null;
    sel = null;
    const name = t ? `“${templateName(t)}”` : `Book default (${defaultLayout ? defaultLayoutName(defaultLayout) : ""})`;
    const where = keys.length === 1 ? `p.${keys[0]}` : `${keys.length} pages`;
    void act([{ action: "set_layout", pages: keys, template: t }], keys.length === 1 ? "Page layout" : "Page layouts", () => {
      const effect = layoutEffect(was, lpages, keys, count, pageCount(spreads));
      if (many) {
        picked = keysLeading(lpages, anchors);
        pickFrom = null;
      }
      // The view stays with the photo the page shown started with.
      const to = shown ? spreads.findIndex((s) => s.slots.includes(shown) || s.sides.some((p) => p.lead === shown)) : -1;
      if (to >= 0 && to !== cur) go(to);
      if (to >= 0) {
        const p = lpages.find((x) => x.at === to && (x.info.slots[0] ?? x.info.lead) === shown);
        if (p) side = p.side;
      }
      return `${t ? `Layout ${name}` : name} on ${where}${effect ? `; ${effect}` : ""}`;
    });
  }
  /** The book's Default layout: every photo page without one of its own takes it. */
  function setDefaultLayout(to: Exclude<PageDefault, "unknown">) {
    if (readOnly || defaultLayout === to) return;
    const count = pageCount(spreads);
    void act([{ action: "set_default_layout", layout: to }], "Default layout", () => {
      const d = pageCount(spreads) - count;
      return `Default layout: ${defaultLayoutName(to)}${d ? `; ${Math.abs(d)} page${Math.abs(d) === 1 ? "" : "s"} ${d > 0 ? "more" : "fewer"}` : ""}`;
    });
  }
  // Picking pages for a layout.
  /** Ctrl+click (`range` false) or Shift+click (true) on page `key`. */
  function pickPage(key: number, range: boolean) {
    const from = pickFrom ?? (picked.length ? null : (shownPage?.key ?? null));
    if (range && from != null) {
      const add = keysBetween(lpages, from, key);
      const next = new Set([...picked, ...add]);
      picked = lpages.filter((p) => next.has(p.key)).map((p) => p.key);
    } else {
      // The first page picked takes the page shown with it: the bar was acting on that one.
      const next = new Set(picked.length || shownPage?.key == null ? picked : [shownPage.key]);
      if (next.has(key) && (picked.length || key !== shownPage?.key)) next.delete(key);
      else next.add(key);
      picked = lpages.filter((p) => next.has(p.key)).map((p) => p.key);
      pickFrom = key;
    }
  }
  function pickAll(keys: number[], what: string) {
    picked = keys;
    pickFrom = null;
    say(keys.length ? `${keys.length} page${keys.length === 1 ? "" : "s"} picked (${what}): the layout bar gives them a layout` : `No photo pages ${what}`);
  }
  function clearPick() {
    if (!picked.length) return false;
    picked = [];
    pickFrom = null;
    return true;
  }
  function resetSpread() {
    if (!spread?.pinned) return;
    sel = null;
    void act([{ action: "reset_spread", spread: spread.id }], "Reset to template", () => "Back to the template: the spread follows the sequence again");
  }
  function reviewed() {
    if (!spread?.review.length) return;
    void act([{ action: "reviewed", spread: spread.id }], "Reviewed", () => "Marked as reviewed");
  }

  // Chapter start: how the book opens its chapters, and one chapter's page taken out of it.
  function setChapterStart(start: Exclude<ChapterOpening, "unknown">) {
    if (readOnly || chapterStart === start) return;
    const way = CHAPTER_START.find((m) => m.id === start)?.name ?? "";
    void act([{ action: "set_chapter_start", start }], "Chapter start", () => `Chapter start: ${way}`);
  }
  function setFirstPage(page: FirstPage) {
    if (readOnly || firstPage === page) return;
    void act([{ action: "set_first_page", page }], "First page", () =>
      page === "left" ? "The book starts on a left page: its first spread is two pages" : "The book starts on a right page, a blank page facing it, as a book opens",
    );
  }
  function setFastening(to: Exclude<api.Fastening, "unknown">) {
    if (readOnly || fastening === to) return;
    void act([{ action: "set_fastening", fastening: to }], "Binding", () =>
      to === "stapled" ? "Binding: stapled, four pages a sheet" : "Binding: glued, two pages a leaf",
    );
  }

  // The page count: the last pages, blank ones added at the end or taken out again.
  /** The page numbered `n`, its spread and what it is (one across both pages: the left's). */
  function pageAt(n: number) {
    const at = spreads.findIndex((s) => s.pages.includes(n));
    if (at < 0) return null;
    const s = spreads[at].pages[0] === n ? 0 : 1;
    const info = spreads[at].sides[s];
    return { at, side: s as 0 | 1, info: nearOf(info, "after") ? info : spreads[at].sides[0] };
  }
  function toPage(n: number) {
    const p = pageAt(n);
    if (!p) return;
    go(p.at);
    side = p.side;
    void tick().then(() => spreadEl?.focus({ preventScroll: true }));
  }
  /** The blank pages of the book's own it ends with, the last first. */
  let endBlanks = $derived.by(() => {
    const out: InsertId[] = [];
    for (let n = book?.page_count ?? 0; n > 0; n--) {
      const id = pageAt(n)?.info.insert;
      if (!id || inserts.get(id)?.kind !== "blank") break;
      out.push(id);
    }
    return out;
  });
  async function addBlanks(n: number) {
    const near = nearOf(pageAt(book?.page_count ?? 0)?.info ?? spreads[0].sides[0], "after");
    if (!near || readOnly) return;
    const add = Array.from({ length: n }, () => ({ action: "insert_page", near, place: "after", kind: "blank" }) as const);
    if (await act(add, "Blank pages at the end", () => `${plural(n, "blank page")} added at the end, in this book only`)) toPage(book?.page_count ?? 0);
  }
  function takeBlanks(ids: InsertId[]) {
    if (readOnly) return;
    void act(ids.map((insert) => ({ action: "delete_page", insert }) as const), "Blank pages at the end", () => `${plural(ids.length, "blank page")} taken out`);
  }
  function setPairing(to: Exclude<Pairing, "unknown">) {
    if (readOnly || pairing === to) return;
    void act([{ action: "set_pairing", pairing: to }], "Pairs", () =>
      to === "facing" ? "Pairs: facing pages, as the template rhythm lays them" : "Pairs: one photo per spread, on its right page, the left one blank",
    );
  }
  function setTextStyles(styles: api.TextStyles) {
    if (readOnly) return;
    void act([{ action: "set_text_styles", styles }], "Text styles", () => "Text styles kept");
  }
  function setFolios(folios: api.Folios) {
    if (readOnly) return;
    void act([{ action: "set_folios", folios }], "Page numbers", () =>
      folios.show ? (folios.not_on.length ? "Page numbers: shown, but not on some pages" : "Page numbers: on every page") : "Page numbers: none",
    );
  }
  function setTextOwn(own: api.TextOwn) {
    if (readOnly) return;
    // As the book writes it: no `hidden` when it is not (the action is read strictly).
    own = own.hidden ? own : { of: own.of, style: own.style };
    void act([{ action: "set_text_own", own }], "Text look", () => (own.hidden ? "Text hidden: it prints nowhere" : "Text look kept"));
  }
  /** A text hidden otherwise than by its own mark: a chapter's title page taken out, a story's text left out. */
  function hideOther(of: api.TextOf) {
    if (of.type === "section") removeChapterPage(of.section);
    else if (of.type === "slot") leaveOut([of.slot]);
  }
  /** The eye on a text in the book. */
  function eye(f: LaidFrame) {
    if (!spread || readOnly) return;
    const of = textOf(spread.id, f.id, f.content, storyText(f));
    if (!of) return;
    if (!hidesItself(of)) return hideOther(of);
    const own = book ? ownOf(book.texts, of) : null;
    setTextOwn({ of, style: own?.style ?? {}, hidden: !f.hidden });
  }
  /** The least a frame is sized to, mm: a text (and a caption) less than a photo. */
  const leastMm = (f: LaidFrame | undefined) => (f && f.look ? MIN_TEXT_MM : MIN_FRAME_MM);
  /** A text added anywhere (Add text): moved, sized and taken away as the user likes. */
  const addedText = (f: LaidFrame | null) => f?.content.type === "text" && !!f.content.added;
  function removeText(f: LaidFrame) {
    if (!spread || readOnly || !addedText(f)) return;
    if (sel === f.id) sel = null;
    void act([{ action: "remove_text", spread: spread.id, frame: f.id }], "Remove text", () => "Text taken away (Ctrl+Z puts it back)");
  }
  /** The missing photo a frame keeps room for, if it does. */
  function placeholderOf(f: LaidFrame): (api.Slot & { kind: { type: "placeholder" } }) | null {
    const s = f.content.type === "slot" ? slots.get(f.content.slot) : undefined;
    return s?.kind.type === "placeholder" ? (s as api.Slot & { kind: { type: "placeholder" } }) : null;
  }
  /** The note on a missing photo, typed on its frame: the story's (every book shows it), in no export. */
  /** Whether a missing photo's note is typed here: the book lays out the version the tab
   *  shows (whose story the tab changes). */
  const notesHere = () => !readOnly && !!onstoryedit && !!layout && layout.version === docVersion;
  /** A missing photo picked to type its note, if it can be here. */
  function noteable(f: LaidFrame): boolean {
    if (!placeholderOf(f)) return false;
    if (notesHere()) return true;
    say("This book lays out another version of the story: note the missing photo in that version's Story tab");
    return false;
  }
  function setPlaceholderNote(f: LaidFrame, label: string) {
    const s = placeholderOf(f);
    if (!s || !notesHere() || !onstoryedit || label === s.kind.label) return;
    const op: api.ProjectOp = { op: "set_kind", id: s.id, kind: { type: "placeholder", kind: s.kind.kind, label } };
    void onstoryedit([op], "Note on a missing photo").then((ok) => {
      if (ok) say(label ? "Note kept on the missing photo: the story's, so every book shows it; exports leave the frame empty (Ctrl+Z undoes it)" : "Note taken off the missing photo");
    });
  }
  function setFolioPage(page: number, show: boolean) {
    if (readOnly) return;
    void act([{ action: "set_folio_page", page, show }], "Page number", () => `Page ${page}: number ${show ? "shown" : "hidden"} by hand`);
  }
  function setCaptionMode(to: Exclude<CaptionMode, "unknown">) {
    if (readOnly || captionMode === to) return;
    void act([{ action: "set_captions", mode: to }], "Captions", () =>
      to === "from_c1" ? "Captions: from Capture One, unless typed here" : to === "typed" ? "Captions: only those typed in this book" : "Captions: none (no room kept for them)",
    );
  }
  /** No captions in this book: from the text bar, the caption picked let go. */
  function hideAllCaptions() {
    if (readOnly || captionMode === "none") return;
    sel = null;
    capSel = null;
    void act([{ action: "set_captions", mode: "none" }], "Hide all captions", () => "No captions in this book: Text styles ▸ Captions (or Book setup) brings them back");
  }
  /** Slots left out of this book brought back, where the book has them. */
  export function bringBack(ids: SlotId[]) {
    if (readOnly || !ids.length) return;
    void act([{ action: "bring_back", slots: ids }], "Restore in this book", () =>
      `${ids.length === 1 ? slotLabel(ids[0]) : plural(ids.length, "slot")} back in this book`,
    );
  }

  // The book's own changes, from a page's menu: in this book only, the story as it is.
  /** What page `s` of the spread shown is (one across both pages: the left). */
  function pageInfo(s: 0 | 1): PageInfo | null {
    if (!spread) return null;
    return s === 1 && spread.template[0] === "spread" ? spread.sides[0] : spread.sides[s];
  }
  function pageMenu(e: MouseEvent) {
    const el = spreadEl ?? aloneEl;
    if (!el || cropping || coverCrop || drag) return;
    e.preventDefault();
    const p = at(e, el.getBoundingClientRect());
    const key = (e.target as Element).closest<HTMLElement>("[data-cover]")?.dataset.cover as CoverKey | undefined;
    if (key) {
      pickCover(key);
      menu = { x: e.clientX, y: e.clientY, cover: key, at: p };
      return;
    }
    if (!spread) return;
    leaveCover();
    const s: 0 | 1 = spread.cover || p.x >= 1 ? 1 : 0;
    side = s;
    menu = { x: e.clientX, y: e.clientY, page: s, at: p };
  }
  /** A page menu's item done: the menu goes, and the keys are the spread's again. */
  function closeMenu() {
    menu = null;
    spreadEl?.focus({ preventScroll: true });
  }
  async function insertPage(page: PageInfo, place: Place, kind: "blank" | "text") {
    const near = nearOf(page, place);
    if (!near || readOnly) return;
    const had = new Set(inserts.keys());
    const ok = await act([{ action: "insert_page", near, place, kind }], kind === "text" ? "Insert a text page" : "Insert a blank page", () =>
      `${INSERT_NAMES[kind]} ${place} this page, in this book only${kind === "text" ? ": type it (Enter keeps it)" : ""}`,
    );
    if (!ok || kind !== "text") return;
    // Typed in at once, where it is.
    const at = spreads.findIndex((x) => x.frames.some((f) => f.content.type === "insert" && !had.has(f.content.insert)));
    if (at < 0) return;
    go(at);
    await tick();
    const f = spreads[at].frames.find((f) => f.content.type === "insert" && !had.has(f.content.insert));
    if (f) await editText(f);
  }
  function breakAfter(page: PageInfo) {
    const near = nearOf(page, "after");
    if (!near || readOnly) return;
    void act([{ action: "break_after", near }], "Break", () => "Break: the next page starts a new spread, in this book only");
  }
  export function removeBreaks(ids: InsertId[]) {
    if (!ids.length || readOnly) return;
    void act(ids.map((insert) => ({ action: "remove_break" as const, insert })), "Remove a break", () => "Break removed: the pages run on");
  }
  export function leaveOut(ids: SlotId[]) {
    if (!ids.length || readOnly) return;
    sel = null;
    void act([{ action: "leave_out", slots: ids }], "Leave out of this book", () =>
      `${ids.length === 1 ? slotLabel(ids[0]) : plural(ids.length, "slot")} left out of this book; the story keeps ${ids.length === 1 ? "it" : "them"} (the “left out” chip brings ${ids.length === 1 ? "it" : "them"} back)`,
    );
  }
  export function deletePage(insert: InsertId) {
    if (readOnly) return;
    sel = null;
    const kind = inserts.get(insert)?.kind ?? "unknown";
    void act([{ action: "delete_page", insert }], `Delete a ${INSERT_NAMES[kind].toLowerCase()}`, (before) => `${INSERT_NAMES[kind]} deleted${pinNote(before) ? "; the spread follows its template again" : ""}`);
  }
  function setPageText(insert: InsertId, text: string) {
    if (inserts.get(insert)?.text === text) return;
    void act([{ action: "set_page_text", insert, text }], "Page text", () => "Text kept");
  }

  // The changes against the story: each to the story, or dropped.
  export function followStory(cs: StoryChange[], chapters: SectionId[] = []) {
    if (readOnly || (!cs.length && !chapters.length)) return;
    const n = cs.length + chapters.length;
    const actions: BookAction[] = [
      ...cs.map((change) => ({ action: "follow_story" as const, change })),
      ...chapters.map((section) => ({ action: "restore_chapter_page" as const, section })),
    ];
    void act(actions, "Follow story", () => (n === 1 ? "The book follows the story there again" : `${plural(n, "change")} dropped: the book follows the story`));
  }
  export function applyToStory(c: StoryChange) {
    const id = edition;
    if (!id || readOnly || !appliesToStory(c)) return;
    flushNudge();
    const what = changeText(c, slotLabel, (s) => titles.get(s) ?? "");
    chain = chain.then(async () => {
      if (edition !== id) return;
      try {
        await api.projectEditionApplyToStory(id, c, "Apply to story");
        // The story changed: the tab reads it again (and the book with it).
        ownDoc = null;
        onstory?.();
        await relayout();
        // One step with the story's change it came with (the tab's Ctrl+Z undoes both).
        onchanged?.(false, true);
        say(`${what}: in the story now, so in every book that follows it (Ctrl+Z in the Story tab undoes it there)`);
      } catch (e) {
        fail(e);
        await relayout();
      }
    });
  }
  function removeChapterPage(section: SectionId) {
    if (readOnly) return;
    const name = titles.get(section) ?? "";
    sel = null;
    void act([{ action: "remove_chapter_page", section }], "Remove a chapter page", () => `Chapter page of “${name}” removed`);
  }
  function restoreChapterPages(sections: SectionId[]) {
    if (readOnly || !sections.length) return;
    const what = sections.length === 1 ? `Chapter page of “${titles.get(sections[0]) ?? ""}”` : plural(sections.length, "chapter page");
    void act(sections.map((section) => ({ action: "restore_chapter_page", section })), "Restore chapter pages", () => `${what} restored`);
  }

  // The keyboard's moves: by 1 mm, 5 mm with Shift, sent once the keys stop.
  let nudgeAt = 0;
  let nudgeSend: (() => void) | null = null;
  function flushNudge() {
    clearTimeout(nudgeAt);
    const send = nudgeSend;
    nudgeSend = null;
    send?.();
  }
  function nudge(f: LaidFrame, dx: number, dy: number, grow: boolean) {
    if (!format || !spread || readOnly) return;
    if (held && held.id !== f.id) flushNudge();
    // Grown from the box as drawn (a caption's, as tall as its words made it), as a corner is.
    const base = grow && held?.id !== f.id ? shownRect(f) : rectOf(f);
    let rect: BookRect;
    if (grow) {
      const w = Math.max(leastMm(f) / format.width, base.w + dx / format.width);
      const h = Math.max(leastMm(f) / format.height, base.h + dy / format.height);
      rect = { ...base, w: Math.min(w, 2.02 - base.x), h: Math.min(h, 1.02 - base.y) };
    } else rect = nudged(format, base, dx, dy);
    held = { id: f.id, rect };
    const s = spread;
    const caption = f.content.type === "caption";
    const ed = edition;
    clearTimeout(nudgeAt);
    nudgeSend = () =>
      void act([{ action: "move_frame", spread: s.id, frame: f.id, rect }], grow ? "Resize a frame" : caption ? "Move a caption" : "Move a frame", (before) => {
        const mm = format ? `${Math.round(rect.x * format.width)}, ${Math.round(rect.y * format.height)} mm` : "";
        return `${grow ? "Resized the frame" : caption ? "Moved the caption" : "Moved the frame"} (${mm})${pinNote(before)}`;
      }, ed).then(() => {
        if (held?.id === f.id && held.rect === rect) held = null;
      });
    nudgeAt = setTimeout(flushNudge, 400) as unknown as number;
  }
  /** Picks a frame from the keyboard, saying which. */
  function pick(f: LaidFrame) {
    sel = f.id;
    capSel = null;
    if (f.content.type === "slot") onslot?.(f.content.slot);
    if (spread) side = spread.cover ? 1 : sideOf(f.rect);
    const what =
      isPhoto(f) ? `Photo ${f.number ?? ""}: ${nameOf(f.key!)}`
      : f.content.type === "section" ? `The chapter page of “${titles.get(f.content.section) ?? ""}”`
      : isText(f) || ownText(f) ? "A text frame"
      : f.content.type === "empty" ? "An empty frame"
      : "A frame";
    const more =
      isPhoto(f) ? ", Enter crops it"
      : ownText(f) ? ", Enter types in it, Delete deletes the page"
      : isText(f) ? ", Enter types in it"
      : f.content.type === "section" ? ", Delete takes the page out of this book"
      : "";
    say(`${what}, picked: the arrows move it, Ctrl+arrows resize it${more}`);
  }
  /** The photo frames of the spread in reading order, for Alt+← → (swap with a neighbour). */
  const photoFrames = () => (spread?.frames ?? []).filter(isPhoto).sort((a, b) => (a.number ?? 0) - (b.number ?? 0));

  /** The book's keys; true when one was handled (the tab then does nothing more with it). */
  export function key(e: KeyboardEvent): boolean {
    if (menu) {
      if (e.key === "Escape") menu = null;
      return e.key === "Escape";
    }
    const t = e.target as Element | null;
    if (previewing && !typingIn(e)) {
      const action = previewKeyAction(e.key, e.ctrlKey || e.metaKey || e.altKey, !!t?.closest?.("button"));
      if (action === "exit") togglePreview();
      else if (action === "next") goStop(stop + 1);
      else if (action === "previous") goStop(stop - 1);
      return action === "swallow" || action === "next" || action === "previous" || action === "exit";
    }
    if ((formatOpen || settingsOpen) && e.key === "Escape") {
      closeSetup();
      return true;
    }
    if (drag && e.key === "Escape") {
      if (cancelDrag()) say("Drag cancelled: nothing changed");
      return true;
    }
    if (typingIn(e)) return false;
    if (textTool && e.key === "Escape") {
      textTool = null;
      return true;
    }
    if (e.key.toLowerCase() === "t" && !e.ctrlKey && !e.metaKey && !e.altKey && !e.repeat && !readOnly && !cropping && !coverCrop) {
      if (textTool) textTool = null;
      else startText();
      return true;
    }
    // Tab and Shift+Tab pick the spread's frames in turn; past the last (or before the
    // first) the focus goes on as usual, to the captions and out.
    if (e.key === "Tab" && !e.ctrlKey && !e.metaKey && !e.altKey && t === spreadEl && spread && !cropping && !onCover) {
      const order = spread.frames.filter((x) => x.content.type !== "caption");
      const i = order.findIndex((x) => x.id === sel);
      const next = e.shiftKey ? (i < 0 ? -1 : i - 1) : i + 1;
      if (next < 0 || next >= order.length) {
        sel = null;
        return false;
      }
      pick(order[next]);
      return true;
    }
    // On the cover, its texts in turn: those of the page picked, and of the one drawn beside it.
    if (e.key === "Tab" && !e.ctrlKey && !e.metaKey && !e.altKey && onCover && cover && !coverCrop && !readOnly && t && (t === aloneEl || t === spreadEl)) {
      const pages = cover.pages;
      const order = (sheet ?? [onCover]).flatMap((k) => (k ? textsOf(pages[coverIndex(k)]).map((n) => ({ k, n })) : []));
      const i = order.findIndex((x) => x.k === onCover && x.n === coverText);
      const next = order[e.shiftKey ? (i < 0 ? -1 : i - 1) : i + 1];
      if (!next) {
        if (coverText != null) pickCover(onCover);
        return false;
      }
      pickCover(next.k, next.n);
      const words = textAt(pages[coverIndex(next.k)], next.n)?.text ?? info.meta.name;
      say(`“${words || "No words yet"}”, picked: Enter types in it, the arrows move it${next.n === MAIN ? "" : ", Delete takes it out"}`);
      return true;
    }
    // A button's own Enter and Space (the bar's, the template strip's) are the button's.
    if ((e.key === "Enter" || e.key === " ") && t?.closest?.("button")) return false;
    // The text tool with no pointer: in the middle of the page picked.
    if (textTool && !textTool.at && e.key === "Enter") {
      const s = onCover ? coverSide(onCover) : spread?.cover ? 1 : side;
      startText({ x: s + 0.5, y: 0.5 });
      return true;
    }
    const ctrl = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    if (ctrl && !e.altKey && (k === "z" || k === "y")) {
      if (k === "y" || e.shiftKey) redo();
      else undo();
      return true;
    }
    if (cropping) {
      const c = cropping;
      const step = e.shiftKey ? 0.05 : 0.01;
      const pan = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[e.key];
      if (e.key === "Enter") done();
      else if (e.key === "Escape") cancelCrop();
      else if (pan) cropping = { ...c, now: panned(c.now, c.aspect, c.shape, -pan[0], -pan[1]) };
      else if (e.key === "+" || e.key === "=") cropping = { ...c, now: scaled(c.now, c.aspect, c.shape, 1.05) };
      else if (e.key === "-") cropping = { ...c, now: scaled(c.now, c.aspect, c.shape, 1 / 1.05) };
      else return false;
      return true;
    }
    if (coverCrop) {
      const step = e.shiftKey ? 0.05 : 0.01;
      const pan = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[e.key];
      if (e.key === "Enter") keepCoverCrop();
      else if (e.key === "Escape") coverCrop = null;
      else if (pan && coverPhoto?.key && format) coverCrop = panned(coverCrop, aspectOf(photos.get(coverPhoto.key)), frameShape(format, coverPhoto.rect), -pan[0], -pan[1]);
      else if (e.key === "+" || e.key === "=") scaleCover(1.05);
      else if (e.key === "-") scaleCover(1 / 1.05);
      else return false;
      return true;
    }
    const arrow = e.key.startsWith("Arrow");
    if (onCover && coverText != null && !ctrl && !e.altKey) {
      const mm = e.shiftKey ? 5 : 1;
      if (arrow) nudgeText(...({ ArrowLeft: [-mm, 0], ArrowRight: [mm, 0], ArrowUp: [0, -mm], ArrowDown: [0, mm] }[e.key as "ArrowLeft"] as [number, number]));
      else if (e.key === "Escape") pickCover(onCover);
      else if (e.key === "Enter") editWords();
      else if ((e.key === "Delete" || e.key === "Backspace") && coverText !== MAIN) removeCoverText(onCover, coverText);
      else return false;
      return true;
    }
    const f = selFrame;
    if (f && !ctrl && e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
      if (!isPhoto(f) || readOnly) return true;
      const all = photoFrames();
      const other = all[all.findIndex((x) => x.id === f.id) + (e.key === "ArrowLeft" ? -1 : 1)];
      if (other) swap(f.id, other.id);
      else say(e.key === "ArrowLeft" ? "No photo before it on this spread" : "No photo after it on this spread");
      return true;
    }
    if (e.altKey) return false;
    if (f && arrow) {
      const mm = e.shiftKey ? 5 : 1;
      const [dx, dy] = { ArrowLeft: [-mm, 0], ArrowRight: [mm, 0], ArrowUp: [0, -mm], ArrowDown: [0, mm] }[e.key as "ArrowLeft"];
      nudge(f, dx, dy, ctrl);
      return true;
    }
    if (ctrl) return false;
    if (f && (e.key === "[" || e.key === "]")) {
      cycle(e.key === "]" ? 1 : -1);
      return true;
    }
    if (f && e.key === "Enter") {
      if (isPhoto(f)) startCrop(f);
      else if (isText(f) || ownText(f) || noteable(f)) editText(f);
      return true;
    }
    if (e.key === "Escape" && sel) {
      flushNudge();
      sel = null;
      return true;
    }
    if (e.key === "Escape" && clearPick()) {
      say("Pages let go of: the layout bar gives the page shown a layout");
      return true;
    }
    // A page of the cover is picked, not the book's page beside it.
    if (onCover && ["Delete", "Backspace", "ContextMenu", "F10"].includes(e.key)) return false;
    // The page menu from the keyboard, for the page shown.
    if ((e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) && spread && spreadEl && t === spreadEl && !cropping) {
      const r = spreadEl.getBoundingClientRect();
      const s: 0 | 1 = spread.cover ? 1 : side;
      menu = { x: r.left + r.width * (s ? 0.75 : 0.25), y: r.top + r.height / 3, page: s };
      return true;
    }
    if (t?.closest?.(".pool")) return false;
    // Delete on a chapter's title page (its frame picked, or the page with the spread
    // focused) takes the page out of this book.
    if ((e.key === "Delete" || e.key === "Backspace") && selFrame && addedText(selFrame) && !readOnly && !e.shiftKey) {
      removeText(selFrame);
      return true;
    }
    if (e.key === "Delete" || e.key === "Backspace") {
      // A page of the book's own: its frame picked, or the page with the spread focused.
      const own = selFrame ? (selFrame.content.type === "insert" ? selFrame.content.insert : null) : (pageInfo(spread?.cover ? 1 : side)?.insert ?? null);
      if (own && !readOnly && !e.shiftKey && (sel || t === spreadEl)) {
        deletePage(own);
        return true;
      }
      const page = pageChapter;
      if (!page || readOnly || e.shiftKey || (!sel && t !== spreadEl)) return false;
      removeChapterPage(page);
      return true;
    }
    if (e.key === "Escape" && onCover && !alone) leaveCover();
    else if (e.key === "ArrowLeft" || e.key === "PageUp") goStop(stop - 1);
    else if (e.key === "ArrowRight" || e.key === "PageDown") goStop(stop + 1);
    else if (e.key === "Home") goStop(0);
    else if (e.key === "End") goStop(stops.length - 1);
    else return false;
    return true;
  }

  // Previews: a photo drawn big on the stage takes the source's preview over its thumbnail,
  // once the spread has been still a moment, as the grid's tiles do.
  let sharp = $state.raw<ReadonlySet<string>>(new Set());
  $effect(() => {
    const s = spread;
    const w = spreadW;
    const f = format;
    if (!s || !f) return;
    const wait = setTimeout(() => {
      const dpr = devicePixelRatio || 1;
      const want = new Set<string>();
      for (const x of s.frames) {
        if (!isPhoto(x)) continue;
        const p = photos.get(x.key!);
        const shape = frameShape(f, x.rect);
        const drawn = ((x.rect.w * w) / 2) * placement(cropOf(x, p, shape), aspectOf(p), shape).w;
        if (needsSharp(drawn, dpr)) want.add(x.key!);
      }
      const was = untrack(() => sharp);
      if (want.size && [...want].some((k) => !was.has(k))) sharp = new Set([...(was.size > 60 ? [] : was), ...want]);
    }, 300);
    return () => clearTimeout(wait);
  });

  // The strip of spreads: only those on or near the screen are drawn.
  const compact = new MediaQuery("(max-height: 800px)");
  let miniWidth = $derived(compact.current ? 100 : 142);
  let stripEl = $state<HTMLElement>();
  let stripLeft = $state(0);
  let stripW = $state(0);
  let shownMinis = $derived(stripWindow(stripLeft, stripW, miniWidth, stops.length));
  $effect(() => {
    const i = stop;
    const el = stripEl;
    if (!el || i < 0) return;
    const left = i * miniWidth;
    if (left < el.scrollLeft || left + miniWidth > el.scrollLeft + el.clientWidth) el.scrollLeft = Math.max(0, left - el.clientWidth / 2 + miniWidth / 2);
  });

  // Format.
  let fmt = $state<BookFormat | null>(null);
  function openFormat() {
    if (!format) return;
    fmt = structuredClone($state.snapshot(format) as BookFormat);
    settingsOpen = false;
    formatOpen = true;
    void tick().then(() => backToSetupButton?.focus());
  }
  function backToSetup() {
    formatOpen = false;
    settingsOpen = true;
    void tick().then(() => formatButton?.focus());
  }
  function closeSetup() {
    settingsOpen = formatOpen = false;
    setupButton?.focus({ preventScroll: true });
  }
  function closeTextStyles() {
    textStylesOpen = false;
    settingsOpen = true;
    setupButton?.focus({ preventScroll: true });
  }
  let fmtProblem = $derived(fmt ? formatProblem(fmt) : null);
  function applyFormat() {
    if (!fmt || fmtProblem || !format) return;
    const next = $state.snapshot(fmt) as BookFormat;
    closeSetup();
    if (sameFormat(next, format)) return;
    void act([{ action: "set_format", format: next }], "Format", () => {
      const pinned = spreads.filter((s) => s.review.includes("marked")).length;
      return `Format ${next.width} × ${next.height} mm${pinned ? `: ${plural(pinned, "pinned spread")} to review` : ": every spread laid out again"}`;
    });
  }

  // What a frame shows.
  /** A spread's pages in words, without the empty one that fills the last spread. */
  const pagesOf = (s: LaidSpread) => pagesText(book && (s.pages[1] ?? 0) > book.page_count ? { pages: [s.pages[0], null] } : s);
  const PIN = "M9 3h6l-1 6 4 4H6l4-4z M12 13v8";
  const pct = (v: number) => `${v * 100}%`;
  const boxStyle = (r: BookRect) => `left:${pct(r.x / 2)};top:${pct(r.y)};width:${pct(r.w / 2)};height:${pct(r.h)}`;
  function photoStyle(c: BookCrop, aspect: number, shape: number) {
    const p = placement(c, aspect, shape);
    return `left:${pct(p.left)};top:${pct(p.top)};width:${pct(p.w)};height:${pct(p.h)}`;
  }
  function ppiOf(f: LaidFrame, r: BookRect, c: BookCrop): number | null {
    const p = photos.get(f.key ?? "");
    if (!p?.shown || !format) return null;
    return Math.round(ppi(c, aspectOf(p), frameShape(format, r), p.shown[0], r.w * format.width));
  }
  /** The most any photo of `s` is cut, in percent; 0 when none is cut a lot. */
  const worstCut = (s: LaidSpread) =>
    format ? Math.max(0, ...s.frames.filter(isPhoto).map((f) => heavyCut(f, photos.get(f.key!), frameShape(format, f.rect)) ?? 0)) : 0;
  /** A text page of the book's own: typed in place, as a text frame is. */
  const ownText = (f: LaidFrame) => f.content.type === "insert" && inserts.get(f.content.insert)?.kind === "text";
  function slotWords(f: LaidFrame): { text: string; muted: boolean } {
    if (f.content.type === "insert") {
      const t = inserts.get(f.content.insert)?.text ?? "";
      return t ? { text: t, muted: false } : { text: "text page: double-click to type", muted: true };
    }
    if (f.content.type === "section") return { text: titles.get(f.content.section) ?? "", muted: false };
    if (f.content.type === "text") return f.content.text ? { text: f.content.text, muted: false } : { text: "text: double-click to type", muted: true };
    if (f.content.type === "empty") return { text: "empty frame", muted: true };
    if (f.content.type === "unknown") return { text: "?", muted: true };
    const s = slots.get(slotOf(f) ?? "");
    if (s?.kind.type === "text") return { text: s.kind.text, muted: false };
    if (s?.kind.type === "placeholder") return { text: s.kind.label || "missing photo: double-click to note what goes here", muted: true };
    return { text: f.key ? nameOf(f.key) : "photo missing", muted: true };
  }
  const stopId = (s: Stop) => ("cover" in s ? `cover ${s.cover.join()}` : (spreads[s.spread]?.id ?? s.spread));
  const HANDLES: Handle[] = ["nw", "ne", "sw", "se"];
  const SIDES: (0 | 1)[] = [0, 1];
  const cornerAt = (h: string) => `left:${h.includes("e") ? 100 : 0}%;top:${h.includes("s") ? 100 : 0}%`;
</script>

<div class="book" class:previewing>
  {#if layout}
    <div class="top" role="toolbar" aria-label="Book">
      <b class="name" title="Book “{info.meta.name}”: its tab's menu (right-click) duplicates, renames or deletes it">Book: {info.meta.name || "Untitled"}</b>
      {#if format}<span class="muted">{formatText(format)}</span>{/if}
      {#if book?.page_count}
        {#if fit}
          <button class="chip fit" class:ok={!fit.more} aria-haspopup="menu" title="How the book's pages come out in its binding (Book setup)" onclick={(e) => {
            const r = e.currentTarget.getBoundingClientRect();
            menu = { x: r.left, y: r.bottom + 2, count: true };
          }}>{pageCountText(book.page_count, fit, fastening)}{cover ? " + cover" : ""} ▾</button>
        {:else}
          <span class="muted">{pageCountText(book.page_count, null, null)}{cover ? " + cover" : ""}</span>
        {/if}
      {/if}
      <span class="sep" aria-hidden="true"></span>
      {#if changeCount}
        <button class="chip removed" aria-haspopup="menu" title="How this book differs from its story (the version's sequence): apply a change to the story, or follow the story again" onclick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          menu = { x: r.left, y: r.bottom + 2, changes: true };
        }}>{onlyLayouts ? plural(changeCount, "custom layout") : plural(changeCount, "change") + " vs story"} ▾</button>
      {:else}
        <span class="chip ok" title="No changes of its own: the book lays the story out as it is">✓ Order follows Story</span>
      {/if}
      {#if leftOut.length}
        <button class="chip out" aria-haspopup="menu" title="Slots of the story this book leaves out: restore them here" onclick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          menu = { x: r.left, y: r.bottom + 2, out: true };
        }}>{leftOut.length} left out ▾</button>
      {/if}
      <span class="tools">
        <button class="toggle" bind:this={previewButton} class:on={previewing} aria-pressed={previewing} title="See the spread without editing marks (Esc to return)" onclick={togglePreview}>{previewing ? "Exit preview" : "Preview"}</button>
        {#if !previewing}
        <button class="toggle" bind:this={setupButton} class:on={settingsOpen || formatOpen || textStylesOpen} aria-expanded={settingsOpen || formatOpen || textStylesOpen} aria-haspopup="dialog" title="First page, Chapter start, Pairs, Captions, Default layout and Text styles: this book's own" onclick={() => { settingsOpen = !(settingsOpen || formatOpen); formatOpen = textStylesOpen = false; }}>Book setup ▾</button>
        <button class="toggle" class:on={showHidden} aria-pressed={showHidden} title="Show the texts and page numbers hidden in this book, faintly" onclick={toggleHidden}>Hidden texts</button>
        <button class="toggle" class:on={guidesOn} aria-pressed={guidesOn} title="Show the bleed (red) and the margins (blue)" onclick={() => keepFlag("book-guides-off", !(guidesOn = !guidesOn))}>Bleed and margins</button>
        {/if}
        {#if onexport}<button class="toggle" aria-haspopup="dialog" title="The book as a file: to read on a screen, to print on paper (also as a booklet), or for a print shop" onclick={onexport}>Export…</button>{/if}
      </span>
    </div>
    {#if layout.version_gone}<p class="note">The version this book laid out was deleted: it lays out “{names.get(layout.version) ?? "?"}” now.</p>{/if}
    {#if layout.view.read_only}<p class="note">This book cannot be changed here: it {layout.view.read_only}.</p>{/if}

    {#if settingsOpen}
      <div class="format settings" role="dialog" aria-label="Book setup">
        <b>Book setup <span class="muted">· {info.meta.name}</span></b>
        <div class="set">
          <span class="muted">Page size and margins</span>
          <button class="toggle" disabled={!format || readOnly} bind:this={formatButton} onclick={openFormat}>Format…</button>
          {#if format}<span>{formatText(format)}</span>{/if}
        </div>
        <div class="set">
          <span class="muted">Binding</span>
          <span class="seg" role="group" aria-label="Binding">
            {#each FASTENINGS as f (f.id)}
              <button class="toggle" class:on={fastening === f.id} aria-pressed={fastening === f.id} title={f.title} disabled={readOnly} onclick={() => setFastening(f.id)}>{f.name}</button>
            {/each}
          </span>
          {#if firstPage}
            <span class="muted">First page</span>
            <span class="seg" role="group" aria-label="First page">
              <button class="toggle" class:on={firstPage === "right"} aria-pressed={firstPage === "right"} disabled={readOnly} onclick={() => setFirstPage("right")}>Right (inside cover left)</button>
              <button class="toggle" class:on={firstPage === "left"} aria-pressed={firstPage === "left"} disabled={readOnly} onclick={() => setFirstPage("left")}>Left</button>
            </span>
          {/if}
          <span class="muted">Cover</span>
          <span class="seg" role="group" aria-label="Cover">
            <button class="toggle" class:on={!!cover} aria-pressed={!!cover} title="Four pages round the book: the front, the back and the two inside them. They have no numbers and count as no pages." disabled={readOnly} onclick={() => { if (!cover) void setCover(newCover(), "Cover", "The book has a cover: the front with its first photo and its name").then((ok) => { if (ok) pickCover("front"); }); }}>On</button>
            <button class="toggle" class:on={!cover} aria-pressed={!cover} title="None: the book's first page is its front" disabled={readOnly} onclick={() => { if (cover) { leaveCover(); void setCover(null, "Cover", "The book has no cover (Ctrl+Z puts it back)"); } }}>Off</button>
          </span>
          {#if chapterStart && chapterStart !== "unknown"}
            <span class="muted">Chapter start</span>
            <span class="seg" role="group" aria-label="Chapter start">
              {#each CHAPTER_START as m (m.id)}
                <button class="toggle" class:on={chapterStart === m.id} aria-pressed={chapterStart === m.id} title={m.title} disabled={readOnly} onclick={() => setChapterStart(m.id)}>{m.name}</button>
              {/each}
            </span>
          {/if}
          {#if pairing && pairing !== "unknown"}
            <span class="muted">Pairs</span>
            <span class="seg" role="group" aria-label="Pairs">
              <button class="toggle" class:on={pairing === "facing"} aria-pressed={pairing === "facing"} title="Photos on both pages of a spread, as the template rhythm lays them" disabled={readOnly} onclick={() => setPairing("facing")}>Facing pages</button>
              <button class="toggle" class:on={pairing === "one_per_spread"} aria-pressed={pairing === "one_per_spread"} title="Each photo on a spread of its own, on the right page, the left one blank" disabled={readOnly} onclick={() => setPairing("one_per_spread")}>One photo per spread</button>
            </span>
          {/if}
          {#if captionMode && captionMode !== "unknown"}
            <span class="muted">Captions</span>
            <span class="seg" role="group" aria-label="Captions">
              <button class="toggle" class:on={captionMode === "from_c1"} aria-pressed={captionMode === "from_c1"} title="The caption (or description) of Capture One, unless one is typed here" disabled={readOnly} onclick={() => setCaptionMode("from_c1")}>From Capture One</button>
              <button class="toggle" class:on={captionMode === "typed"} aria-pressed={captionMode === "typed"} title="Only the captions typed in this book" disabled={readOnly} onclick={() => setCaptionMode("typed")}>Only those typed here</button>
              <button class="toggle" class:on={captionMode === "none"} aria-pressed={captionMode === "none"} title="No captions, and no room kept for them on the pages" disabled={readOnly} onclick={() => setCaptionMode("none")}>None</button>
            </span>
          {/if}
          {#if book}
            <span class="muted">Texts</span>
            <span><button class="toggle" aria-haspopup="dialog" title="Fonts, sizes, colours and boxes of the chapter titles, text pages, captions and page numbers, and which pages show their numbers" onclick={() => { settingsOpen = false; textStylesOpen = true; }}>Text styles…</button></span>
          {/if}
          {#if defaultLayout && defaultLayout !== "unknown"}
            <span class="muted">Default layout</span>
            <span class="seg" role="group" aria-label="Default layout">
              {#each offeredLayouts(defaultLayout) as d (d.id)}
                <button class="toggle" class:on={defaultLayout === d.id} aria-pressed={defaultLayout === d.id} title={d.title} disabled={readOnly} onclick={() => setDefaultLayout(d.id)}>{d.name}</button>
              {/each}
            </span>
          {/if}
        </div>
        <p class="muted"><b>Continue</b>: no title page, the photos run on. <b>Title page</b>: the chapter's title on a page of its own. <b>Title spread</b>: the title on a left page, the chapter's first photo facing it, on a new spread (a blank page before it when needed). Untitled chapters never get a title page.</p>
        <p class="muted"><b>Default layout</b>: what every photo page without a layout of its own takes. A page's own layout (the layout bar) is kept by its page number.{defaultLayout === "rhythm" ? " Classic rhythm: this book is laid out as before page layouts; once you pick another, it is gone from the list." : defaultLayout === "varied" ? " Varied (classic) does not look at the photos' shapes; once you pick another, it is gone from the list." : ""}</p>
        <p class="muted">These are this book's own: the story and the other books keep theirs.</p>
        <div class="buttons"><span class="muted">Changes apply immediately</span><button class="toggle" onclick={closeSetup}>Done</button></div>
      </div>
    {/if}
    {#if textStylesOpen && book && format}
      <TextStylesWindow
        styles={book.styles}
        folios={book.folios}
        captions={book.captions}
        looks={book.looks}
        boxes={book.boxes}
        {format}
        {readOnly}
        onstyles={setTextStyles}
        onfolios={setFolios}
        oncaptions={setCaptionMode}
        used={fontsIn(book.styles, book.texts)}
        onclose={closeTextStyles}
      />
    {/if}
    {#if formatOpen && fmt}
      <div class="format" role="dialog" aria-label="Book format">
        <b>Book format</b>
        <button class="toggle" bind:this={backToSetupButton} onclick={backToSetup}>Back to book setup</button>
        <div class="presets">
          {#each FORMAT_PRESETS as p}
            <button class="toggle" class:on={fmt.width === p.width && fmt.height === p.height} title="{p.width} × {p.height} mm" onclick={() => fmt && (fmt = withPreset($state.snapshot(fmt), p))}>{p.name}</button>
          {/each}
        </div>
        <!-- Enter in a size field applies, as the button does. -->
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="fields" onkeydown={(e) => { if (e.key === "Enter" && !e.isComposing) { e.preventDefault(); applyFormat(); } }}>
          <label>Page width <span><input type="number" min="50" max="1000" bind:value={fmt.width} /> mm</span></label>
          <label>Page height <span><input type="number" min="50" max="1000" bind:value={fmt.height} /> mm</span></label>
          <label>Bleed <span><input type="number" min="0" max="25" bind:value={fmt.bleed} /> mm</span></label>
          <label>Outer margin <span><input type="number" min="0" bind:value={fmt.margins.outer} /> mm</span></label>
          <label>Inner margin <span><input type="number" min="0" bind:value={fmt.margins.inner} /> mm</span></label>
          <label>Top margin <span><input type="number" min="0" bind:value={fmt.margins.top} /> mm</span></label>
          <label>Bottom margin <span><input type="number" min="0" bind:value={fmt.margins.bottom} /> mm</span></label>
        </div>
        <p class="muted">The first page and how chapters start are the book's own, in Book setup. After a change, spreads that follow the sequence are laid out again; pinned ones keep their frames in proportion and are marked to review.</p>
        {#if fmtProblem}<p class="problem" role="alert">{fmtProblem}</p>{/if}
        <div class="buttons">
          <button class="toggle on" disabled={!!fmtProblem} onclick={applyFormat}>Apply</button>
          <button class="toggle" onclick={closeSetup}>Cancel</button>
        </div>
      </div>
    {/if}

    <div class="ebar" class:oftext={textPicked && !textTool} aria-label="Spread">
      {#if !previewing && !cropping && !coverCrop}
        <button class="toggle texttool" class:on={!!textTool} aria-pressed={!!textTool} disabled={readOnly} title="Text anywhere on a page (T): click where it goes and type. A double-click on an empty place does the same." onclick={() => { if (textTool) textTool = null; else startText(); }}><b>T</b> Text</button>
      {/if}
      {#if textTool && !previewing}
        <span class="muted" aria-live="polite">Click where the text goes and type, or drag to draw its box (Enter: in the middle of the page) · Enter keeps it · Esc: no text</span>
      {:else if textPicked}
        {@render textBar()}
      {:else if onCover && cover && !previewing}
        {@const key = onCover}
        <b>{coverName(key)}</b>
        {#if coverCrop}
          <span class="muted" aria-live="polite">Cropping · {Math.round(coverCrop.zoom * 100)}% · drag the photo, scale it with the wheel or + −</span>
          <button class="toggle" aria-label="Smaller" onclick={() => scaleCover(1 / 1.1)}>−</button>
          <button class="toggle" aria-label="Larger" onclick={() => scaleCover(1.1)}>+</button>
          <button class="toggle on" onclick={keepCoverCrop}>Done ↵</button>
          <button class="toggle" onclick={() => { coverCrop = null; holdFocus(); }}>Cancel (Esc)</button>
        {:else}
          <span class="muted">Pick what it shows below. The cover has no page numbers and counts as no pages.</span>
        {/if}
      {:else if alone}
        <span class="muted">Cover · ← → to turn pages · Esc to edit</span>
      {:else if spread}
        <span class="muted">Spread {cur + 1} of {spreads.length}{pagesOf(spread) ? ` · ${pagesOf(spread)}` : ""}</span>
        {#if previewing}
          <span class="muted">Layout preview · ← → to turn pages · Esc to edit</span>
        {:else}
        {#if spread.pinned}<span class="chip pin"><svg viewBox="0 0 24 24" aria-hidden="true"><path d={PIN} /></svg>pinned</span>{/if}
        {#if spread.review.length}
          <span class="chip review" title={reviewTitle(spread.review)}>to review: {reviewTitle(spread.review)}</span>
          <button class="toggle" disabled={readOnly} onclick={reviewed}>Mark reviewed</button>
        {/if}
        {#if spread.pinned && !readOnly}<button class="toggle" title="Discard manual frame positions and added text boxes on this spread. Undo restores them." onclick={resetSpread}>Reset to template</button>{/if}
        {#if cropping}
          {@const c = cropping}
          <span class="sep" aria-hidden="true"></span>
          <b>Cropping {nameOf(c.key)}</b>
          <span class="muted" aria-live="polite">{Math.round(c.now.zoom * 100)}%</span>
          <button class="toggle" title="The photo just covers the frame" onclick={() => cropTo("fill")}>Fill</button>
          <button class="toggle" title="The whole photo inside the frame" onclick={() => cropTo("fit")}>Fit</button>
          <button class="toggle" title="Centred on the subject Capture One's framing found" onclick={() => cropTo("subject")}>Centre from C1</button>
          <button class="toggle on" onclick={done}>Done ↵</button>
          <button class="toggle" onclick={cancelCrop}>Cancel (Esc)</button>
        {:else if editing}
          <span class="sep" aria-hidden="true"></span>
          <b>Typing</b>
          <button class="toggle on" onmousedown={(e) => e.preventDefault()} onclick={() => spreadEl?.focus()}>Done</button>
          <span class="muted">Enter keeps it · Shift+Enter: a new line · Esc: as it was</span>
        {:else if capSel}
          {@const key = spread.frames.find((x) => x.content.type === "caption" && x.content.slot === capSel)?.key ?? null}
          {@const p = key ? photos.get(key) : undefined}
          {@const src = layout ? captionSource(layout.view.doc, capSel, p, captionMode ?? undefined) : "none"}
          <span class="sep" aria-hidden="true"></span>
          <b>Caption{key ? ` of ${nameOf(key)}` : ""}</b>
          <span class="chip" class:own={src === "own"} class:c1={src === "c1"}>{CAPTION_SOURCE[src]}</span>
          <button class="toggle" disabled={src !== "own" || readOnly} onmousedown={(e) => e.preventDefault()} onclick={() => capSel && restoreCaption(capSel)}>Restore from C1</button>
          <button class="toggle" disabled={src !== "own" || readOnly} onmousedown={(e) => e.preventDefault()} onclick={() => capSel && captionToSource(capSel)}>Save to C1</button>
          <span class="muted">Enter keeps it · Shift+Enter: a new line</span>
        {:else if selFrame?.content.type === "caption"}
          <span class="sep" aria-hidden="true"></span>
          <b>Caption box</b>
          <span class="muted">Drag ⠿ to move it, a corner to size it (Ctrl+arrows) · it grows down when its words need more room</span>
          {#if selCut}<span class="cut" role="status" title={selCut}>⚠ {selCut}</span>{/if}
        {:else if pageChapter}
          {@const page = pageChapter}
          <span class="sep" aria-hidden="true"></span>
          <b>Chapter page · “{titles.get(page) ?? ""}”</b>
          {#if !readOnly}
            <button class="toggle" title="Take this chapter's title page out of this book (Delete); “chapter pages removed” in the book bar puts it back" onclick={() => removeChapterPage(page)}>Remove chapter page</button>
          {/if}
          <span class="muted">The title is the chapter's: rename it in the Story tab</span>
          {#if selCut}<span class="cut" role="status" title={selCut}>⚠ {selCut}</span>{/if}
        {:else if selFrame && addedText(selFrame)}
          {@const f0 = selFrame}
          <span class="sep" aria-hidden="true"></span>
          <b>Text added to this page</b>
          {#if !readOnly}<button class="toggle" title="Take this text away (Delete)" onclick={() => removeText(f0)}>Remove text</button>{/if}
          <span class="muted">Double-click or Enter: type in it · drag it or a corner; it snaps to the margins, centres and other frames</span>
          {#if selCut}<span class="cut" role="status" title={selCut}>⚠ {selCut}</span>{/if}
        {:else if selFrame && placeholderOf(selFrame)}
          <span class="sep" aria-hidden="true"></span>
          <b>Missing photo</b>
          <span class="muted">Double-click or Enter: note what goes here (shown in the book window only; exports leave it empty)</span>
        {:else if selFrame?.content.type === "insert"}
          {@const own = selFrame.content.insert}
          <span class="sep" aria-hidden="true"></span>
          <b>Text page of this book's own</b>
          {#if !readOnly}<button class="toggle" title="Delete this page (Delete)" onclick={() => deletePage(own)}>Delete page</button>{/if}
          <span class="muted">Double-click or Enter: type in it</span>
          {#if selCut}<span class="cut" role="status" title={selCut}>⚠ {selCut}</span>{/if}
        {:else if selFrame && isPhoto(selFrame)}
          {@const stack = stackOf(selFrame)}
          <span class="sep" aria-hidden="true"></span>
          <b>{selFrame.number ? `${selFrame.number} · ` : ""}{nameOf(selFrame.key!)}</b>
          {#if stack.length > 1}
            <span class="alts" role="group" aria-label="Alternates in this book">
              <button class="toggle" aria-label="Previous alternate" title="Previous alternate ([)" disabled={readOnly} onclick={() => cycle(-1)}>‹</button>
              <span>{stack.indexOf(selFrame.key!) + 1}/{stack.length}</span>
              <button class="toggle" aria-label="Next alternate" title="Next alternate (])" disabled={readOnly} onclick={() => cycle(1)}>›</button>
            </span>
          {/if}
          {#if !readOnly}
            {@const frame = selFrame}
            <button class="toggle" onclick={() => { startCrop(frame); spreadEl?.focus(); }}>Crop</button>
            <button class="toggle" title="Show the whole photo" onclick={() => { startCrop(frame); cropTo("fit"); done(); }}>Fit</button>
            <button class="toggle" title="Cover the frame" onclick={() => { startCrop(frame); cropTo("fill"); done(); }}>Fill</button>
            {#if stack.length > 1}
              <button class="toggle" title="Use the next alternate in this book only" onclick={() => cycle(1)}>Replace with next alternate</button>
            {/if}
          {/if}
          <span class="muted">Alt+drag or Alt+← → to swap</span>
        {:else if !readOnly}
          <span class="muted">Click a frame (or Tab to it), then drag it or a corner; arrows move it by 1 mm (Shift: 5 mm)</span>
        {/if}
        {/if}
      {/if}
    </div>

    <div class="stage" inert={previewing} bind:clientWidth={stageW} bind:clientHeight={stageH}>
      {#if sheet && cover && format}
        {@const f = format}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (the arrows turn the pages) -->
        <div class="spread alone" class:around={!!sheet[0] && !!sheet[1]} bind:this={aloneEl} style="width:{spreadW}px;aspect-ratio:{2 * f.width}/{f.height}" tabindex="0" role="application" aria-roledescription="cover" oncontextmenu={pageMenu} aria-label={sheet.flatMap((k) => (k ? [coverName(k)] : [])).join(", ")}>
          {#if guidesOn && !previewing}
            {@const [from, pages] = [sheet[0] ? 0 : 1, sheet[0] && sheet[1] ? 2 : 1]}
            <div class="bleed" style="inset:{(-f.bleed / f.height) * 100}% auto {(-f.bleed / f.height) * 100}% {(from - f.bleed / f.width) * 50}%;width:{(pages + (2 * f.bleed) / f.width) * 50}%"></div>
          {/if}
          {#each sheet as key (key)}
            {#if key}
              {@render coverPage(key)}
            {/if}
          {/each}
          {@render textToolLayer()}
        </div>
      {:else if spread && format}
        {@const f = format}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (the editor takes the keys: arrows, [ ], Enter) -->
        <div
          class="spread"
          class:crop-mode={!!cropping}
          bind:this={spreadEl}
          style="width:{spreadW}px;aspect-ratio:{2 * f.width}/{f.height};{book ? lookVars(book.looks, f) : ''}"
          tabindex="0"
          role="application"
          aria-roledescription="spread"
          aria-label="Spread {cur + 1} of {spreads.length}{pagesOf(spread) ? `, ${pagesOf(spread)}` : ''}{spread.pinned ? ', pinned' : ''}"
          onpointerdown={down}
          onpointermove={moveTo}
          onpointerup={up}
          onpointercancel={cancelDrag}
          onlostpointercapture={() => drag && cancelDrag()}
          ondblclick={dbl}
          oncontextmenu={pageMenu}
        >
          {#if spread.cover && !cover}<div class="cover" aria-hidden="true"></div>{/if}
          {#each SIDES as s}
            {@const inside = insideOn(cur, s)}
            {#if inside}{@render coverPage(inside)}{/if}
          {/each}
          {#each SIDES as s}
            {@const k = spread.sides[s].key}
            {#if k != null && pickedSet.has(k)}
              <div class="pickedpage" style="left:{s * 50}%;{spread.template[0] === 'spread' ? 'width:100%' : ''}" aria-hidden="true"></div>
            {/if}
          {/each}
          {#if guidesOn && !previewing}
            <div class="bleed" style="inset:{(-f.bleed / f.height) * 100}% {(-f.bleed / (2 * f.width)) * 100}%"></div>
            {#each SIDES as s}
              {#if !(spread.cover && s === 0) && !insideOn(cur, s)}
                {@const m = pageMargins(f, s)}
                <div class="margin" style="left:{(s + m.left) * 50}%;top:{m.top * 100}%;width:{(1 - m.left - m.right) * 50}%;height:{(1 - m.top - m.bottom) * 100}%"></div>
              {/if}
            {/each}
          {/if}
          {#each spread.frames as fr (fr.id)}
            {@const r = rectOf(fr)}
            {#if fr.hidden && (!showHidden || previewing)}
              <!-- hidden in this book -->
            {:else if fr.content.type === "caption"}
              {@const slot = fr.content.slot}
              {@const p = fr.key ? photos.get(fr.key) : undefined}
              {@const own = !!layout && captionSource(layout.view.doc, slot, p, captionMode ?? undefined) === "own"}
              {@const onPhoto = overPhoto(r, spread)}
              {@const words = layout ? captionText(layout.view.doc, slot, p, captionMode ?? undefined) : ""}
              <div
                class="capf"
                class:sel={sel === fr.id}
                class:onphoto={onPhoto}
                class:hidden={fr.hidden}
                data-frame={fr.id}
                data-h={r.h}
                use:overflows={{ h: r.h, text: words, caption: { rect: r, photos: spread.frames.filter((g) => g.content.type === "slot").map(rectOf), id: fr.id, format: f } }}
                use:autofit={{ auto: fr.look?.size === "auto", min: cqwOf(CAPTION_FIT_MIN_PT, f), max: fitMaxCqw(r.h, f), key: `${words}|${r.w}|${r.h}|${fr.look?.font}|${fr.look?.leading}|${fr.look?.weight}|${fr.look?.italic}|${fr.look?.tracking}|${fr.look?.case}` }}
                style="left:{pct(r.x / 2)};top:{pct(r.y)};width:{pct(r.w / 2)};min-height:{pct(r.h)};{fr.look ? frameLook(fr.look, f, false) : ''}"
              >
                {#if !readOnly}<button class="eye" aria-label={fr.hidden ? "Show this caption" : "Hide this caption"} title={fr.hidden ? "Show it again" : "Hide it: it prints nowhere"} onpointerdown={(e) => e.stopPropagation()} onclick={() => eye(fr)}>{fr.hidden ? "◌" : "◉"}</button>{/if}
                <button class="grip" data-grip={fr.id} aria-label="Move the caption of photo {fr.number ?? ''} (or select it and use the arrows)" title="Drag to move the caption" disabled={readOnly} onclick={() => (sel = fr.id)}>⠿</button>
                {#if fr.number}<i class="num" aria-hidden="true">{fr.number}</i>{/if}
                <span
                  class="words"
                  class:own
                  contenteditable={readOnly ? "false" : "plaintext-only"}
                  role="textbox"
                  tabindex="0"
                  aria-label="Caption of photo {fr.number ?? ''}"
                  data-ph="Add a caption"
                  spellcheck="true"
                  use:editable={{
                    text: layout ? captionText(layout.view.doc, slot, p, captionMode ?? undefined) : "",
                    // The words of Capture One's caption again: the book follows it again.
                    commit: (t) => setCaption(slot, t === (captionMode === "typed" ? "" : trimEnd(p?.caption ?? "")) ? null : t),
                    onfocus: () => {
                      capSel = slot;
                      sel = fr.id;
                    },
                    onblur: () => setTimeout(() => {
                      if (!holdCap && !(document.activeElement as HTMLElement | null)?.closest?.(".book .ebar")) capSel = null;
                    }, 0),
                  }}
                ></span>
                {#if sel === fr.id && !readOnly}
                  {#each HANDLES as h}<div class="handle" data-handle={h} style={cornerAt(h)}></div>{/each}
                {/if}
              </div>
            {:else if isPhoto(fr)}
              {@const p = photos.get(fr.key!)}
              {@const shape = frameShape(f, r)}
              {@const inCrop = cropping?.frame === fr.id}
              {@const c = inCrop && cropping ? cropping.now : cropOf(fr, p, shape)}
              {@const aspect = aspectOf(p)}
              {@const q = ppiOf(fr, r, c)}
              {@const cut = inCrop ? null : heavyCut(fr, p, shape)}
              {@const stack = stackOf(fr)}
              <div class="frame photo" class:sel={sel === fr.id && !inCrop} class:cropping={inCrop} class:target={swapTo === fr.id} data-frame={fr.id} style={boxStyle(r)}>
                {#if inCrop}
                  <div class="ph ghost" style={photoStyle(c, aspect, shape)}>{@render pic(p, fr.key!)}</div>
                {/if}
                <div class="clip"><div class="ph" style={photoStyle(c, aspect, shape)}>{@render pic(p, fr.key!)}</div></div>
                {#if fr.number}<i class="num" aria-hidden="true">{fr.number}</i>{/if}
                {#if !previewing && q !== null && q < 300}<i class="ppi" class:bad={q < SOFT_PPI} title="Library preview at {q} ppi · {q < SOFT_PPI ? 'too soft for print' : 'on the edge'}. Reduce the frame or export with a larger final file.">{q} ppi</i>{/if}
                {#if cut !== null}<i class="cutmark" title="{cut}% of this photo is cut. The Whole photo layout shows all of it; a double-click sets the crop by hand.">✂ {cut}%</i>{/if}
                {#if stack.length > 1}<i class="count" title="Alternates in this book: [ ]">{stack.indexOf(fr.key!) + 1}/{stack.length}</i>{/if}
                {#if inCrop}
                  {@const pl = placement(c, aspect, shape)}
                  {#each HANDLES as h}
                    <div class="handle" data-corner={h} style="left:{pct(pl.left + (h.includes('e') ? pl.w : 0))};top:{pct(pl.top + (h.includes('s') ? pl.h : 0))}"></div>
                  {/each}
                {:else if sel === fr.id && !readOnly}
                  {#each HANDLES as h}<div class="handle" data-handle={h} style={cornerAt(h)}></div>{/each}
                {/if}
              </div>
            {:else}
              {@const w = slotWords(fr)}
              <div
                class="frame words-frame"
                class:title={fr.content.type === "section"}
                class:sel={sel === fr.id}
                class:empty={w.muted}
                class:target={swapTo === fr.id}
                class:hidden={fr.hidden}
                class:edge={!!cutOf(fr, r, f)}
                data-frame={fr.id}
                title={cutOf(fr, r, f) || (fr.content.type === "section" ? `Chapter page of “${w.text}”: Remove chapter page in the bar above (or Delete) takes it out of this book` : undefined)}
                use:autofit={{ auto: fr.look?.size === "auto", min: cqwOf(FIT_MIN_PT, f), max: fitMaxCqw(r.h, f), key: `${w.text}|${r.w}|${r.h}|${fr.look?.font}|${fr.look?.leading}|${fr.look?.weight}|${fr.look?.italic}|${fr.look?.tracking}|${fr.look?.case}|${editing === fr.id}` }}
                style="{boxStyle(r)};{fr.look ? frameLook(fr.look, f) : ''}"
              >
                {#if fr.look && !readOnly && editing !== fr.id}<button class="eye" aria-label={fr.hidden ? "Show this text" : "Hide this text"} title={fr.content.type === "section" ? "Take this chapter's title page out of this book" : storyText(fr) ? "Leave this text out of this book (the story keeps it)" : fr.hidden ? "Show it again" : "Hide it: it stays here, faint, and prints nowhere"} onpointerdown={(e) => e.stopPropagation()} onclick={() => eye(fr)}>{fr.hidden ? "◌" : "◉"}</button>{/if}
                {#if editing === fr.id && fr.content.type === "insert"}
                  {@const own = fr.content.insert}
                  <span
                    class="text"
                    contenteditable="plaintext-only"
                    role="textbox"
                    tabindex="0"
                    aria-label="Text page"
                    spellcheck="true"
                    use:editable={{ text: inserts.get(own)?.text ?? "", commit: (t) => setPageText(own, t), onblur: () => { editing = null; holdFocus(); } }}
                  ></span>
                {:else if editing === fr.id && fr.content.type === "text"}
                  <span
                    class="text"
                    contenteditable="plaintext-only"
                    role="textbox"
                    tabindex="0"
                    aria-label="Text"
                    spellcheck="true"
                    use:editable={{ text: fr.content.type === "text" ? fr.content.text : "", commit: (t) => !t && addedText(fr) ? removeText(fr) : spread && act([{ action: "set_text", spread: spread.id, frame: fr.id, text: t }], "Text", (before) => `Text kept${pinNote(before)}`), onblur: () => { editing = null; holdFocus(); } }}
                  ></span>
                {:else if editing === fr.id && placeholderOf(fr)}
                  {@const ph = placeholderOf(fr)}
                  <span
                    class="text"
                    contenteditable="plaintext-only"
                    role="textbox"
                    tabindex="0"
                    aria-label="Note on the missing photo"
                    spellcheck="true"
                    use:editable={{ text: ph?.kind.label ?? "", commit: (t) => setPlaceholderNote(fr, t), onblur: () => { editing = null; holdFocus(); } }}
                  ></span>
                {:else}
                  <span class="text">{previewing && w.muted ? "" : w.text}</span>
                {/if}
                {#if sel === fr.id && !readOnly && editing !== fr.id}
                  {#each HANDLES as h}<div class="handle" data-handle={h} style={cornerAt(h)}></div>{/each}
                {/if}
              </div>
            {/if}
          {/each}
          {@render textToolLayer()}
          {#each guides as g}
            {#if "gap" in g}
              {#if g.gap === "x"}<div class="guide gap" style="left:{g.from * 50}%;width:{(g.to - g.from) * 50}%;top:{g.at * 100}%;height:1px"></div>
              {:else}<div class="guide gap" style="top:{g.from * 100}%;height:{(g.to - g.from) * 100}%;left:{g.at * 50}%;width:1px"></div>{/if}
            {:else if "x" in g}<div class="guide" style="left:{g.x * 50}%;top:-2%;bottom:-2%;width:1px"></div>
            {:else}<div class="guide" style="top:{g.y * 100}%;left:-1%;right:-1%;height:1px"></div>{/if}
          {/each}
          {#each SIDES as s}
            {@const n = spread.pages[s]}
            {#if n != null && !insideOn(cur, s)}
              {@const shown = spread.folios[s]}
              {@const byHand = book?.folio_pages[String(n)] !== undefined}
              {@const at = folioAlign(book?.looks.folio.align ?? "start", s)}
              {#if shown || (showHidden && !previewing)}
                <i class="folio" class:off={!shown} class:top={book?.folios.at === "top"} style="left:{(s + FOLIO_IN) * 50}%;text-align:{at}">{folioNumber(book?.folios, n)}{byHand && !previewing ? " ✋" : ""}</i>
              {/if}
              {#if !readOnly && !previewing}
                <button
                  class="foot"
                  style="left:{(s + (at === 'left' ? FOLIO_IN : at === 'right' ? 1 - FOLIO_IN - 0.08 : 0.46)) * 50}%"
                  aria-label="{shown ? 'Hide' : 'Show'} the number of page {n}"
                  title="{shown ? 'Hide' : 'Show'} this page's number, by hand{byHand ? ' (set by hand now)' : ''}"
                  onpointerdown={(e) => e.stopPropagation()}
                  onclick={() => setFolioPage(n, !shown)}>{folioNumber(book?.folios, n)}{shown ? " ◉" : " ◌"}</button>
              {/if}
            {/if}
          {/each}
        </div>
      {:else if layout && !spreads.length}
        <p class="muted">Nothing to lay out: the sequence of “{names.get(layout.version) ?? ""}” is empty.</p>
      {/if}
    </div>

    {#if previewing}
      <!-- The spread navigator stays available in preview. -->
    {:else if onCover && cover && coverDoc && !readOnly}
      {@const key = onCover}
      {@const own = asShown(coverDoc, key)}
      <CoverBar
        of={key}
        page={own}
        keys={coverKeys}
        {photos}
        {nameOf}
        beside={alone ? undefined : () => { side = coverSide(key) ? 0 : 1; leaveCover(); }}
        onlayout={(layout) => own.layout !== layout && changeCover(key, { layout }, `${coverName(key)}: ${COVER_LAYOUTS.find((l) => l.id === layout)?.name}`)}
        onphoto={(photo) => changeCover(key, { photo: photo ?? undefined }, photo ? `${coverName(key)}: ${nameOf(photo)}` : `${coverName(key)}: the book's own photo again`)}
        oncrop={() => { startCoverCrop(); home(); }}
        onread={(keys) => void readPhotos(keys)}
      />
    {:else if spread && format && !readOnly}
      {@const across = spread.template[0] === "spread"}
      {@const many = picked.length > 0}
      {@const pickedPages = lpages.filter((p) => pickedSet.has(p.key))}
      {@const now = many ? (pickedPages.every((p) => p.template === pickedPages[0]?.template) ? pickedPages[0]?.template : null) : across ? "spread" : spread.template[side]}
      {@const own = many ? pickedPages.some((p) => p.info.own) : !!shownPage?.info.own}
      {@const where = many ? `the ${picked.length} pages picked` : shownPage ? `p.${shownPage.key}` : `the ${side ? "right" : "left"} page`}
      <div class="templates" role="toolbar" aria-label={many ? `Layout of ${picked.length} pages` : shownPage ? `Layout of page ${shownPage.key}` : "Template"}>
        {#if many}
          <span class="muted">Layout · {picked.length} pages</span>
          <button class="toggle clear" aria-label="Let go of the picked pages" title="Let go of the picked pages (Esc)" onclick={clearPick}>×</button>
        {:else if shownPage}
          <span class="muted">Layout · p.{shownPage.key}</span>
          {#if shownPage.info.own}<span class="chip own" title="This page has a layout of its own, kept by its page number; Book default gives it the book's again">own</span>{/if}
        {:else}
          <span class="muted" title={spread.pinned ? "A pinned spread keeps its templates" : "This page takes no page layout: a template pins the spread"}>Template</span>
        {/if}
        {#if !many}
          <span class="seg" role="group" aria-label="Page">
            <button class="toggle" class:on={side === 0} aria-pressed={side === 0} disabled={spread.cover && !cover} onclick={() => { const k = insideOn(cur, 0); if (k) pickCover(k); else side = 0; }}>left</button>
            <button class="toggle" class:on={side === 1} aria-pressed={side === 1} onclick={() => { const k = insideOn(cur, 1); if (k) pickCover(k); else side = 1; }}>right</button>
          </span>
        {/if}
        {#each PAGE_TEMPLATES as t}
          <button class="tp" class:on={now === t.id} aria-pressed={now === t.id} disabled={!many && spread.cover && side === 0} title="“{t.name}” on {where}" onclick={() => setLayout(t.id)}>
            <svg viewBox="0 0 30 38" width="30" height="38" aria-hidden="true">
              <rect width="30" height="38" fill="#ece8e1" />
              {#each templateFrames(t.id, side, format) as tf}
                {#if tf.text}<rect x={(tf.rect.x - side) * 30 + 3} y={(tf.rect.y + tf.rect.h / 2) * 38 - 1} width={tf.rect.w * 30 - 6} height="2" fill="#6b655c" />
                {:else}<rect x={(tf.rect.x - side) * 30} y={tf.rect.y * 38} width={tf.rect.w * 30} height={tf.rect.h * 38} fill="#8d97a6" />{/if}
              {/each}
            </svg>
            <span>{t.id === "text" ? "Text-only page" : t.name}</span>
          </button>
        {/each}
        <button class="tp" class:on={now === "spread"} aria-pressed={now === "spread"} disabled={!many && spread.cover} title={targets.length ? `One photo across a spread from ${where}, starting on a left page` : "One photo across both pages"} onclick={() => setLayout("spread")}>
          <svg viewBox="0 0 60 38" width="60" height="38" aria-hidden="true"><rect width="60" height="38" fill="#8d97a6" /><path d="M30 0v38" stroke="#0004" /></svg>
          <span>Spread</span>
        </button>
        {#if targets.length}
          <button class="toggle" disabled={!own} title={own ? `${where} take${many ? "" : "s"} the book's Default layout again (${defaultLayout ? defaultLayoutName(defaultLayout) : ""})` : "Already the book's Default layout"} onclick={() => setLayout(null)}>Book default</button>
        {/if}
      </div>
    {/if}

    <div class="strip" class:compact={compact.current} style:--mini-width="{miniWidth - 10}px" bind:this={stripEl} bind:clientWidth={stripW} onscroll={(e) => (stripLeft = e.currentTarget.scrollLeft)} aria-label="Spreads">
      <div class="run" style="width:{stops.length * miniWidth}px">
        {#each stops.slice(shownMinis[0], shownMinis[1]) as st, k (stopId(st))}
          {@const at = shownMinis[0] + k}
          {#if "cover" in st}
            {@const names = st.cover.flatMap((c) => (c ? [coverName(c)] : [])).join(", ")}
            <button class="mini" class:on={at === stop} style="left:{at * miniWidth}px" data-covers={names} aria-current={at === stop ? "true" : undefined} aria-label={names} onclick={() => goStop(at)}>
              <span class="page none" style="aspect-ratio:{format ? (2 * format.width) / format.height : 1.6}">
                {#each drawn(st.cover) as c (c)}{#if c}{@render coverMini(c)}{/if}{/each}
              </span>
              <span class="label">{names}</span>
            </button>
          {:else}
          {@const i = st.spread}
          {@const s = spreads[i]}
          {@const cut = worstCut(s)}
          <button
            class="mini"
            class:on={at === stop}
            style="left:{at * miniWidth}px"
            data-spread={s.id}
            aria-current={at === stop ? "true" : undefined}
            aria-label="Spread {i + 1}{pagesOf(s) ? `, ${pagesOf(s)}` : ''}{s.pinned ? ', pinned' : ''}{s.review.length ? ', to review' : ''}{cut ? `, ${cut}% of a photo cut` : ''}{picked.length && s.sides.some((p) => p.key != null && pickedSet.has(p.key)) ? ', pages picked' : ''}"
            onclick={() => go(i)}
          >
            <span class="page" style="aspect-ratio:{format ? (2 * format.width) / format.height : 1.6}">
              {#if s.cover && !cover}<span class="cover"></span>{/if}
              {#each SIDES as x}
                {@const inside = insideOn(i, x)}
                {#if inside}{@render coverMini(inside)}{/if}
              {/each}
              {#each s.frames as fr (fr.id)}
                {#if isPhoto(fr)}
                  {@const p = photos.get(fr.key!)}
                  <span class="mf" style={boxStyle(fr.rect)}>
                    {#if p?.row != null}<img src={api.thumbUrl(p.row)} alt="" loading="lazy" decoding="async" draggable="false" style="object-position:{(fr.crop?.cx ?? p.subject?.[0] ?? 0.5) * 100}% {(fr.crop?.cy ?? p.subject?.[1] ?? 0.5) * 100}%" />{/if}
                  </span>
                {:else if fr.content.type === "text" || fr.content.type === "section" || (fr.content.type === "insert" && !!inserts.get(fr.content.insert)?.text) || (fr.content.type === "slot" && slots.get(fr.content.slot)?.kind.type === "text")}
                  <span class="mt" style={boxStyle(fr.rect)}></span>
                {:else if fr.content.type !== "caption"}
                  <span class="me" style={boxStyle(fr.rect)}></span>
                {/if}
              {/each}
            </span>
            <span class="label">{pagesOf(s) || "cover"}{#if cut}<i class="cut" title="{cut}% of a photo is cut">✂ {cut}%</i>{/if}</span>
            {#if s.pinned}<i class="badge pin" title="pinned"><svg viewBox="0 0 24 24" aria-hidden="true"><path d={PIN} /></svg></i>{/if}
            {#if s.review.length}<i class="badge review" title="to review: {reviewTitle(s.review)}">!</i>{/if}
            {#if picked.length && s.sides.some((p) => p.key != null && pickedSet.has(p.key))}<i class="badge picked" title="pages picked for a layout">✓</i>{/if}
          </button>
          {/if}
        {/each}
      </div>
    </div>
  {/if}
</div>

{#snippet layoutItems(key: number, s: 0 | 1)}
  {@const p = lpages.find((x) => x.key === key)}
  {@const lead = p ? leadOf(p.info) : null}
  {@const chapter = lead ? sectionOf.get(lead) : undefined}
  <button role="menuitem" aria-haspopup="menu" onclick={() => (menu = menu && { x: menu.x, y: menu.y, layouts: s })}>Layout{p ? `: ${templateName(p.template)}${p.info.own ? " (own)" : ""}` : ""} ▸</button>
  <button role="menuitem" onclick={() => { pickPage(key, false); closeMenu(); }}>{pickedSet.has(key) ? "Let go of this page" : picked.length ? "Add this page to the pick" : "Pick this page"}<span class="key">Ctrl+click</span></button>
  {#if chapter}
    <button role="menuitem" onclick={() => { pickAll(chapterKeys(lpages, chapter, (x) => sectionOf.get(x)), `of “${titles.get(chapter) ?? ""}”`); closeMenu(); }}>Pick all photo pages of this chapter</button>
  {/if}
  <button role="menuitem" onclick={() => { pickAll(lpages.map((x) => x.key), "of the book"); closeMenu(); }}>Pick all photo pages of the book</button>
{/snippet}

{#snippet textBar()}
  {#if onCover && cover && coverDoc && coverText != null}
    {@const key = onCover}
    {@const laid = cover.pages[coverIndex(key)]}
    {@const words = textAt(laid, coverText)}
    {@const own = asShown(coverDoc, key)}
    {#if words}
      {@const n = coverText}
      {@const of = { type: "section" as const, section: `${key} ${n}` }}
      <TextBar
        {of}
        own={{ of, style: (n === MAIN ? own.style : own.more?.[n]?.style) ?? {} }}
        look={words.look}
        label={n === MAIN ? `Words of the ${coverName(key).toLowerCase()}` : `Text on the ${coverName(key).toLowerCase()}`}
        hidden={false}
        hidetitle={n === MAIN ? "Take the words off this page" : "Take this text off the page"}
        hidename={n === MAIN ? undefined : "Remove text"}
        {readOnly}
        onown={(o) => {
          // Of the text it was changed for, though another may be picked by now.
          const [on, at] = o.of.type === "section" ? o.of.section.split(" ") : [key, n];
          changeCoverText(on as CoverKey, Number(at), { style: o.style }, "Text look kept");
        }}
        onhide={() => { if (n !== MAIN) return removeCoverText(key, n); coverText = null; changeCover(key, own.layout === "around" ? { text: "" } : { layout: own.layout === "photo_title" ? "full" : "blank" }, "No words on this page"); }}
        used={book ? fontsIn(book.styles, book.texts) : []}
      />
      {#if coverText === MAIN && laid.text?.placed}<button class="toggle" title="Back to where the layout puts them" onclick={() => changeCover(key, { at: undefined }, "The words are where the layout puts them")}>Put back</button>{/if}
      <span class="muted hint">{coverEditing ? `Enter keeps the words · Shift+Enter: a new line · Esc: as they were${coverText === MAIN && key === "front" ? " · none: the book's name" : ""}` : `Double-click or Enter to type · drag it, or move it by 1 mm with the arrows (Shift: 5 mm) · Tab: the next text${coverText === MAIN ? "" : " · Del takes it out"}`}</span>
    {/if}
  {:else if selText && spread}
    {@const f0 = selText.frame}
    <TextBar
      of={selText.of}
      own={book ? ownOf(book.texts, selText.of) : null}
      look={selText.look}
      under={selText.under}
      label={selText.label}
      hidden={selText.frame.hidden}
      {readOnly}
      onown={setTextOwn}
      onhide={() => selText && hideOther(selText.of)}
      onhideall={captionMode && captionMode !== "unknown" ? hideAllCaptions : undefined}
      used={book ? fontsIn(book.styles, book.texts) : []}
    />
    {#if selCut}<span class="cut" role="status" title={selCut}>⚠ {selCut}</span>{/if}
    {#if f0.content.type === "caption"}
      {@const slot = f0.content.slot}
      {@const src = layout ? captionSource(layout.view.doc, slot, f0.key ? photos.get(f0.key) : undefined, captionMode ?? undefined) : "none"}
      <span class="chip" class:own={src === "own"} class:c1={src === "c1"}>{CAPTION_SOURCE[src]}</span>
      {#if src === "own"}
        <button class="toggle" onmousedown={(e) => e.preventDefault()} onclick={() => restoreCaption(slot)}>Restore from C1</button>
        <button class="toggle" onmousedown={(e) => e.preventDefault()} onclick={() => captionToSource(slot)}>Save to C1</button>
      {/if}
    {:else if addedText(f0)}
      <button class="toggle" title="Take this text away (Delete)" onclick={() => removeText(f0)}>Remove text</button>
    {:else if f0.content.type === "insert"}
      {@const page = f0.content.insert}
      <button class="toggle" title="Delete this page (Delete)" onclick={() => deletePage(page)}>Delete page</button>
    {/if}
    <span class="muted hint">{editing || capSel ? "Enter keeps it · Shift+Enter: a new line · Esc: as it was" : f0.content.type === "caption" ? "Drag ⠿ to move it, a corner to size it (Ctrl+arrows) · it grows down when its words need more room" : f0.content.type === "section" ? "The title is the chapter's: rename it in the Story tab" : "Double-click or Enter: type in it · drag it or a corner"}</span>
  {/if}
{/snippet}
{#snippet textHere()}
  <button role="menuitem" disabled={readOnly} onclick={() => { const p = menu?.at; menu = null; if (p) startText(p); }}>Add text here<span class="key">T</span></button>
{/snippet}
{#snippet textToolLayer()}
  {#if textTool && format && !previewing}
    {#key textTool}
      {@const own = textTool}
      <TextTool {format} looks={[newLook(0), newLook(1)]} ink={newInk} start={own.at} onplace={(s, rect, text) => void placeNewText(s, rect, text)} onclose={() => { if (textTool === own) textTool = null; holdFocus(); }} />
    {/key}
  {/if}
{/snippet}
{#snippet coverPage(key: CoverKey)}
  {#if cover && format}
    <CoverPageView
      page={cover.pages[coverIndex(key)]}
      of={key}
      title={info.meta.name}
      {photos}
      {format}
      guides={guidesOn && !previewing}
      picked={previewing || onCover !== key ? null : (coverText ?? "page")}
      bind:cropping={() => (cropsOn(key) ? coverCrop : null), (c) => { if (cropsOn(key)) coverCrop = c; }}
      bind:place={() => (coverPlace?.key === key ? coverPlace : null), (p) => (coverPlace = p && { key, n: p.n, rect: p.rect })}
      {readOnly}
      onpick={(what) => pickCover(key, what)}
      onplace={(n, rect) => placeText(key, n, rect)}
      editing={onCover === key && coverEditing ? coverText : null}
      onedit={editWords}
      ontyped={(n, words, rect) => typedOnCover(key, n, words, rect)}
      oncancel={() => say("Drag cancelled: nothing changed")}
      onleft={() => { coverEditing = false; holdFocus(); }}
      oncrop={startCoverCrop}
      ontext={(p) => startText(p)}
    />
  {/if}
{/snippet}
{#snippet coverMini(key: CoverKey)}
  {#if cover && format}<CoverPageView mini page={cover.pages[coverIndex(key)]} of={key} title={info.meta.name} {photos} {format} />{/if}
{/snippet}

{#snippet pic(p: BookPhoto | undefined, key: string)}
  {#if p?.row != null}
    <img src={api.thumbUrl(p.row)} alt="" decoding="async" draggable="false" />
    {#if sharp.has(key)}
      <img class="sharp" src={api.previewUrl(p.row)} alt="" decoding="async" draggable="false" onload={(e) => e.currentTarget.classList.add("ready")} />
    {/if}
  {:else}
    <span class="gone">{nameOf(key)}</span>
  {/if}
{/snippet}

{#if menu?.changes}
  <Menu x={menu.x} y={menu.y} class="changes" title="“{info?.meta.name ?? ''}”: {plural(changeCount, 'change')} vs story" onclose={() => (menu = null)}>
    {#each changes as c, i (i)}
      <div class="menu-note">{changeText(c, slotLabel, (s) => titles.get(s) ?? "")}</div>
      {#if appliesToStory(c)}
        <button role="menuitem" disabled={readOnly} title="Make it the story's: every book that follows the story gets it" onclick={() => { menu = null; applyToStory(c); }}>Apply to story</button>
      {/if}
      <button role="menuitem" disabled={readOnly} title="Drop it from this book: the book shows the story there again" onclick={() => { menu = null; followStory([c]); }}>Follow story</button>
    {/each}
    {#each removed as id (id)}
      <div class="menu-note">Chapter page of “{titles.get(id) ?? ""}” removed</div>
      <button role="menuitem" disabled={readOnly} onclick={() => { menu = null; restoreChapterPages([id]); }}>Follow story (restore it)</button>
    {/each}
    {#if changeCount > 1}
      <div class="menu-sep" role="separator"></div>
      <button role="menuitem" disabled={readOnly} onclick={() => { menu = null; followStory(changes, removed); }}>Follow story everywhere ({changeCount})</button>
    {/if}
  </Menu>
{:else if menu?.layouts !== undefined}
  {@const key = pageInfo(menu.layouts)?.key ?? null}
  {@const tpl = key != null ? lpages.find((p) => p.key === key)?.template : undefined}
  {@const isOwn = key != null && !!lpages.find((p) => p.key === key)?.info.own}
  <Menu x={menu.x} y={menu.y} title={key != null ? `Layout of p.${key}` : "Layout"} onclose={() => (menu = null)}>
    {#if key != null}
      {@const close = (run: () => void) => () => { run(); closeMenu(); }}
      {@const one = () => { picked = []; pickFrom = null; side = menu?.layouts ?? side; }}
      {#each [...PAGE_TEMPLATES, { id: "spread" as const, name: "Spread" }] as t (t.id)}
        <button role="menuitemradio" aria-checked={tpl === t.id} onclick={close(() => { one(); setLayout(t.id); })}>{t.name}{#if tpl === t.id}<span class="key">✓</span>{/if}</button>
      {/each}
      <div class="menu-sep" role="separator"></div>
      <button role="menuitem" disabled={!isOwn} onclick={close(() => { one(); setLayout(null); })}>Book default ({defaultLayout ? defaultLayoutName(defaultLayout) : ""})</button>
    {/if}
  </Menu>
{:else if menu?.cover}
  <Menu x={menu.x} y={menu.y} title={coverName(menu.cover)} onclose={() => (menu = null)}>
    {@render textHere()}
  </Menu>
{:else if menu?.page !== undefined}
  {@const page = pageInfo(menu.page)}
  {@const own = page?.insert ? inserts.get(page.insert) : undefined}
  <Menu x={menu.x} y={menu.y} title={own ? INSERT_NAMES[own.kind] : page?.chapter ? `Chapter page · “${titles.get(page.chapter) ?? ""}”` : page?.slots.length ? plural(page.slots.length, "slot") : page?.key != null ? `p.${page.key}` : "Blank page"} onclose={() => (menu = null)}>
    {#if menu.at}{@render textHere()}{/if}
    {#if readOnly || !page}
      <div class="menu-note">This book cannot be changed here.</div>
    {:else if !nearOf(page, "after")}
      {#if page.key != null}
        {@render layoutItems(page.key, menu.page)}
      {:else}
        <div class="menu-note">A blank page the layout keeps (for the next page to start a spread): nothing to change on it.</div>
      {/if}
    {:else}
      {@const close = (run: () => void) => () => { run(); closeMenu(); }}
      {#if page.key != null}
        {@render layoutItems(page.key, menu.page)}
        <div class="menu-sep" role="separator"></div>
      {/if}
      <button role="menuitem" onclick={close(() => insertPage(page, "before", "blank"))}>Insert blank page before</button>
      <button role="menuitem" onclick={close(() => insertPage(page, "after", "blank"))}>Insert blank page after</button>
      <button role="menuitem" onclick={close(() => insertPage(page, "before", "text"))}>Insert text page before</button>
      <button role="menuitem" onclick={close(() => insertPage(page, "after", "text"))}>Insert text page after</button>
      <div class="menu-sep" role="separator"></div>
      {#if page.breaks.length}
        <button role="menuitem" title="The pages after it run on, on this spread when there is room" onclick={close(() => removeBreaks(page.breaks))}>Remove break</button>
      {:else}
        <button role="menuitem" title="The next page starts a new spread, in this book only" onclick={close(() => breakAfter(page))}>Break here</button>
      {/if}
      {#if page.slots.length}
        <button role="menuitem" title="Out of this book only: the story and other books keep {page.slots.length === 1 ? 'it' : 'them'}" onclick={close(() => leaveOut(page.slots))}>
          Leave out of this book{page.slots.length > 1 ? ` (${page.slots.length})` : ""}
        </button>
      {/if}
      {#if page.chapter && !own}
        {@const section = page.chapter}
        <button role="menuitem" onclick={close(() => removeChapterPage(section))}>Remove chapter page<span class="key">Del</span></button>
      {/if}
      {#if own}
        {@const id = own.id}
        <button role="menuitem" class="danger" onclick={close(() => deletePage(id))}>Delete page<span class="key">Del</span></button>
      {/if}
    {/if}
  </Menu>
{:else if menu?.count && fit && book}
  {@const count = book.page_count}
  <Menu x={menu.x} y={menu.y} title={plural(count, "page")} onclose={() => (menu = null)}>
    <div class="menu-note">
      {#if fit.more}{fastening === "stapled" ? "A folded sheet has four pages" : "A leaf has two pages"}: {count + fit.more} pages would make {plural(fit.sheets, fastening === "stapled" ? "sheet" : "leaf", fastening === "stapled" ? "sheets" : "leaves")}.
      {:else}{plural(fit.sheets, fastening === "stapled" ? "sheet" : "leaf", fastening === "stapled" ? "sheets" : "leaves")}: the pages come out even.{/if}
      {#if fit.lead}The book starts on a left page, so a blank one comes before it on paper.{/if}
    </div>
    {#if fit.more}
      <button role="menuitem" disabled={readOnly} onclick={() => { const n = fit!.more; menu = null; void addBlanks(n); }}>Add {plural(fit.more, "blank page")} at the end</button>
      {#if count > fit.over && fit.over}
        <button role="menuitem" title="Take these out, or put them with other photos, to end on a full {fastening === 'stapled' ? 'sheet' : 'leaf'}" onclick={() => { const n = count - fit!.over + 1; menu = null; toPage(n); }}>Show the last {plural(fit.over, "page")}: the ones too many</button>
      {/if}
      <div class="menu-note">Or leave it: Export adds the blank pages when it makes a booklet.</div>
    {/if}
    {#if endBlanks.length}
      <button role="menuitem" disabled={readOnly} onclick={() => { const ids = endBlanks; menu = null; takeBlanks(ids); }}>Take out the {endBlanks.length === 1 ? "blank page" : plural(endBlanks.length, "blank page")} at the end</button>
    {/if}
  </Menu>
{:else if menu?.out}
  <Menu x={menu.x} y={menu.y} title="“{info.meta.name}”: {leftOut.length} left out" onclose={() => (menu = null)}>
    {#each leftOut as id (id)}
      <button role="menuitem" disabled={readOnly} title="Back in this book, where it has it" onclick={() => { menu = null; bringBack([id]); }}>{slotLabel(id)}<span class="key">Restore</span></button>
    {/each}
    {#if leftOut.length > 1}
      <div class="menu-sep" role="separator"></div>
      <button role="menuitem" disabled={readOnly} onclick={() => { menu = null; bringBack(leftOut); }}>Restore all ({leftOut.length})</button>
    {/if}
    <div class="menu-note">Left out of this book only: the story and the other books keep them.</div>
  </Menu>
{/if}

<style>
  .book { flex: 1 1 auto; min-width: 0; min-height: min-content; display: flex; flex-direction: column; position: relative; }
  .muted { color: var(--muted); }
  .top, .ebar, .templates { flex: none; display: flex; align-items: center; flex-wrap: wrap; gap: 6px 8px; padding: 5px 12px; border-bottom: 1px solid var(--line); }
  .texttool { flex: none; }
  /* A text picked: one row, whatever it holds, so the page does not move under the pointer. */
  .ebar.oftext { flex-wrap: nowrap; }
  .oftext > .hint { flex: 1 1 0; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .oftext > :is(.toggle, .chip) { flex: none; }
  .oftext > .cut { flex: 1 1 0; min-width: 120px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .texttool b { font-family: Georgia, serif; }
  .ebar { min-height: 37px; font-size: 12px; }
  .previewing .spread :is(.num, .count, .cutmark, .grip, .eye, .handle, .pickedpage, .guide) { display: none; }
  .previewing .label .cut { display: none; }
  .previewing .spread .words::before, .previewing .spread .words::after { content: none; }
  .previewing .spread :is(.capf, .words-frame) { outline: none; border-color: transparent; box-shadow: none; }
  .top .tools { margin-left: auto; display: flex; flex-wrap: wrap; gap: 6px; }
  .chip { display: inline-flex; align-items: center; gap: 4px; padding: 1px 8px; border: 1px solid var(--line); border-radius: 99px; font-size: 11px; color: var(--muted); white-space: nowrap; }
  .chip svg { width: 11px; height: 11px; fill: none; stroke: currentColor; stroke-width: 2; }
  .chip.pin { color: var(--queued); border-color: var(--queued); }
  .chip.review, .chip.own { color: #ffc46b; border-color: #ffc46b; }
  .chip.review { max-width: 340px; overflow: hidden; text-overflow: ellipsis; }
  .chip.c1 { color: #5fcf8e; }
  .chip.removed { color: #ffc46b; border-color: #ffc46b; cursor: pointer; }
  .chip.removed:hover { background: var(--hover); }
  .chip.out { color: #ff9b9b; border-color: #ff9b9b88; cursor: pointer; }
  .chip.out:hover { background: var(--hover); }
  .chip.out:focus-visible { outline: 2px solid var(--queued); outline-offset: 1px; }
  .chip.fit { color: #ffc46b; border-color: #ffc46b; cursor: pointer; }
  .chip.fit:hover { background: var(--hover); }
  .chip.fit:focus-visible { outline: 2px solid var(--queued); outline-offset: 1px; }
  .chip.ok { color: #5fcf8e; border-color: #5fcf8e66; }
  .name { font-size: 13px; max-width: 280px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sep { width: 1px; height: 18px; background: var(--line); }
  .alts { display: inline-flex; align-items: center; gap: 4px; }
  .alts .toggle { padding: 0 7px; }
  .note { margin: 0; padding: 4px 12px; color: #f0c674; background: #2a2618; font-size: 12px; }
  .toggle { padding: 2px 9px; font-size: 12px; }
  .toggle:disabled { opacity: 0.45; cursor: default; }
  .toggle:focus-visible, .chip.removed:focus-visible, .tp:focus-visible, .mini:focus-visible, .grip:focus-visible { outline: 2px solid var(--queued); outline-offset: 1px; }

  .stage { flex: 1 1 auto; min-height: 160px; display: grid; place-items: center; overflow: hidden; background: #141414; position: relative; }
  .spread { position: relative; container-type: inline-size; background: #efebe4; box-shadow: 0 10px 30px #000a; user-select: none; touch-action: none; outline: none; }
  .spread:focus-visible { box-shadow: 0 0 0 2px var(--queued), 0 10px 30px #000a; }
  .spread::before { content: ""; position: absolute; left: 50%; top: 0; bottom: 0; width: 6px; margin-left: -3px; background: linear-gradient(90deg, #0000, #0000001f, #0000); z-index: 3; pointer-events: none; }
  .spread.alone, .mini .page.none { background: #1f1f1f; box-shadow: none; }
  .spread.alone:not(.around)::before { display: none; }
  .cover { position: absolute; left: 0; top: 0; bottom: 0; width: 50%; background: repeating-linear-gradient(45deg, #c2bbaf 0 5px, #b8b1a5 5px 10px); }
  .bleed { position: absolute; border: 1px dashed #e0565b; pointer-events: none; z-index: 4; }
  .margin { position: absolute; border: 1px dashed #6ea8ffaa; pointer-events: none; z-index: 4; }
  .frame { position: absolute; background: #d8d2c8; }
  .frame .clip { position: absolute; inset: 0; overflow: hidden; }
  .ph { position: absolute; pointer-events: none; }
  .ph :global(img) { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .ph :global(img.sharp) { transition: opacity 0.15s; }
  .ph :global(img.sharp:not(.ready)) { opacity: 0; }
  .ph .gone { position: absolute; inset: 0; display: grid; place-items: center; color: #7d766c; font-size: 11px; }
  .ghost { opacity: 0.36; outline: 1px solid #fff9; }
  .frame.photo { cursor: move; }
  .frame.sel { outline: 2px solid var(--queued); outline-offset: 1px; z-index: 5; }
  .frame.cropping { z-index: 8; cursor: grab; }
  .frame.cropping .clip { outline: 2px solid var(--queued); }
  .frame.target { outline: 3px solid #5fcf8e; outline-offset: 1px; z-index: 5; }
  .words-frame { background: none; display: flex; align-items: var(--text-v, center); text-align: var(--text-align, center); font-family: var(--text-font, Georgia, serif); font-size: var(--text-size, 3.1cqw); line-height: var(--text-lh, 1.15); color: var(--text-colour, #2a2622); font-weight: var(--text-weight, 400); font-style: var(--text-style, normal); letter-spacing: var(--text-ls, normal); text-transform: var(--text-tt, none); cursor: move; }
  .words-frame.title { align-items: var(--title-v, center); text-align: var(--title-align, center); font-family: var(--title-font, Georgia, serif); font-size: var(--title-size, 3.1cqw); line-height: var(--title-lh, 1.15); color: var(--title-colour, #2a2622); font-weight: var(--title-weight, 400); font-style: var(--title-style, normal); letter-spacing: var(--title-ls, normal); text-transform: var(--title-tt, none); }
  .words-frame.empty { border: 1px dashed #9e978c; color: #7d766c; font: 1.2cqw "Segoe UI", sans-serif; }
  .words-frame .text { flex: 1; min-width: 0; white-space: pre-wrap; overflow-wrap: anywhere; overflow: hidden; max-height: 100%; outline: none; }
  .words-frame .text[contenteditable] { cursor: text; background: #4fa3e02a; box-shadow: 0 0 0 1px var(--queued); min-width: 2em; }
  .handle { position: absolute; width: 12px; height: 12px; margin: -6px 0 0 -6px; background: #fff; border: 2px solid var(--queued); border-radius: 2px; z-index: 9; cursor: nwse-resize; }
  /* A text's, outside its box: a low one keeps its words in sight. */
  :is(.words-frame, .capf) > .handle[data-handle="nw"] { translate: -6px -6px; }
  :is(.words-frame, .capf) > .handle[data-handle="ne"] { translate: 6px -6px; }
  :is(.words-frame, .capf) > .handle[data-handle="sw"] { translate: -6px 6px; }
  :is(.words-frame, .capf) > .handle[data-handle="se"] { translate: 6px 6px; }
  .handle[data-handle="ne"], .handle[data-handle="sw"], .handle[data-corner="ne"], .handle[data-corner="sw"] { cursor: nesw-resize; }
  .num { position: absolute; left: 0.7cqw; top: 0.7cqw; z-index: 3; background: #fff; color: #222; border-radius: 50%; width: 2.1cqw; height: 2.1cqw; min-width: 16px; min-height: 16px; display: grid; place-items: center; font: 700 max(10px, 1.05cqw) "Segoe UI", sans-serif; font-style: normal; }
  .ppi { position: absolute; right: 4px; top: 4px; z-index: 3; font: 600 11px/1 "Segoe UI", sans-serif; background: #ffc46bee; color: #221; padding: 3px 5px; border-radius: 3px; font-style: normal; }
  .ppi.bad { background: #ff7b7bee; }
  .cutmark { position: absolute; left: 4px; bottom: 4px; z-index: 3; font: 600 11px/1 "Segoe UI", sans-serif; background: #ffc46bee; color: #221; padding: 3px 5px; border-radius: 3px; font-style: normal; }
  .count { position: absolute; right: 4px; bottom: 4px; z-index: 3; font: 600 11px/1 "Segoe UI", sans-serif; background: #000b; color: #fff; padding: 3px 6px; border-radius: 10px; font-style: normal; }
  .capf { position: absolute; z-index: 6; font-family: var(--caption-font, Georgia, serif); font-size: var(--caption-size, 1.2cqw); line-height: var(--caption-lh, 1.3); color: var(--caption-colour, #3a352f); text-align: var(--caption-align, start); font-weight: var(--caption-weight, 400); font-style: var(--caption-style, normal); letter-spacing: var(--caption-ls, normal); text-transform: var(--caption-tt, none); display: flex; gap: 0.6cqw; align-items: baseline; padding: 0.3cqw; border: 1px dashed #0000; border-radius: 2px; }
  .capf.onphoto { background: var(--caption-back, #fffc); }
  .capf:not(.onphoto) { background: var(--caption-back, none); }
  .capf:global(.edge), .words-frame.edge { outline: 1.5px dashed #e8932a; outline-offset: -1px; }
  .cut { color: #f0a040; }
  .capf:global(.over) { border-color: #ff7b7b; box-shadow: inset 0 -3px 0 #ff7b7b; }
  .capf:hover, .capf.sel { border-color: #6ea8ffaa; }
  .capf .num { position: static; flex: none; background: #2a2622; color: #fff; width: 1.9cqw; height: 1.9cqw; font-size: max(9px, 1cqw); }
  .grip { cursor: grab; color: #8a8378; font: 14px/1 "Segoe UI", sans-serif; touch-action: none; padding: 0 2px; }
  .capf .words { flex: 1; min-width: 1em; outline: none; cursor: text; border-radius: 2px; padding: 0 1px; white-space: pre-wrap; overflow-wrap: anywhere; }
  .capf .words:focus { background: #4fa3e02a; box-shadow: 0 0 0 1px var(--queued); }
  .capf .words:empty::before { content: attr(data-ph); color: #9b948a; font-style: italic; }
  .capf .words.own::after { content: " ●"; color: #d9902a; font-size: 0.8em; }
  .guide { position: absolute; background: #ff4fa3; z-index: 10; pointer-events: none; }
  .guide.gap { outline: 2px solid #ff4fa366; }
  .hidden { opacity: 0.35; background-image: repeating-linear-gradient(135deg, #0000 0 6px, #6b655c22 6px 8px) !important; }
  /* On top of the box, not in it: a small text keeps its words to click. */
  .eye { position: absolute; right: 10px; bottom: 100%; z-index: 8; opacity: 0; pointer-events: none; padding: 0 4px; font: 11px/1.4 "Segoe UI", sans-serif; background: #fffd; color: #2a2622; border: 1px solid #9e978c; border-radius: 3px; cursor: pointer; }
  .words-frame:hover > .eye, .capf:hover > .eye, .eye:focus-visible { opacity: 1; pointer-events: auto; }
  .foot { position: absolute; top: calc(100% + 3px); width: 4%; min-width: 26px; height: 17px; padding: 0; opacity: 0.45; background: none; color: #d8d2c8; border: 1px solid #5a554e; border-radius: 3px; font: 10px/1 "Segoe UI", sans-serif; cursor: pointer; }
  .foot:hover, .foot:focus-visible { opacity: 1; }
  .folio.off { opacity: 0.35; }
  .folio.top { bottom: auto; top: 2.6%; }
  .folio { position: absolute; bottom: 2.6%; width: 44.4%; font-family: var(--folio-font, Georgia, serif); font-size: var(--folio-size, 1.05cqw); line-height: var(--folio-lh, 1.2); color: var(--folio-colour, #6b655c); font-weight: var(--folio-weight, 400); font-style: var(--folio-style, normal); letter-spacing: var(--folio-ls, normal); text-transform: var(--folio-tt, none); pointer-events: none; }

  .templates { flex: none; border-top: 1px solid var(--line); border-bottom: 0; overflow-x: auto; overflow-y: hidden; flex-wrap: nowrap; }
  .templates > * { flex: none; }
  .seg { display: inline-flex; gap: 2px; }
  .tp { flex: none; display: flex; flex-direction: column; align-items: center; gap: 2px; padding: 3px 5px; border: 1px solid var(--line); border-radius: 4px; font-size: 11px; color: var(--muted); min-width: 52px; }
  .tp.on { border-color: var(--queued); color: var(--text); }
  .tp:disabled { opacity: 0.4; cursor: default; }
  .tp:hover:not(:disabled) { background: var(--hover); }

  .strip { flex: none; overflow-x: auto; overflow-y: hidden; border-top: 1px solid var(--line); background: var(--panel); height: 134px; }
  .strip.compact { height: 108px; }
  .run { position: relative; height: 100%; }
  .mini { position: absolute; top: 6px; width: var(--mini-width); display: flex; flex-direction: column; gap: 3px; padding: 4px; border: 2px solid transparent; border-radius: 5px; }
  .mini.on { border-color: var(--queued); }
  .mini:hover { background: var(--hover); }
  .mini .page { position: relative; display: block; width: 100%; background: #efebe4; overflow: hidden; }
  .mini .cover { position: absolute; }
  .mf, .mt, .me { position: absolute; overflow: hidden; }
  .mf { background: #b9b2a6; }
  .mf img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .mt { background: linear-gradient(#0000 45%, #6b655c 45% 55%, #0000 55%); }
  .me { border: 1px dashed #9e978c; }
  .label { font-size: 11px; color: var(--muted); text-align: left; }
  .label .cut { float: right; background: #ffc46b; color: #221; border-radius: 3px; padding: 0 3px; font: 600 10px/14px "Segoe UI", sans-serif; }
  .badge { position: absolute; top: 7px; width: 17px; height: 17px; border-radius: 50%; display: grid; place-items: center; font: 700 11px "Segoe UI", sans-serif; font-style: normal; }
  .badge.pin { right: 7px; background: var(--queued); color: #0b1220; }
  .badge.pin svg { width: 11px; height: 11px; fill: none; stroke: currentColor; stroke-width: 2; }
  .badge.review { left: 7px; background: #ffc46b; color: #221; }
  .badge.picked { left: 50%; translate: -50% 0; background: var(--queued); color: #0b1220; }
  .pickedpage { position: absolute; top: 0; bottom: 0; width: 50%; outline: 3px solid var(--queued); outline-offset: -3px; background: #7fb6ff1a; pointer-events: none; z-index: 5; }
  .clear { padding: 0 7px; }

  .format { position: absolute; right: 10px; top: 40px; z-index: 40; background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 12px; width: min(440px, calc(100% - 20px)); box-shadow: 0 20px 40px #000a; }
  .presets { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 8px; }
  .fields { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; margin: 12px 0; }
  .fields label { display: flex; flex-direction: column; gap: 3px; font-size: 12px; color: var(--muted); }
  .fields span { display: flex; gap: 6px; align-items: center; color: var(--text); }
  .fields input { width: 90px; padding: 3px 6px; background: var(--bg); border: 1px solid var(--line); border-radius: 4px; color: var(--text); }
  .format p { font-size: 12px; margin: 0 0 8px; }
  .problem { color: var(--error); }
  .buttons { display: flex; gap: 6px; }
  .settings { width: min(560px, calc(100% - 20px)); }
  .set { display: grid; grid-template-columns: max-content 1fr; gap: 8px 12px; align-items: center; margin: 10px 0; font-size: 12px; }
</style>
