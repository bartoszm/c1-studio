<script lang="ts">
  // The Projects tab's sequence: chapters as blocks of tiles, or facing pairs (`P`). A
  // drop puts what is dragged beside the tile nearest the pointer; held still on a photo's
  // middle (or with Alt) it stacks onto it as alternates. While dragging only classes move
  // (no state, no call) and a timer waits for the hold: one edit is made on the drop.
  // Clicks, drags and menus are caught once on the board.
  import { untrack } from "svelte";
  import type { SvelteSet } from "svelte/reactivity";
  import * as api from "./lib/api";
  import type { PhotoState, ProjectDoc, ProjectOp, ProjectPhoto, Section, SlotId } from "./lib/api";
  import { inCentre, nearestGap, type Box } from "./lib/reorder";
  import { dropMarker, ghost } from "./lib/drag";
  import type { PickHow } from "./lib/selection";
  import { stateText } from "./lib/projects";
  import {
    BLANK, PLACEHOLDERS, edgeSpeed, endOf, newId, pagesOf, placeBeside, pos, slotName, spreads, stackable,
    type Dragged, type Page, type Placed, type Target,
  } from "./lib/storyboard";

  let {
    doc, flat, photo, nameOf, picked, focus, size, pairs, newSpreads, firstLeft, readOnly, cut, dragged,
    ondrag, onpick, onmenu, ondrop, onchoose, onunalternate, onunstack, onsection, onsectionmenu, onopen,
  }: {
    doc: ProjectDoc;
    flat: Placed[];
    /** What the library has of a photo, once read. */
    photo: (key: string) => ProjectPhoto | undefined;
    /** A photo's name: its file's now, or the one kept when it was added. */
    nameOf: (key: string) => string;
    picked: SvelteSet<SlotId>;
    focus: SlotId | null;
    /** The tiles' width, px. */
    size: number;
    pairs: boolean;
    /** In pairs, each chapter starts on a spread of its own. */
    newSpreads: boolean;
    /** In pairs, the first page is a left-hand one (else right, a blank before it). */
    firstLeft: boolean;
    readOnly: boolean;
    /** Slots cut, waiting to be pasted: shown faded. */
    cut: SlotId[];
    /** What is being dragged now, here or from the grid. */
    dragged: () => Dragged | null;
    ondrag: (what: Dragged | null) => void;
    onpick: (n: number, how?: PickHow) => void;
    onmenu: (id: SlotId, e: MouseEvent) => void;
    ondrop: (what: Dragged, to: Target) => void;
    onchoose: (id: SlotId, key: string) => void;
    onunalternate: (id: SlotId, key: string) => void;
    onunstack: (id: SlotId) => void;
    /** A change to the chapters: one edit. */
    onsection: (ops: ProjectOp[], label: string) => void;
    onsectionmenu: (section: Section, e: MouseEvent) => void;
    onopen: (id: SlotId) => void;
  } = $props();

  let board: HTMLElement;
  let byId = $derived(new Map(flat.map((p) => [p.slot.id, p])));
  let cutSet = $derived(new Set(cut));
  let chapterStarts = $derived(new Set(doc.sequence.sections.map((s) => s.slots[0]?.id).filter(Boolean)));
  /** In pairs, a drop past the last page goes to the end of the last chapter. */
  let last = $derived(doc.sequence.sections.at(-1));
  /** The photo slot whose alternates show in a strip under it. */
  let openAlt = $state<SlotId | null>(null);
  /** Tiles this small show no caption: the whole sequence fits on screen. */
  let tiny = $derived(size < 56);

  // Thumbnails are 450 px wide: tiles bigger than that (in device pixels) take the preview,
  // as the grid's do, once scrolling or resizing stops and only for the tiles on or near the
  // screen, laid over the thumbnail when it arrives. A tile that leaves goes back to its
  // thumbnail (the preview stays in the HTTP cache). Smaller tiles read nothing of this.
  let sharp = $state.raw<ReadonlySet<SlotId>>(new Set());
  // The window moved to a screen of another density.
  let dpr = $state(devicePixelRatio);
  $effect(() => {
    const q = matchMedia(`(resolution: ${dpr}dppx)`);
    const change = () => (dpr = devicePixelRatio);
    q.addEventListener("change", change);
    return () => q.removeEventListener("change", change);
  });
  let wantSharp = $derived(size * dpr > 560);
  /** Bumped when the board scrolls or changes size (the strip, the pool, the window). */
  let moved = $state(0);
  $effect(() => {
    const seen = new ResizeObserver(() => moved++);
    seen.observe(board);
    return () => seen.disconnect();
  });
  $effect(() => {
    if (!wantSharp) {
      if (untrack(() => sharp.size)) sharp = new Set();
      return;
    }
    void moved;
    void size;
    void flat;
    void pairs;
    const wait = setTimeout(() => {
      const r = board.getBoundingClientRect();
      const near = new Set<SlotId>();
      for (const t of board.querySelectorAll<HTMLElement>("[data-slot]")) {
        const b = t.getBoundingClientRect();
        if (b.bottom > r.top - r.height / 2 && b.top < r.bottom + r.height / 2) near.add(t.dataset.slot!);
      }
      const was = untrack(() => sharp);
      if (near.size !== was.size || [...near].some((id) => !was.has(id))) sharp = near;
    }, 300);
    return () => clearTimeout(wait);
  });

  const mark = dropMarker();

  const tileOf = (e: Event) => (e.target as Element | null)?.closest?.<HTMLElement>("[data-slot]") ?? null;

  /** Brings the slot `id` into view and gives it the keyboard focus. */
  export function reveal(id: SlotId) {
    const el = board?.querySelector<HTMLElement>(`[data-slot="${id}"]`);
    if (!el) return;
    el.scrollIntoView({ block: "nearest", inline: "nearest" });
    el.focus({ preventScroll: true });
  }

  /** The slot shown above or below `id` (`dir` -1 or 1): the nearest by x in the next row
   *  of tiles, whatever chapter it is in. */
  export function vertical(id: SlotId, dir: -1 | 1): SlotId | null {
    const tiles = [...board.querySelectorAll<HTMLElement>("[data-slot]")];
    const from = tiles.find((t) => t.dataset.slot === id)?.getBoundingClientRect();
    if (!from) return null;
    let best: [number, number, string] | null = null;
    for (const t of tiles) {
      const r = t.getBoundingClientRect();
      const dy = dir > 0 ? r.top - from.bottom : from.top - r.bottom;
      if (dy < -2) continue;
      const score: [number, number, string] = [Math.round(dy), Math.abs(r.left - from.left), t.dataset.slot!];
      if (!best || score[0] < best[0] || (score[0] === best[0] && score[1] < best[1])) best = score;
    }
    return best?.[2] ?? null;
  }

  function click(e: MouseEvent) {
    const target = e.target as Element;
    if (openAlt && !target.closest(".alts") && !target.closest(".count")) openAlt = null;
    if (target.closest("button, input, .alts")) return;
    const tile = tileOf(e);
    const p = tile && byId.get(tile.dataset.slot!);
    if (p) onpick(p.n, { add: e.ctrlKey || e.metaKey, range: e.shiftKey });
  }

  function start(e: DragEvent) {
    const tile = tileOf(e);
    if (!tile || readOnly || !e.dataTransfer) return e.preventDefault();
    const id = tile.dataset.slot!;
    const ids = picked.has(id) ? flat.filter((p) => picked.has(p.slot.id)).map((p) => p.slot.id) : [id];
    ondrag({ type: "slots", ids });
    openAlt = null;
    e.dataTransfer.setData("text/plain", `${ids.length} slots`);
    e.dataTransfer.effectAllowed = "move";
    const img = tile.querySelector<HTMLImageElement>(".box img");
    if (img) ghost(e.dataTransfer, img);
  }

  // Where a drag lands. Every drop inserts, beside the tile nearest the pointer in its row
  // (a pointer in a gap lands in that gap); it stacks onto a photo as an alternate only on
  // purpose: held still in the tile's narrow middle for a moment, or with Alt held.
  const ONTO_ZONE = 0.22;
  const DWELL_MS = 500;
  /** The tiles of a list (a chapter's, or the pairs'), less those dragged, with their boxes
   *  relative to the list: read once per drag, so tiles moved aside to show the gap do not
   *  move what the pointer is matched against. */
  let laid = new Map<Element, { tiles: HTMLElement[]; boxes: Box[] }>();
  function layoutOf(list: Element, moving: readonly string[]) {
    let l = laid.get(list);
    if (!l) {
      const at = list.getBoundingClientRect();
      const tiles = [...list.querySelectorAll<HTMLElement>("[data-slot]")].filter((t) => !moving.includes(t.dataset.slot!));
      const boxes = tiles.map((t) => {
        const r = t.getBoundingClientRect();
        return { left: r.left - at.left, top: r.top - at.top, right: r.right - at.left, bottom: r.bottom - at.top };
      });
      laid.set(list, (l = { tiles, boxes }));
    }
    return l;
  }
  /** The pointer held still over a tile's middle: after `DWELL_MS` a drop there stacks. A
   *  timer, so nothing is done on each dragover while it waits. */
  let dwell: { tile: HTMLElement; x: number; y: number; ready: boolean; timer: ReturnType<typeof setTimeout> } | null = null;
  function dwelt(tile: HTMLElement, e: DragEvent): boolean {
    if (dwell && dwell.tile === tile && Math.hypot(e.clientX - dwell.x, e.clientY - dwell.y) <= 6) return dwell.ready;
    stopDwell();
    const d: NonNullable<typeof dwell> = { tile, x: e.clientX, y: e.clientY, ready: false, timer: setTimeout(() => {
      d.ready = true;
      if (dwell === d) mark.set(tile, "drop-onto");
    }, DWELL_MS) };
    dwell = d;
    return false;
  }
  function stopDwell() {
    if (dwell) clearTimeout(dwell.timer);
    dwell = null;
  }
  /** The drag is over or gone: no mark, no timer, the layout read again next time. */
  function settle() {
    mark.set(null);
    stopDwell();
    laid = new Map();
  }

  function over(e: DragEvent) {
    const what = dragged();
    if (!what || readOnly) return;
    const r = board.getBoundingClientRect();
    const v = edgeSpeed(e.clientY, r.top, r.bottom);
    if (v) board.scrollTop += v;
    const list = (e.target as Element).closest?.(".tiles, .spreads");
    if (!list) {
      stopDwell();
      return mark.set(null);
    }
    const { tiles, boxes } = layoutOf(list, what.type === "slots" ? what.ids : []);
    const at = list.getBoundingClientRect();
    const [x, y] = [e.clientX - at.left, e.clientY - at.top];
    const near = nearestGap(boxes, x, y);
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = what.type === "slots" ? "move" : "copy";
    // A blank page in pairs stands for the page it faces: the one before the first page is
    // the start of the sequence (before that page), one left so that a chapter starts on a
    // new spread is the end of the chapter before (after the page it faces).
    const blank = (e.target as Element).closest?.<HTMLElement>(".filler");
    const facing = blank?.closest(".spread")?.querySelector<HTMLElement>("[data-slot]");
    if (blank && facing) {
      stopDwell();
      return mark.set(tiles.includes(facing) ? facing : null, blank.dataset.lead ? "drop-before" : "drop-after");
    }
    if (!near) {
      // An empty chapter, or one whose every tile is being dragged.
      stopDwell();
      return mark.set(list.querySelector(":scope > [data-end]"), "drop-end");
    }
    const tile = tiles[near.i];
    // The tile whose middle the pointer is on: the one the gap is before, or (on the right
    // half of a middle) the one before that.
    const mid = inCentre(boxes[near.i], x, y, ONTO_ZONE) ? near.i : near.side === "before" && near.i > 0 && inCentre(boxes[near.i - 1], x, y, ONTO_ZONE) ? near.i - 1 : -1;
    const under = mid < 0 ? null : tiles[mid];
    const middle = !!under && byId.get(under.dataset.slot!)?.slot.kind.type === "photo" && stackable(what, byId);
    if (middle && under && (e.altKey || dwelt(under, e))) return mark.set(under, "drop-onto");
    if (!middle) stopDwell();
    // The bar in the gap, and the tiles either side of it moved apart.
    const k = near.side === "before" ? near.i - 1 : near.i + 1;
    const beside = tiles[k] && Math.abs(boxes[k].top - boxes[near.i].top) < 2 ? tiles[k] : null;
    mark.set(tile, `drop-${near.side}`, ...(beside ? [[beside, near.side === "before" ? "nudge-left" : "nudge-right"] as [Element, string]] : []));
  }

  function drop(e: DragEvent) {
    const what = dragged();
    const at = mark.get();
    settle();
    ondrag(null);
    if (!what || !at) return;
    e.preventDefault();
    const [el, cls] = at as [HTMLElement, string];
    const p = el.dataset.slot ? byId.get(el.dataset.slot) : undefined;
    if (p) ondrop(what, cls === "drop-onto" ? { onto: p.slot.id } : placeBeside(p, cls === "drop-after" ? "after" : "before"));
    else if (el.dataset.end) {
      const section = doc.sequence.sections.find((s) => s.id === el.dataset.end);
      if (section) ondrop(what, endOf(section, what.type === "slots" ? what.ids : []));
    }
  }

  function leave(e: DragEvent) {
    // Out of the board, not from one of its tiles to the next (where the browser may not
    // say where the pointer went).
    const r = board.getBoundingClientRect();
    const out = e.clientX <= r.left || e.clientX >= r.right || e.clientY <= r.top || e.clientY >= r.bottom;
    if (out && !board.contains(e.relatedTarget as Node | null)) settle();
  }

  function context(e: MouseEvent) {
    const tile = tileOf(e);
    if (!tile) return;
    e.preventDefault();
    onmenu(tile.dataset.slot!, e);
  }

  function rename(section: Section, title: string) {
    if (title !== section.title) onsection([{ op: "rename_section", id: section.id, title }], "Rename a chapter");
  }
  function note(section: Section, text: string) {
    if (text !== section.note) onsection([{ op: "note_section", id: section.id, note: text }], "Note on a chapter");
  }
  function addChapter() {
    const last = doc.sequence.sections.at(-1);
    onsection([{ op: "add_section", id: newId(), title: "New chapter", after: last?.id ?? null }], "New chapter");
  }
  const stateClass = (s: PhotoState | undefined) => (s && s !== "Ok" ? `state ${s.toLowerCase()}` : "");
