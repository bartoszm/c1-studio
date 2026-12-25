<!--
  The controls of a text's look: font, size (points, or Auto: as large as fits its frame),
  colour, alignment, up-and-down alignment and line spacing. Used by Text styles (a kind of
  text) and the text bar (one text). It shows `style`, what is set; what is not set shows
  as `look`, the look the text has now. Changes go out as patches: a value `undefined` is
  taken away.
-->
<script lang="ts">
  import FontPicker from "./FontPicker.svelte";
  import type { FontFamily, Look, TextAlign, TextStyle, TextVAlign } from "./lib/api";
  import { WEIGHT_NAMES, hasWeights, parseSize, sizeField, sizeText } from "./lib/textStyle";

  let {
    style,
    look,
    readOnly,
    folio = false,
    noAuto = false,
    vertical = true,
    leading = true,
    compact = false,
    used = [],
    under = null,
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
    /** Fonts already in this book: the font list shows them first. */
    used?: readonly string[];
    /** The box behind the words with none of its own: the kind's, or a caption's on a photo. */
    under?: string | null;
    /** `soon`: one of many (a colour being dragged), to be sent when they rest. */
    onpatch: (patch: Partial<TextStyle>, soon?: boolean) => void;
  } = $props();

  let advanced = $state(false);
  let families = $state<FontFamily[]>([]);
  /** The family the text is set in now, as this machine has it. */
  const family = $derived(families.find((f) => f.name === (style.font ?? look.font ?? "Georgia")));
  const weight = $derived(style.weight ?? look.weight);
  const italic = $derived(style.italic ?? look.italic);
  const upper = $derived((style.case ?? look.case) === "upper");
  const tracking = $derived(style.tracking ?? look.tracking);
  /** The box behind the words as set (`#rrggbbaa`), if one shows. */
  const box = $derived.by(() => {
    const b = (style.back ?? under ?? "").toLowerCase();
    return /^#[0-9a-f]{8}$/.test(b) && !b.endsWith("00") ? b : null;
  });
  /** Light words get a dark box, dark ones a white one: either way they read on it. */
  const lightWords = $derived.by(() => {
    const [r, g, b] = [1, 3, 5].map((i) => parseInt((style.colour ?? look.colour).slice(i, i + 2), 16));
    return 0.3 * r + 0.59 * g + 0.11 * b > 140;
  });
  /** The weights to offer: the family's, and the one set if it has no face for it. */
  const weights = $derived([...new Set([...(family?.weights ?? [400, 700]), weight])].sort((a, b) => a - b));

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

<div class="tc" class:compact class:more={compact && advanced}>
  <div class="field">
    <span>Font</span>
    <span class="row">
      <FontPicker
        value={style.font}
        shown={style.font ?? look.font}
        empty={compact ? "As its kind" : "The book's serif (Georgia)"}
        {used}
        {readOnly}
        onpick={(font) => onpatch({ font })}
        onfamilies={(f) => (families = f)}
      />
      <span class="seg" role="group" aria-label="Face">
        <button class="toggle face" class:on={weight >= 600} aria-pressed={weight >= 600} disabled={readOnly} title="Bold" style="font-weight:700" onclick={() => onpatch({ weight: weight >= 600 ? 400 : 700 })}>B</button>
        <button class="toggle face" class:on={italic} aria-pressed={italic} disabled={readOnly} title="Italic" style="font-style:italic;font-family:Georgia,serif" onclick={() => onpatch({ italic: !italic })}>I</button>
        <button class="toggle face" class:on={upper} aria-pressed={upper} disabled={readOnly} title="In capitals, whatever the case typed" onclick={() => onpatch({ case: upper ? "as_typed" : "upper" })}>AA</button>
      </span>
      {#if hasWeights(family) || (weight !== 400 && weight !== 700)}
        <select class="weight" aria-label="Weight" disabled={readOnly} value={weight} onchange={(e) => onpatch({ weight: Number(e.currentTarget.value) })}>
          {#each weights as w (w)}<option value={w}>{WEIGHT_NAMES[w] ?? w}{family && !family.weights.includes(w) ? " (made heavier)" : ""}</option>{/each}
        </select>
      {/if}
    </span>
  </div>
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
  {#if !folio}
    <div class="field">
      <span>Box</span>
      <span class="row">
        <button
          class="toggle"
          class:on={!!box}
          aria-pressed={!!box}
          disabled={readOnly}
          title={box ? "No box behind the words" : "A box behind the words, so they read over a photo"}
          onclick={() => onpatch({ back: box ? (under ? "#ffffff00" : undefined) : under ? undefined : lightWords ? "#000000b3" : "#ffffffcc" })}>{box ? "On" : "Off"}</button>
        {#if box}
          <input type="color" aria-label="Box colour" disabled={readOnly} value={box.slice(0, 7)} oninput={(e) => onpatch({ back: e.currentTarget.value + box.slice(7, 9) }, true)} />
          <input
            class="num pct"
            type="number"
            min="10"
            max="100"
            step="10"
            aria-label="Box opacity, per cent"
            title="How solid the box is, per cent"
            disabled={readOnly}
            value={Math.round((parseInt(box.slice(7, 9), 16) / 255) * 100)}
            onchange={(e) => {
              const v = Math.min(100, Math.max(10, Number(e.currentTarget.value) || 80));
              onpatch({ back: box.slice(0, 7) + Math.round((v / 100) * 255).toString(16).padStart(2, "0") });
            }}
          /><span class="unit">%</span>
        {/if}
      </span>
    </div>
  {/if}
  {#if compact}
    <button class="toggle" aria-expanded={advanced} onclick={() => (advanced = !advanced)}>{advanced ? "Fewer options" : "More typography…"}</button>
  {/if}
  {#if !compact || advanced}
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
  <label>
    <span>{compact ? "Spacing" : "Letter spacing"}</span>
    <input
      class="num"
      type="number"
      min="-200"
      max="1000"
      step="10"
      disabled={readOnly}
      value={tracking}
      title="Room between the letters, in thousandths of the size (negative: tighter)"
      onchange={(e) => {
        const v = Number(e.currentTarget.value);
        if (Number.isFinite(v) && v >= -200 && v <= 1000) onpatch({ tracking: Math.round(v) });
      }}
    />
  </label>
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
  {/if}
</div>

<style>
  .tc { display: flex; flex-direction: column; gap: 8px; }
  .tc label, .field { display: grid; grid-template-columns: 96px 1fr; gap: 8px; align-items: center; color: var(--muted); }
  .tc label > :global(*:last-child), .field > :last-child { color: var(--text); }
  .compact { flex-direction: row; align-items: center; gap: 6px 12px; }
  .compact > * { flex: none; }
  .compact .seg { flex-wrap: nowrap; }
  .compact.more { flex-wrap: wrap; }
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
  .face { min-width: 26px; }
  .weight { max-width: 120px; }
  .mini { padding: 0 6px; }
  .pct { width: 52px; }
  .unit { color: var(--muted); font-size: 12px; }
</style>
