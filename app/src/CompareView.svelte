<script lang="ts">
  // Two versions side by side, in place of the sequence: A, the open version, and B, another.
  // Each is a strip of small tiles, marked with what B has that A has not (added, removed,
  // moved, changed); under them the list of those changes, to pick and bring into A as one
  // revision of A's history (Ctrl+Z takes them back). A is always the open version: picking
  // another A opens it, and the swap opens B.
  import { onMount, tick } from "svelte";
  import * as api from "./lib/api";
  import type { Comparison, DocView, Project, ProjectPhoto, SlotId, VersionId } from "./lib/api";
  import SlotThumb from "./SlotThumb.svelte";
  import { flatten, pos, slotName } from "./lib/storyboard";
  import { TAGS, changeOf, changeSig, changeText, keptPicks, marks, otherVersion, type Mark } from "./lib/versions";

  let { project, view, first, photo, nameOf, readOnly, onopen, onapplied, say, onerror }: {
    project: Project;
    /** A: the open version at its head. */
    view: DocView;
    /** B at first; null: the version A was made from, or else another. */
    first: VersionId | null;
    photo: (key: string) => ProjectPhoto | undefined;
    nameOf: (key: string) => string;
    readOnly: boolean;
    /** Opens another version as A. */
    onopen: (id: VersionId) => Promise<void>;
    /** The changes were made in A: shown as the open version. */
    onapplied: (next: DocView) => Promise<unknown>;
    say: (text: string) => void;
    onerror: (text: string) => void;
  } = $props();

  // svelte-ignore state_referenced_locally (B at first; picked by the user from then on)
  let b = $state<VersionId | null>(first && first !== view.version ? first : otherVersion(project, view.version));
  let cmp = $state.raw<Comparison | null>(null);
  /** The changes ticked: key → the change as it was seen (`changeSig`). */
  let picked = $state.raw(new Map<string, string>());
  /** Bumped to compare again (a pick refused: a version changed since). */
  let again = $state(0);
  let busy = $state(false);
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

  // B must be another version of the project, and be there still.
  $effect(() => {
    if (!b || b === view.version || !project.versions.some((v) => v.id === b)) b = otherVersion(project, view.version);
  });
  // Compared again on every new view of A (an edit, undo, a cherry-pick), another B, and
  // when a pick was refused.
  let comparing = 0;
  /** The two versions the ticks were made on: other versions, other changes. */
  let pickedFor = "";
  $effect(() => {
    const [x, y] = [view.version, b];
    void view.rev;
    void view;
    void again;
    if (!y || x === y) {
      cmp = null;
      return;
    }
    const n = ++comparing;
    api
      .projectCompare(x, y)
      .then(async (c) => {
        if (n !== comparing) return;
        cmp = c;
        // Ticks stay only on the same two versions, and only where the change is still
        // exactly the one ticked; another B (or A) starts with none.
        const pair = `${x} ${y}`;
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
      .catch((e) => onerror(String(e)));
  });

  const photoOf = (key: string) => photo(key) ?? theirs.get(key);
  const bNames = $derived(new Map(cmp?.b.doc.pool.map((e) => [e.photo.key, e.photo.name]) ?? []));
  const nameAny = (key: string) => photoOf(key)?.name ?? bNames.get(key) ?? nameOf(key);
  let nameA = $derived(project.versions.find((v) => v.id === view.version)?.meta.name ?? "A");
  let nameB = $derived(project.versions.find((v) => v.id === b)?.meta.name ?? "B");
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
    if (!b) return;
    const was = view.version;
    const to = b;
    await onopen(to);
    b = was;
  }
  async function apply() {
    if (!cmp || !b || busy || readOnly || !picked.size) return;
    const keys = cmp.changes.filter((c) => picked.has(c.key)).map((c) => c.key);
    busy = true;
    try {
      const next = await api.projectCherryPick(view.version, b, cmp.heads, keys);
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
        say(`“${nameA}” or “${nameB}” changed since they were compared: nothing was brought over. Compared again; check the ticks (${ticked} before) and apply again`);
      } else onerror(String(e));
    } finally {
      busy = false;
    }
  }
</script>