</script>

{#snippet tile(p: Placed)}
  {@const slot = p.slot}
  {@const k = slot.kind}
  {@const shown = k.type === "photo" ? photo(k.chosen) : undefined}
  {@const name = slotName(slot, nameOf)}
  {@const st = k.type === "photo" ? stateText(shown?.state) : null}
  <div
    class="tile {k.type} {stateClass(shown?.state)}"
    class:picked={picked.has(slot.id)}
    class:focus={focus === slot.id}
    class:cut={cutSet.has(slot.id)}
    class:open={openAlt === slot.id}
    data-slot={slot.id}
    role="option"
    aria-selected={picked.has(slot.id)}
    aria-label="{pos(p.n)}. {name}{st ? ` (${st})` : ''}"
    tabindex={focus === slot.id || (focus === null && p.n === 0) ? 0 : -1}
    draggable={!readOnly}
    title={st ? `${name}: ${st}` : name}
  >
    <div class="box">
      {#if k.type === "photo"}
        {#if shown?.row != null}
          <img src={api.thumbUrl(shown.row)} alt="" loading="lazy" decoding="async" draggable="false" />
          {#if wantSharp && sharp.has(slot.id)}
            <!-- Another photo chosen: a new image, not yet ready, not the last one's preview. -->
            {#key shown.row}
              <img class="sharp" src={api.previewUrl(shown.row)} alt="" decoding="async" draggable="false" onload={(e) => e.currentTarget.classList.add("ready")} />
            {/key}
          {/if}
        {:else}
          <span class="gone">{name}</span>
        {/if}
        {#if st}<span class="badge">{shown?.state}</span>{/if}
        {#if k.stack.length > 1}
          <button
            class="count"
            aria-label="Alternates: {k.stack.indexOf(k.chosen) + 1} of {k.stack.length}"
            aria-expanded={openAlt === slot.id}
            title="Show the alternates ([ and ] switch)"
            onclick={() => (openAlt = openAlt === slot.id ? null : slot.id)}
          >{k.stack.indexOf(k.chosen) + 1}/{k.stack.length}</button>
        {/if}
      {:else if k.type === "placeholder"}
        <span class="hold">{k.kind === "unknown" ? "?" : PLACEHOLDERS[k.kind]}{#if k.label}<small>{k.label}</small>{/if}</span>
      {:else if k.type === "text"}
        <span class="words">{k.text || "Text"}</span>
      {:else}
        <span class="hold">?</span>
      {/if}
    </div>
    {#if !tiny}<div class="cap"><em>{pos(p.n)}</em>{name}</div>{/if}
    {#if openAlt === slot.id && k.type === "photo"}
      <div class="alts" role="listbox" aria-label="Alternates of {pos(p.n)}">
        {#each k.stack as key (key)}
          {@const ph = photo(key)}
          <div class="alt" class:on={key === k.chosen}>
            <button role="option" aria-selected={key === k.chosen} aria-label="Show {nameOf(key)}" title={nameOf(key)} disabled={readOnly} onclick={() => onchoose(slot.id, key)}>
              {#if ph?.row != null}<img src={api.thumbUrl(ph.row)} alt="" decoding="async" draggable="false" />{:else}<span class="gone">{nameOf(key)}</span>{/if}
            </button>
            {#if key !== k.chosen && !readOnly}
              <button class="drop-alt" aria-label="Take {nameOf(key)} out of this slot" title="Take it out of this slot (it stays in the pool)" onclick={() => onunalternate(slot.id, key)}>×</button>
            {/if}
          </div>
        {/each}
        {#if !readOnly}<button class="unstack" onclick={() => { openAlt = null; onunstack(slot.id); }}>Unstack</button>{/if}
      </div>
    {/if}
  </div>
{/snippet}
{#snippet pageOf(page: Page<Placed>, lead: boolean)}
  <div class="page">
    {#if page === BLANK}
      <!-- Left blank: before a first page on the right, or so that the next chapter starts on
           a spread of its own. -->
      {#if lead}
        <span class="filler" data-lead="1" title="Blank: the first page is on the right, as a book opens">blank</span>
      {:else}
        <span class="filler" title="Blank page: the next chapter starts on a new spread">blank</span>
      {/if}
    {:else if page}
      {#if chapterStarts.has(page.slot.id)}<span class="chap">{page.section.title || `Chapter ${page.s + 1}`}</span>{/if}
      {@render tile(page)}
    {:else}
      <span class="blank">—</span>
    {/if}
  </div>
{/snippet}
<!-- The keys are the tab's (ProjectsPane), on the focused tile. -->
<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="board"
  class:tiny
  bind:this={board}
  style:--ts="{size}px"
  role="listbox"
  aria-multiselectable="true"
  aria-label="Sequence"
  tabindex="-1"
  onclick={click}
  ondblclick={(e) => { const t = tileOf(e); if (t && !(e.target as Element).closest("button, .alts")) onopen(t.dataset.slot!); }}
  oncontextmenu={context}
  ondragstart={start}
  ondragover={over}
  ondragleave={leave}
  ondrop={drop}
  ondragend={() => { settle(); ondrag(null); }}
  onscroll={() => moved++}
>
  {#if pairs}
    <div class="spreads">
      {#each spreads(flat, { chapterOf: newSpreads ? (p) => p.s : undefined, firstLeft }) as [left, right], k}
        <div class="spread" role="group" aria-label={pagesOf(k, right !== null, firstLeft)}>
          <div class="pages">
            {@render pageOf(left, k === 0 && !firstLeft)}
            {@render pageOf(right, false)}
          </div>
          <div class="folio">{pagesOf(k, right !== null, firstLeft)}</div>
        </div>
      {/each}
      {#if last}<div class="end" data-end={last.id}>{flat.length ? "" : "Drop photos here"}</div>{/if}
    </div>
  {:else}
    {#each doc.sequence.sections as section, s (section.id)}
      <section class="chapter" aria-label={section.title || `Chapter ${s + 1}`}>
        <div class="chapter-head">
          <input
            class="title"
            value={section.title}
            placeholder="Chapter {s + 1}"
            aria-label="Title of chapter {s + 1}"
            disabled={readOnly}
            onchange={(e) => rename(section, e.currentTarget.value)}
            onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()}
          />
          <span class="count-of">{section.slots.length} slot{section.slots.length === 1 ? "" : "s"}</span>
          <input
            class="note"
            value={section.note}
            placeholder="Note"
            aria-label="Note on chapter {s + 1}"
            disabled={readOnly}
            onchange={(e) => note(section, e.currentTarget.value)}
            onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()}
          />
          <button class="more" aria-label="Chapter menu" title="Move, split or delete the chapter" onclick={(e) => onsectionmenu(section, e)}>⋯</button>
        </div>
        <div class="tiles">
          {#each section.slots as slot (slot.id)}
            {@const p = byId.get(slot.id)}
            {#if p}{@render tile(p)}{/if}
          {/each}
          <div class="end" data-end={section.id}>{section.slots.length ? "" : "Drop photos here"}</div>
        </div>
      </section>
    {/each}
    {#if !readOnly}<button class="add-chapter" onclick={addChapter}>+ New chapter</button>{/if}
  {/if}
</div>

<style>
  .board { flex: 1 1 auto; min-width: 0; overflow: auto; padding: 8px 12px 24px; outline: none; }
  /* Off screen, a chapter is laid out only roughly: a long sequence opens fast. */
  .chapter { margin-bottom: 14px; content-visibility: auto; contain-intrinsic-size: auto 400px; }
  .chapter-head { display: flex; align-items: center; gap: 8px; margin-bottom: 4px; }
  .chapter-head input { font: inherit; color: inherit; background: none; border: 1px solid transparent; border-radius: 3px; padding: 2px 6px; }
  .chapter-head input:hover:not(:disabled), .chapter-head input:focus { border-color: var(--line); background: var(--panel); outline: none; }
  .chapter-head .title { font-weight: 600; font-size: 14px; width: min(280px, 40%); }
  .chapter-head .note { flex: 1; min-width: 80px; color: var(--muted); }
  .count-of { color: var(--muted); font-size: 12px; white-space: nowrap; }
  .more { padding: 0 8px; color: var(--muted); border-radius: 3px; }
  .more:hover { background: var(--hover); color: var(--text); }
  .tiles { display: grid; grid-template-columns: repeat(auto-fill, var(--ts)); gap: 8px; padding: 2px; }
  .tile { position: relative; width: var(--ts); border-radius: 4px; padding: 3px; background: var(--panel); border: 1px solid transparent; cursor: grab; user-select: none; outline: none;
    /* Tiles off screen are not laid out or painted: a long chapter costs what is shown. */
    content-visibility: auto; contain-intrinsic-size: auto var(--ts) auto calc(var(--ts) + 22px); }
  .tile:focus-visible, .tile.focus { border-color: var(--queued); }
  .tile:focus-visible { box-shadow: 0 0 0 2px var(--queued); }
  .tile.picked { background: #2b3a4d; }
  .tile.cut { opacity: 0.45; border-style: dashed; border-color: var(--muted); }
  .box { position: relative; height: calc(var(--ts) - 8px); display: flex; align-items: center; justify-content: center; overflow: hidden; }
  /* The thumbnail scaled to the tile, bigger than it too; the preview over it, faded in once
     it has arrived. */
  .box img { width: 100%; height: 100%; object-fit: contain; }
  .box img.sharp { position: absolute; inset: 0; opacity: 0; transition: opacity 0.15s; }
  .box img.sharp:global(.ready) { opacity: 1; }
  .tiny .tile { padding: 1px; }
  .tiny .box { height: calc(var(--ts) - 4px); }
  .gone { padding: 4px; font-size: 11px; color: var(--muted); text-align: center; overflow-wrap: anywhere; }
  .hold { display: flex; flex-direction: column; align-items: center; gap: 2px; width: 100%; height: 100%; justify-content: center; border: 1px dashed #555; border-radius: 3px; color: var(--muted); font-size: 12px; text-align: center; }
  .hold small { font-size: 11px; color: var(--text); overflow-wrap: anywhere; }
  .words { padding: 6px; font-size: 12px; line-height: 1.3; overflow: hidden; white-space: pre-wrap; overflow-wrap: anywhere; color: var(--text); background: #2a2a2a; width: 100%; height: 100%; }
  .cap { padding-top: 2px; font-size: 11px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .cap em { font-style: normal; color: var(--text); font-weight: 600; margin-right: 4px; font-variant-numeric: tabular-nums; }
  .count { position: absolute; top: 3px; left: 3px; min-height: 20px; padding: 0 6px; font-size: 11px; font-weight: 600; color: #fff; background: rgb(0 0 0 / 75%); border: 1px solid rgb(255 255 255 / 30%); border-radius: 10px; }
  .count:hover, .count[aria-expanded="true"] { background: var(--queued); }
  .badge { position: absolute; right: 3px; bottom: 3px; padding: 0 4px; font-size: 10px; border-radius: 3px; background: rgb(0 0 0 / 75%); color: #f0c674; }
  .state img { opacity: 0.45; }
  .state.missing .box { outline: 1px dashed var(--error); outline-offset: -1px; }
  /* A tile that draws outside itself (the alternates strip, the bar of a drop beside it)
     is laid out and painted as usual: off-screen skipping would clip it. */
  .tile.open, .tile:global(.drop-before), .tile:global(.drop-after) { content-visibility: visible; }
  .tile.open { z-index: 12; }
  /* Where a drop lands. Beside a tile (insert, the default): a thick bar in the gap, the
     tiles either side moved apart. Onto it (an alternate, held or with Alt): the tile dims
     under a label, no bar. The chapter's end: its cell outlined. */
  .tile { transition: transform 80ms ease-out; }
  .tile:global(.drop-before) { transform: translateX(5px); }
  .tile:global(.drop-after), .tile:global(.nudge-left) { transform: translateX(-5px); }
  .tile:global(.nudge-right) { transform: translateX(5px); }
  .tile:global(.drop-before)::before, .tile:global(.drop-after)::after {
    content: ""; position: absolute; top: -4px; bottom: -4px; width: 5px; border-radius: 3px; z-index: 3;
    background: var(--queued); box-shadow: 0 0 0 1px rgb(0 0 0 / 60%);
  }
  .tile:global(.drop-before)::before { left: -12px; }
  .tile:global(.drop-after)::after { right: -12px; }
  .tile:global(.drop-onto) .box img { opacity: 0.35; }
  .tile:global(.drop-onto) .box::after {
    content: "⧉ + Alternate"; position: absolute; inset: 0; display: grid; place-items: center; z-index: 3;
    background: rgb(0 0 0 / 45%); color: #fff; font-size: 12px; font-weight: 600; border: 2px dashed var(--queued); border-radius: 3px;
  }
  .end { min-height: 32px; border: 1px dashed transparent; border-radius: 4px; display: grid; place-items: center; color: var(--muted); font-size: 11px; }
  .end:global(.drop-end) { border-color: var(--queued); }
  .alts { position: absolute; z-index: 12; top: calc(100% + 4px); left: 0; display: flex; align-items: center; gap: 6px; padding: 6px; background: var(--panel); border: 1px solid var(--line); border-radius: 6px; box-shadow: 0 10px 30px rgb(0 0 0 / 60%); cursor: default; }
  .alt { position: relative; }
  .alt > button[role="option"] { width: 76px; height: 76px; display: flex; align-items: center; justify-content: center; padding: 2px; border: 2px solid transparent; border-radius: 4px; }
  .alt.on > button[role="option"] { border-color: var(--queued); }
  .alt img { max-width: 100%; max-height: 100%; }
  .drop-alt { position: absolute; top: -6px; right: -6px; width: 18px; height: 18px; line-height: 16px; border-radius: 50%; background: #444; font-size: 12px; }
  .drop-alt:hover { background: var(--error); }
  .unstack { padding: 2px 8px; border: 1px solid var(--line); border-radius: 4px; white-space: nowrap; }
  .unstack:hover { background: var(--hover); }
  .add-chapter { padding: 4px 10px; border: 1px dashed var(--line); border-radius: 4px; color: var(--muted); }
  .add-chapter:hover { color: var(--text); background: var(--hover); }
  .spreads { display: grid; grid-template-columns: repeat(auto-fill, calc(var(--ts) * 2 + 40px)); gap: 14px; }
  .spread { background: #222; border: 1px solid var(--line); border-radius: 4px; padding: 8px; }
  .pages { position: relative; display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
  .pages::after { content: ""; position: absolute; left: 50%; top: 0; bottom: 0; border-left: 1px dashed #4a4a4a; }
  .page { display: flex; flex-direction: column; justify-content: flex-end; align-items: center; min-height: 48px; }
  .chap { align-self: stretch; font-size: 10px; font-weight: 600; color: var(--queued); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .blank { color: #555; margin: auto; }
  .filler { width: var(--ts); height: var(--ts); box-sizing: border-box; display: grid; place-items: center; border: 1px dashed #3d3d3d; border-radius: 4px; color: #4a4a4a; font-size: 10px; }
  .folio { margin-top: 4px; font-size: 11px; text-align: center; color: var(--muted); }
</style>
