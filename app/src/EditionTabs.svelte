<script lang="ts">
  // The Projects tab's workspace tabs: the Story (the version's sequence) and each book or
  // exhibition's walls (edition) laying it out, with how many changes of its own it has against the story.
  // A book's menu (right-click, or Shift+F10 on its tab) duplicates, renames or deletes it.
  // The arrows move between the tabs, as a tab list's do.
  import type { EditionId, EditionInfo } from "./lib/api";

  let { editions, tab, others, onselect, onmenu, onnew, onothers }: {
    /** The books laying out the version shown, oldest first. */
    editions: EditionInfo[];
    /** "story", or the book open. */
    tab: "story" | EditionId;
    /** How many books lay out the project's other versions. */
    others: number;
    onselect: (tab: "story" | EditionId) => void;
    onmenu: (id: EditionId, at: { x: number; y: number }) => void;
    /** A new book, or walls. */
    onnew: (kind: "book" | "walls") => void;
    onothers: (at: { x: number; y: number }) => void;
  } = $props();

  let list = $state<HTMLElement>();
  const ids = $derived<("story" | EditionId)[]>(["story", ...editions.map((e) => e.id)]);

  function key(e: KeyboardEvent) {
    const at = ids.indexOf(tab);
    let to = -1;
    if (e.key === "ArrowRight") to = (at + 1) % ids.length;
    else if (e.key === "ArrowLeft") to = (at - 1 + ids.length) % ids.length;
    else if (e.key === "Home") to = 0;
    else if (e.key === "End") to = ids.length - 1;
    else if ((e.key === "F10" && e.shiftKey) || e.key === "ContextMenu") {
      if (tab === "story") return;
      const r = list?.querySelector<HTMLElement>(`[data-tab="${tab}"]`)?.getBoundingClientRect();
      if (r) onmenu(tab, { x: r.left + 8, y: r.bottom + 2 });
      e.preventDefault();
      return;
    } else return;
    e.preventDefault();
    e.stopPropagation();
    onselect(ids[to]);
    list?.querySelector<HTMLElement>(`[data-tab="${ids[to]}"]`)?.focus();
  }
  const below = (e: MouseEvent) => {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    return { x: r.left, y: r.bottom + 2 };
  };
</script>

<div class="edition-tabs">
  <!-- svelte-ignore a11y_interactive_supports_focus (each tab takes the focus, as a tab list's do) -->
  <div class="list" role="tablist" aria-label="Story, books and walls" tabindex="-1" bind:this={list} onkeydown={key}>
    <button class="tab" class:on={tab === "story"} role="tab" aria-selected={tab === "story"} tabindex={tab === "story" ? 0 : -1} data-tab="story" title="The story: the shared sequence for books and exhibitions" onclick={() => onselect("story")}>Story</button>
    {#each editions as e (e.id)}
      <button
        class="tab"
        class:on={tab === e.id}
        role="tab"
        aria-selected={tab === e.id}
        tabindex={tab === e.id ? 0 : -1}
        data-tab={e.id}
        title="{e.kind === 'walls' ? 'Walls' : 'Book'} “{e.meta.name}”{e.changes ? ` · ${e.changes} change${e.changes === 1 ? '' : 's'} vs story` : ' · follows the story'} (right-click: duplicate, rename, delete)"
        onclick={() => onselect(e.id)}
        oncontextmenu={(ev) => { ev.preventDefault(); onmenu(e.id, { x: ev.clientX, y: ev.clientY }); }}
      ><span class="kind">{e.kind === "walls" ? "Walls:" : "Book:"}</span>{e.meta.name || "Untitled"}{#if e.changes}<i class="count" aria-label="{e.changes} change{e.changes === 1 ? '' : 's'} vs story">{e.changes}</i>{/if}</button>
    {/each}
  </div>
  <button class="add" title="A new book laying out this version's story" onclick={() => onnew("book")}>+ Book</button>
  <button class="add" title="An exhibition: this version's story hung on the walls of a room" onclick={() => onnew("walls")}>+ Walls</button>
  {#if others}
    <button class="other" aria-haspopup="menu" title="Books and exhibitions for other versions" onclick={(e) => onothers(below(e))}>{others} in other versions ▾</button>
  {/if}
</div>

<style>
  .edition-tabs { flex: none; display: flex; align-items: flex-end; gap: 4px; padding: 4px 12px 0; border-bottom: 1px solid var(--line); background: #1d1d1d; min-width: 0; }
  .list { display: flex; align-items: flex-end; gap: 2px; min-width: 0; overflow-x: auto; overflow-y: hidden; outline: none; }
  .tab { flex: none; display: inline-flex; align-items: center; gap: 5px; padding: 4px 12px 5px; border: 1px solid transparent; border-bottom: 0; border-radius: 5px 5px 0 0; color: var(--muted); font-size: 12px; max-width: 240px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .tab:hover { color: var(--text); background: var(--hover); }
  .tab.on { color: var(--text); background: var(--bg); border-color: var(--line); margin-bottom: -1px; padding-bottom: 6px; }
  .tab:focus-visible, .add:focus-visible, .other:focus-visible { outline: 2px solid var(--queued); outline-offset: -2px; }
  .kind { color: var(--muted); }
  .count { font-style: normal; min-width: 16px; padding: 0 5px; border-radius: 8px; font-size: 10px; line-height: 15px; text-align: center; background: #ffc46b; color: #221; }
  .add, .other { flex: none; padding: 3px 9px 5px; font-size: 12px; color: var(--muted); border-radius: 5px 5px 0 0; }
  .add:hover, .other:hover { color: var(--text); background: var(--hover); }
  .other { margin-left: auto; }
</style>