<section class="compare" aria-label="Compare two versions" tabindex="-1" bind:this={root}>
  <div class="head">
    <label>A <select aria-label="Version A, the open one" value={view.version} onchange={(e) => onopen(e.currentTarget.value)}>
      {#each project.versions as v (v.id)}<option value={v.id}>{v.meta.name}</option>{/each}
    </select></label>
    <button class="toggle" title="Open B, and compare A with it" aria-label="Swap A and B" disabled={!b} onclick={swap}>⇄</button>
    <label>B <select aria-label="Version B" value={b} onchange={(e) => (b = e.currentTarget.value)}>
      {#each project.versions.filter((v) => v.id !== view.version) as v (v.id)}<option value={v.id}>{v.meta.name}</option>{/each}
    </select></label>
    {#if cmp}
      <span class="count" aria-live="polite">{cmp.changes.length === 0 ? "No differences" : `${cmp.changes.length} difference${cmp.changes.length === 1 ? "" : "s"}`}</span>
      {#if cmp.matching === "photos"}<span class="muted" title="Neither was made from the other: slots are matched by their photos">matched by photo</span>{/if}
    {/if}
  </div>
  {#if !b}
    <p class="muted pad">This project has one version: make a copy of it to compare.</p>
  {:else if cmp}
    {#each [{ side: "a" as const, name: nameA, strip: stripA, marked: m.a }, { side: "b" as const, name: nameB, strip: stripB, marked: m.b }] as s (s.side)}
      <div class="row">
        <span class="lab" title={s.name}>{s.side.toUpperCase()} <small>{s.name}</small></span>
        <div class="strip" role="group" aria-label="Version {s.side.toUpperCase()}, “{s.name}”">
          {#each s.strip as p (p.slot.id)}
            {@const mk = s.marked.get(p.slot.id)}
            {@const label = `${pos(p.n)}. ${slotName(p.slot, nameAny)}${mk ? `: ${MARK_WORDS[mk]}` : ""}`}
            {#if p.i === 0 && p.s > 0}<span class="chap" aria-hidden="true"></span>{/if}
            {#if mk}
              {@const c = changeOf(cmp.changes, s.side, p.slot.id)}
              <button class="ct m-{mk}" class:sel={!!c && picked.has(c.key)} aria-pressed={!!c && picked.has(c.key)} aria-label={label} title={label} onclick={() => fromTile(s.side, p.slot.id)}>
                <SlotThumb slot={p.slot} photo={photoOf} nameOf={nameAny} />
                <i aria-hidden="true">{mk === "add" ? "+" : mk === "rem" ? "−" : mk === "mov" ? "↔" : "≈"}</i>
              </button>
            {:else}
              <div class="ct" role="img" aria-label={label} title={label}><SlotThumb slot={p.slot} photo={photoOf} nameOf={nameAny} /></div>
            {/if}
          {:else}
            <span class="muted">No slots</span>
          {/each}
        </div>
      </div>
    {/each}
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
          <button class="toggle on" disabled={!picked.size || busy || readOnly} onclick={apply}>Apply selected to “{nameA}” ({picked.size})</button>
          <span class="muted">One change in “{nameA}”'s history: Ctrl+Z takes it back. “{nameB}” stays as it is.</span>
        </div>
      {/if}
    </div>
  {:else}
    <p class="muted pad">Comparing…</p>
  {/if}
</section>

<style>
  .compare:focus { outline: none; }
  .compare { flex: 1 1 auto; min-width: 0; min-height: 0; display: flex; flex-direction: column; gap: 8px; padding: 10px 12px; overflow: auto; font-size: 12px; }
  .head { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .head select { font: inherit; color: var(--text); background: var(--bg); border: 1px solid var(--line); border-radius: 3px; max-width: 220px; }
  .count { font-weight: 600; }
  .muted { color: var(--muted); }
  .pad { padding: 12px 0; }
  .row { display: flex; align-items: center; gap: 8px; }
  .lab { width: 64px; flex: none; font-weight: 700; display: flex; flex-direction: column; }
  .lab small { font-weight: normal; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .strip { flex: 1; min-width: 0; display: flex; gap: 4px; overflow-x: auto; padding: 4px 2px 8px; }
  .chap { flex: none; width: 2px; margin: 0 4px; background: var(--line); }
  .ct { position: relative; flex: none; width: 68px; height: 68px; display: flex; align-items: center; justify-content: center; padding: 2px; border: 2px solid transparent; border-radius: 4px; background: var(--panel); }
  .ct i { position: absolute; right: 2px; top: 1px; font-style: normal; font-weight: 700; font-size: 12px; padding: 0 4px; border-radius: 3px; background: rgb(0 0 0 / 75%); }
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
  .changes { display: flex; flex-direction: column; gap: 6px; border-top: 1px solid var(--line); padding-top: 8px; min-height: 0; }
  .ch-head { display: flex; align-items: center; gap: 12px; }
  .all { color: var(--muted); display: inline-flex; gap: 4px; align-items: center; }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 2px; }
  li label { display: flex; align-items: center; gap: 8px; padding: 3px 4px; border-radius: 4px; cursor: pointer; }
  li label:hover { background: var(--hover); }
  .tag { flex: none; min-width: 96px; text-align: center; font-size: 10px; text-transform: uppercase; letter-spacing: 0.04em; padding: 1px 6px; border-radius: 3px; }
  .t-add { background: #163a26; color: #9ff0c0; }
  .t-rem { background: #4a1c1c; color: #ffb0b0; }
  .t-mov { background: #1c2f4a; color: #b0d0ff; }
  .t-chg { background: #4a3a14; color: #ffd99a; }
  .t-sec { background: #333; color: var(--text); }
  .text { overflow-wrap: anywhere; }
  .apply { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  .apply .toggle:disabled { opacity: 0.5; cursor: default; }
</style>
