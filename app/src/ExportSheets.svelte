<script lang="ts">
  // The paper a book is printed on, in the Export window: one sheet at a time, its front
  // and its back, with the book's photos and page numbers where they will be, the fold
  // (dashed blue) and the cut (solid red).
  import { thumbUrl } from "./lib/api";
  import type { ExportPreview, Imposition, Sheet } from "./lib/api";
  import { cellsOf } from "./lib/exportEdition";

  let { preview, layout }: { preview: ExportPreview; layout: Imposition } = $props();

  let at = $state(0);
  /** The cover's own sheet first, when it is apart, then the others. */
  let sides = $derived([...preview.cover, ...preview.sides]);
  let covers = $derived(preview.cover.length / 2);
  let papers = $derived(sides.length / 2);
  /** The sheet shown: another layout can have fewer. */
  let shown = $derived(Math.min(at, papers - 1));
  let faces = $derived([
    { name: "Front", side: sides[2 * shown] },
    { name: "Back", side: sides[2 * shown + 1] },
  ]);
  const step = (by: number) => (at = Math.max(0, Math.min(papers - 1, shown + by)));
  let folded = $derived(layout !== "one_up");
  let cut = $derived(layout === "booklet_four" && shown >= covers);
  const label = (name: string, side: Sheet) =>
    [
      `${name}: ${side.placed.length ? `pages ${side.placed.map((p) => preview.pages[p.page].number ?? "without a number").join(", ")}` : "empty"}`,
      ...(cut ? ["cut across the middle"] : []),
      ...(folded ? ["folded down the middle"] : []),
    ].join(", ");
</script>

<div class="sheets" class:upright={faces[0].side.size.h > faces[0].side.size.w}>
  {#each faces as { name, side } (name)}
    {@const { w, h } = side.size}
    <figure>
      <svg viewBox="0 0 {w} {h}" role="img" aria-label={label(name, side)}>
        <rect width={w} height={h} fill="#fdfdfb" />
        {#each cellsOf(side, preview.pages) as cell (cell.page)}
          {@const page = preview.pages[cell.page]}
          <svg x={cell.at.x} y={cell.at.y} width={cell.at.w} height={cell.at.h} viewBox="0 0 {page.trim.w} {page.trim.h}">
            <rect width={page.trim.w} height={page.trim.h} fill="#fff" stroke="#ccc" stroke-width={1 / cell.scale} />
            {#each page.photos as p, i (i)}
              <svg x={p.clip.x} y={p.clip.y} width={p.clip.w} height={p.clip.h} viewBox="{p.clip.x} {p.clip.y} {p.clip.w} {p.clip.h}">
                <image href={thumbUrl(p.row)} x={p.photo.x} y={p.photo.y} width={p.photo.w} height={p.photo.h} preserveAspectRatio="xMidYMid slice" />
              </svg>
            {/each}
          </svg>
          {#if page.number != null}
            {@const r = Math.min(13, cell.at.w / 5)}
            <circle cx={cell.at.x + cell.at.w / 2} cy={cell.at.y + cell.at.h / 2} {r} fill="rgb(0 0 0 / 65%)" />
            <text x={cell.at.x + cell.at.w / 2} y={cell.at.y + cell.at.h / 2} font-size={r} dy="0.35em">{page.number}</text>
          {/if}
        {/each}
        {#if folded}
          <line x1={w / 2} x2={w / 2} y1="0" y2={h} class="fold" />
        {/if}
        {#if cut}
          <line x1="0" x2={w} y1={h / 2} y2={h / 2} class="cut" />
        {/if}
      </svg>
      <figcaption>{name}{side.placed.length ? "" : " (empty)"}</figcaption>
    </figure>
  {/each}
</div>
{#if folded}
  <p class="legend">
    <span><svg viewBox="0 0 26 4" aria-hidden="true"><line x2="26" y1="2" y2="2" class="fold" /></svg>Fold</span>
    {#if cut}<span><svg viewBox="0 0 26 4" aria-hidden="true"><line x2="26" y1="2" y2="2" class="cut" /></svg>Cut</span>{/if}
  </p>
{/if}
<div class="step">
  <button aria-label="Previous sheet" disabled={shown === 0} onclick={() => step(-1)}>‹</button>
  <span aria-live="polite">{shown < covers ? "Cover" : `Sheet ${shown - covers + 1} of ${papers - covers}`}</span>
  <button aria-label="Next sheet" disabled={shown >= papers - 1} onclick={() => step(1)}>›</button>
</div>

<style>
  .sheets { display: grid; gap: 8px; }
  .sheets.upright { grid-template-columns: 1fr 1fr; }
  figure { margin: 0; text-align: center; }
  figure > svg { display: block; width: 100%; height: auto; }
  figcaption { margin-top: 2px; color: var(--muted); font-size: 12px; }
  text { fill: #fff; text-anchor: middle; font-weight: 600; }
  line { stroke-width: 1.2; }
  .fold { stroke: #1f86d1; stroke-dasharray: 5 3; }
  .cut { stroke: #d63b3b; }
  .legend { display: flex; justify-content: center; gap: 16px; margin: 6px 0 0; color: var(--muted); font-size: 12px; }
  .legend svg { width: 26px; height: 4px; margin-right: 6px; vertical-align: middle; }
  .step { display: flex; align-items: center; justify-content: center; gap: 8px; margin-top: 6px; }
  .step button { min-width: 30px; padding: 2px 8px; border: 1px solid var(--line); border-radius: 4px; }
  .step button:hover:not(:disabled) { background: var(--hover); }
  .step button:disabled { opacity: 0.4; cursor: default; }
</style>
