<!--
  Text put on a page where it is wanted: over the open book on the stage, a click starts
  typing there, a drag draws the box to type in. Typed words are handed over (`onplace`)
  once left; with none, nothing is made. Used for the book's pages and its cover alike.
-->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import type { BookFormat, BookRect, Look } from "./lib/api";
  import { MIN_TEXT_MM, SNAP_MM, nearest, pageMargins } from "./lib/book";
  import { editable } from "./lib/editable";
  import { frameLook } from "./lib/textStyle";

  let {
    format,
    looks,
    ink,
    start = null,
    onplace,
    onclose,
  }: {
    format: BookFormat;
    /** The look of a text on each page, left and right; none: no page there to write on. */
    looks: [Look | null, Look | null];
    /** The colour of a text in the box `r`, where it is not its look's (over a photo). */
    ink?: (r: BookRect) => string | null;
    /** Where to start typing at once, on the open book (0..2 across). */
    start?: { x: number; y: number } | null;
    onplace: (side: 0 | 1, rect: BookRect, text: string) => void;
    onclose: () => void;
  } = $props();

  type Point = { x: number; y: number };
  let root = $state<HTMLElement>();
  let words = $state<HTMLElement>();
  let from: Point | null = null;
  /** The box being drawn. */
  let drawn = $state.raw<BookRect | null>(null);
  /** The text being typed: its box, as tall as drawn at least. */
  let draft = $state.raw<{ side: 0 | 1; rect: BookRect } | null>(null);
  let closed = false;

  const pct = (v: number) => `${v * 100}%`;
  const at = (e: PointerEvent): Point => {
    const r = root!.getBoundingClientRect();
    return { x: ((e.clientX - r.left) / r.width) * 2, y: (e.clientY - r.top) / r.height };
  };
  const sideAt = (p: Point): 0 | 1 => (p.x < 1 ? 0 : 1);

  /** The box of a text whose first line starts (ends, or has its middle) at `p`. */
  function boxAt(p: Point, side: 0 | 1, look: Look): BookRect {
    const m = pageMargins(format, side);
    const tol = SNAP_MM / format.width;
    const [l, r] = [side + m.left, side + 1 - m.right];
    const x = nearest(p.x, [l, r, side + 0.5], tol)?.at ?? p.x;
    const least = 0.25;
    const line = Math.max(MIN_TEXT_MM, (look.pt * look.leading) / 2.8346) / format.height;
    let [x0, x1] = [Math.min(x, side + 1 - least), Math.max(r, x + least)];
    if (look.align === "centre") {
      const half = Math.max(least / 2, Math.min(x - l, r - x));
      [x0, x1] = [x - half, x + half];
    } else if (look.align === "end") [x0, x1] = [Math.min(l, x - least), Math.max(x, side + least)];
    const w = Math.min(1, x1 - x0);
    x0 = Math.max(side, Math.min(side + 1 - w, x0));
    return { x: x0, y: Math.max(0, Math.min(1 - line, p.y - line / 2)), w: Math.min(w, side + 1 - x0), h: line };
  }
  async function type(side: 0 | 1, rect: BookRect) {
    draft = { side, rect };
    await tick();
    words?.focus();
  }
  function begin(p: Point) {
    const side = sideAt(p);
    const look = looks[side];
    if (look) void type(side, boxAt(p, side, look));
  }

  function down(e: PointerEvent) {
    e.stopPropagation();
    if (e.button !== 0 || (e.target as Element).closest("[contenteditable]")) return;
    e.preventDefault();
    // A click beside the words being typed keeps them.
    if (draft) return words?.blur();
    const p = at(e);
    if (!looks[sideAt(p)]) return;
    from = p;
    root!.setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    if (!from) return;
    const p = at(e);
    const side = sideAt(from);
    const x = Math.max(side, Math.min(side + 1, p.x));
    const y = Math.max(0, Math.min(1, p.y));
    const box = { x: Math.min(from.x, x), y: Math.min(from.y, y), w: Math.abs(x - from.x), h: Math.abs(y - from.y) };
    drawn = box.w * format.width >= MIN_TEXT_MM && box.h * format.height >= MIN_TEXT_MM ? box : null;
  }
  function up() {
    if (!from) return;
    const [p, box] = [from, drawn];
    from = drawn = null;
    if (box) void type(sideAt(p), box);
    else begin(p);
  }
  function close() {
    if (closed) return;
    closed = true;
    onclose();
  }
  function place(text: string) {
    if (!draft || !words || !text || closed) return;
    // As tall as its words.
    const h = words.offsetHeight / root!.clientHeight;
    const r = draft.rect;
    const tall = Math.min(1, Math.max(r.h, h + 0.002));
    onplace(draft.side, { ...r, y: Math.min(r.y, 1 - tall), h: tall }, text);
  }
  onMount(() => {
    if (start) begin(start);
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions (a place to click; T and Esc are the book's keys) -->
<div class="tool" class:typing={!!draft} bind:this={root} onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={() => (from = drawn = null)} ondblclick={(e) => e.stopPropagation()} oncontextmenu={(e) => { e.preventDefault(); e.stopPropagation(); }}>
  {#if drawn}<div class="drawn" style="left:{pct(drawn.x / 2)};top:{pct(drawn.y)};width:{pct(drawn.w / 2)};height:{pct(drawn.h)}"></div>{/if}
  {#if draft}
    {@const base = looks[draft.side]}
    {@const colour = ink?.(draft.rect)}
    {@const look = base && colour ? { ...base, colour } : base}
    <div class="draft" style="left:{pct(draft.rect.x / 2)};top:{pct(draft.rect.y)};width:{pct(draft.rect.w / 2)};min-height:{pct(draft.rect.h)};{look ? frameLook(look, format) : ''}">
      <span
        bind:this={words}
        contenteditable="plaintext-only"
        role="textbox"
        tabindex="0"
        aria-label="New text"
        aria-multiline="true"
        spellcheck="true"
        data-ph="Type here"
        use:editable={{ text: "", commit: place, onblur: close }}
      ></span>
    </div>
  {/if}
</div>

<style>
  .tool { position: absolute; inset: 0; z-index: 20; cursor: text; }
  .tool.typing { cursor: default; }
  .drawn { position: absolute; border: 1px dashed var(--queued); background: #4fa3e022; }
  .draft { position: absolute; display: flex; outline: 2px solid var(--queued); outline-offset: 2px; user-select: text; }
  .draft span { flex: 1; min-width: 0; outline: none; white-space: pre-wrap; overflow-wrap: anywhere; cursor: text; }
  .draft span:empty::before { content: attr(data-ph); opacity: 0.45; }
</style>
