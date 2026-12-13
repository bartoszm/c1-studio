<script lang="ts">
  // How a wall arranges its prints: the layout, and its count of rows or of prints across.
  import type { ArrangeKind } from "./lib/api";
  import { LAYOUTS, countOf, kindOf, withCount, type LayoutType } from "./lib/walls";

  let { kind, disabled = false, onset }: { kind: ArrangeKind; disabled?: boolean; onset: (kind: ArrangeKind) => void } = $props();

  let count = $derived(countOf(kind));
</script>

<select aria-label="Layout" value={kind.type} {disabled} onchange={(e) => onset(kindOf(e.currentTarget.value as LayoutType, kind))}>
  {#each LAYOUTS as [type, name] (type)}<option value={type}>{name}</option>{/each}
</select>
{#if count}
  <input
    type="number"
    min="1"
    max={count.max}
    value={count.n}
    {disabled}
    aria-label={count.of === "rows" ? "Rows" : "Prints across"}
    onchange={(e) => {
      const next = withCount(kind, Number(e.currentTarget.value));
      e.currentTarget.value = String(countOf(next)?.n ?? "");
      onset(next);
    }}
  />
  <span class="muted">{count.of}</span>
{/if}

<style>
  select { font-size: 12px; }
  input { width: 46px; }
  .muted { color: var(--muted); }
</style>
