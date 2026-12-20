<script lang="ts">
  // The Frames ▾ panel of a walls tab: the exhibition's own frames (what its prints hang in)
  // and the user's library of frames (shared by every show and catalog). A show keeps a copy
  // of each library frame it uses, so a library change never moves a hung show: *Update from
  // library* takes it on request. One form edits a frame of either list: its size given
  // exactly (turned with the photo or as given) or by its long edge (the short side follows
  // the photo, rounded up to a whole cm), its mat (none: 0), its face, and what an exact frame
  // does with a photo of another shape (fit it, the mat wider on a side; or fill it, cropped).
  import * as api from "./lib/api";
  import type { FrameLibrary, FrameType, FrameTypeId, ShowFrame, SlotId, WallsAction } from "./lib/api";
  import { newId } from "./lib/storyboard";
  import { settings } from "./lib/settings.svelte";
  import { autoName, cm, frameProblem, frameText, newFrame, parseCm, parseCm0 } from "./lib/walls";

  let {
    frames,
    defaultId,
    uses,
    library = $bindable(null),
    readOnly,
    start = null,
    act,
    say,
    onerror,
    onclose,
  }: {
    /** The exhibition's frames. */
    frames: ShowFrame[];
    /** The show's frame (Room settings ▾). */
    defaultId: FrameTypeId;
    /** How many prints hang in each frame. */
    uses: Map<FrameTypeId, number>;
    library?: FrameLibrary | null;
    readOnly: boolean;
    /** Open on a new frame for the show, which these prints then hang in. */
    start?: { assign: SlotId[] } | null;
    act: (actions: WallsAction[], label: string, done?: () => string | void) => Promise<boolean>;
    say: (text: string) => void;
    onerror: (text: string) => void;
    onclose: () => void;
  } = $props();

  /** `named`: the name was typed (else it follows what the frame is). */
  type Form = { name: string; named: boolean; outer: boolean; kind: "exact" | "long_edge"; w: string; h: string; long: string; turns: boolean; mat: string; face: string; fill: boolean };
  /** The frame edited: of the show or of the library, new or not; `assign`: prints it frames when saved. */
  let editing = $state<{ where: "show" | "library"; id: FrameTypeId; from: FrameTypeId | null; isNew: boolean; form: Form; assign: SlotId[] } | null>(null);
  /** A frame being taken away: the show's (with where its prints go) or the library's. */
  let removing = $state<{ where: "show" | "library"; id: FrameTypeId; replace: string } | null>(null);

  const formOf = (f: FrameType, named = true): Form => ({
    name: f.name,
    named,
    outer: f.outer,
    kind: f.size.type === "long_edge" ? "long_edge" : "exact",
    w: f.size.type === "exact" ? cm(f.size.w_mm) : "50",
    h: f.size.type === "exact" ? cm(f.size.h_mm) : "70",
    long: f.size.type === "long_edge" ? cm(f.size.long_mm) : f.size.type === "exact" ? cm(Math.max(f.size.w_mm, f.size.h_mm)) : "50",
    turns: f.size.type === "exact" ? f.size.turns : true,
    mat: cm(f.mat_mm),
    face: cm(f.face_mm),
    fill: f.fit === "fill",
  });
  /** The frame as typed, or what is wrong with it. */
  function frameOf(id: FrameTypeId, f: Form): FrameType | string {
    const [mat, face] = [parseCm0(f.mat), parseCm0(f.face)];
    if (mat == null || face == null) return "The mat and the face are in cm (0: none)";
    let size: FrameType["size"];
    if (f.kind === "exact") {
      const [w, h] = [parseCm(f.w), parseCm(f.h)];
      if (w == null || h == null) return "A frame is width × height in cm";
      size = { type: "exact", w_mm: w, h_mm: h, turns: f.turns };
    } else {
      const long = parseCm(f.long);
      if (long == null) return "A frame's long edge is in cm";
      size = { type: "long_edge", long_mm: long };
    }
    const name = f.named ? f.name.trim() : autoName({ size, mat_mm: mat, outer: f.outer });
    const frame: FrameType = { id, name, size, mat_mm: mat, face_mm: face, fit: f.fill ? "fill" : "fit", outer: f.outer };
    return frameProblem(frame) ?? frame;
  }

  $effect(() => {
    if (start && !readOnly) {
      const f = newFrame(newId(), settings.wallsOuter);
      editing = { where: "show", id: f.id, from: null, isNew: true, form: formOf(f, false), assign: start.assign };
    }
  });

  const fail = (e: unknown) => onerror(String(e));
  const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
  const nameOf = (id: FrameTypeId | null) => frames.find((f) => f.frame.id === id)?.frame.name ?? "the show's frame";
  /** The library frame a show frame came from, if the library still has it. */
  const source = (sf: ShowFrame) => (sf.from ? library?.frames.find((f) => f.id === sf.from) : undefined);
  /** Whether a show frame is what its library frame is (the id aside). */
  const same = (a: FrameType, b: FrameType) => JSON.stringify({ ...a, id: "" }) === JSON.stringify({ ...b, id: "" });
  const editable = (f: FrameType) => f.size.type !== "unknown" && f.fit !== "unknown";

  function edit(where: "show" | "library", f: FrameType, from: FrameTypeId | null = null) {
    removing = null;
    editing = { where, id: f.id, from, isNew: false, form: formOf(f), assign: [] };
  }
  function add(where: "show" | "library") {
    removing = null;
    const f = newFrame(newId(), settings.wallsOuter);
    editing = { where, id: f.id, from: null, isNew: true, form: formOf(f, false), assign: [] };
  }
  async function save() {
    const e = editing;
    if (!e) return;
    const frame = frameOf(e.id, e.form);
    if (typeof frame === "string") return say(frame);
    if (e.where === "library") {
      try {
        library = await api.librarySaveFrame(frame);
        say(`“${frame.name}” is in the library${e.isNew ? "" : " as changed: shows that use it keep their copies until updated"}`);
        editing = null;
      } catch (err) {
        fail(err);
      }
      return;
    }
    const sf: ShowFrame = { frame, from: e.from };
    const n = uses.get(frame.id) ?? 0;
    const actions: WallsAction[] = e.isNew
      ? [{ action: "add_frame", frame: sf }, ...(e.assign.length ? [{ action: "set_print_frame", slots: e.assign, frame: frame.id } as WallsAction] : [])]
      : [{ action: "set_frame", frame: sf }];
    const ok = await act(actions, e.isNew ? "New frame" : "Frame", () =>
      e.isNew ? `“${frame.name}” is the show's${e.assign.length ? `: ${plural(e.assign.length, "print")} hang in it` : ""}` : `“${frame.name}” changed${n ? `: ${plural(n, "print")} hang anew` : ""}`,
    );
    if (ok) editing = null;
  }
  function useInShow(f: FrameType) {
    const have = frames.find((sf) => sf.from === f.id);
    if (have) return say(`The show has “${f.name}” already (as “${have.frame.name}”)`);
    void act([{ action: "add_frame", frame: { frame: { ...f, id: newId() }, from: f.id } }], "Frame from library", () => `“${f.name}” copied into the show: give it to prints from the print bar`);
  }
  function update(sf: ShowFrame) {
    const lib = source(sf);
    if (!lib) return;
    const n = uses.get(sf.frame.id) ?? 0;
    void act([{ action: "set_frame", frame: { frame: { ...lib, id: sf.frame.id }, from: lib.id } }], "Update frame", () => `“${lib.name}” as the library has it${n ? `: ${plural(n, "print")} hang anew` : ""}`);
  }
  async function keepInLibrary(sf: ShowFrame) {
    try {
      const id = newId();
      library = await api.librarySaveFrame({ ...sf.frame, id });
      // The show's copy now comes from it: *Update from library* follows later changes.
      await act([{ action: "set_frame", frame: { frame: sf.frame, from: id } }], "Frame", () => `“${sf.frame.name}” is in the library too`);
    } catch (err) {
      fail(err);
    }
  }
  async function remove() {
    const r = removing;
    if (!r) return;
    if (r.where === "library") {
      try {
        const name = library?.frames.find((f) => f.id === r.id)?.name ?? "The frame";
        library = await api.libraryRemoveFrame(r.id);
        say(`“${name}” is out of the library: shows keep their copies`);
        removing = null;
      } catch (err) {
        fail(err);
      }
      return;
    }
    const replace = r.replace || null;
    const n = uses.get(r.id) ?? 0;
    const name = nameOf(r.id);
    const ok = await act([{ action: "remove_frame", frame: r.id, replace }], "Remove frame", () => `“${name}” removed${n ? `: ${plural(n, "print")} hang in ${replace ? `“${nameOf(replace)}”` : "the show's frame"}` : ""}`);
    if (ok) removing = null;
  }
  let closeButton = $state<HTMLButtonElement>();
  export function cancelEdit(): boolean {
    if (!editing && !removing) return false;
    editing = removing = null;
    closeButton?.focus();
    return true;
  }
  const keys = (e: KeyboardEvent) => {
    e.stopPropagation();
    if (e.key === "Enter") void save();
    if (e.key === "Escape") cancelEdit();
  };
