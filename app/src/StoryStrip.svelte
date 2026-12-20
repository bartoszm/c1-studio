<script lang="ts">
  // The book tab's story strip, docked under the spreads: the story's slots in this book's
  // order, one row of small tiles chapter by chapter, with what the book does of its own
  // marked on them: ↔ a slot it puts elsewhere, a slot it leaves out struck through, its own
  // pages and breaks as small markers between the tiles (a click shows the page), a missing
  // photo dashed (a pool photo dropped on it fills it). The selector targets the shared Story or just this layout.
  // Alt always requests a local move. The words beside the pointer say
  // which. While dragging only classes move (no state, no call): one change on the drop.
  import { tick } from "svelte";
  import { MediaQuery, type SvelteSet } from "svelte/reactivity";
  import type { EditionLayout, InsertId, ProjectDoc, ProjectPhoto, SlotId } from "./lib/api";
  import { dropHint, dropMarker, ghost } from "./lib/drag";
  import { inCentre, nearestGap, type Box } from "./lib/reorder";
  import type { PickHow } from "./lib/selection";
  import { edgeSpeed, flatten, isMissing, pos, slotName, type Dragged } from "./lib/storyboard";
  import { insertGlyph, insertText, marksOf, stripDrop, stripGroups, type StripDrop, type StripTarget } from "./lib/strip";
  import SlotThumb from "./SlotThumb.svelte";

  let {
    walls, localOrder, onlocal, doc, layout, photo, nameOf, picked, focus, readOnly, dragged, ondrag, onpick, ondrop, onmenu, oninsert, oninsertmenu, onopen,
  }: {
    /** The story: the version's sequence. */
    walls: boolean;
    localOrder: boolean;
    onlocal: (local: boolean) => void;
    doc: ProjectDoc;
    /** The book laid out: its order of the story's slots and its changes. */
    layout: EditionLayout;
    photo: (key: string) => ProjectPhoto | undefined;
    nameOf: (key: string) => string;
    picked: SvelteSet<SlotId>;
    focus: SlotId | null;
    readOnly: boolean;
    /** What is being dragged now, here, from the pool or the grid. */
    dragged: () => Dragged | null;
    ondrag: (what: Dragged | null) => void;
    /** A tile clicked: picked (Ctrl adds, Shift a range), in the strip's order. */
    onpick: (id: SlotId, how: PickHow) => void;
    ondrop: (drop: StripDrop) => void;
    onmenu: (id: SlotId, e: MouseEvent) => void;
    /** A marker of the book's own page or break clicked: the page shown. */
    oninsert: (id: InsertId) => void;
    oninsertmenu: (id: InsertId, e: MouseEvent) => void;
    onopen: (id: SlotId) => void;
  } = $props();

  let row = $state<HTMLElement>();
  let flat = $derived(flatten(doc));
  let byId = $derived(new Map(flat.map((p) => [p.slot.id, p])));
  let edition = $derived(walls ? "this exhibition" : "this book");
  const compact = new MediaQuery("(max-height: 800px)");
  let foldChoice = $state<boolean>();
  let folded = $derived(foldChoice ?? compact.current);
  let groups = $derived(stripGroups(doc, layout.order));
  let marks = $derived(marksOf(layout.view.doc, layout.changes));
  let photos = $derived(flat.filter((p) => p.slot.kind.type === "photo").length);
  /** A slot by its place in the story, for the hint and the tile's title. */
  const label = (id: SlotId) => {
    const p = byId.get(id);
    return p ? `${pos(p.n)} “${slotName(p.slot, nameOf)}”` : "a slot";
  };

  const tileOf = (e: Event) => (e.target as Element | null)?.closest?.<HTMLElement>("[data-slot]") ?? null;

  /** A request to find an unplaced print also opens a folded navigator. */
  export async function showTile(id: SlotId) {
    foldChoice = false;
    await tick();
    reveal(id);
  }

  /** Brings the tile of `id` into view and gives it the keyboard focus. */
  export function reveal(id: SlotId, focusIt = true) {
    const el = row?.querySelector<HTMLElement>(`[data-slot="${id}"]`);
    if (!el || !row) return;
    // Across the strip only: the tab around it is not scrolled (a click on a spread, which
    // picks the tile, must not move the spread under the pointer).
    const r = row.getBoundingClientRect();
    const t = el.getBoundingClientRect();
    if (t.left < r.left) row.scrollLeft -= r.left - t.left + 12;
    else if (t.right > r.right) row.scrollLeft += t.right - r.right + 12;
    if (focusIt) el.focus({ preventScroll: true });
  }

  function click(e: MouseEvent) {
    const mark = (e.target as Element).closest<HTMLElement>("[data-insert]");
    if (mark) return oninsert(mark.dataset.insert!);
    const tile = tileOf(e);
    if (tile) onpick(tile.dataset.slot!, { add: e.ctrlKey || e.metaKey, range: e.shiftKey });
  }

  function context(e: MouseEvent) {
    const mark = (e.target as Element).closest<HTMLElement>("[data-insert]");
    if (mark) {
      e.preventDefault();
      return oninsertmenu(mark.dataset.insert!, e);
    }
    const tile = tileOf(e);
    if (!tile) return;
    e.preventDefault();
    onmenu(tile.dataset.slot!, e);
  }

  function start(e: DragEvent) {
    const tile = tileOf(e);
    if (!tile || readOnly || !e.dataTransfer) return e.preventDefault();
    const id = tile.dataset.slot!;
    // A tile dragged that was not picked is picked alone: the keys after the drop act on it.
    if (!picked.has(id)) onpick(id, { add: false, range: false });
    const order = layout.order.map(([x]) => x);
    const ids = picked.has(id) ? order.filter((x) => picked.has(x)) : [id];
    ondrag({ type: "slots", ids });
    e.dataTransfer.setData("text/plain", `${ids.length} slots`);
    e.dataTransfer.effectAllowed = "move";
    const img = tile.querySelector<HTMLImageElement>(".box img");
    if (img) ghost(e.dataTransfer, img);
  }

  // Where a drag lands: beside the tile nearest the pointer in its chapter, at a chapter's
  // start (its label) or end, or onto a missing photo's middle (photos of the pool fill it).
  const mark = dropMarker();
  const hint = dropHint();
  /** The tiles of a chapter less those dragged, with their boxes relative to the chapter:
   *  read once per drag (see Storyboard). */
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
  /** The drop the pointer is at now, and what it was worked out for. */
  let pending: { key: string; drop: StripDrop | null } | null = null;
  function settle() {
    mark.set(null);
    hint.hide();
    laid = new Map();
    pending = null;
  }

  function over(e: DragEvent) {
    const what = dragged();
    if (!what || readOnly || !row) return;
    const r = row.getBoundingClientRect();
    const v = edgeSpeed(e.clientX, r.left, r.right);
    if (v) row.scrollLeft += v;
    const t = e.target as Element;
    let to: StripTarget | null = null;
    let at: [Element, string] | null = null;
    const head = t.closest?.<HTMLElement>("[data-start]");
    const list = t.closest?.<HTMLElement>(".tiles");
    if (head) {
      to = { at: "start", section: head.dataset.start! };
      at = [head, "drop-on"];
    } else if (list) {
      const { tiles, boxes } = layoutOf(list, what.type === "slots" ? what.ids : []);
      const lr = list.getBoundingClientRect();
      const [x, y] = [e.clientX - lr.left, e.clientY - lr.top];
      const near = nearestGap(boxes, x, y);
      const end = list.querySelector<HTMLElement>(":scope > [data-end]");
      if (!near) {
        to = { at: "end", section: list.dataset.section! };
        if (end) at = [end, "drop-end"];
      } else {
        const tile = tiles[near.i];
        const id = tile.dataset.slot!;
        const slot = byId.get(id)?.slot;
        if (what.type === "photos" && isMissing(slot) && inCentre(boxes[near.i], x, y, 0.7)) {
          to = { at: "onto", id };
          at = [tile, "drop-onto"];
        } else if (near.side === "after" && near.i === tiles.length - 1 && end && x > boxes[near.i].right + 4) {
          to = { at: "end", section: list.dataset.section! };
          at = [end, "drop-end"];
        } else {
          to = { at: "tile", id, side: near.side };
          at = [tile, `drop-${near.side}`];
        }
      }
    }
    if (!to) {
      mark.set(null);
      hint.hide();
      pending = null;
      return;
    }
    const local = e.altKey || localOrder;
    const key = `${JSON.stringify(to)}|${local}`;
    if (pending?.key !== key) pending = { key, drop: stripDrop(doc, layout.order, what, to, local, label, walls) };
    const drop = pending.drop;
    if (!drop || !at) {
      mark.set(null);
      hint.hide();
      return;
    }
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = what.type === "slots" ? "move" : "copy";
    mark.set(at[0], at[1], ...(drop.local ? [[at[0], "local"] as [Element, string]] : []));
    hint.show(drop.hint, e.clientX, e.clientY, drop.local);
  }

  function drop(e: DragEvent) {
    const done = pending?.drop ?? null;
    settle();
    ondrag(null);
    if (!done) return;
    e.preventDefault();
    ondrop(done);
  }

  function leave(e: DragEvent) {
    if (!row) return;
    const r = row.getBoundingClientRect();
    const out = e.clientX <= r.left || e.clientX >= r.right || e.clientY <= r.top || e.clientY >= r.bottom;
    if (out && !row.contains(e.relatedTarget as Node | null)) settle();
  }

  const chapterTitle = (title: string, s: number) => title.trim() || `Part ${s + 1}`;
