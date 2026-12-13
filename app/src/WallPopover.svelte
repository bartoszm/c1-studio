<script lang="ts">
  // A wall's settings, over the wall's left side: its name, size, layout, how a row lines up,
  // the gap between prints, its place in the room. Each is set as it is changed, so the wall
  // is seen changing beside it.
  import type { Align, LaidWall } from "./lib/api";
  import ArrangeFields from "./ArrangeFields.svelte";
  import CmInput from "./CmInput.svelte";
  import { WALL_LIMITS, arrangeHint, type WallChange } from "./lib/walls";

  let {
    wall,
    at,
    count,
    readOnly,
    onset,
    onmove,
    onremove,
    onclose,
    say,
  }: {
    wall: LaidWall;
    /** Its place in the room, from 0, and how many walls there are. */
    at: number;
    count: number;
    readOnly: boolean;
    onset: (change: WallChange) => void;
    onmove: (by: -1 | 1) => void;
    onremove: () => void;
    onclose: () => void;
    say: (text: string) => void;
  } = $props();

  const ALIGNS: [Align, string][] = [["top", "Tops"], ["centre", "Centres"], ["bottom", "Bottoms"]];

  function named(e: Event & { currentTarget: HTMLInputElement }) {
    const name = e.currentTarget.value.trim();
    if (name) onset({ name });
    else e.currentTarget.value = wall.name;
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions (Esc closes it from any of its fields) -->
<div class="wall-pop" role="dialog" aria-label="Wall settings" tabindex="-1" onkeydown={(e) => { if (e.key === "Escape") { e.stopPropagation(); onclose(); } }}>
  <span class="row name">
    <span class="lbl">Name</span>
    <input class="wname" value={wall.name} disabled={readOnly} aria-label="Wall name" onchange={named} />
    <span class="muted">wall {at + 1} of {count}</span>
    <button class="mini x" aria-label="Close" onclick={onclose}>✕</button>
  </span>
  <span class="row">
    <span class="lbl">Size</span>
    <CmInput value={wall.width_mm} range={WALL_LIMITS.width} label="Wall width" disabled={readOnly} onset={(width_mm) => onset({ width_mm })} onbad={say} />
    ×
    <CmInput value={wall.height_mm} range={WALL_LIMITS.height} label="Wall height" disabled={readOnly} onset={(height_mm) => onset({ height_mm })} onbad={say} />
    <span class="muted">cm, wide × high</span>
  </span>
  <span class="row">
    <span class="lbl">Layout</span>
    <ArrangeFields kind={wall.arrange.kind} disabled={readOnly} onset={(kind) => onset({ kind })} />
  </span>
  {#if arrangeHint(wall.arrange.kind)}<span class="muted small hint">{arrangeHint(wall.arrange.kind)}</span>{/if}
  <span class="row">
    <span class="lbl">Align</span>
    <span class="seg" role="group" aria-label="Align">
      {#each ALIGNS as [a, label] (a)}
        <button class="toggle" class:on={wall.arrange.align === a} aria-pressed={wall.arrange.align === a} disabled={readOnly} title="The {label.toLowerCase()} of a row's prints line up" onclick={() => onset({ align: a })}>{label}</button>
      {/each}
    </span>
    <span class="muted gap">Gap</span>
    <CmInput value={wall.arrange.gap_mm} range={WALL_LIMITS.gap} label="Gap" disabled={readOnly} onset={(gap_mm) => onset({ gap_mm })} onbad={say} />
    <span class="muted">cm</span>
  </span>
  {#if !readOnly}
    <span class="row end">
      <button class="mini" title="Move this wall back in the room" disabled={at <= 0} onclick={() => onmove(-1)}>← Move back</button>
      <button class="mini" title="Move this wall on in the room" disabled={at >= count - 1} onclick={() => onmove(1)}>Move on →</button>
      <button class="mini danger" title="Take this wall away: its prints flow onto the walls after it" disabled={count < 2} onclick={onremove}>Remove wall</button>
    </span>
  {/if}
</div>

<style>
  .wall-pop { position: absolute; top: 8px; left: 8px; width: 410px; max-width: calc(100% - 16px); max-height: calc(100% - 16px); box-sizing: border-box; overflow: auto; z-index: 20; display: flex; flex-direction: column; gap: 6px; padding: 8px 10px; background: #1c1c1e; border: 1px solid var(--line); border-radius: 6px; box-shadow: 0 6px 20px #0008; font-size: 12px; outline: none; }
  .row { display: flex; align-items: center; flex-wrap: wrap; gap: 6px; }
  .row.end { justify-content: flex-end; margin-top: 2px; }
  .x { margin-left: auto; }
  .muted { color: var(--muted); }
  .small { font-size: 11px; }
  .lbl { min-width: 42px; color: var(--muted); }
  .hint { margin: -3px 0 0 48px; }
  .gap { margin-left: 6px; }
  .wname { flex: 1 1 100px; min-width: 0; max-width: 190px; }
  .name { flex-wrap: nowrap; white-space: nowrap; }
  .seg { display: inline-flex; gap: 2px; }
  .toggle, .mini { padding: 2px 9px; font-size: 12px; }
  .toggle:disabled, .mini:disabled { opacity: 0.45; cursor: default; }
  .danger { color: #ff9b9b; }
</style>