</script>

<div class="panel frames" role="dialog" aria-label="Frames">
  <b>Frames</b>
  {#if editing}
    {@const f = editing.form}
    {@const made = frameOf(editing.id, f)}
    <div class="editor" role="group" aria-label={editing.isNew ? "New frame" : "Edit frame"}>
      <span class="row">
        <span class="muted">{editing.isNew ? "New frame" : "Frame"} {editing.where === "library" ? "in the library" : "of this show"}</span>
        <input class="name" value={f.named || typeof made === "string" ? f.name : made.name} oninput={(e) => { f.name = e.currentTarget.value; f.named = true; }} onkeydown={keys} aria-label="Frame name" />
        {#if !f.named}<span class="muted small">named from its size until you name it</span>{/if}
      </span>
      <span class="row">
        <span class="seg" role="group" aria-label="Size">
          <button class="toggle" class:on={f.kind === "exact"} title="The size as given: a photo of another shape is fitted or cropped" onclick={() => (f.kind = "exact")}>Exact size</button>
          <button class="toggle" class:on={f.kind === "long_edge"} title="Only the long edge: the short side follows the photo, rounded up to a whole cm (the mat takes the rest)" onclick={() => (f.kind = "long_edge")}>Long edge</button>
        </span>
        <span class="seg" role="group" aria-label="The size is">
          <button class="toggle" class:on={f.outer} title="The size is the frame's outer edge: the face is inside it (Settings › Walls sets what new frames take)" onclick={() => (f.outer = true)}>Outer</button>
          <button class="toggle" class:on={!f.outer} title="The size is the glass's: the face goes round it" onclick={() => (f.outer = false)}>Glass</button>
        </span>
        {#if f.kind === "exact"}
          <input class="n" bind:value={f.w} onkeydown={keys} aria-label="Frame width, cm" /> × <input class="n" bind:value={f.h} onkeydown={keys} aria-label="Frame height, cm" /> cm
          <label title="Turned to the photo's way (upright for an upright photo); else hung as given"><input type="checkbox" bind:checked={f.turns} /> turns with the photo</label>
        {:else}
          <input class="n" bind:value={f.long} onkeydown={keys} aria-label="Long edge, cm" /> cm the long edge
        {/if}
      </span>
      <span class="row">
        <label>Mat <input class="n" bind:value={f.mat} onkeydown={keys} aria-label="Mat, cm" /> cm <span class="muted">(0: no mat)</span></label>
        <label>Face <input class="n" bind:value={f.face} onkeydown={keys} aria-label="Frame face, cm" /> cm</label>
        {#if f.kind === "exact"}
          <span class="seg" role="group" aria-label="A photo of another shape">
            <button class="toggle" class:on={!f.fill} title="The whole photo shows: the mat (or the paper) is wider on a side" onclick={() => (f.fill = false)}>Fit</button>
            <button class="toggle" class:on={f.fill} title="The opening is the frame's shape: the photo is cropped to fill it" onclick={() => (f.fill = true)}>Fill</button>
          </span>
        {/if}
      </span>
      {#if typeof made === "string"}<span class="bad small">{made}</span>{/if}
      <span class="row end">
        <button onclick={() => (editing = null)}>Cancel</button>
        <button class="primary" disabled={editing.where === "show" && readOnly} onclick={save}>{editing.isNew ? "Add" : "Save"}</button>
      </span>
    </div>
  {:else}
    <div class="cols">
      <section aria-label="This show's frames">
        <span class="row head"><b class="muted">This show</b>{#if !readOnly}<button class="mini" onclick={() => add("show")}>New frame</button>{/if}</span>
        {#each frames as sf (sf.frame.id)}
          {@const f = sf.frame}
          {@const n = uses.get(f.id) ?? 0}
          {@const lib = source(sf)}
          <div class="item">
            <span class="what">
              <b>{f.name}</b>{#if f.id === defaultId}<i class="dflt" title="The show's frame (Room settings ▾): every print not given another"> show's</i>{/if}
              <span class="muted">{editable(f) ? frameText(f) : "a frame only a newer C1 Studio knows"} · {plural(n, "print")}</span>
            </span>
            {#if removing?.where === "show" && removing.id === f.id}
              {@const r = removing}
              <span class="row">
                {#if n}
                  <span class="muted">its prints go to</span>
                  <select bind:value={r.replace} aria-label="Frame its prints go to">
                    <option value="">the show's frame</option>
                    {#each frames.filter((o) => o.frame.id !== f.id && o.frame.id !== defaultId) as o (o.frame.id)}<option value={o.frame.id}>{o.frame.name}</option>{/each}
                  </select>
                {/if}
                <button class="mini danger" onclick={remove}>Remove</button>
                <button class="mini" onclick={() => (removing = null)}>Cancel</button>
              </span>
            {:else if !readOnly}
              <span class="row">
                {#if lib && !same(lib, f)}<button class="mini" title="Take the library's “{lib.name}” as it is now: {frameText(lib)}" onclick={() => update(sf)}>Update from library</button>{/if}
                {#if !lib && editable(f)}<button class="mini" title="Keep a copy in the library, for other shows" onclick={() => keepInLibrary(sf)}>To library</button>{/if}
                {#if editable(f)}<button class="mini" onclick={() => edit("show", f, sf.from)}>Edit</button>{/if}
                <button class="mini danger" disabled={f.id === defaultId} title={f.id === defaultId ? "The show's frame stays: pick another in Room settings ▾ first" : "Take it out of this show"} onclick={() => (removing = { where: "show", id: f.id, replace: "" })}>Remove</button>
              </span>
            {/if}
          </div>
        {/each}
      </section>
      <section aria-label="Library frames">
        <span class="row head"><b class="muted">Library</b><span class="muted small">every show, every catalog</span><button class="mini" disabled={!library} onclick={() => add("library")}>New frame</button></span>
        {#if library?.problem}<p class="bad small">{library.problem}</p>{/if}
        {#if !library}<span class="muted">Reading the library…</span>{/if}
        {#each library?.frames ?? [] as f (f.id)}
          {@const inShow = frames.some((sf) => sf.from === f.id)}
          <div class="item">
            <span class="what"><b>{f.name}</b><span class="muted">{editable(f) ? frameText(f) : "a frame only a newer C1 Studio knows"}</span></span>
            {#if removing?.where === "library" && removing.id === f.id}
              <span class="row">
                <span class="muted">Shows keep their copies.</span>
                <button class="mini danger" onclick={remove}>Remove from library</button>
                <button class="mini" onclick={() => (removing = null)}>Cancel</button>
              </span>
            {:else}
              <span class="row">
                {#if !readOnly && editable(f)}<button class="mini" disabled={inShow} title={inShow ? "The show has a copy" : "Copy it into this show"} onclick={() => useInShow(f)}>{inShow ? "In this show" : "Use in show"}</button>{/if}
                {#if editable(f)}<button class="mini" onclick={() => edit("library", f)}>Edit</button>{/if}
                <button class="mini danger" onclick={() => (removing = { where: "library", id: f.id, replace: "" })}>Remove</button>
              </span>
            {/if}
          </div>
        {/each}
      </section>
    </div>
    <p class="muted small">A show keeps a copy of each library frame it uses: changing the library moves no show until <i>Update from library</i>. Give prints a frame from the print bar; Room settings ▾ picks the show's frame.</p>
    <span class="row end"><button bind:this={closeButton} onclick={onclose}>Close</button></span>
  {/if}
</div>

<style>
  .panel { flex: none; display: flex; flex-direction: column; gap: 8px; padding: 10px 14px; border-bottom: 1px solid var(--line); background: #1c1c1c; font-size: 12px; }
  .muted { color: var(--muted); }
  .small { font-size: 11px; margin: 0; }
  .bad { color: #ff9b9b; }
  .row { display: flex; align-items: center; flex-wrap: wrap; gap: 6px; }
  .row.end { justify-content: flex-end; }
  .head { margin-bottom: 4px; }
  .cols { display: grid; grid-template-columns: 1fr 1fr; gap: 14px; }
  section { min-width: 0; max-height: 260px; overflow: auto; }
  .item { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 3px 4px; border-bottom: 1px solid var(--line); }
  .what { display: flex; flex-direction: column; min-width: 0; }
  .what b, .what span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dflt { color: var(--queued); font-style: normal; font-size: 11px; }
  .editor { display: flex; flex-direction: column; gap: 8px; }
  input.n { width: 52px; }
  input.name { width: 220px; }
  .seg { display: inline-flex; gap: 2px; }
  .toggle, .mini { padding: 2px 9px; font-size: 12px; }
  .mini:disabled { opacity: 0.45; cursor: default; }
  .danger { color: #ff9b9b; }
</style>
