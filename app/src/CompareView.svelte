<script lang="ts">
  // Two versions side by side, in place of the sequence: A, the open version, and B, another.
  // Each is a strip of small tiles, marked with what B has that A has not (added, removed,
  // moved, changed); under them the list of those changes, to pick and bring into A as one
  // revision of A's history (Ctrl+Z takes them back). A is always the open version: picking
  // another A opens it, and the swap opens B.
  //
  // The tiles zoom as the sequence's do (the slider in the head, Ctrl+wheel, Ctrl+plus,
  // minus and 0), to a size of their own, up to two strips and the list filling the view;
  // big ones take the preview. The two strips scroll together, so a position in one is
  // under the same position in the other. Enter or a double-click opens a tile's photo in
  // the viewer; Esc comes back to it.
  //
  // B may also be a version as it was at a past revision (`past`, from the History; the open
  // version's own past too): its changes come back into A the same way. A past state never
  // changes, so only an edit of A makes a pick wait for the comparison again.
  import { onMount, tick } from "svelte";
  import * as api from "./lib/api";
  import type { Comparison, DocView, Project, ProjectPhoto, SlotId, VersionId } from "./lib/api";
  import SlotThumb from "./SlotThumb.svelte";
  import TileSize from "./TileSize.svelte";
  import Viewer from "./Viewer.svelte";
  import { flatten, maxTile, pos, slotName, type Placed } from "./lib/storyboard";
  import { sharpTiles, tileZoom } from "./lib/tiles.svelte";
  import { STRIP_MIN, STRIP_TILE, TAGS, changeOf, comparedAs, changeSig, changeText, keptPicks, marks, otherVersion, stripFit, type Mark } from "./lib/versions";
  import { bringLabel, pastText, whenLong, type PastState } from "./lib/timeline";

  let { project, view, first, past = null, photo, nameOf, readOnly, version, viewing = $bindable(false), onopen, onapplied, say, onerror }: {
    project: Project;
    /** A: the open version at its head. */
    view: DocView;
    /** B at first; null: the version A was made from, or else another. */
    first: VersionId | null;
    /** B at first as it was at a past revision (`first` is not read then). */
    past?: PastState | null;
    photo: (key: string) => ProjectPhoto | undefined;
    nameOf: (key: string) => string;
    readOnly: boolean;
    /** Bumped after edits in the library, for the viewer to read its photo again. */
    version: number;
    /** A tile's photo is open in the viewer (its keys are the viewer's then). */
    viewing?: boolean;
    /** Opens another version as A. */
    onopen: (id: VersionId) => Promise<void>;
    /** The changes were made in A: shown as the open version. */
    onapplied: (next: DocView) => Promise<unknown>;
    say: (text: string) => void;
    onerror: (text: string) => void;
  } = $props();

  // svelte-ignore state_referenced_locally (B at first; picked by the user from then on)
  let pastB = $state<PastState | null>(past);
  // svelte-ignore state_referenced_locally (B at first; picked by the user from then on)
  let b = $state<VersionId | null>(past ? past.version : first && first !== view.version ? first : otherVersion(project, view.version));
  /** B's past revision, while B is the past state given; null: B at its head. */
  let bRev = $derived(pastB && pastB.version === b ? pastB.rev : null);
  let cmp = $state.raw<Comparison | null>(null);
  /** The changes ticked: key → the change as it was seen (`changeSig`). */
  let picked = $state.raw(new Map<string, string>());
  /** Bumped to compare again (a pick refused: a version changed since). */
  let again = $state(0);
  let busy = $state(false);
  /** A comparison on its way: until it is in, the one shown is of what was before. */
  let pending = $state(false);
  /** B's photos the open version's pool has not: read here, for B's strip. */
  let theirs = $state.raw(new Map<string, ProjectPhoto>());
  let listEl = $state<HTMLElement>();
  let root = $state<HTMLElement>();

  /** The keys (Esc, Ctrl+Z) stay the tab's when what had the focus is gone or disabled: the
   *  sequence's tile, as the view opened; the apply button, once applied. */
  function keepKeys() {
    const at = document.activeElement as HTMLButtonElement | null;
    if (!at || at === document.body || at.disabled) root?.focus();
  }
  onMount(keepKeys);

  // B must be another version of the project (or a past state of any, A's too), and be
  // there still.
  $effect(() => {
    const there = !!b && project.versions.some((v) => v.id === b);
    if (there && bRev !== null) return;
    if (!there || b === view.version) b = otherVersion(project, view.version);
  });
  // Compared again on every new view of A (an edit, undo, a cherry-pick), another B, and
  // when a pick was refused.
  let comparing = 0;
  /** The two versions the ticks were made on: other versions, other changes. */
  let pickedFor = "";
  $effect(() => {
    const [x, y, r] = [view.version, b, bRev];
    void view.rev;
    void view;
    void again;
    if (!y || (x === y && r === null)) {
      cmp = null;
      return;
    }
    const n = ++comparing;
    pending = true;
    (r === null ? api.projectCompare(x, y) : api.projectCompareAt({ version: x }, { version: y, rev: r }))
      .then(async (c) => {
        if (n !== comparing) return;
        cmp = c;
        pending = false;
        // Ticks stay only on the same two versions, and only where the change is still
        // exactly the one ticked; another B (or A) starts with none.
        const pair = `${x} ${y} ${r ?? ""}`;
        picked = pair === pickedFor ? keptPicks(picked, c) : new Map();
        pickedFor = pair;
        const missing = c.b.doc.pool.map((e) => e.photo.key).filter((k) => !photo(k) && !theirs.has(k));
        if (missing.length) {
          const read = await api.projectPhotos(missing);
          const next = new Map(theirs);
          for (const p of read) next.set(p.key, p);
          theirs = next;
        }
      })
      .catch((e) => {
        if (n === comparing) pending = false;
        onerror(String(e));
      });
  });
  /** What is ticked may be brought over: the comparison shown is of A and B as they are. */
  let current = $derived(!pending && comparedAs(cmp, view.version, view.rev, b, bRev));

  const photoOf = (key: string) => photo(key) ?? theirs.get(key);
  const bNames = $derived(new Map(cmp?.b.doc.pool.map((e) => [e.photo.key, e.photo.name]) ?? []));
  const nameAny = (key: string) => photoOf(key)?.name ?? bNames.get(key) ?? nameOf(key);
  let nameA = $derived(project.versions.find((v) => v.id === view.version)?.meta.name ?? "A");
  /** B's version's name; with its past revision, B's name on the screen. */
  let versionB = $derived(project.versions.find((v) => v.id === b)?.meta.name ?? "B");
  let nameB = $derived(pastB && bRev !== null ? `${versionB} · ${pastB.name ?? whenLong(pastB.at)}` : versionB);
  let m = $derived(cmp ? marks(cmp.changes) : { a: new Map<SlotId, Mark>(), b: new Map<SlotId, Mark>() });
  let stripA = $derived(cmp ? flatten(cmp.a.doc) : []);
  let stripB = $derived(cmp ? flatten(cmp.b.doc) : []);
  let texts = $derived(cmp ? new Map(cmp.changes.map((c) => [c.key, changeText(c, cmp!, nameAny)])) : new Map<string, string>());
  let all = $derived(!!cmp && cmp.changes.length > 0 && cmp.changes.every((c) => picked.has(c.key)));
  const MARK_WORDS: Record<Mark, string> = { add: "added in B", rem: "not in B", mov: "moved in B", chg: "changed in B" };

  function toggle(key: string) {
    const c = cmp?.changes.find((x) => x.key === key);
    if (!cmp || !c) return;
    const next = new Map(picked);
    if (!next.delete(key)) next.set(key, changeSig(c, cmp));
    picked = next;
  }
  function toggleAll() {
    const c = cmp;
    picked = all || !c ? new Map() : new Map(c.changes.map((x) => [x.key, changeSig(x, c)]));
  }
  /** A marked tile: its change picked or not, and shown in the list. */
  function fromTile(side: "a" | "b", id: SlotId) {
    if (!cmp) return;
    const c = changeOf(cmp.changes, side, id);
    if (!c) return;
    toggle(c.key);
    listEl?.querySelector<HTMLElement>(`[data-key="${CSS.escape(c.key)}"]`)?.scrollIntoView({ block: "nearest" });
  }
  async function swap() {
    if (!b || bRev !== null) return;
    const was = view.version;
    const to = b;
    await onopen(to);
    b = was;
  }
  async function apply() {
    if (!cmp || !b || !current || busy || readOnly || !picked.size) return;
    const keys = cmp.changes.filter((c) => picked.has(c.key)).map((c) => c.key);
    busy = true;
    const from = pastB && bRev !== null ? pastB : null;
    try {
      const label = from ? bringLabel(keys.length, versionB, from) : undefined;
      const next = await api.projectCherryPick(view.version, { version: b, rev: bRev }, cmp.heads, keys, label);
      picked = new Map();
      await onapplied(next);
      await tick();
      keepKeys();
      say(`Brought ${keys.length} change${keys.length === 1 ? "" : "s"} from “${nameB}” into “${nameA}”: one step, Ctrl+Z takes ${keys.length === 1 ? "it" : "them"} back`);
    } catch (e) {
      if (String(e).includes(api.CHANGED_SINCE)) {
        // Compared again: the ticks stay where the change is still the one ticked.
        const ticked = keys.length;
        again++;
        const who = from ? `“${nameA}”` : `“${nameA}” or “${nameB}”`;
        say(`${who} changed since they were compared: nothing was brought over. Compared again; check the ticks (${ticked} before) and apply again`);
      } else onerror(String(e));
    } finally {
      busy = false;
    }
  }

  // The tiles' size. The biggest: two strips, each as tall as half of what the head and the
  // list (`LIST_MIN` at least, so it stays readable) leave, a tile as wide as a strip at most.
  const LIST_MIN = 128;
  /** A strip's padding and scroll bar, under and over its tiles. */
  const AROUND = { w: 4, h: 30 };
  const GAP = 4;
  /** A chapter's mark between tiles: its line and margins. */
  const MARK = 10;
  let rootH = $state(0);
  let headH = $state(0);
  let rowsW = $state(0);
  /** A strip's width: the row's, less its label (64 px and a gap). */
  let stripW = $derived(Math.max(0, rowsW - 72));
  let rowRoom = $derived(rootH > 0 ? Math.max(1, (rootH - 20 - headH - 3 * 8 - LIST_MIN) / 2) : 0);
  let maxSize = $derived(Math.max(STRIP_MIN, maxTile(stripW, rowRoom, false, AROUND)));
  const breaks = (strip: Placed[]) => strip.filter((p) => p.i === 0 && p.s > 0).length;
  /** Both strips across the view, or as near as the smallest tile gets. */
  let fit = $derived(
    Math.min(
      ...[stripA, stripB].map((s) => stripFit(s.length, breaks(s), stripW - AROUND.w, { gap: GAP, mark: MARK, min: STRIP_MIN, max: maxSize })),
    ),
  );
  const zoom = tileZoom("project-compare-tiles", { fallback: STRIP_TILE, min: STRIP_MIN, max: () => maxSize, fit: () => fit });
  let size = $derived(zoom.size);
  const sharp = sharpTiles({ board: () => root, size: () => size, deps: () => [stripA, stripB], key: "tile" });
  $effect(() => (root ? zoom.wheel(root) : undefined));

  // The two strips scroll together. One put where the other is says so with a scroll of its
  // own, which is not followed back: a shorter strip, at its end, would pull the other back.
  const strips: HTMLElement[] = [];
  const put = new WeakMap<HTMLElement, number>();
  function follow(from: HTMLElement) {
    const was = put.get(from);
    put.delete(from);
    if (was === from.scrollLeft) return;
    for (const other of strips) {
      if (!other || other === from || Math.abs(other.scrollLeft - from.scrollLeft) < 1) continue;
      const before = other.scrollLeft;
      other.scrollLeft = from.scrollLeft;
      if (other.scrollLeft !== before) put.set(other, other.scrollLeft);
    }
  }
  // The wheel over a strip that does not fit scrolls it across (with Ctrl, it zooms).
  $effect(() => {
    const el = root;
    if (!el) return;
    const across = (e: WheelEvent) => {
      if (e.ctrlKey || e.metaKey || e.shiftKey || !e.deltaY || e.deltaX) return;
      const strip = (e.target as Element | null)?.closest?.<HTMLElement>(".strip");
      if (!strip || strip.scrollWidth <= strip.clientWidth) return;
      e.preventDefault();
      strip.scrollLeft += e.deltaY;
    };
    el.addEventListener("wheel", across, { passive: false });
    return () => el.removeEventListener("wheel", across);
  });

  // The keys: a tile focused per strip (one tab stop each), the arrows between tiles (up and
  // down to the other strip, at the same position), Enter to the viewer.
  type Side = "a" | "b";
  const tileKey = (side: Side, id: SlotId) => `${side}:${id}`;
  const stripOf = (side: Side) => (side === "a" ? stripA : stripB);
  let focusOf = $state<Record<Side, SlotId | null>>({ a: null, b: null });
  /** The tile of each strip the Tab key reaches: the one focused last, else the first. */
  let tabbed = $derived({
    a: stripA.some((p) => p.slot.id === focusOf.a) ? focusOf.a : (stripA[0]?.slot.id ?? null),
    b: stripB.some((p) => p.slot.id === focusOf.b) ? focusOf.b : (stripB[0]?.slot.id ?? null),
  });
  const tileAt = (el: EventTarget | null) => {
    const t = (el as Element | null)?.closest?.<HTMLElement>("[data-tile]");
    if (!t) return null;
    const [side, ...id] = t.dataset.tile!.split(":");
    return { el: t, side: side as Side, id: id.join(":") };
  };
  /** Focuses the tile `id` of a strip; gone, the one now at its place there (`n`), the
   *  strip's last, or the comparison itself, so the keys stay the tab's. */
  function focusTile(side: Side, id: SlotId, n?: number) {
    const strip = stripOf(side);
    const near = strip.some((p) => p.slot.id === id) ? id : n !== undefined ? strip[Math.min(n, strip.length - 1)]?.slot.id : undefined;
    const el = near ? root?.querySelector<HTMLElement>(`[data-tile="${CSS.escape(tileKey(side, near))}"]`) : null;
    if (!el) return root?.focus();
    el.focus({ preventScroll: true });
    el.scrollIntoView({ block: "nearest", inline: "nearest" });
  }
  function onkey(e: KeyboardEvent) {
    if (looking) {
      // The viewer's keys: Enter or Space would press the tile under it.
      if (e.key === "Enter" || e.key === " ") e.preventDefault();
      return;
    }
    if (zoom.byKey(e)) return e.preventDefault();
    const t = tileAt(e.target);
    if (!t || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
    const strip = stripOf(t.side);
    const at = strip.findIndex((p) => p.slot.id === t.id);
    let to: [Side, Placed | undefined] | null = null;
    if (e.key === "Enter") open(t.side, t.id);
    else if (e.key === "ArrowLeft" || e.key === "ArrowRight") to = [t.side, strip[at + (e.key === "ArrowLeft" ? -1 : 1)]];
    else if (e.key === "Home" || e.key === "End") to = [t.side, e.key === "Home" ? strip[0] : strip.at(-1)];
    else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
      const side: Side = t.side === "a" ? "b" : "a";
      const other = stripOf(side);
      to = [side, other[Math.min(at, other.length - 1)]];
    } else return;
    e.preventDefault();
    if (to?.[1]) focusTile(to[0], to[1].slot.id);
  }

  // The viewer, over a tile's photo; it steps through the photos of that tile's strip.
  /** The tile whose photo is shown, and where it was in its strip (`n`). */
  let looking = $state<{ side: Side; id: SlotId; n: number } | null>(null);
  $effect(() => {
    viewing = looking !== null;
  });
  const rowOf = (p: Placed | undefined) => {
    const k = p?.slot.kind;
    return k?.type === "photo" ? (photoOf(k.chosen)?.row ?? undefined) : undefined;
  };
  let lookable = $derived(looking ? stripOf(looking.side).filter((p) => rowOf(p) !== undefined) : []);
  // The photo shown gone (out of the library, its slot out of the strip, the comparison
  // gone): the viewer closes, and the keys are the tab's again.
  $effect(() => {
    const at = looking;
    if (at && rowOf(lookable.find((p) => p.slot.id === at.id)) === undefined) void closeViewer();
  });
  function open(side: Side, id: SlotId) {
    const strip = stripOf(side);
    const n = strip.findIndex((x) => x.slot.id === id);
    if (strip[n]?.slot.kind.type !== "photo") return;
    if (rowOf(strip[n]) === undefined) return say("This photo is not in the library");
    looking = { side, id, n };
  }
  async function closeViewer() {
    const was = looking;
    looking = null;
    if (!was) return;
    await tick();
    focusTile(was.side, was.id, was.n);
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions (the keys of the tiles inside) -->
<section
  class="compare"
  aria-label="Compare two versions"
  tabindex="-1"
  style:--cs="{size}px"
  style:--list-min="{LIST_MIN}px"
  bind:this={root}
  bind:clientHeight={rootH}
  onkeydown={onkey}
  onfocusin={(e) => {
    const t = tileAt(e.target);
    if (t) focusOf[t.side] = t.id;
  }}
  ondblclick={(e) => {
    const t = tileAt(e.target);
    if (t) open(t.side, t.id);
  }}
>
  <div class="head" bind:clientHeight={headH}>
    <label>A <select aria-label="Version A, the open one" value={view.version} onchange={(e) => onopen(e.currentTarget.value)}>
      {#each project.versions as v (v.id)}<option value={v.id}>{v.meta.name}</option>{/each}
    </select></label>
    <button class="toggle" title={bRev !== null ? "B is a past state: it cannot be opened" : "Open B, and compare A with it"} aria-label="Swap A and B" disabled={!b || bRev !== null} onclick={swap}>⇄</button>
    <label>B <select
      aria-label="Version B"
      value={b}
      onchange={(e) => {
        pastB = null;
        b = e.currentTarget.value;
      }}
    >
      {#each project.versions.filter((v) => v.id !== view.version || (bRev !== null && v.id === b)) as v (v.id)}<option value={v.id}>{v.meta.name}</option>{/each}
    </select></label>
    {#if pastB && bRev !== null}
      <span class="past-b" title="B is “{versionB}” as it was then, read-only: what it had that A has not comes back as one step">
        as of {pastText(pastB)}
        {#if pastB.version !== view.version}<button class="clear" aria-label="Compare with “{versionB}” as it is now" title="Compare with “{versionB}” as it is now" onclick={() => (pastB = null)}>✕</button>{/if}
      </span>
    {/if}
    {#if cmp}
      <span class="count" aria-live="polite">{cmp.changes.length === 0 ? "No differences" : `${cmp.changes.length} difference${cmp.changes.length === 1 ? "" : "s"}`}</span>
      {#if cmp.matching === "photos"}<span class="muted" title="Neither was made from the other: slots are matched by their photos">matched by photo</span>{/if}
    {/if}
    <span class="zoom"><TileSize {size} min={STRIP_MIN} max={maxSize} {fit} what="both strips" onsize={zoom.set} /></span>
  </div>
  {#if !b}
    <p class="muted pad">This project has one version: make a copy of it to compare.</p>
  {:else if cmp}
    <div class="rows" bind:clientWidth={rowsW}>
      {#each [{ side: "a" as const, name: nameA, strip: stripA, marked: m.a }, { side: "b" as const, name: nameB, strip: stripB, marked: m.b }] as s, k (s.side)}
        <div class="row">
          <span class="lab" title={s.name}>{s.side.toUpperCase()} <small>{s.name}</small></span>
          <div class="strip" role="group" aria-label="Version {s.side.toUpperCase()}, “{s.name}”" bind:this={strips[k]} onscroll={(e) => follow(e.currentTarget)}>
            {#each s.strip as p (p.slot.id)}
              {@const mk = s.marked.get(p.slot.id)}
              {@const c = mk ? changeOf(cmp.changes, s.side, p.slot.id) : undefined}
              {@const label = `${pos(p.n)}. ${slotName(p.slot, nameAny)}${mk ? `: ${MARK_WORDS[mk]}` : ""}`}
              {@const tk = tileKey(s.side, p.slot.id)}
              {#if p.i === 0 && p.s > 0}<span class="chap" aria-hidden="true"></span>{/if}
              <!-- A marked tile ticks its change; any opens its photo in the viewer (Enter, a double-click). -->
              <button
                class="ct {mk ? `m-${mk}` : 'plain'}"
                class:sel={!!c && picked.has(c.key)}
                aria-pressed={c ? picked.has(c.key) : undefined}
                aria-label={label}
                title={p.slot.kind.type === "photo" ? `${label} (Enter or double-click: the viewer)` : label}
                data-tile={tk}
                tabindex={tabbed[s.side] === p.slot.id ? 0 : -1}
                onclick={() => mk && fromTile(s.side, p.slot.id)}
              >
                <span class="box"><SlotThumb slot={p.slot} photo={photoOf} nameOf={nameAny} sharp={sharp.has(tk)} /></span>
                {#if mk}<i aria-hidden="true">{mk === "add" ? "+" : mk === "rem" ? "−" : mk === "mov" ? "↔" : "≈"}</i>{/if}
              </button>
            {:else}
              <span class="muted">No slots</span>
            {/each}
          </div>
        </div>
      {/each}
    </div>
    <div class="changes">
      <div class="ch-head">
        <b>What “{nameB}” has that “{nameA}” does not</b>
        {#if cmp.changes.length}<label class="all"><input type="checkbox" checked={all} onchange={toggleAll} /> select all</label>{/if}
      </div>
      <ul bind:this={listEl} aria-label="Changes to bring into “{nameA}”">
        {#each cmp.changes as c (c.key)}
          {@const t = TAGS[c.kind]}
          <li data-key={c.key}>
            <label>
              <input type="checkbox" checked={picked.has(c.key)} onchange={() => toggle(c.key)} />
              <span class="tag t-{t.mark}">{t.tag}</span>
              <span class="text">{texts.get(c.key)}</span>
            </label>
          </li>
        {:else}
          <li class="muted">“{nameA}” has everything “{nameB}” has, in the same order.</li>
        {/each}
      </ul>
      {#if cmp.changes.length}
        <div class="apply">
          <button class="toggle on" disabled={!picked.size || !current || busy || readOnly} title={current ? "" : "Comparing again…"} onclick={apply}>Apply selected to “{nameA}” ({picked.size})</button>
          <span class="muted">One change in “{nameA}”'s history: Ctrl+Z takes it back. {bRev !== null ? "The History keeps that state as it was." : `“${nameB}” stays as it is.`}</span>
        </div>
      {/if}
    </div>
  {:else}
    <p class="muted pad">Comparing…</p>
  {/if}
</section>

{#if looking}
  {@const at = lookable.findIndex((p) => p.slot.id === looking?.id)}
  {@const row = rowOf(lookable[at])}
  {#if row !== undefined}
    <Viewer
      {row}
      next={rowOf(lookable[at + 1])}
      {version}
      blocked={false}
      onclose={closeViewer}
      onstep={(d) => {
        const p = lookable[at + d];
        if (p && looking) {
          looking = { side: looking.side, id: p.slot.id, n: p.n };
          focusOf[looking.side] = p.slot.id;
        }
      }}
    />
  {/if}
{/if}

<style>
  .compare:focus { outline: none; }
  /* The head, the two strips (as tall as their tiles), and the list in what is left: at least
     `--list-min`, scrolled on its own. */
  .compare { flex: 1 1 auto; min-width: 0; min-height: 0; display: flex; flex-direction: column; gap: 8px; padding: 10px 12px; overflow: auto; font-size: 12px; }
  .head { flex: none; display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .head select { font: inherit; color: var(--text); background: var(--bg); border: 1px solid var(--line); border-radius: 3px; max-width: 220px; }
  .zoom { margin-left: auto; display: inline-flex; align-items: center; gap: 8px; }
  .past-b { display: inline-flex; align-items: center; gap: 4px; padding: 1px 2px 1px 8px; border-radius: 10px; background: #2a3550; color: #c8d8ff; white-space: nowrap; }
  .past-b .clear { font: inherit; line-height: 1; padding: 2px 5px; border: 0; border-radius: 8px; background: transparent; color: inherit; cursor: pointer; }
  .past-b .clear:hover { background: rgb(255 255 255 / 12%); }
  .count { font-weight: 600; }
  .muted { color: var(--muted); }
  .pad { padding: 12px 0; }
  .rows { flex: none; display: flex; flex-direction: column; gap: 8px; }
  .row { display: flex; align-items: center; gap: 8px; }
  .lab { width: 64px; flex: none; font-weight: 700; display: flex; flex-direction: column; }
  .lab small { font-weight: normal; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .strip { flex: 1; min-width: 0; display: flex; align-items: center; gap: 4px; overflow-x: auto; padding: 4px 2px 8px; }
  .chap { flex: none; align-self: stretch; width: 2px; margin: 0 4px; background: var(--line); }
  /* A tile `--cs` square; its mark's border and sign grow with it, within reason. */
  .ct { position: relative; flex: none; width: var(--cs); height: var(--cs); padding: 2px; border: clamp(2px, calc(var(--cs) / 90), 4px) solid transparent; border-radius: 4px; background: var(--panel); }
  .ct.plain { cursor: default; }
  .box { position: relative; width: 100%; height: 100%; display: flex; align-items: center; justify-content: center; overflow: hidden; }
  .ct i { position: absolute; right: 2px; top: 1px; z-index: 1; font-style: normal; font-weight: 700; font-size: clamp(12px, calc(var(--cs) * 0.05), 20px); line-height: 1.3; padding: 0 0.35em; border-radius: 3px; background: rgb(0 0 0 / 75%); }
  .ct.m-add { border-color: #3fb96b; }
  .ct.m-add i { color: #7be3a0; }
  .ct.m-rem { border-color: #e05a5a; }
  .ct.m-rem i { color: #ff9a9a; }
  .ct.m-rem :global(img) { opacity: 0.5; }
  .ct.m-mov { border-color: #4f8fe0; }
  .ct.m-mov i { color: #9cc3ff; }
  .ct.m-chg { border-color: #d6a630; }
  .ct.m-chg i { color: #f0d27a; }
  .ct.sel { box-shadow: 0 0 0 2px var(--text); }
  .ct:focus-visible { outline: 2px solid var(--queued); outline-offset: 1px; }
  .changes { flex: 1 1 0; min-height: var(--list-min); display: flex; flex-direction: column; gap: 6px; border-top: 1px solid var(--line); padding-top: 8px; }
  .ch-head { flex: none; display: flex; align-items: center; gap: 12px; }
  .all { color: var(--muted); display: inline-flex; gap: 4px; align-items: center; }
  ul { flex: 1 1 0; min-height: 0; overflow: auto; list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 2px; }
  li label { display: flex; align-items: center; gap: 8px; padding: 3px 4px; border-radius: 4px; cursor: pointer; }
  li label:hover { background: var(--hover); }
  .tag { flex: none; min-width: 96px; text-align: center; font-size: 10px; text-transform: uppercase; letter-spacing: 0.04em; padding: 1px 6px; border-radius: 3px; }
  .t-add { background: #163a26; color: #9ff0c0; }
  .t-rem { background: #4a1c1c; color: #ffb0b0; }
  .t-mov { background: #1c2f4a; color: #b0d0ff; }
  .t-chg { background: #4a3a14; color: #ffd99a; }
  .t-sec { background: #333; color: var(--text); }
  .text { overflow-wrap: anywhere; }
  .apply { flex: none; display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  .apply .toggle:disabled { opacity: 0.5; cursor: default; }
</style>
