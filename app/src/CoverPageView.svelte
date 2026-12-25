<!--
  A page of a book's cover, drawn on the open book it is a page of (its parent is the spread,
  its places are the spread's): on the stage, where it can be picked and its photo cropped,
  and small in the strip.
-->
<script lang="ts">
  import * as api from "./lib/api";
  import type { BookCrop, BookFormat, BookPhoto, CoverKey, LaidCoverPage } from "./lib/api";
  import { MIN_TEXT_MM, frameShape, moved, pageMargins, resized, type Guide, type Handle } from "./lib/book";
  import { panned, placement, scaled } from "./lib/bookCrop";
  import { aspectOf, cropOf } from "./lib/bookView";
  import { MAIN, coverName, coverSide, grown, onPage, tightBox } from "./lib/cover";
  import { editable } from "./lib/editable";
  import { CAPTION_FIT_MIN_PT, cqwOf, fitMaxCqw, frameLook, largestFitting } from "./lib/textStyle";

  let {
    page,
    of,
    title,
    photos,
    format,
    mini = false,
    picked = null,
    guides = false,
    cropping = $bindable(null),
    place = $bindable(null),
    readOnly = false,
    onpick,
    onplace,
    onedit,
    editing = null,
    ontyped,
    onleft,
    oncrop,
    ontext,
    oncancel,
  }: {
    page: LaidCoverPage;
    of: CoverKey;
    /** The book's name: the front's words when it has none of its own. */
    title: string;
    photos: ReadonlyMap<string, BookPhoto>;
    format: BookFormat;
    /** In the strip: a thumbnail, the words as a line. */
    mini?: boolean;
    /** What of it is picked: the page, or one of its texts (`MAIN`, or an added one's number). */
    picked?: "page" | number | null;
    guides?: boolean;
    /** The crop being made on it, if one is. */
    cropping?: BookCrop | null;
    /** Where a text is being moved to, on the open book, until the book has it there. */
    place?: { n: number; rect: api.BookRect } | null;
    readOnly?: boolean;
    onpick?: (what: "page" | number) => void;
    /** A text let go of at `rect` (on the open book). */
    onplace?: (n: number, rect: api.BookRect) => void;
    /** A text double-clicked: its words are typed. */
    onedit?: () => void;
    /** The text being typed in its place. */
    editing?: number | null;
    /** `rect`: the box the words need, if theirs only held those before (else null). */
    ontyped?: (n: number, words: string, rect: api.BookRect | null) => void;
    /** Its typing is over. */
    onleft?: () => void;
    /** The photo double-clicked. */
    oncrop?: () => void;
    /** An empty place double-clicked, at `p` on the open book: a text goes there. */
    ontext?: (p: { x: number; y: number }) => void;
    /** A drag of a text given up by Esc. */
    oncancel?: () => void;
  } = $props();

  let side = $derived(coverSide(of));
  let photo = $derived(page.photo?.key ? photos.get(page.photo.key) : undefined);
  let aspect = $derived(aspectOf(photo));
  let shape = $derived(page.photo ? frameShape(format, page.photo.rect) : 1);
  let crop = $derived(cropping ?? (page.photo ? cropOf(page.photo, photo, shape) : null));
  let texts = $derived(
    [...(page.text ? [{ n: MAIN, ...page.text }] : []), ...page.more.map((t, n) => ({ n, ...t }))].map((t) => ({
      ...t,
      words: t.text ?? title,
      rect: place?.n === t.n ? place.rect : t.rect,
      placed: t.placed || place?.n === t.n,
    })),
  );
  let lines = $state.raw<Guide[]>([]);
  let m = $derived(pageMargins(format, side));

  const pct = (v: number) => `${v * 100}%`;
  const box = (r: api.BookRect) => `left:${pct(r.x / 2)};top:${pct(r.y)};width:${pct(r.w / 2)};height:${pct(r.h)}`;
  const placed = (c: BookCrop) => {
    const p = placement(c, aspect, shape);
    return `left:${pct(p.left)};top:${pct(p.top)};width:${pct(p.w)};height:${pct(p.h)}`;
  };

  // Cropping: a drag moves the photo in its frame, the wheel scales it.
  let from: { x: number; y: number; crop: BookCrop; w: number; h: number } | null = null;
  function down(e: PointerEvent) {
    if (e.button !== 0 || (e.target as Element).closest("[contenteditable]")) return;
    if (!cropping) return grab(e);
    const el = e.currentTarget as HTMLElement;
    const frame = el.querySelector(".photo")?.getBoundingClientRect();
    if (!frame) return;
    el.setPointerCapture(e.pointerId);
    from = { x: e.clientX, y: e.clientY, crop: cropping, w: frame.width, h: frame.height };
  }
  function move(e: PointerEvent) {
    if (from && cropping) cropping = panned(from.crop, aspect, shape, (e.clientX - from.x) / from.w, (e.clientY - from.y) / from.h);
  }
  // A text: a drag moves it (its box inside the margins shrinks to its words first), one of
  // a handle resizes its box.
  const HANDLES: Handle[] = ["nw", "ne", "sw", "se", "w", "e"];
  let drag: { n: number; handle: Handle | null; x: number; y: number; start: api.BookRect; w: number; h: number; on: boolean } | null = null;
  function grab(e: PointerEvent) {
    const t = e.target as Element;
    const handle = t.closest<HTMLElement>("[data-handle]");
    const frame = t.closest<HTMLElement>(".words");
    const text = texts.find((x) => x.n === Number(frame?.dataset.text));
    // A box larger than its words is taken by the words; once picked and placed, anywhere in it.
    if (!frame || !text || !(handle || t.closest("span") || (picked === text.n && text.placed))) return onpick?.("page");
    onpick?.(text.n);
    if (readOnly) return;
    const el = e.currentTarget as HTMLElement;
    const r = el.getBoundingClientRect();
    const start = handle || text.placed || text.look.size === "auto" ? text.rect : (tightBox(frame, text.look, side) ?? text.rect);
    drag = { n: text.n, handle: (handle?.dataset.handle as Handle | undefined) ?? null, x: e.clientX, y: e.clientY, start, w: r.width, h: r.height, on: false };
    el.setPointerCapture(e.pointerId);
  }
  function dragged(e: PointerEvent) {
    if (!drag) return;
    const [px, py] = [e.clientX - drag.x, e.clientY - drag.y];
    if (!drag.on && Math.hypot(px, py) < 4) return;
    drag.on = true;
    const others = texts.filter((t) => t.n !== drag!.n && t.placed).map((t) => t.rect);
    const [dx, dy] = [px / drag.w, py / drag.h];
    const to = drag.handle ? resized(format, drag.start, drag.handle, dx, dy, others, MIN_TEXT_MM) : moved(format, drag.start, dx, dy, others);
    const at = onPage(to.rect, side);
    place = { n: drag.n, rect: { ...at, x: at.x + side } };
    lines = to.guides;
  }
  /** As on the book's pages: words are typed, a photo is cropped, an empty place takes a text. */
  function dbl(e: MouseEvent) {
    // By the point: the press captured the pointer, so the target is the page itself.
    const under = document.elementsFromPoint(e.clientX, e.clientY);
    if (cropping || under.some((x) => x.closest("[contenteditable]"))) return;
    if (picked != null && picked !== "page" && under.some((x) => x.closest(`[data-text="${picked}"]`))) return onedit?.();
    if (page.photo && under.some((x) => x.closest(".photo"))) return oncrop?.();
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    ontext?.({ x: side + (e.clientX - r.left) / r.width, y: (e.clientY - r.top) / r.height });
  }
  /** The text being typed, while its box is as wide as its words (a drag made it so): a box
   *  sized by hand, or by the layout, stays as it is. */
  let hugs: { rect: api.BookRect; look: api.Look } | null = null;
  const frameOf = (node: HTMLElement) => node.closest<HTMLElement>(".words")!;
  function typing(node: HTMLElement) {
    const t = texts.find((x) => x.n === editing);
    const tight = t?.placed && t.look.size !== "auto" ? tightBox(frameOf(node), t.look, side) : null;
    hugs = t && tight && Math.abs(tight.w - t.rect.w) < 0.01 ? { rect: t.rect, look: t.look } : null;
    node.focus();
    getSelection()?.selectAllChildren(node);
  }
  /** The box of the words just typed, as wide as they are up to the margins; null: as it was. */
  function refit(n: number): api.BookRect | null {
    const frame = root?.querySelector<HTMLElement>(`[data-text="${n}"]`);
    if (!hugs || !frame) return null;
    const width = frame.style.width;
    frame.style.width = pct(1 - m.left - m.right);
    const need = tightBox(frame, hugs.look, side);
    frame.style.width = width;
    return need && grown(hugs.rect, need.w, need.h, hugs.look, side);
  }
  /** Esc gives a drag up, before the book's own keys; Ctrl+Z undoes the change before it. */
  function keys(e: KeyboardEvent) {
    if (!drag) return;
    const esc = e.key === "Escape";
    if (!esc && !((e.ctrlKey || e.metaKey) && ["z", "y"].includes(e.key.toLowerCase()))) return;
    const on = drag.on;
    letGo(false);
    if (!esc) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if (on) oncancel?.();
  }
  let root = $state<HTMLElement>();
  function letGo(keep: boolean) {
    from = null;
    const d = drag;
    drag = null;
    lines = [];
    if (!d?.on) return;
    if (keep && place) onplace?.(d.n, place.rect);
    else place = null;
  }
  function wheel(node: HTMLElement) {
    const on = (e: WheelEvent) => {
      if (!cropping || !e.deltaY) return;
      e.preventDefault();
      cropping = scaled(cropping, aspect, shape, Math.exp(-e.deltaY * 0.0015));
    };
    node.addEventListener("wheel", on, { passive: false });
    return { destroy: () => node.removeEventListener("wheel", on) };
  }

  /** Words set to fit their frame (Auto): the largest size at which they do, found again as
   *  the page is resized or they change. */
  function autofit(node: HTMLElement, o: { auto: boolean; h: number; key: string }) {
    let now = o;
    const run = () => {
      const text = node.querySelector<HTMLElement>("span");
      if (!text) return;
      if (!now.auto) return void (text.style.fontSize = "");
      const cqw = largestFitting(cqwOf(CAPTION_FIT_MIN_PT, format), fitMaxCqw(now.h, format), (v) => {
        text.style.fontSize = `${v}cqw`;
        return text.scrollHeight <= node.clientHeight + 1 && text.scrollWidth <= node.clientWidth + 1;
      });
      text.style.fontSize = `${cqw}cqw`;
    };
    const seen = new ResizeObserver(run);
    seen.observe(node);
    node.addEventListener("input", run);
    run();
    return {
      update(next: typeof o) {
        now = next;
        run();
      },
      destroy: () => seen.disconnect(),
    };
  }
