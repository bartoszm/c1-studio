<!--
  A book's Text styles: how each kind of its texts looks (font, size, colour, alignment, line
  spacing), where each goes when no one moved it (its default box), and which pages show
  their numbers. The pages behind follow as you change it.

  The window keeps what you set as you set it: nothing here is drawn again from the book
  while it is open, so a field never jumps under the cursor. Each change goes to the book
  at once (a colour being picked, a little later); a run of them is one step to undo.
-->
<script lang="ts" module>
  /** The machine's fonts, read once a session. */
  let cached: string[] | null = null;
</script>

<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import * as api from "./lib/api";
  import type { BookFormat, BookRect, Folios, Looks, TextAlign, TextBoxes, TextStyles, TextVAlign } from "./lib/api";
  import { pageMargins } from "./lib/book";
  import {
    FOLIO_SKIPS, KINDS, boxMoved, canon, boxResized, fontStack, isOwn, parseSize, sizeText, skips, styleOf, withBox, withCaption, withSkip, withStyle,
    type KindId,
  } from "./lib/textStyle";

  let {
    styles,
    folios,
    looks,
    boxes,
    format,
    readOnly,
    onstyles,
    onfolios,
    onclose,
  }: {
    styles: TextStyles;
    folios: Folios;
    /** As the book sets them now: what a value left unset shows. */
    looks: Looks;
    boxes: TextBoxes;
    format: BookFormat;
    readOnly: boolean;
    onstyles: (s: TextStyles) => void;
    onfolios: (f: Folios) => void;
    onclose: () => void;
  } = $props();

  // What the window shows: set from the book when it opens, then by you. What the book
  // comes back with after your own changes is not shown again (a field would jump while
  // you type); a change from elsewhere (Ctrl+Z, say) is.
  let draft = $state<TextStyles>(structuredClone(untrack(() => $state.snapshot(styles))));
  let pages = $state<Folios>(structuredClone(untrack(() => $state.snapshot(folios))));
  /** What was sent and may not be back yet, as JSON; the last of them. */
  let inflight = { styles: new Set<string>(), folios: new Set<string>() };
  let lastSent = { styles: "", folios: "" };
  $effect(() => {
    const now = canon(styles);
    untrack(() => {
      if (now === lastSent.styles) inflight.styles.clear();
      else if (!inflight.styles.has(now) && !later) {
        draft = JSON.parse(now);
        sizeTyped = null;
      }
    });
  });
  $effect(() => {
    const now = canon(folios);
    untrack(() => {
      if (now === lastSent.folios) inflight.folios.clear();
      else if (!inflight.folios.has(now)) pages = JSON.parse(now);
    });
  });
  function out(next: TextStyles) {
    const json = canon(next);
    inflight.styles.add(json);
    lastSent.styles = json;
    onstyles(JSON.parse(json));
  }
  let kind = $state<KindId>("title");

  let families = $state<string[]>(cached ?? []);
  onMount(async () => {
    try {
      families = cached ??= await api.fonts();
    } catch {
      families = [];
    }
  });

  const own = $derived(styleOf(draft, kind));
  const look = $derived(looks[kind]);

  // A colour being dragged across: sent when it rests a moment.
  let later = 0;
  function send(next: TextStyles) {
    clearTimeout(later);
    later = 0;
    draft = next;
    out($state.snapshot(next) as TextStyles);
  }
  function sendSoon(next: TextStyles) {
    draft = next;
    clearTimeout(later);
    later = window.setTimeout(() => {
      later = 0;
      out($state.snapshot(draft) as TextStyles);
    }, 200);
  }
  onDestroy(() => {
    if (later) {
      clearTimeout(later);
      out($state.snapshot(draft) as TextStyles);
    }
  });

  // The size field: what is typed until Enter or leaving it.
  let sizeTyped = $state<string | null>(null);
  const sizeShown = $derived(sizeTyped ?? (typeof own.size === "number" ? sizeText(own.size) : ""));
  const sizeBad = $derived(sizeTyped !== null && parseSize(sizeTyped) === null);
  function commitSize() {
    if (sizeTyped === null) return;
    const size = parseSize(sizeTyped);
    if (size !== null) send(withStyle(draft, kind, { size }));
    sizeTyped = size === null ? sizeTyped : null;
  }
  function pick(k: KindId) {
    commitSize();
    sizeTyped = null;
    kind = k;
  }

  const ALIGNS: { id: TextAlign; name: string; folio?: string }[] = [
    { id: "start", name: "Left", folio: "Outer edge" },
    { id: "centre", name: "Centre", folio: "Middle" },
    { id: "end", name: "Right", folio: "Inner edge" },
    { id: "justify", name: "Justified" },
  ];
  const VALIGNS: { id: TextVAlign; name: string }[] = [
    { id: "top", name: "Top" },
    { id: "middle", name: "Middle" },
    { id: "bottom", name: "Bottom" },
  ];

  // The default box, on a small page.
  const boxKind = $derived(kind === "title" || kind === "text" || kind === "added" ? kind : null);
  const box = $derived<BookRect | null>(boxKind ? (draft[boxKind].frame ?? boxes[boxKind]) : null);
  const m = $derived(pageMargins(format, 1));
  const PAGE_W = 132;
  const pageH = $derived((PAGE_W * format.height) / format.width);
  const mbox = $derived({ left: m.left * PAGE_W, top: m.top * pageH, w: (1 - m.left - m.right) * PAGE_W, h: (1 - m.top - m.bottom) * pageH });
  let drag: { from: BookRect; x: number; y: number; corner: boolean } | null = null;
  let dragged = $state<BookRect | null>(null);
  function boxDown(e: PointerEvent, corner: boolean) {
    if (readOnly || !box) return;
    e.preventDefault();
    e.stopPropagation();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    drag = { from: box, x: e.clientX, y: e.clientY, corner };
  }
  function boxMove(e: PointerEvent) {
    if (!drag) return;
    const dx = (e.clientX - drag.x) / mbox.w;
    const dy = (e.clientY - drag.y) / mbox.h;
    dragged = drag.corner ? boxResized(drag.from, dx, dy) : boxMoved(drag.from, dx, dy);
  }
  function boxUp() {
    if (drag && dragged && boxKind) send(withBox(draft, boxKind, dragged));
    drag = null;
    dragged = null;
  }
  const shownBox = $derived(dragged ?? box);

  // Captions: their frame's height and gap, in mm as the window shows them.
  const mm = (fraction: number) => Math.round(fraction * format.height * 10) / 10;
  function setCaption(which: "height" | "gap", text: string) {
    const t = text.trim().replace(",", ".");
    if (!t) return send(withCaption(draft, { [which]: undefined }));
    const v = Number(t) / format.height;
    const [lo, hi] = which === "height" ? [0.005, 0.3] : [0, 0.2];
    if (Number.isFinite(v) && v >= lo && v <= hi) send(withCaption(draft, { [which]: Math.round(v * 1e5) / 1e5 }));
  }

  function setFolios(next: Folios) {
    pages = next;
    const json = canon(next);
    inflight.folios.add(json);
    lastSent.folios = json;
    onfolios(JSON.parse(json));
  }

  function resetKind() {
    sizeTyped = null;
    let next = withStyle(draft, kind, { font: undefined, size: undefined, colour: undefined, align: undefined, valign: undefined, leading: undefined });
    if (boxKind) next = withBox(next, boxKind, null);
    if (kind === "caption") next = withCaption(next, { height: undefined, gap: undefined });
    send(next);
  }

  function key(e: KeyboardEvent) {
    if (e.key === "Escape" && !e.defaultPrevented) {
      e.stopPropagation();
      onclose();
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="ts" role="dialog" aria-label="Text styles" tabindex="-1" onkeydown={key}>
  <b>Text styles</b>
  <div class="cols">
    <div class="kinds" role="tablist" aria-label="Kind of text">
      {#each KINDS as k (k.id)}
        <button role="tab" class="kind" class:on={kind === k.id} aria-selected={kind === k.id} title={k.hint} onclick={() => pick(k.id)}>
          <span class="sample" style="font-family:{fontStack(looks[k.id].font)};color:{looks[k.id].colour}">{k.id === "folio" ? "12" : "Aa"}</span>
          <span class="name">{k.name}</span>
          {#if isOwn(draft, k.id)}<span class="own" title="Set in this book">●</span>{/if}
        </button>
      {/each}
    </div>
    <div class="controls" role="tabpanel" aria-label={KINDS.find((k) => k.id === kind)?.name}>
      <label>
        <span>Font</span>
        <select
          disabled={readOnly}
          value={own.font ?? ""}
          style="font-family:{fontStack(own.font)}"
          onchange={(e) => send(withStyle(draft, kind, { font: e.currentTarget.value || undefined }))}
        >
          <option value="" style="font-family:{fontStack(null)}">The book's serif (Georgia)</option>
          {#if own.font && !families.includes(own.font)}<option value={own.font}>{own.font} (not on this computer)</option>{/if}
          {#each families as name (name)}<option value={name} style="font-family:{fontStack(name)}">{name}</option>{/each}
        </select>
      </label>
      <label>
        <span>Size</span>
        <span class="row">
          <input
            class="num"
            class:bad={sizeBad}
            disabled={readOnly}
            value={sizeShown}
            placeholder={sizeText(look.pt)}
            aria-invalid={sizeBad}
            title="In points, 2 to 400; empty: the book window's size, which follows the page's width"
            oninput={(e) => (sizeTyped = e.currentTarget.value)}
            onblur={commitSize}
            onkeydown={(e) => { if (e.key === "Enter") { e.preventDefault(); commitSize(); } }}
          /> pt
        </span>
      </label>
      <label>
        <span>Colour</span>
        <span class="row">
          <input type="color" disabled={readOnly} value={own.colour ?? look.colour} oninput={(e) => sendSoon(withStyle(draft, kind, { colour: e.currentTarget.value }))} />
          {#if own.colour}<button class="toggle mini" disabled={readOnly} title="The book window's colour" onclick={() => send(withStyle(draft, kind, { colour: undefined }))}>×</button>{/if}
        </span>
      </label>
      <div class="field">
        <span>{kind === "folio" ? "Where" : "Across"}</span>
        <span class="seg" role="group" aria-label="Alignment">
          {#each ALIGNS.filter((a) => kind !== "folio" || a.folio) as a (a.id)}
            {@const on = (own.align ?? look.align) === a.id}
            <button class="toggle" class:on aria-pressed={on} disabled={readOnly} onclick={() => send(withStyle(draft, kind, { align: a.id }))}>{kind === "folio" ? a.folio : a.name}</button>
          {/each}
        </span>
      </div>
      {#if kind !== "folio" && kind !== "caption"}
        <div class="field">
          <span>Up and down</span>
          <span class="seg" role="group" aria-label="Vertical alignment">
            {#each VALIGNS as v (v.id)}
              {@const on = (own.valign ?? look.valign) === v.id}
              <button class="toggle" class:on aria-pressed={on} disabled={readOnly} onclick={() => send(withStyle(draft, kind, { valign: v.id }))}>{v.name}</button>
            {/each}
          </span>
        </div>
      {/if}
      {#if kind !== "folio"}
        <label>
          <span>Line spacing</span>
          <input
            class="num"
            type="number"
            min="0.5"
            max="4"
            step="0.05"
            disabled={readOnly}
            value={own.leading ?? look.leading}
            onchange={(e) => {
              const v = Number(e.currentTarget.value);
              if (Number.isFinite(v) && v >= 0.5 && v <= 4) send(withStyle(draft, kind, { leading: Math.round(v * 100) / 100 }));
            }}
          />
        </label>
      {/if}
      {#if boxKind && shownBox}
        <div class="field top">
          <span>Default box</span>
          <span class="boxcol">
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div class="page" style="width:{PAGE_W}px;height:{pageH}px" onpointermove={boxMove} onpointerup={boxUp} onpointercancel={boxUp}>
              <div class="mbox" style="left:{mbox.left}px;top:{mbox.top}px;width:{mbox.w}px;height:{mbox.h}px">
                <div class="mid v"></div>
                <div class="mid h"></div>
                <div
                  class="box"
                  class:dragging={!!dragged}
                  style="left:{shownBox.x * 100}%;top:{shownBox.y * 100}%;width:{shownBox.w * 100}%;height:{shownBox.h * 100}%"
                  title="Drag to move; the corner sizes it. It snaps to the margins and the middle."
                  onpointerdown={(e) => boxDown(e, false)}
                >
                  <div class="corner" onpointerdown={(e) => boxDown(e, true)}></div>
                </div>
              </div>
            </div>
            <small class="muted">Where a {kind === "title" ? "chapter's title" : kind === "text" ? "text page's words" : "new text"} go{kind === "title" ? "es" : ""}, inside the margins (blue).</small>
            {#if draft[boxKind].frame}<button class="toggle" disabled={readOnly} onclick={() => boxKind && send(withBox(draft, boxKind, null))}>Where it was</button>{/if}
          </span>
        </div>
      {/if}
      {#if kind === "caption"}
        <label>
          <span>Frame height</span>
          <span class="row"><input class="num" disabled={readOnly} value={mm(draft.caption.height ?? boxes.caption.h)} onchange={(e) => setCaption("height", e.currentTarget.value)} /> mm</span>
        </label>
        <label>
          <span>Below the photo</span>
          <span class="row"><input class="num" disabled={readOnly} value={mm(draft.caption.gap ?? boxes.caption.gap)} onchange={(e) => setCaption("gap", e.currentTarget.value)} /> mm</span>
        </label>
      {/if}
      {#if kind === "folio"}
        <label class="check"><input type="checkbox" disabled={readOnly} checked={pages.show} onchange={(e) => setFolios({ ...pages, show: e.currentTarget.checked })} /> Show page numbers</label>
        <div class="field top">
          <span>Not on</span>
          <span class="checks">
            {#each FOLIO_SKIPS as k (k.id)}
              <label class="check"><input type="checkbox" disabled={readOnly || !pages.show} checked={skips(pages, k.id)} onchange={(e) => setFolios(withSkip(pages, k.id, e.currentTarget.checked))} /> {k.name}</label>
            {/each}
          </span>
        </div>
      {/if}
      {#if isOwn(draft, kind)}
        <button class="toggle reset" disabled={readOnly} title="Everything of this kind as the book window sets it" onclick={resetKind}>Back to the book window's look</button>
      {/if}
    </div>
  </div>
  <p class="muted">These are this book's own. Sizes left empty follow the page's width, as before.</p>
  <div class="buttons"><button class="toggle" onclick={onclose}>Close</button></div>
</div>

<style>
  .ts { position: absolute; right: 10px; top: 40px; z-index: 41; background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 12px; width: min(430px, calc(100% - 20px)); max-height: calc(100% - 50px); overflow-y: auto; box-shadow: 0 20px 40px #000a; font-size: 12px; outline: none; }
  .cols { display: flex; flex-direction: column; gap: 10px; margin: 10px 0; }
  .kinds { display: flex; flex-wrap: wrap; gap: 3px; }
  .kind { display: flex; align-items: center; gap: 6px; padding: 3px 7px 3px 3px; border: 1px solid transparent; border-radius: 5px; background: none; color: var(--text); text-align: left; cursor: pointer; }
  .kind:hover { background: var(--bg); }
  .kind.on { border-color: var(--queued); background: var(--bg); }
  .sample { width: 26px; height: 22px; display: grid; place-items: center; background: #efebe4; border-radius: 3px; font-size: 14px; flex: none; }
  .own { color: #d9902a; font-size: 9px; }
  .controls { display: flex; flex-direction: column; gap: 8px; min-width: 0; }
  .controls label, .field { display: grid; grid-template-columns: 96px 1fr; gap: 8px; align-items: center; color: var(--muted); }
  .field.top { align-items: start; }
  .controls label > :global(*:last-child), .field > :last-child { color: var(--text); }
  .controls label.check { display: flex; gap: 6px; color: var(--text); }
  .checks { display: flex; flex-direction: column; gap: 4px; }
  .row { display: flex; gap: 6px; align-items: center; }
  select { max-width: 100%; padding: 3px 6px; background: var(--bg); border: 1px solid var(--line); border-radius: 4px; color: var(--text); font-size: 13px; }
  .num { width: 70px; padding: 3px 6px; background: var(--bg); border: 1px solid var(--line); border-radius: 4px; color: var(--text); }
  .num.bad { border-color: var(--error); }
  input[type="color"] { width: 40px; height: 24px; padding: 0; border: 1px solid var(--line); border-radius: 4px; background: none; }
  .seg { display: inline-flex; flex-wrap: wrap; gap: 2px; }
  .toggle { padding: 2px 9px; font-size: 12px; }
  .toggle.on { color: var(--text); border-color: var(--queued); }
  .toggle:disabled { opacity: 0.45; }
  .mini { padding: 0 6px; }
  .reset { align-self: flex-start; }
  .boxcol { display: flex; flex-direction: column; gap: 6px; align-items: flex-start; }
  .page { position: relative; background: #efebe4; border-radius: 2px; touch-action: none; }
  .mbox { position: absolute; outline: 1px dashed #4f8fd8; }
  .mid { position: absolute; background: #4f8fd855; pointer-events: none; }
  .mid.v { left: 50%; top: 0; bottom: 0; width: 1px; }
  .mid.h { top: 50%; left: 0; right: 0; height: 1px; }
  .box { position: absolute; background: #2a262233; outline: 1px solid #2a2622; cursor: move; }
  .box.dragging { outline-color: #ff5fa2; }
  .corner { position: absolute; right: -4px; bottom: -4px; width: 8px; height: 8px; background: #fff; border: 1px solid #2a2622; cursor: nwse-resize; }
  p { margin: 0 0 8px; }
  .buttons { display: flex; gap: 6px; }
</style>
