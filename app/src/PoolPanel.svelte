<script lang="ts">
  // The pool of a version, docked beside its sequence: every candidate photo, marked with
  // how this version uses it (in the sequence, as an alternate) and which other versions
  // do. Photos drag from here into the sequence; a tile dropped here leaves the sequence
  // (its photo stays in the pool), and grid photos dropped here join the pool. In a book's
  // tab a tile dropped here with Alt held is left out of that book only (`hint` says so).
  import { untrack } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import * as api from "./lib/api";
  import type { PoolScope, ProjectDoc, ProjectPhoto } from "./lib/api";
  import { dropHint, dropMarker, ghost } from "./lib/drag";
  import { pickAt, inOrder } from "./lib/selection";
  import { stateText } from "./lib/projects";
  import type { Dragged } from "./lib/storyboard";

  let {
    doc, photo, nameOf, used, others, readOnly, scope, dragged, hint, ondrag, ondrop, onmenu, oninsert, onalternate, onremove, onscope, onfold,
  }: {
    doc: ProjectDoc;
    photo: (key: string) => ProjectPhoto | undefined;
    nameOf: (key: string) => string;
    /** How this version's sequence uses each photo. */
    used: Map<string, "chosen" | "alternate">;
    /** The other versions whose sequence uses each photo, by name. */
    others: Map<string, string[]>;
    readOnly: boolean;
    /** Where photos added go by default: the project's setting. */
    scope: PoolScope;
    dragged: () => Dragged | null;
    /** What a drop of `what` here would do, said beside the pointer (Alt held: `alt`); none
     *  says nothing. */
    hint?: (what: Dragged, alt: boolean) => { text: string; local: boolean } | null;
    ondrag: (what: Dragged | null) => void;
    /** Slots dropped here (out of the sequence), or grid photos (into the pool); `alt`: with
     *  Alt held. */
    ondrop: (what: Dragged, alt: boolean) => void;
    onmenu: (keys: string[], e: MouseEvent) => void;
    /** Enter or a double click: into the sequence, after the slot focused there. */
    oninsert: (keys: string[]) => void;
    /** Shift+Enter: as alternates of the slot focused there, as a drop on its middle does. */
    onalternate: (keys: string[]) => void;
    /** Delete: out of the pool, once asked. */
    onremove: (keys: string[]) => void;
    onscope: (scope: PoolScope) => void;
    /** Fold the pool to a narrow rail, for room. */
    onfold: () => void;
  } = $props();

  let unusedOnly = $state(false);
  let unusedCount = $derived(doc.pool.filter((e) => !used.has(e.photo.key)).length);
  let shown = $derived(unusedOnly ? doc.pool.filter((e) => !used.has(e.photo.key)) : doc.pool);
  let keys = $derived(shown.map((e) => e.photo.key));
  const picked = new SvelteSet<string>();
  let anchor: number | null = null;
  let focusKey = $state<string | null>(null);
  let aside: HTMLElement;
  const mark = dropMarker();

  /** The photos an action takes: those picked, else the one clicked. */
  const taking = (key: string) => (picked.has(key) ? inOrder(keys, picked) : [key]);

  function pick(i: number, e: MouseEvent | KeyboardEvent) {
    anchor = pickAt(picked, anchor, i, (k) => keys[k], { add: e.ctrlKey || e.metaKey, range: e.shiftKey }, focusKey ?? undefined);
    focusKey = keys[i];
  }

  function start(e: DragEvent, key: string) {
    if (readOnly || !e.dataTransfer) return e.preventDefault();
    const ks = taking(key);
    ondrag({ type: "photos", keys: ks });
    e.dataTransfer.setData("text/plain", `${ks.length} photos`);
    e.dataTransfer.effectAllowed = "copy";
    const img = (e.currentTarget as Element).querySelector("img");
    if (img) ghost(e.dataTransfer, img);
  }

  function over(e: DragEvent) {
    const what = dragged();
    if (!what || what.type === "photos" || readOnly) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = what.type === "slots" ? "move" : "copy";
    mark.set(aside, "drop-pool");
    const said = hint?.(what, e.altKey);
    if (said) words.show(said.text, e.clientX, e.clientY, said.local);
    else words.hide();
  }
  const words = dropHint();

  function drop(e: DragEvent) {
    const what = dragged();
    const marked = !!mark.get();
    mark.set(null);
    words.hide();
    ondrag(null);
    if (!what || !marked) return;
    e.preventDefault();
    ondrop(what, e.altKey);
  }

  // A photo the filter hides, or one taken out, is no longer the focused one nor picked:
  // Delete must not offer to remove a photo not on screen.
  $effect(() => {
    const on = new Set(keys);
    untrack(() => {
      if (focusKey !== null && !on.has(focusKey)) focusKey = null;
      for (const k of [...picked]) if (!on.has(k)) picked.delete(k);
    });
  });

  function key(e: KeyboardEvent) {
    // The photos' own keys: the header's checkbox and select keep theirs.
    if (!(e.target as Element | null)?.closest?.(".items")) return;
    const i = focusKey === null ? -1 : keys.indexOf(focusKey);
    if (e.key === "Delete" || e.key === "Backspace") {
      if (focusKey && !readOnly) onremove(taking(focusKey));
    } else if (e.key === "Enter" && e.shiftKey) {
      if (focusKey && !readOnly) onalternate(taking(focusKey));
    } else if (e.key === "Enter") {
      if (focusKey && !readOnly) oninsert(taking(focusKey));
    } else if ((e.key === "ArrowRight" || e.key === "ArrowLeft") && !e.altKey && keys.length) {
      const to = Math.max(0, Math.min(keys.length - 1, i + (e.key === "ArrowRight" ? 1 : -1)));
      pick(to, e);
      aside.querySelector<HTMLElement>(`[data-key="${CSS.escape(keys[to])}"]`)?.focus();
    } else return;
    // The pool's own: the storyboard's keys must not act on it too.
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<aside
  class="pool"
  bind:this={aside}
  aria-label="Pool: the candidate photos of this version"
  ondragover={over}
  ondragleave={(e) => { if (!aside.contains(e.relatedTarget as Node | null)) { mark.set(null); words.hide(); } }}
  ondragend={() => words.hide()}
  ondrop={drop}
  onkeydown={key}
>
  <div class="head">
    <b>Pool</b>
    <span class="muted">{doc.pool.length}</span>
    <button class="fold" aria-label="Fold the pool" title="Fold the pool to a narrow rail, for room (Ctrl+Alt+B)" onclick={onfold}>»</button>
    <label class="unused" title="Only the photos this version's sequence does not use">
      <input type="checkbox" bind:checked={unusedOnly} /> unused only ({unusedCount})
    </label>
    <label class="scope" title="Where photos added to this pool go too: the project's default, which Add to project… can change each time">
      New photos go to
      <select value={scope} disabled={readOnly} onchange={(e) => onscope(e.currentTarget.value as PoolScope)}>
        <option value="all">every version</option>
        <option value="this">this version</option>
      </select>
    </label>
  </div>
  <div class="items" role="listbox" aria-multiselectable="true" aria-label="Pool photos">
    {#each shown as entry, i (entry.photo.key)}
      {@const k = entry.photo.key}
      {@const ph = photo(k)}
      {@const u = used.get(k)}
      {@const o = others.get(k)}
      {@const st = stateText(ph?.state)}
      <!-- svelte-ignore a11y_click_events_have_key_events (the pool's keys are on the aside) -->
      <div
        class="item"
        class:used={u === "chosen"}
        class:picked={picked.has(k)}
        class:focus={focusKey === k}
        data-key={k}
        role="option"
        aria-selected={picked.has(k)}
        aria-label="{nameOf(k)}{u ? (u === 'chosen' ? ', in the sequence' : ', an alternate') : ', unused'}{o ? `, also used in ${o.join(', ')}` : ''}{st ? `, ${st}` : ''}"
        title="{nameOf(k)}{entry.note ? `\n${entry.note}` : ''}{st ? `\n${st}` : ''}"
        tabindex={focusKey === k || (focusKey === null && i === 0) ? 0 : -1}
        draggable={!readOnly}
        ondragstart={(e) => start(e, k)}
        onclick={(e) => pick(i, e)}
        ondblclick={() => !readOnly && oninsert(taking(k))}
        oncontextmenu={(e) => { e.preventDefault(); if (!picked.has(k)) pick(i, e); onmenu(taking(k), e); }}
      >
        {#if ph?.row != null}
          <img src={api.thumbUrl(ph.row)} alt="" loading="lazy" decoding="async" draggable="false" />
        {:else}
          <span class="gone">{nameOf(k)}</span>
        {/if}
        <span class="marks">
          {#if u}<span class="use {u}">{u === "chosen" ? "in sequence" : "alternate"}</span>{/if}
          {#if ph && ph.state !== "Ok"}<span class="use state">{ph.state}</span>{/if}
        </span>
        {#if o}<span class="elsewhere" title="Used in {o.join(', ')}">in {o.join(", ")}</span>{/if}
        {#if entry.note}<span class="noted" aria-hidden="true">✎</span>{/if}
      </div>
    {:else}
      <p class="empty">
        {doc.pool.length ? "Every photo of the pool is in the sequence." : "No photos yet. Drag photos here from the grid below, or right-click them there: Add to project…"}
      </p>
    {/each}
  </div>
  <p class="hint">Drop a tile here to take it out of the sequence; its photo stays in the pool.</p>
</aside>

<style>
  .pool { width: 268px; flex: none; display: flex; flex-direction: column; min-height: 0; border-left: 1px solid var(--line); background: #222; }
  .pool:global(.drop-pool) { box-shadow: inset 0 0 0 2px var(--queued); }
  .head { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 8px; padding: 6px 10px; border-bottom: 1px solid var(--line); }
  .fold { order: -1; padding: 0 6px; border-radius: 3px; color: var(--muted); }
  .fold:hover { background: var(--hover); color: var(--text); }
  .muted { color: var(--muted); }
  .unused, .scope { font-size: 12px; color: var(--muted); display: inline-flex; align-items: center; gap: 4px; }
  .scope select { font: inherit; color: var(--text); background: var(--bg); border: 1px solid var(--line); border-radius: 3px; }
  .items { flex: 1; overflow: auto; padding: 8px; display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 6px; align-content: start; }
  .item { position: relative; aspect-ratio: 1; display: flex; align-items: center; justify-content: center; padding: 3px; background: var(--panel); border: 2px solid transparent; border-radius: 4px; cursor: grab; outline: none; }
  .item:focus-visible, .item.focus { border-color: var(--queued); }
  .item.picked { background: #2b3a4d; }
  .item.used img { opacity: 0.45; }
  .item img { max-width: 100%; max-height: 100%; object-fit: contain; }
  .gone { font-size: 10px; color: var(--muted); overflow-wrap: anywhere; text-align: center; }
  .marks { position: absolute; left: 2px; top: 2px; display: flex; flex-direction: column; align-items: flex-start; gap: 1px; }
  .use { font-size: 9px; padding: 0 4px; border-radius: 3px; background: rgb(0 0 0 / 80%); }
  .use.alternate { color: #f0c674; }
  .use.state { color: var(--error); }
  .elsewhere { position: absolute; left: 2px; right: 2px; bottom: 2px; font-size: 9px; padding: 0 4px; border-radius: 3px; background: rgb(0 0 0 / 80%); color: #9cc3e8; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .noted { position: absolute; right: 3px; top: 2px; font-size: 11px; }
  .empty { grid-column: 1 / -1; color: var(--muted); font-size: 12px; margin: 8px 2px; }
  .hint { margin: 0; padding: 6px 10px; font-size: 11px; color: var(--muted); border-top: 1px solid var(--line); }
</style>
