<script lang="ts">
  // The pool of a version, docked beside its sequence: every candidate photo, marked with
  // how this version uses it (in the sequence, as an alternate) and which other versions
  // do. Photos drag from here into the sequence; a tile dropped here leaves the sequence
  // (its photo stays in the pool), and grid photos dropped here join the pool. In a book's
  // tab a tile dropped here with Alt held is left out of that book only (`hint` says so).
  // Its left edge drags to make it wider, and it shows one to five photos per row (both kept);
  // Enter or a double click opens a photo in the viewer, which steps through those shown.
  import { tick, untrack } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import * as api from "./lib/api";
  import type { PoolScope, ProjectDoc, ProjectPhoto } from "./lib/api";
  import { dropHint, dropMarker, ghost } from "./lib/drag";
  import { pickAt, inOrder } from "./lib/selection";
  import { POOL_COLS_DEFAULT, POOL_COLS_MAX, poolCols, poolStep, stateText } from "./lib/projects";
  import { zoomKey, type Dragged } from "./lib/storyboard";
  import { POOL_DEFAULT, POOL_MIN, clampPool, storedPool } from "./lib/splitter";
  import { keepChoice, readKept } from "./lib/stored";
  import { sharpTiles } from "./lib/tiles.svelte";
  import Viewer from "./Viewer.svelte";

  let {
    multipleVersions, doc, photo, nameOf, used, others, readOnly, scope, version, dragged, hint, ondrag, ondrop, onmenu, oninsert, onalternate, onremove, onscope, onfold, onsay,
    viewing = $bindable(false),
  }: {
    multipleVersions: boolean;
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
    /** Bumped after edits in the library, for the viewer to read its photo again. */
    version: number;
    dragged: () => Dragged | null;
    /** What a drop of `what` here would do, said beside the pointer (Alt held: `alt`); none
     *  says nothing. */
    hint?: (what: Dragged, alt: boolean) => { text: string; local: boolean } | null;
    ondrag: (what: Dragged | null) => void;
    /** Slots dropped here (out of the sequence), or grid photos (into the pool); `alt`: with
     *  Alt held. */
    ondrop: (what: Dragged, alt: boolean) => void;
    onmenu: (keys: string[], e: MouseEvent) => void;
    /** Ctrl+Enter: into the sequence, after the slot focused there. */
    oninsert: (keys: string[]) => void;
    /** Shift+Enter: as alternates of the slot focused there, as a drop on its middle does. */
    onalternate: (keys: string[]) => void;
    /** Delete: out of the pool, once asked. */
    onremove: (keys: string[]) => void;
    onscope: (scope: PoolScope) => void;
    /** Fold the pool to a narrow rail, for room. */
    onfold: () => void;
    /** Something to tell the user, on the status line. */
    onsay: (text: string) => void;
    /** A photo of the pool is open in the viewer (the keys are the viewer's then). */
    viewing?: boolean;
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

  // How wide the pool is: dragged by its left edge, within what it and the board beside it
  // (the sequence, a book, walls) share. Not the whole row: the history's timeline is in it too.
  let wanted = $state(storedPool(readKept("project-pool-width")));
  let paneW = $state(0);
  $effect(() => {
    const board = aside.previousElementSibling;
    if (!board) return;
    const seen = new ResizeObserver(() => (paneW = board.clientWidth + aside.offsetWidth));
    seen.observe(board);
    seen.observe(aside);
    return () => seen.disconnect();
  });
  /** A kept width wider than the tab has room for now comes back when the window grows. */
  let width = $derived(paneW ? clampPool(wanted, paneW) : wanted);
  function setWidth(px: number, keep = true) {
    wanted = clampPool(px, paneW || 10_000);
    if (keep) keepChoice("project-pool-width", String(wanted));
  }
  let splitting = $state(false);
  function splitStart(e: PointerEvent) {
    if (e.button !== 0) return;
    // Or a quick pull starts a drag of the pool's picked photo instead, which ends this one.
    e.preventDefault();
    const handle = e.currentTarget as HTMLElement;
    handle.setPointerCapture(e.pointerId);
    const [startX, start] = [e.clientX, width];
    splitting = true;
    // Dragged left, the pool grows.
    const move = (ev: PointerEvent) => setWidth(start + (startX - ev.clientX), false);
    const end = () => {
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", end);
      handle.removeEventListener("pointercancel", end);
      splitting = false;
      setWidth(wanted);
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", end);
    handle.addEventListener("pointercancel", end);
  }
  function splitKey(e: KeyboardEvent) {
    const step = e.shiftKey ? 80 : 20;
    if (e.key === "ArrowLeft") setWidth(width + step);
    else if (e.key === "ArrowRight") setWidth(width - step);
    else if (e.key === "Home") setWidth(POOL_DEFAULT);
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  // How many photos a row shows: fewer, bigger.
  let cols = $state(poolCols(readKept("project-pool-cols")));
  function setCols(n: number) {
    cols = poolCols(String(n));
    keepChoice("project-pool-cols", String(cols));
  }
  // Ctrl+wheel over the pool: bigger (fewer per row) or smaller. Not a passive listener: the
  // page must not zoom.
  $effect(() => {
    const turn = (e: WheelEvent) => {
      if (!(e.ctrlKey || e.metaKey) || !e.deltaY) return;
      e.preventDefault();
      e.stopPropagation();
      untrack(() => setCols(cols + (e.deltaY < 0 ? -1 : 1)));
    };
    aside.addEventListener("wheel", turn, { passive: false });
    return () => aside.removeEventListener("wheel", turn);
  });
  /** A tile's width, about: what the row leaves each (padding 8, gaps 6). */
  let tileW = $derived((width - 16 - 6 * (cols - 1)) / cols);
  let itemsEl = $state<HTMLElement>();
  const sharp = sharpTiles({ board: () => itemsEl, size: () => tileW, deps: () => keys, key: "key" });

  // The viewer, over a pool photo; it steps through the photos shown that the library has.
  let looking = $state<string | null>(null);
  $effect(() => {
    viewing = looking !== null;
  });
  const rowOf = (k: string | undefined) => (k === undefined ? undefined : (photo(k)?.row ?? undefined));
  let lookable = $derived(looking ? keys.filter((k) => rowOf(k) !== undefined) : []);
  // The photo shown gone (out of the pool or the library, hidden by the filter): the viewer
  // closes, and the keys are the pool's again.
  $effect(() => {
    if (looking && !lookable.includes(looking)) void closeViewer();
  });
  /** Opens the photo `k` in the viewer. */
  export function open(k: string) {
    if (rowOf(k) === undefined) return onsay("This photo is not in the library");
    looking = k;
  }
  const tileOf = (k: string) => aside.querySelector<HTMLElement>(`[data-key="${CSS.escape(k)}"]`);
  /** Only `k` picked, and in focus: where the viewer is, and where it leaves the pool. */
  function only(k: string) {
    picked.clear();
    picked.add(k);
    focusKey = k;
    anchor = keys.indexOf(k);
  }
  async function closeViewer() {
    const was = looking;
    looking = null;
    if (!was) return;
    await tick();
    const el = keys.includes(was) ? tileOf(was) : null;
    if (!el) return aside.querySelector<HTMLElement>(".item[tabindex='0']")?.focus();
    el.focus({ preventScroll: true });
    el.scrollIntoView({ block: "nearest" });
  }

  function key(e: KeyboardEvent) {
    if (looking) {
      // The viewer's keys: Enter or Space would press the tile under it.
      if (e.key === "Enter" || e.key === " ") e.preventDefault();
      return;
    }
    const z = zoomKey(e);
    if (z !== null) {
      // Ctrl+plus, Ctrl+minus, Ctrl+0: the pool's tiles, not the sequence's.
      setCols(z === "fit" ? POOL_COLS_DEFAULT : cols - z);
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    // The photos' own keys: the header's fields and the edge keep theirs.
    if (!(e.target as Element | null)?.closest?.(".items")) return;
    const i = focusKey === null ? -1 : keys.indexOf(focusKey);
    const by = { ArrowRight: 1, ArrowLeft: -1, ArrowDown: cols, ArrowUp: -cols }[e.key];
    if (e.key === "Delete" || e.key === "Backspace") {
      if (focusKey && !readOnly) onremove(taking(focusKey));
    } else if (e.key === "Enter" && e.shiftKey) {
      if (focusKey && !readOnly) onalternate(taking(focusKey));
    } else if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      if (focusKey && !readOnly) oninsert(taking(focusKey));
    } else if (e.key === "Enter") {
      if (focusKey) open(focusKey);
    } else if (by !== undefined && !e.altKey && keys.length) {
      const to = poolStep(i, by, cols, keys.length);
      pick(to, e);
      const el = tileOf(keys[to]);
      el?.focus({ preventScroll: true });
      el?.scrollIntoView({ block: "nearest" });
    } else return;
    // The pool's own: the storyboard's keys must not act on it too.
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<aside
  class="pool"
  class:splitting
  style:width="{width}px"
  bind:this={aside}
  aria-label="Pool: the candidate photos of this version"
  ondragover={over}
  ondragleave={(e) => { if (!aside.contains(e.relatedTarget as Node | null)) { mark.set(null); words.hide(); } }}
  ondragend={() => words.hide()}
  ondrop={drop}
  onkeydown={key}
>
  <!-- A window splitter: a separator that can be focused and moved with the arrow keys. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div
    class="edge"
    role="separator"
    aria-orientation="vertical"
    aria-label="Width of the pool"
    aria-valuemin={POOL_MIN}
    aria-valuenow={width}
    tabindex="0"
    title="Drag to make the pool wider; arrow keys too, Home resets"
    onpointerdown={splitStart}
    onkeydown={splitKey}
    ondblclick={() => setWidth(POOL_DEFAULT)}
  ></div>
  <div class="head">
    <b>Project photos</b>
    <span class="muted">{doc.pool.length}</span>
    <button class="fold" aria-label="Fold the pool" title="Fold the pool to a narrow rail, for room (Ctrl+Alt+B)" onclick={onfold}>»</button>
    <label class="unused" title="Only the photos this version's sequence does not use">
      <input type="checkbox" bind:checked={unusedOnly} /> Unused in Story ({unusedCount})
    </label>
    <!-- As the grid's tile size in the header: − and + around a size slider (bigger to the
         right), then the count per row in a box of its own. At an end − or + is only dimmed
         (setCols clamps): a disabled button would drop the focus, and Ctrl+plus with it. -->
    <span class="per" title="Photo size: Ctrl+wheel over the pool, Ctrl+plus and Ctrl+minus; Ctrl+0 resets">
      <button aria-label="Smaller photos" aria-disabled={cols >= POOL_COLS_MAX} onclick={() => setCols(cols + 1)}>−</button>
      <input
        type="range"
        aria-label="Photo size"
        min="1"
        max={POOL_COLS_MAX}
        step="1"
        value={POOL_COLS_MAX + 1 - cols}
        oninput={(e) => setCols(POOL_COLS_MAX + 1 - +e.currentTarget.value)}
        onchange={(e) => e.currentTarget.blur()}
      />
      <button aria-label="Bigger photos" aria-disabled={cols <= 1} onclick={() => setCols(cols - 1)}>+</button>
      <label title="Photos per row, 1 to {POOL_COLS_MAX}">
        <input
          type="number"
          min="1"
          max={POOL_COLS_MAX}
          value={cols}
          onchange={(e) => { setCols(poolCols(e.currentTarget.value)); e.currentTarget.value = String(cols); }}
          onkeydown={(e) => { if (e.key === "Enter" || e.key === "Escape") e.currentTarget.blur(); }}
        />
        per row
      </label>
    </span>
    {#if multipleVersions}
      <label class="scope" title="Where photos added to this pool go too: the project's default, which Add to project… can change each time">
        New photos go to
        <select value={scope} disabled={readOnly} onchange={(e) => onscope(e.currentTarget.value as PoolScope)}>
          <option value="all">every version</option>
          <option value="this">this version</option>
        </select>
      </label>
    {/if}
  </div>
  <div class="items" style:--cols={cols} bind:this={itemsEl} role="listbox" aria-multiselectable="true" aria-label="Pool photos">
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
        title="{nameOf(k)}{entry.note ? `\n${entry.note}` : ''}{st ? `\n${st}` : ''}\nEnter or double-click: the viewer"
        tabindex={focusKey === k || (focusKey === null && i === 0) ? 0 : -1}
        draggable={!readOnly}
        ondragstart={(e) => start(e, k)}
        onclick={(e) => pick(i, e)}
        ondblclick={() => open(k)}
        oncontextmenu={(e) => { e.preventDefault(); if (!picked.has(k)) pick(i, e); onmenu(taking(k), e); }}
      >
        {#if ph?.row != null}
          <img src={api.thumbUrl(ph.row)} alt="" loading="lazy" decoding="async" draggable="false" />
          {#if sharp.has(k)}
            <!-- A big tile: the preview over the thumbnail, shown once it has arrived. -->
            <img class="sharp" src={api.previewUrl(ph.row)} alt="" decoding="async" draggable="false" onload={(e) => e.currentTarget.classList.add("ready")} />
          {/if}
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
  <p class="hint">Enter to preview · Ctrl+Enter to add to Story</p>
</aside>

{#if looking}
  {@const at = lookable.indexOf(looking)}
  {@const row = rowOf(lookable[at])}
  {#if row !== undefined}
    <Viewer
      {row}
      next={rowOf(lookable[at + 1])}
      {version}
      blocked={false}
      onclose={closeViewer}
      onstep={(d) => {
        const k = lookable[at + d];
        if (k) {
          looking = k;
          only(k);
        }
      }}
    />
  {/if}
{/if}

<style>
  .pool { position: relative; flex: none; display: flex; flex-direction: column; min-height: 0; border-left: 1px solid var(--line); background: #222; }
  .pool.splitting { user-select: none; }
  .edge { position: absolute; left: -3px; top: 0; bottom: 0; width: 7px; z-index: 2; cursor: col-resize; outline: none; }
  .edge:hover, .edge:focus-visible, .splitting .edge { background: var(--queued); opacity: 0.6; }
  .pool:global(.drop-pool) { box-shadow: inset 0 0 0 2px var(--queued); }
  .head { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 8px; padding: 6px 10px; border-bottom: 1px solid var(--line); }
  .fold { order: -1; padding: 0 6px; border-radius: 3px; color: var(--muted); }
  .fold:hover { background: var(--hover); color: var(--text); }
  .muted { color: var(--muted); }
  .per { display: inline-flex; flex-wrap: wrap; max-width: 100%; align-items: center; gap: 4px; font-size: 12px; color: var(--muted); }
  .per label { display: inline-flex; align-items: center; gap: 4px; margin-left: 4px; white-space: nowrap; }
  .per input[type="range"] { width: 56px; accent-color: var(--accent); }
  .per input[type="number"] { width: 34px; font: inherit; color: var(--text); background: var(--bg); border: 1px solid var(--line); border-radius: 3px; }
  .per button { width: 22px; height: 22px; padding: 0; border-radius: 3px; color: var(--muted); }
  .per button:hover:not([aria-disabled="true"]) { background: var(--hover); color: var(--text); }
  .per button[aria-disabled="true"] { opacity: 0.4; cursor: default; }
  .unused, .scope { font-size: 12px; color: var(--muted); display: inline-flex; align-items: center; gap: 4px; }
  .scope { flex-wrap: wrap; }
  .scope select { font: inherit; color: var(--text); background: var(--bg); border: 1px solid var(--line); border-radius: 3px; }
  .items { flex: 1; overflow: auto; padding: 8px; display: grid; grid-template-columns: repeat(var(--cols), minmax(0, 1fr)); gap: 6px; align-content: start; }
  .item { position: relative; aspect-ratio: 1; display: flex; align-items: center; justify-content: center; padding: 3px; background: var(--panel); border: 2px solid transparent; border-radius: 4px; cursor: grab; outline: none; }
  .item:focus-visible, .item.focus { border-color: var(--queued); }
  .item.picked { background: #2b3a4d; }
  .item.used img { opacity: 0.45; }
  /* The thumbnail scaled to the tile, bigger than it too; the preview over it, hidden until
     it has arrived whatever a used photo's opacity is, hence !important. */
  .item img { width: 100%; height: 100%; min-width: 0; min-height: 0; object-fit: contain; }
  .item img.sharp { position: absolute; inset: 3px; width: calc(100% - 6px); height: calc(100% - 6px); transition: opacity 0.15s; }
  .item img.sharp:not(:global(.ready)) { opacity: 0 !important; }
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