</script>

{#snippet contents()}
  {#if page.photo}
    <div class="photo" class:cropping={!!cropping} style={box({ ...page.photo.rect, x: (page.photo.rect.x - side) * 2, w: page.photo.rect.w * 2 })}>
      {#if photo?.row != null && crop}
        <div class="ph" style={placed(crop)}>
          <img src={api.thumbUrl(photo.row)} alt="" decoding="async" draggable="false" />
          {#if !mini}<img class="sharp" src={api.previewUrl(photo.row)} alt="" decoding="async" draggable="false" onload={(e) => e.currentTarget.classList.add("ready")} />{/if}
        </div>
      {:else if !mini}
        <span class="none">{page.photo.key ? "photo missing" : "no photo yet"}</span>
      {/if}
    </div>
  {/if}
  {#each texts as t (t.n)}
    {@const [r, look] = [t.rect, t.look]}
    {#if t.words || (picked != null && !mini)}
      {#if mini}
        {@const y = r.h < 0.15 || look.valign === "middle" ? r.y + r.h / 2 : look.valign === "bottom" ? r.y + r.h - 0.06 : r.y + 0.06}
        <i class="line" style="background:{look.colour};left:{pct(r.x - side + r.w * 0.1)};width:{pct(r.w * 0.8)};top:{pct(y)}"></i>
      {:else}
        <div
          class="words"
          class:sel={picked === t.n}
          class:placed={t.placed}
          data-text={t.n}
          use:autofit={{ auto: look.size === "auto", h: r.h, key: `${t.words}|${JSON.stringify(look)}|${editing === t.n}` }}
          style="{box({ ...r, x: (r.x - side) * 2, w: r.w * 2 })};{frameLook(look, format)}"
        >{#if editing === t.n}<span
            contenteditable="plaintext-only"
            role="textbox"
            tabindex="0"
            aria-label="Words of the {coverName(of).toLowerCase()}"
            spellcheck="true"
            use:editable={{ text: t.words, commit: (w) => ontyped?.(t.n, w, refit(t.n)), onblur: () => onleft?.() }}
            use:typing
          ></span>{:else}<span class:empty={!t.words}>{t.words || "Double-click to type"}</span>{/if}
          {#if editing !== t.n && picked === t.n && !readOnly && t.placed}
            {#each HANDLES as h (h)}<i class="handle {h}" data-handle={h}></i>{/each}
          {/if}
        </div>
      {/if}
    {/if}
  {/each}
{/snippet}

<svelte:window onkeydowncapture={keys} />

{#if mini}
  <span class="page small" data-inner={of} style="left:{side * 50}%">{@render contents()}</span>
{:else}
  <div
    class="page"
    class:sel={picked === "page"}
    style="left:{side * 50}%"
    data-cover={of}
    bind:this={root}
    role="group"
    aria-label={coverName(of)}
    onpointerdown={down}
    onpointermove={(e) => (drag ? dragged(e) : move(e))}
    onpointerup={() => letGo(true)}
    onpointercancel={() => letGo(false)}
    ondblclick={dbl}
    use:wheel
  >
    {@render contents()}
    {#each lines as g}
      {#if "x" in g}<div class="guide" style="left:{pct(g.x - side)};top:0;bottom:0;width:1px"></div>
      {:else if "y" in g}<div class="guide" style="top:{pct(g.y)};left:0;right:0;height:1px"></div>{/if}
    {/each}
    {#if guides}<div class="margin" style="left:{pct(m.left)};top:{pct(m.top)};width:{pct(1 - m.left - m.right)};height:{pct(1 - m.top - m.bottom)}"></div>{/if}
  </div>
{/if}

<style>
  .page { position: absolute; top: 0; bottom: 0; width: 50%; background: #efebe4; overflow: hidden; }
  .page.sel::after { content: ""; position: absolute; inset: 0; box-shadow: inset 0 0 0 2px var(--queued); pointer-events: none; }
  .photo { position: absolute; overflow: hidden; background: #d8d2c8; }
  .photo.cropping { cursor: grab; }
  .ph { position: absolute; }
  .ph img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .ph img.sharp { transition: opacity 0.15s; }
  .ph img.sharp:not(:global(.ready)) { opacity: 0; }
  .none { position: absolute; inset: 0; display: grid; place-items: center; color: #7d766c; font-size: 11px; }
  .words { position: absolute; display: flex; }
  .words span { cursor: move; flex: 1; min-width: 0; white-space: pre-wrap; overflow-wrap: anywhere; }
  .words.sel { outline: 2px solid var(--queued); outline-offset: 1px; }
  .empty { opacity: 0.5; }
  .margin { position: absolute; border: 1px dashed #6ea8ffaa; pointer-events: none; }
  .words span[contenteditable] { cursor: text; outline: none; background: #4fa3e02a; min-width: 2em; user-select: text; }
  .words.sel.placed { cursor: move; }
  .handle { position: absolute; width: 10px; height: 10px; margin: -5px; background: #fff; border: 2px solid var(--queued); border-radius: 2px; cursor: nwse-resize; }
  /* Outside the box: a low one keeps its words in sight. */
  .handle.nw { left: 0; top: 0; translate: -5px -5px; }
  .handle.ne { left: 100%; top: 0; translate: 5px -5px; cursor: nesw-resize; }
  .handle.sw { left: 0; top: 100%; translate: -5px 5px; cursor: nesw-resize; }
  .handle.se { left: 100%; top: 100%; translate: 5px 5px; }
  .handle.w { left: 0; top: 50%; translate: -5px; cursor: ew-resize; }
  .handle.e { left: 100%; top: 50%; translate: 5px; cursor: ew-resize; }
  .guide { position: absolute; background: #ff5fa8; pointer-events: none; }
  .line { position: absolute; height: 3px; margin-top: -1px; outline: 1px solid #0003; }
</style>
