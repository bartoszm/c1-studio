<!--
  The controls of a text's look: font, size (points, or Auto: as large as fits its frame),
  colour, alignment, up-and-down alignment and line spacing. Used by Text styles (a kind of
  text) and the text bar (one text). It shows `style`, what is set; what is not set shows
  as `look`, the look the text has now. Changes go out as patches: a value `undefined` is
  taken away.
-->
<script lang="ts" module>
  /** The machine's fonts, read once a session. */
  let cached: string[] | null = null;
  let loading: Promise<string[]> | null = null;
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import * as api from "./lib/api";
  import type { Look, TextAlign, TextStyle, TextVAlign } from "./lib/api";
  import { fontStack, parseSize, sizeField, sizeText } from "./lib/textStyle";

  let {
    style,
    look,
    readOnly,
    folio = false,
    noAuto = false,
    vertical = true,
    leading = true,
    compact = false,
    onpatch,
  }: {
    style: TextStyle;
    look: Look;
    readOnly: boolean;
    /** Page numbers: alignment is outer edge, middle, inner edge. */
    folio?: boolean;
    /** No Auto: the size is one for all texts of the kind (captions; page numbers too). */
    noAuto?: boolean;
    vertical?: boolean;
    leading?: boolean;
    /** In a bar: one row, short labels. */
    compact?: boolean;
    /** `soon`: one of many (a colour being dragged), to be sent when they rest. */
    onpatch: (patch: Partial<TextStyle>, soon?: boolean) => void;
  } = $props();

  let families = $state<string[]>(cached ?? []);
  onMount(async () => {
    if (cached) return;
    try {
      families = cached = await (loading ??= api.fonts());
    } catch {
      loading = null;
    }
  });

  // The size field: what is typed until Enter or leaving it.
  let sizeTyped = $state<string | null>(null);
  const autoOk = $derived(!folio && !noAuto);
  /** Forgets what was typed and not kept (another text or kind is shown). */
  export function forget() {
    sizeTyped = null;
  }
  // A kind with one size for all (captions, page numbers) shows an Auto stored before as
  // what it is set in: its kind's size (the book sets it so).
  const ownSize = $derived(!autoOk && style.size === "auto" ? undefined : style.size);
  const sizeShown = $derived(sizeTyped ?? sizeField(ownSize));
  const sizeBad = $derived(sizeTyped !== null && (parseSize(sizeTyped) === null || (!autoOk && parseSize(sizeTyped) === "auto")));
  /** Keeps what was typed in the size field, if it is a size. */
  export function commitSize() {
    if (sizeTyped === null) return;
    const size = parseSize(sizeTyped);
    if (size === null || (!autoOk && size === "auto")) return;
    sizeTyped = null;
    onpatch({ size });
  }
  const auto = $derived(style.size === "auto" || (style.size === undefined && look.size === "auto"));

  const ALIGNS: { id: TextAlign; name: string; short: string; folio?: string }[] = [
    { id: "start", name: "Left", short: "⯇", folio: "Outer edge" },
    { id: "centre", name: "Centre", short: "≡", folio: "Middle" },
    { id: "end", name: "Right", short: "⯈", folio: "Inner edge" },
    { id: "justify", name: "Justified", short: "☰" },
  ];
  const VALIGNS: { id: TextVAlign; name: string; short: string }[] = [
    { id: "top", name: "Top", short: "⤒" },
    { id: "middle", name: "Middle", short: "↕" },
    { id: "bottom", name: "Bottom", short: "⤓" },
  ];
</script>

