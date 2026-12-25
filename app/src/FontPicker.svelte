<!--
  The font of a text: a button that shows it in its own face, and a list to search with the
  machine's families grouped (those in this book, faces made for books, then serif, sans
  serif, script, display, monospace), each name in its own face. Type to narrow it, arrows
  to move, Enter to pick, Esc to leave it as it was.
-->
<script lang="ts" module>
  import type { FontFamily } from "./lib/api";
  /** The machine's fonts, read once a session. */
  let cached: FontFamily[] | null = null;
  let loading: Promise<FontFamily[]> | null = null;
</script>

<script lang="ts">
  import { onMount, tick } from "svelte";
  import * as api from "./lib/api";
  import { fontGroups, fontStack } from "./lib/textStyle";

  let {
    value,
    shown,
    empty,
    used = [],
    readOnly,
    onpick,
    onfamilies,
  }: {
    /** The font set; none: as the level above. */
    value: string | undefined;
    /** The font the text is set in now (`value`, or the level above's); none: the book's serif. */
    shown: string | null;
    /** What picking none means, as the list says it. */
    empty: string;
    /** Fonts already in this book. */
    used?: readonly string[];
    readOnly: boolean;
    onpick: (font: string | undefined) => void;
    /** The machine's families, once read. */
    onfamilies?: (f: FontFamily[]) => void;
  } = $props();

  let families = $state<FontFamily[]>(cached ?? []);
  onMount(async () => {
    if (cached) return onfamilies?.(cached);
    try {
      families = cached = await (loading ??= api.fonts());
      onfamilies?.(cached);
    } catch {
      loading = null;
    }
  });

  let open = $state(false);
  let query = $state("");
  let at = $state(0);
  let searchEl = $state<HTMLInputElement>();
  let listEl = $state<HTMLElement>();
  let rootEl = $state<HTMLElement>();

  const groups = $derived(open ? fontGroups(families, query, used) : []);
  /** The choices in the list's order: none first (unless searching), then each group's. */
  const choices = $derived<(string | undefined)[]>([...(query.trim() ? [] : [undefined]), ...groups.flatMap((g) => g.families.map((f) => f.name))]);
  const missing = $derived(!!value && families.length > 0 && !families.some((f) => f.name === value));

  async function show() {
    if (readOnly) return;
    open = true;
    query = "";
    at = Math.max(0, choices.indexOf(value));
    await tick();
    searchEl?.focus();
    scrollTo(at);
  }
  function pick(font: string | undefined) {
    open = false;
    if (font !== value) onpick(font);
  }
  function scrollTo(i: number) {
    listEl?.querySelector<HTMLElement>(`[data-i="${i}"]`)?.scrollIntoView({ block: "nearest" });
  }
  function key(e: KeyboardEvent) {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      at = Math.min(choices.length - 1, Math.max(0, at + (e.key === "ArrowDown" ? 1 : -1)));
      scrollTo(at);
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (choices.length) pick(choices[at]);
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      open = false;
    }
  }
  /** Over everything, by its button: above it or below, where there is more room. */
  function float(node: HTMLElement) {
    node.showPopover();
    const place = () => {
      const r = rootEl!.getBoundingClientRect();
      const [over, under] = [r.top - 12, innerHeight - r.bottom - 12];
      const up = over > under;
      node.style.left = `${Math.max(8, Math.min(innerWidth - node.offsetWidth - 8, r.left))}px`;
      node.style.top = up ? "auto" : `${r.bottom + 4}px`;
      node.style.bottom = up ? `${innerHeight - r.top + 4}px` : "auto";
      node.style.maxHeight = `${Math.min(420, Math.max(over, under))}px`;
    };
    place();
    addEventListener("resize", place);
    return { destroy: () => removeEventListener("resize", place) };
  }
  function outside(e: PointerEvent) {
    if (open && rootEl && !rootEl.contains(e.target as Node)) open = false;
  }
</script>

<svelte:window onpointerdown={outside} />

<span class="fp" bind:this={rootEl}>
  <button
    type="button"
    class="current"
    disabled={readOnly}
    aria-haspopup="listbox"
    aria-expanded={open}
    title={missing ? `${value}: not on this computer (it is set in the book's serif here)` : "The font: type to find one"}
    style="font-family:{fontStack(shown)}"
    onclick={() => (open ? (open = false) : show())}
  >{value ?? empty}{missing ? " (not here)" : ""}</button>
  {#if open}
    <div class="pop" popover="manual" use:float role="dialog" aria-label="Fonts">
      <input
        bind:this={searchEl}
        class="find"
        placeholder="Find a font"
        aria-label="Find a font"
        aria-controls="font-list"
        bind:value={query}
        oninput={() => (at = 0)}
        onkeydown={key}
      />
      <div class="list" id="font-list" role="listbox" bind:this={listEl} aria-label="Fonts">
        {#if !query.trim()}
          <button type="button" role="option" class="opt" class:on={at === 0} aria-selected={value === undefined} data-i="0" style="font-family:{fontStack(null)}" onclick={() => pick(undefined)}>{empty}</button>
        {/if}
        {#each groups as g, gi (g.title)}
          {@const base = groups.slice(0, gi).reduce((n, x) => n + x.families.length, query.trim() ? 0 : 1)}
          <div class="group" role="presentation">{g.title}</div>
          {#each g.families as f, k (g.title + f.name)}
            {@const i = base + k}
            <button type="button" role="option" class="opt" class:on={at === i} aria-selected={value === f.name} data-i={i} style="font-family:{fontStack(f.name)}" title={f.name} onclick={() => pick(f.name)}>{f.name}</button>
          {/each}
        {:else}
          <div class="none">No font has “{query.trim()}” in its name</div>
        {/each}
      </div>
    </div>
  {/if}
</span>

<style>
  .fp { position: relative; display: inline-block; min-width: 0; }
  .current { max-width: 190px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; padding: 3px 8px; background: var(--bg); border: 1px solid var(--line); border-radius: 4px; color: var(--text); font-size: 13px; text-align: left; cursor: pointer; }
  .current:disabled { opacity: 0.45; cursor: default; }
  .pop { position: fixed; inset: auto; margin: 0; box-sizing: border-box; width: 280px; color: var(--text); overflow: hidden; background: var(--panel); border: 1px solid var(--line); border-radius: 6px; box-shadow: 0 12px 30px #000a; padding: 6px; display: flex; flex-direction: column; gap: 6px; }
  .find { flex: none; padding: 4px 7px; background: var(--bg); border: 1px solid var(--line); border-radius: 4px; color: var(--text); font-size: 13px; }
  .list { flex: 1 1 auto; min-height: 0; overflow-y: auto; display: flex; flex-direction: column; }
  .group { flex: none; position: sticky; top: 0; background: var(--panel); color: var(--muted); font: 600 10px/1.8 "Segoe UI", sans-serif; text-transform: uppercase; letter-spacing: 0.05em; padding: 4px 4px 0; }
  .opt { flex: none; min-height: 26px; text-align: left; padding: 3px 6px; border: none; border-radius: 3px; background: none; color: var(--text); font-size: 15px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; cursor: pointer; content-visibility: auto; contain-intrinsic-size: auto 24px; }
  .opt:hover, .opt.on { background: var(--bg); }
  .opt[aria-selected="true"] { box-shadow: inset 2px 0 0 var(--queued); }
  .none { color: var(--muted); padding: 6px; font-size: 12px; }
</style>
