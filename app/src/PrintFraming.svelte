<script lang="ts">
  // The print bar's *Adjust* card: the picked prints' framing changed in place, a part at a
  // time (their frame's size, mat, face, fit or fill), without a frame of their own. Each
  // part shows what the prints have (their frame's, greyed, until one makes it its own; a
  // dot and ↺ when one has); with several prints that differ it says *mixed*. A change is
  // made when typed (Enter, or leaving the field) for every print picked, one step to undo.
  // *Save as frame…* keeps the framing as a frame of the show's (and of the library, if
  // asked), named from what it is unless named otherwise.
  import { untrack } from "svelte";
  import type { Fit, FrameSize, FrameType, PrintFrame, PrintOwn } from "./lib/api";
  import { autoName, cm, parseCm, parseCm0 } from "./lib/walls";

  let {
    prints,
    readOnly,
    onown,
    onreset,
    onsave,
    onclose,
    say,
  }: {
    /** The prints picked: the frame each hangs in, and what of it is its own. */
    prints: { number: number; frame: FrameType; own: PrintFrame }[];
    readOnly: boolean;
    onown: (own: PrintOwn) => Promise<boolean>;
    onreset: () => void;
    onsave: (frame: FrameType, toLibrary: boolean) => void;
    onclose: () => void;
    say: (text: string) => void;
  } = $props();

  /** A print's frame as it has it. */
  const effective = (p: { frame: FrameType; own: PrintFrame }): FrameType => ({
    ...p.frame,
    size: p.own.size ?? p.frame.size,
    mat_mm: p.own.mat_mm ?? p.frame.mat_mm,
    face_mm: p.own.face_mm ?? p.frame.face_mm,
    fit: p.own.fit ?? p.frame.fit,
  });
  /** The one value every print has (undefined: they differ). */
  function common<T>(get: (f: FrameType) => T): T | undefined {
    const vs = prints.map((p) => get(effective(p)));
    const k = JSON.stringify(vs[0]);
    return vs.every((v) => JSON.stringify(v) === k) ? vs[0] : undefined;
  }
  let size = $derived(common((f) => f.size));
  let mat = $derived(common((f) => f.mat_mm));
  let face = $derived(common((f) => f.face_mm));
  let fit = $derived(common((f) => f.fit));
  let anyExact = $derived(prints.some((p) => effective(p).size.type === "exact"));
  const own = (part: "size" | "mat_mm" | "face_mm" | "fit") => prints.some((p) => p.own[part] !== undefined);
  let owned = $derived(prints.some((p) => p.own.size || p.own.mat_mm !== undefined || p.own.face_mm !== undefined || p.own.fit));

  // What is typed. A field is read again when other prints are picked, or when what it shows
  // changes: a change made in one field leaves what is being typed in the next.
  let t = $state({ w: "", h: "", long: "", mat: "", face: "" });
  let picks = $derived(prints.map((p) => p.number).join());
  let sizeNow = $derived(JSON.stringify(size));
  $effect(() => {
    void [picks, sizeNow];
    const s = untrack(() => size);
    t.w = s?.type === "exact" ? cm(s.w_mm) : "";
    t.h = s?.type === "exact" ? cm(s.h_mm) : "";
    t.long = s?.type === "long_edge" ? cm(s.long_mm) : "";
  });
  $effect(() => {
    void picks;
    t.mat = mat === undefined ? "" : cm(mat);
  });
  $effect(() => {
    void picks;
    t.face = face === undefined ? "" : cm(face);
  });
  /** The change sent last, until the prints are read again: Enter and then leaving the
   *  field send it once. */
  let sent = "";
  $effect(() => {
    void prints;
    sent = "";
  });

  function send(own: PrintOwn) {
    const k = JSON.stringify(own);
    if (k === sent) return;
    sent = k;
    void onown(own);
  }
  function setSize(next: FrameSize) {
    if (JSON.stringify(next) !== JSON.stringify(size)) send({ part: "size", value: next });
  }
  function sizeTyped() {
    if (size?.type === "long_edge" || (!size && t.long)) {
      const l = parseCm(t.long);
      if (l == null) return say("The long edge is in cm");
      return setSize({ type: "long_edge", long_mm: l });
    }
    const [w, h] = [parseCm(t.w), parseCm(t.h)];
    if (w == null || h == null) return say("A frame is width × height in cm");
    setSize({ type: "exact", w_mm: w, h_mm: h, turns: size?.type === "exact" ? size.turns : true });
  }
  function toKind(kind: "exact" | "long_edge") {
    const first = effective(prints[0]).size;
    if (kind === "long_edge") {
      const long = first.type === "exact" ? Math.max(first.w_mm, first.h_mm) : first.type === "long_edge" ? first.long_mm : 500;
      setSize({ type: "long_edge", long_mm: long });
    } else {
      const base = prints[0].frame.size;
      setSize(base.type === "exact" ? base : { type: "exact", w_mm: 500, h_mm: 700, turns: true });
    }
  }
  function numTyped(part: "mat" | "face", text: string, was: number | undefined) {
    const v = parseCm0(text);
    if (v == null) return say(`The ${part} is in cm (0: none)`);
    if (v !== was) send({ part, value: v });
  }
  const keys = (e: KeyboardEvent, then: () => void) => {
    e.stopPropagation();
    if (e.key === "Enter") then();
    if (e.key === "Escape") onclose();
  };

  // Save as frame.
  let saving = $state<{ name: string; typed: boolean; library: boolean } | null>(null);
  let saveAs = $derived(effective(prints[0]));
  function startSave() {
    saving = { name: autoName(saveAs), typed: false, library: false };
  }
  function save() {
    const s = saving;
    if (!s) return;
    const name = (s.typed ? s.name : autoName(saveAs)).trim();
    if (!name) return say("A frame has a name");
    onsave({ ...saveAs, name }, s.library);
    saving = null;
  }
  /** The picked prints' frames differ in whether their size is the outer edge. */
  const mixedOuter = $derived(new Set(prints.map((p) => p.frame.outer)).size > 1);