<div class="tc" class:compact>
  <label>
    <span>Font</span>
    <select
      disabled={readOnly}
      value={style.font ?? ""}
      style="font-family:{fontStack(style.font ?? look.font)}"
      onchange={(e) => onpatch({ font: e.currentTarget.value || undefined })}
    >
      <option value="" style="font-family:{fontStack(null)}">{compact ? "As its kind" : "The book's serif (Georgia)"}</option>
      {#if style.font && !families.includes(style.font)}<option value={style.font}>{style.font} (not on this computer)</option>{/if}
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
        placeholder={look.size === "auto" ? "auto" : sizeText(look.pt)}
        aria-invalid={sizeBad}
        aria-label={autoOk ? "Size in points, or auto" : "Size in points"}
        title="In points, 2 to 400{autoOk ? ', or “auto”: as large as fits its frame' : noAuto ? ': one size for all of them; a box too small for its words grows' : ''}; empty: {compact ? 'as its kind' : 'the book window’s size, which follows the page’s width'}"
        oninput={(e) => (sizeTyped = e.currentTarget.value)}
        onblur={commitSize}
        onkeydown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            commitSize();
          }
        }}
      />
      {#if autoOk}
        <button
          class="toggle"
          class:on={auto}
          aria-pressed={auto}
          disabled={readOnly}
          title="As large as fits its frame, growing and shrinking with its words and its frame"
          onclick={() => {
            sizeTyped = null;
            onpatch({ size: auto ? (style.size === "auto" ? undefined : Math.round(look.pt * 10) / 10) : "auto" });
          }}>Auto</button>
      {/if}
      {#if !compact}pt{/if}
    </span>
  </label>
  <label>
    <span>Colour</span>
    <span class="row">
      <input type="color" disabled={readOnly} value={style.colour ?? look.colour} oninput={(e) => onpatch({ colour: e.currentTarget.value }, true)} />
      {#if style.colour}<button class="toggle mini" disabled={readOnly} title="Its kind's colour" onclick={() => onpatch({ colour: undefined })}>×</button>{/if}
    </span>
  </label>
  <div class="field">
    <span>{folio ? "Where" : "Across"}</span>
    <span class="seg" role="group" aria-label="Alignment">
      {#each ALIGNS.filter((a) => !folio || a.folio) as a (a.id)}
        {@const on = (style.align ?? look.align) === a.id}
        <button class="toggle" class:on aria-pressed={on} title={folio ? a.folio : a.name} disabled={readOnly} onclick={() => onpatch({ align: a.id })}>{folio ? a.folio : compact ? a.short : a.name}</button>
      {/each}
    </span>
  </div>
  {#if vertical}
    <div class="field">
      <span>Up and down</span>
      <span class="seg" role="group" aria-label="Vertical alignment">
        {#each VALIGNS as v (v.id)}
          {@const on = (style.valign ?? look.valign) === v.id}
          <button class="toggle" class:on aria-pressed={on} title={v.name} disabled={readOnly} onclick={() => onpatch({ valign: v.id })}>{compact ? v.short : v.name}</button>
        {/each}
      </span>
    </div>
  {/if}
  {#if leading}
    <label>
      <span>{compact ? "Lines" : "Line spacing"}</span>
      <input
        class="num"
        type="number"
        min="0.5"
        max="4"
        step="0.05"
        disabled={readOnly}
        value={style.leading ?? look.leading}
        title="The line's height, in sizes of the font"
        onchange={(e) => {
          const v = Number(e.currentTarget.value);
          if (Number.isFinite(v) && v >= 0.5 && v <= 4) onpatch({ leading: Math.round(v * 100) / 100 });
        }}
      />
    </label>
  {/if}
</div>

<style>
  .tc { display: flex; flex-direction: column; gap: 8px; }
  .tc label, .field { display: grid; grid-template-columns: 96px 1fr; gap: 8px; align-items: center; color: var(--muted); }
  .tc label > :global(*:last-child), .field > :last-child { color: var(--text); }
  .compact { flex-direction: row; flex-wrap: wrap; align-items: center; gap: 6px 12px; }
  .compact label, .compact .field { display: flex; gap: 5px; }
  .compact select { max-width: 170px; }
  .row { display: flex; gap: 6px; align-items: center; }
  select { max-width: 100%; padding: 3px 6px; background: var(--bg); border: 1px solid var(--line); border-radius: 4px; color: var(--text); font-size: 13px; }
  .num { width: 64px; padding: 3px 6px; background: var(--bg); border: 1px solid var(--line); border-radius: 4px; color: var(--text); }
  .num.bad { border-color: var(--error); }
  input[type="color"] { width: 40px; height: 24px; padding: 0; border: 1px solid var(--line); border-radius: 4px; background: none; }
  .seg { display: inline-flex; flex-wrap: wrap; gap: 2px; }
  .toggle { padding: 2px 9px; font-size: 12px; }
  .toggle.on { color: var(--text); border-color: var(--queued); }
  .toggle:disabled { opacity: 0.45; }
  .mini { padding: 0 6px; }
</style>
