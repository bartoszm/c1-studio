<!--
  A page of a book's cover, drawn on the open book it is a page of (its parent is the spread,
  its places are the spread's): on the stage, where it can be picked and its photo cropped,
  and small in the strip.
-->
<script lang="ts">
  import * as api from "./lib/api";
  import type { BookCrop, BookFormat, BookPhoto, CoverKey, LaidCoverPage } from "./lib/api";
  import { frameShape, pageMargins } from "./lib/book";
  import { panned, placement, scaled } from "./lib/bookCrop";
  import { aspectOf, cropOf } from "./lib/bookView";
  import { coverName, coverSide } from "./lib/cover";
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
    onpick,
  }: {
    page: LaidCoverPage;
    of: CoverKey;
    /** The book's name: the front's words when it has none of its own. */
    title: string;
    photos: ReadonlyMap<string, BookPhoto>;
    format: BookFormat;
    /** In the strip: a thumbnail, the words as a line. */
    mini?: boolean;
    /** What of it is picked. */
    picked?: "page" | "text" | null;
    guides?: boolean;
    /** The crop being made on it, if one is. */
    cropping?: BookCrop | null;
    onpick?: (what: "page" | "text") => void;
  } = $props();

  let side = $derived(coverSide(of));
  let photo = $derived(page.photo?.key ? photos.get(page.photo.key) : undefined);
  let aspect = $derived(aspectOf(photo));
  let shape = $derived(page.photo ? frameShape(format, page.photo.rect) : 1);
  let crop = $derived(cropping ?? (page.photo ? cropOf(page.photo, photo, shape) : null));
  let words = $derived(page.text ? (page.text.text ?? title) : "");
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
    if (e.button !== 0) return;
    if (!cropping) return onpick?.((e.target as Element).closest(".words span") ? "text" : "page");
    const el = e.currentTarget as HTMLElement;
    const frame = el.querySelector(".photo")?.getBoundingClientRect();
    if (!frame) return;
    el.setPointerCapture(e.pointerId);
    from = { x: e.clientX, y: e.clientY, crop: cropping, w: frame.width, h: frame.height };
  }
  function move(e: PointerEvent) {
    if (from && cropping) cropping = panned(from.crop, aspect, shape, (e.clientX - from.x) / from.w, (e.clientY - from.y) / from.h);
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
  function autofit(node: HTMLElement, o: { auto: boolean; key: string }) {
    let now = o;
    const text = node.querySelector<HTMLElement>("span")!;
    const run = () => {
      if (!now.auto || !page.text) return void (text.style.fontSize = "");
      const cqw = largestFitting(cqwOf(CAPTION_FIT_MIN_PT, format), fitMaxCqw(page.text.rect.h, format), (v) => {
        text.style.fontSize = `${v}cqw`;
        return text.scrollHeight <= node.clientHeight + 1 && text.scrollWidth <= node.clientWidth + 1;
      });
      text.style.fontSize = `${cqw}cqw`;
    };
    const seen = new ResizeObserver(run);
    seen.observe(node);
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
  {#if page.text && (words || (picked && !mini))}
    {@const r = page.text.rect}
    {@const look = page.text.look}
    {#if mini}
      <i class="line {look.valign}" style="background:{look.colour}"></i>
    {:else}
      <div
        class="words"
        class:sel={picked === "text"}
        use:autofit={{ auto: look.size === "auto", key: `${words}|${JSON.stringify(look)}` }}
        style="{box({ ...r, x: (r.x - side) * 2, w: r.w * 2 })};{frameLook(look, format)}"
      ><span class:empty={!words}>{words || "no words yet"}</span></div>
    {/if}
  {/if}
{/snippet}

{#if mini}
  <span class="page small" data-inner={of} style="left:{side * 50}%">{@render contents()}</span>
{:else}
  <div
    class="page"
    class:sel={picked === "page"}
    style="left:{side * 50}%"
    data-cover={of}
    role="group"
    aria-label={coverName(of)}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={() => (from = null)}
    onpointercancel={() => (from = null)}
    use:wheel
  >
    {@render contents()}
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
  .words span { cursor: pointer; flex: 1; min-width: 0; white-space: pre-wrap; overflow-wrap: anywhere; }
  .words.sel { outline: 2px solid var(--queued); outline-offset: 1px; }
  .empty { opacity: 0.5; }
  .margin { position: absolute; border: 1px dashed #6ea8ffaa; pointer-events: none; }
  .line { position: absolute; left: 20%; right: 20%; height: 3px; top: 48%; outline: 1px solid #0003; }
  .line.top { top: 16%; }
  .line.bottom { top: 82%; }
</style>