</script>

<div class="card" role="dialog" aria-label="Adjust framing">
  <span class="row ttl">
    <b title="A part changed here is {prints.length === 1 ? "this print's" : "these prints'"} own; the frame stays as it is for the others">{prints.length === 1 ? `Print ${prints[0].number}` : `${prints.length} prints`}: own framing</b>
    <button class="mini x" aria-label="Close" onclick={onclose}>✕</button>
  </span>
  <span class="row">
    <span class="lbl">Size{#if own("size")}<i class="dot" title="Its own"></i>{/if}</span>
    <span class="seg" role="group" aria-label="Size given">
      <button class="toggle" class:on={size?.type === "exact"} disabled={readOnly} onclick={() => toKind("exact")}>Exact</button>
      <button class="toggle" class:on={size?.type === "long_edge"} disabled={readOnly} onclick={() => toKind("long_edge")}>Long edge</button>
    </span>
    {#if size === undefined}
      <span class="muted">mixed</span>
    {:else if size.type === "exact"}
      <input class="n" bind:value={t.w} disabled={readOnly} aria-label="Width, cm" onkeydown={(e) => keys(e, sizeTyped)} onblur={sizeTyped} /> ×
      <input class="n" bind:value={t.h} disabled={readOnly} aria-label="Height, cm" onkeydown={(e) => keys(e, sizeTyped)} onblur={sizeTyped} /> cm
      <label><input type="checkbox" checked={size.turns} disabled={readOnly} onchange={(e) => setSize({ ...size, turns: e.currentTarget.checked } as FrameSize)} /> turns</label>
    {:else if size.type === "long_edge"}
      <input class="n" bind:value={t.long} disabled={readOnly} aria-label="Long edge, cm" onkeydown={(e) => keys(e, sizeTyped)} onblur={sizeTyped} /> cm
    {/if}
    <span class="muted" title={mixedOuter ? "Some of the picked prints' frames are sized at the outer edge, some at the glass" : prints[0].frame.outer ? "Sizes are the frame's outer edge, the face inside (as the frame is made)" : "Sizes are the glass's, the face round it (as the frame is made)"}>{mixedOuter ? "outer / glass" : prints[0].frame.outer ? "outer" : "glass"}</span>
    {#if own("size") && !readOnly}<button class="mini" title="The frame's size again" onclick={() => onown({ part: "size", value: null })}>↺</button>{/if}
  </span>
  <span class="row">
    <span class="lbl">Mat{#if own("mat_mm")}<i class="dot" title="Its own"></i>{/if}</span>
    <input class="n" bind:value={t.mat} placeholder={mat === undefined ? "mixed" : ""} disabled={readOnly} aria-label="Mat, cm" onkeydown={(e) => keys(e, () => numTyped("mat", t.mat, mat))} onblur={() => t.mat && numTyped("mat", t.mat, mat)} /> cm
    {#if own("mat_mm") && !readOnly}<button class="mini" title="The frame's mat again" onclick={() => onown({ part: "mat", value: null })}>↺</button>{/if}
    <span class="lbl">Face{#if own("face_mm")}<i class="dot" title="Its own"></i>{/if}</span>
    <input class="n" bind:value={t.face} placeholder={face === undefined ? "mixed" : ""} disabled={readOnly} aria-label="Face, cm" onkeydown={(e) => keys(e, () => numTyped("face", t.face, face))} onblur={() => t.face && numTyped("face", t.face, face)} /> cm
    {#if own("face_mm") && !readOnly}<button class="mini" title="The frame's face again" onclick={() => onown({ part: "face", value: null })}>↺</button>{/if}
    {#if anyExact}
      <span class="lbl">Photo{#if own("fit")}<i class="dot" title="Its own"></i>{/if}</span>
      <span class="seg" role="group" aria-label="A photo of another shape">
        <button class="toggle" class:on={fit === "fit"} disabled={readOnly} title="All the photo shows: the mat (or the paper) is wider on a side" onclick={() => fit !== "fit" && onown({ part: "fit", value: "fit" as Fit })}>Fit</button>
        <button class="toggle" class:on={fit === "fill"} disabled={readOnly} title="The opening is the frame's shape: the photo is cropped to fill it" onclick={() => fit !== "fill" && onown({ part: "fit", value: "fill" as Fit })}>Fill</button>
      </span>
      {#if own("fit") && !readOnly}<button class="mini" title="As the frame says" onclick={() => onown({ part: "fit", value: null })}>↺</button>{/if}
    {/if}
  </span>
  {#if saving}
    {@const s = saving}
    <span class="row">
      <span class="lbl">Name</span>
      <input class="name" value={s.typed ? s.name : autoName(saveAs)} aria-label="Frame name" oninput={(e) => { s.name = e.currentTarget.value; s.typed = true; }} onkeydown={(e) => keys(e, save)} />
      <label><input type="checkbox" bind:checked={s.library} /> also in the library</label>
      <button class="mini" onclick={() => (saving = null)}>Cancel</button>
      <button class="mini primary" onclick={save}>Save</button>
    </span>
    {#if prints.length > 1 && owned}<span class="muted small">Saved as Print {prints[0].number} is framed; all {prints.length} prints then hang in it.</span>{/if}
  {:else if !readOnly}
    <span class="row end">
      <button class="mini" disabled={!owned} title="Framed as the frame is again" onclick={onreset}>Reset to frame</button>
      <button class="mini" title="Keep this framing as a frame of the show's: the prints then hang in it" onclick={startSave}>Save as frame…</button>
    </span>
  {/if}
</div>

<style>
  /* Docked at the stage's right, beside the wall (which leaves it the room). */
  .card { position: absolute; top: 8px; right: 8px; max-height: calc(100% - 16px); width: 320px; box-sizing: border-box; overflow: auto; z-index: 20; display: flex; flex-direction: column; gap: 6px; padding: 8px 10px; background: #1c1c1e; border: 1px solid var(--line); border-radius: 6px; box-shadow: 0 6px 20px #0008; font-size: 12px; }
  .row { display: flex; align-items: center; flex-wrap: wrap; gap: 6px; }
  .row.end { justify-content: flex-end; }
  .ttl { gap: 10px; }
  .x { margin-left: auto; }
  .muted { color: var(--muted); }
  .small { font-size: 11px; }
  .lbl { min-width: 36px; color: var(--muted); display: inline-flex; align-items: center; gap: 3px; }
  .dot { width: 6px; height: 6px; border-radius: 50%; background: #ffc46b; display: inline-block; }
  input.n { width: 46px; }
  input.name { width: 200px; }
  .seg { display: inline-flex; gap: 2px; }
  .toggle, .mini { padding: 2px 9px; font-size: 12px; }
  .mini.primary { background: var(--queued); color: #fff; border: 0; }
</style>