</script>

<section class="story-strip" class:folded aria-label="Story order in {edition}">
  <div class="head">
    <button class="toggle fold" aria-expanded={!folded} onclick={() => (foldChoice = !folded)}>{folded ? "▸" : "▾"} Story order ({photos})</button>
    {#if !readOnly}
      <label>Reorder by dragging
        <select value={String(localOrder)} onchange={(e) => onlocal(e.currentTarget.value === "true")} aria-label="Reorder by dragging" title="Alt+drag always moves locally. Adding new photos changes the shared Story.">
          <option value="false">Shared Story</option>
          <option value="true">{walls ? "This exhibition" : "This book"} only</option>
        </select>
      </label>
      <span class="muted how">Ctrl+←/→ Shared Story · Ctrl+Shift+←/→ {edition} only</span>
    {/if}
    <span class="legend" aria-hidden="true">
      <span><i class="lg mv">↔</i>own order</span>
      <span><i class="lg out"></i>left out</span>
      {#if !walls}<span><i class="lg own"></i>book's own page</span>{/if}
      <span><i class="lg miss"></i>missing</span>
    </span>
  </div>
  <!-- The keys are the tab's (ProjectsPane), on the focused tile. -->
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div
    class="row"
    bind:this={row}
    role="listbox"
    aria-label="Story order in {edition}"
    aria-multiselectable="true"
    aria-orientation="horizontal"
    tabindex="-1"
    onclick={click}
    ondblclick={(e) => { const t = tileOf(e); if (t) onopen(t.dataset.slot!); }}
    oncontextmenu={context}
    ondragstart={start}
    ondragover={over}
    ondragleave={leave}
    ondrop={drop}
    ondragend={() => { settle(); ondrag(null); }}
  >
    {#each groups as g (g.section.id)}
      {@const title = chapterTitle(g.section.title, g.s)}
      <div class="group" role="group" aria-label={title}>
        <div class="label" class:untitled={!g.section.title.trim()} data-start={g.section.id} title="“{title}”: drop here for the start of this chapter">{title}</div>
        <div class="tiles" data-section={g.section.id}>
          {#each g.slots as id (id)}
            {@const p = byId.get(id)}
            {#if p}
              {#each marks.before.get(id) ?? [] as i (i.id)}
                <button class="imark" class:brk={i.kind === "break"} data-insert={i.id} tabindex="-1" title={insertText(i, label)} aria-label={insertText(i, label)}>{insertGlyph(i)}</button>
              {/each}
              {@const out = marks.out.has(id)}
              {@const mv = marks.moved.get(id)}
              {@const name = slotName(p.slot, nameOf)}
              {@const said = `${pos(p.n)}. ${name}${mv ? `, in its own order here (${mv.place} ${label(mv.anchor)})` : ""}${out ? `, left out of ${edition}` : ""}`}
              <div
                class="tile {p.slot.kind.type}"
                class:missing={isMissing(p.slot)}
                class:out
                class:mv={!!mv}
                class:picked={picked.has(id)}
                class:focus={focus === id}
                data-slot={id}
                role="option"
                aria-selected={picked.has(id)}
                aria-label={said}
                title={said}
                tabindex={focus === id || (focus === null && p.n === 0) ? 0 : -1}
                draggable={!readOnly}
              >
                <div class="box"><SlotThumb slot={p.slot} {photo} {nameOf} /></div>
                <span class="n">{pos(p.n)}</span>
                {#if mv}<i class="mk" aria-hidden="true">↔</i>{/if}
              </div>
              {#each marks.after.get(id) ?? [] as i (i.id)}
                <button class="imark" class:brk={i.kind === "break"} data-insert={i.id} tabindex="-1" title={insertText(i, label)} aria-label={insertText(i, label)}>{insertGlyph(i)}</button>
              {/each}
            {/if}
          {/each}
          <div class="end" data-end={g.section.id} aria-hidden="true"></div>
        </div>
      </div>
    {/each}
  </div>
</section>

<style>
  .story-strip { flex: none; border-top: 1px solid var(--line); background: var(--panel); display: flex; flex-direction: column; min-width: 0; }
  .head { display: flex; align-items: center; flex-wrap: nowrap; gap: 12px; padding: 2px 12px; font-size: 11px; white-space: nowrap; overflow: hidden; }
  .muted { color: var(--muted); }
  .how { margin-right: auto; }
  .folded .row, .folded .legend { display: none; }
  .fold { padding: 3px 6px; }
  select { font: inherit; color: var(--text); background: var(--bg); border: 1px solid var(--line); border-radius: 4px; padding: 3px; }
  .head { container-type: inline-size; }
  @container (max-width: 930px) { .legend { display: none; } }
  @container (max-width: 680px) { .how { display: none; } }
  .legend { display: inline-flex; gap: 10px; color: var(--muted); }
  .lg { display: inline-block; width: 12px; height: 10px; margin-right: 3px; vertical-align: -1px; border-radius: 2px; font-style: normal; font-size: 10px; line-height: 10px; text-align: center; }
  .lg.mv { color: #ffc46b; }
  .lg.out { background: linear-gradient(to top right, #0000 45%, #ff7b7b 45% 55%, #0000 55%), #3a3a3a; }
  .lg.own { border: 1px dashed #ffc46b; }
  .lg.miss { border: 1px dashed var(--muted); }
  .row { display: flex; align-items: stretch; gap: 10px; overflow-x: auto; overflow-y: hidden; padding: 2px 12px 6px; outline: none; }
  .group { flex: none; display: flex; flex-direction: column; gap: 3px; }
  .label { font-size: 11px; font-weight: 600; color: var(--queued); white-space: nowrap; max-width: 220px; overflow: hidden; text-overflow: ellipsis; padding: 1px 4px; border: 1px dashed transparent; border-radius: 3px; cursor: default; }
  .label.untitled { color: var(--muted); font-weight: 400; font-style: italic; }
  .label:global(.drop-on) { border-color: var(--queued); background: #4fa3e022; }
  .label:global(.drop-on.local) { border-color: #ffc46b; background: #ffc46b22; }
  .tiles { display: flex; align-items: center; gap: 4px; min-height: 58px; padding-left: 2px; border-left: 2px solid #3a3a3a; }
  .tile { position: relative; flex: none; width: 52px; height: 52px; padding: 2px; border-radius: 3px; border: 1px solid transparent; background: #262626; cursor: grab; user-select: none; outline: none;
    content-visibility: auto; contain-intrinsic-size: 52px 52px; transition: transform 80ms ease-out; }
  .box { position: relative; width: 100%; height: 100%; display: flex; align-items: center; justify-content: center; overflow: hidden; }
  .box :global(img) { object-fit: cover; }
  .box :global(.words), .box :global(.hold) { font-size: 9px; padding: 2px; }
  .n { position: absolute; left: 2px; bottom: 1px; padding: 0 3px; font-size: 9px; line-height: 12px; border-radius: 2px; background: rgb(0 0 0 / 70%); color: #ddd; font-variant-numeric: tabular-nums; }
  .mk { position: absolute; right: 1px; top: 1px; width: 14px; height: 14px; border-radius: 50%; display: grid; place-items: center; font: 700 10px/1 "Segoe UI", sans-serif; background: #ffc46b; color: #221; font-style: normal; }
  .tile.mv { border-color: #ffc46b88; }
  .tile.out .box { opacity: 0.35; }
  .tile.out::after { content: ""; position: absolute; inset: 0; background: linear-gradient(to top right, #0000 calc(50% - 1px), #ff7b7b calc(50% - 1px) calc(50% + 1px), #0000 calc(50% + 1px)); pointer-events: none; }
  .tile.missing { background: none; border: 1px dashed var(--muted); }
  .tile.picked { background: #2b3a4d; }
  .tile:focus-visible, .tile.focus { border-color: var(--queued); }
  .tile:focus-visible { box-shadow: 0 0 0 2px var(--queued); }
  .imark { flex: none; width: 14px; height: 30px; padding: 0; display: grid; place-items: center; font-size: 10px; color: #ffc46b; border: 1px dashed #ffc46b; border-radius: 2px; }
  .imark.brk { width: 10px; border-style: dotted; }
  .imark:hover { background: #ffc46b22; }
  .end { flex: none; width: 18px; align-self: stretch; border: 1px dashed transparent; border-radius: 3px; }
  .end:global(.drop-end) { border-color: var(--queued); }
  .end:global(.drop-end.local) { border-color: #ffc46b; }
  /* Where a drop lands: a bar in the gap (blue: the story; amber: this book only), or onto a
     missing photo, which it fills. */
  .tile:global(.drop-before)::before, .tile:global(.drop-after)::before {
    content: ""; position: absolute; top: -3px; bottom: -3px; width: 4px; border-radius: 2px; z-index: 3; background: var(--queued); box-shadow: 0 0 0 1px rgb(0 0 0 / 60%);
  }
  .tile:global(.drop-before)::before { left: -5px; }
  .tile:global(.drop-after)::before { right: -5px; }
  .tile:global(.drop-before.local)::before, .tile:global(.drop-after.local)::before { background: #ffc46b; }
  .tile:global(.drop-before), .tile:global(.drop-after) { content-visibility: visible; }
  .tile:global(.drop-onto) { border: 2px solid var(--queued); background: #4fa3e033; }
</style>
