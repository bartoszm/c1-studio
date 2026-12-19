<script lang="ts">
  import type { SvelteSet } from "svelte/reactivity";
  import type { Filter, QueryResult } from "./lib/api";
  import { dayOf, dayStart } from "./lib/around";
  import { dateTree } from "./lib/dates";
  import { rangeText } from "./lib/filterTerms";
  import type { Node } from "./lib/tree";
  import Tree from "./Tree.svelte";

  // The Dates section of the sidebar, under its heading.
  let { open, filter, facets, expanded, onfilter }: {
    /** Unfolded; folded, a custom range being typed stays for when it opens again. */
    open: boolean;
    filter: Filter;
    facets: QueryResult["facets"] | undefined;
    /** The tree branches open, shared with the other trees of the sidebar. */
    expanded: SvelteSet<string>;
    /** Changes these fields of the filter, and shows what it selects. */
    onfilter: (patch: Partial<Filter>) => void;
  } = $props();

  // Dates: the tree of years, months and weeks, or a custom range of days. Picking one
  // lets go of the other, so the filter never asks for dates that contradict.
  let dateNodes = $derived(
    dateTree(facets?.year ?? [], facets?.month ?? [], facets?.week ?? []),
  );
  let dateSelected = $derived(
    filter.week ? "d:" + filter.week : filter.month ? "d:" + filter.month : filter.year ? "d:" + filter.year : undefined,
  );

  /** A year, month or week: it opens to show what is under it. Picking the one picked
   *  goes up a level. */
  function pickDate(node: Node) {
    const v = node.value;
    const at = (key: string) => ({
      year: +key.slice(0, 4),
      month: key.length >= 7 ? key.slice(0, 7) : undefined,
      week: key.length > 7 ? key : undefined,
      captured: undefined,
    });
    if (dateSelected === node.key) {
      const up = v.length > 7 ? v.slice(0, 7) : v.length > 4 ? v.slice(0, 4) : "";
      onfilter(up ? at(up) : { year: undefined, month: undefined, week: undefined });
    } else {
      expanded.add(node.key);
      onfilter(at(v));
    }
  }

  // Range ends are local days (`dayOf`, `dayStart` in lib/around.ts).
  let rangeFrom = $derived(filter.captured?.from === undefined ? "" : dayOf(filter.captured.from));
  let rangeTo = $derived(filter.captured?.to === undefined ? "" : dayOf(filter.captured.to));

  /** Days `from` to `to`, both included; "" leaves that end open. */
  function setRange(from: string, to: string) {
    // Typing a year in a date box passes through 0002, 0020…: wait for a whole one.
    if ([from, to].some((d) => d && +d.slice(0, 4) < 1800)) return;
    if (from && to && from > to) [from, to] = [to, from];
    const captured = from || to
      ? { from: from ? dayStart(from) : undefined, to: to ? dayStart(to, 1) - 1 : undefined }
      : undefined;
    onfilter(captured ? { captured, year: undefined, month: undefined, week: undefined } : { captured });
  }

  /** The custom range being typed, both ends optional; null while closed. */
  let custom = $state<{ from: string; to: string } | null>(null);
  function openCustom() {
    custom = custom ? null : { from: rangeFrom, to: rangeTo };
  }
  function closeOnEscape(e: KeyboardEvent) {
    if (e.key === "Escape") custom = null;
  }
  function applyCustom(e?: Event) {
    e?.preventDefault();
    if (!custom) return;
    setRange(custom.from, custom.to);
    custom = null;
  }

  // Ranges ending today, left open so photos taken later today join.
  const PRESETS: [string, number][] = [["7 days", 7], ["30 days", 30], ["90 days", 90], ["365 days", 365]];
  function presetFrom(days: number) {
    return dayOf(dayStart(dayOf(Date.now()), 1 - days));
  }
  const isPreset = (days: number) => rangeFrom === presetFrom(days) && rangeTo === "";
</script>

{#if open}
  <Tree nodes={dateNodes} selected={dateSelected} {expanded} onpick={pickDate} />
  <div class="custom">
    {#if filter.captured}
      <button class="range-on" class:open={custom} title="Change the range" onclick={openCustom}>
        {rangeText(filter.captured)}
      </button>
      <button class="drop" title="Any date" onclick={() => { custom = null; setRange("", ""); }}>×</button>
    {:else}
      <button class:open={custom} onclick={openCustom}>Custom range…</button>
    {/if}
  </div>
  {#if custom}
    <form class="range" onsubmit={applyCustom}>
      <label>From <input type="date" bind:value={custom.from} onkeydown={closeOnEscape} /></label>
      <label>To <input type="date" bind:value={custom.to} onkeydown={closeOnEscape} /></label>
      <p class="hint">Either end can stay empty: from a day on, or up to one.</p>
      <div class="presets">
        Last
        {#each PRESETS as [name, days]}
          <button type="button" class:on={isPreset(days)} onclick={() => { custom = null; setRange(presetFrom(days), ""); }}>
            {name}
          </button>
        {/each}
      </div>
      <div class="actions">
        <button type="button" onclick={() => (custom = null)}>Cancel</button>
        <button type="submit" class="primary">Apply</button>
      </div>
    </form>
  {/if}
{/if}
