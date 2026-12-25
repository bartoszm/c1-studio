<script lang="ts">
  // What a new book starts as, under its name: a zine or a photo book, then its page size
  // and binding, with the page drawn over an A4. Each kind keeps its own size and binding.
  import { BOOK_KINDS, FASTENINGS, FORMAT_PRESETS, chosenPreset, type NewBookChoice } from "./lib/bookView";

  let { choice = $bindable() }: { choice: NewBookChoice } = $props();

  let own = $derived(choice[choice.kind]);
  let page = $derived(chosenPreset(choice));
  let m = $derived(page.margins);
  /** The page and the A4 behind it, side by side in one view. */
  let box = $derived({ w: Math.max(210, page.width), h: Math.max(297, page.height) });
</script>

<div class="kinds" role="group" aria-label="Kind of book">
  {#each BOOK_KINDS as k (k.id)}
    <button class="toggle" class:on={choice.kind === k.id} aria-pressed={choice.kind === k.id} onclick={() => (choice.kind = k.id)}><b>{k.name}</b><small>{k.hint}</small></button>
  {/each}
</div>
<div class="what">
  <div>
    <div class="sizes" role="group" aria-label="Page size">
      {#each FORMAT_PRESETS.filter((p) => p.kind === choice.kind) as p (p.name)}
        <button class="toggle" class:on={own.size === p.name} aria-pressed={own.size === p.name} title="{p.width} × {p.height} mm" onclick={() => (choice[choice.kind].size = p.name)}>{p.name}</button>
      {/each}
    </div>
    <div class="binding">
      <span class="muted">Binding</span>
      <span class="seg" role="group" aria-label="Binding">
        {#each FASTENINGS as f (f.id)}
          <button class:on={own.fastening === f.id} aria-pressed={own.fastening === f.id} title={f.title} onclick={() => (choice[choice.kind].fastening = f.id)}>{f.name}</button>
        {/each}
      </span>
    </div>
    <div class="binding">
      <span class="muted">Cover</span>
      <span class="seg" role="group" aria-label="Cover">
        <button class:on={own.cover} aria-pressed={own.cover} title="Four pages round the book: the front, the back and the two inside them" onclick={() => (choice[choice.kind].cover = true)}>On</button>
        <button class:on={!own.cover} aria-pressed={!own.cover} title="None: the book's first page is its front" onclick={() => (choice[choice.kind].cover = false)}>Off</button>
      </span>
    </div>
    <p class="muted">{page.width} × {page.height} mm. Margins: inner {m.inner}, outer {m.outer}, top {m.top}, bottom {m.bottom} mm. All of it can be changed later in Book setup.</p>
  </div>
  <svg viewBox="-2 -2 {box.w + 4} {box.h + 4}" role="img" aria-label="The page, {page.width} × {page.height} mm, over an A4">
    <rect width="210" height="297" class="a4" />
    <rect width={page.width} height={page.height} class="page" />
    <rect x={m.inner} y={m.top} width={page.width - m.inner - m.outer} height={page.height - m.top - m.bottom} class="margins" />
  </svg>
</div>

<style>
  .kinds { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; margin: 4px 0 8px; }
  .kinds button { padding: 6px 10px; text-align: left; }
  small { display: block; color: var(--muted); font-size: 12px; }
  .what { display: grid; grid-template-columns: 1fr 110px; gap: 14px; }
  .sizes { display: flex; flex-wrap: wrap; gap: 4px; }
  .binding { display: flex; align-items: center; gap: 8px; margin: 8px 0; }
  svg { width: 100%; max-height: 150px; }
  .a4 { fill: none; stroke: var(--muted); stroke-width: 1.5; stroke-dasharray: 6 5; }
  .page { fill: #fbfaf6; }
  .margins { fill: #dfeaf2; stroke: var(--queued); stroke-width: 1.5; }
</style>
