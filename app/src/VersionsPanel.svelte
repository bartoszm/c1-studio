<script lang="ts">
  // The Projects tab's versions, docked at the left of the sequence: the tree of versions
  // (each under the one it was made from, with its status), and the open version's history,
  // newest first. A revision is restored (the head moves there; nothing is deleted), named
  // to be found again, looked at without restoring it, or branched from into a new version.
  // The history is read again whenever the version shown changes (an edit, undo, redo).
  import { untrack } from "svelte";
  import Menu from "./Menu.svelte";
  import * as api from "./lib/api";
  import type { DocView, HistoryView, Project, VersionId, VersionStatus } from "./lib/api";
  import { STATUSES } from "./lib/projects";
  import { historyRows, mergeHistory, pathMoved, versionTree, whenText, type HistoryRow } from "./lib/versions";

  let {
    project, view, previewing, readOnly, onopen, onstatus, onrename, ondelete, onduplicate, onpromote, oncompare,
    onrestore, onbranch, onpreview, onnamed, onfold, onerror,
  }: {
    project: Project;
    /** The open version at its head: read again, the history is read again too. */
    view: DocView;
    /** The revision being looked at, if one is. */
    previewing: number | null;
    readOnly: boolean;
    onopen: (id: VersionId) => void;
    onstatus: (id: VersionId, status: VersionStatus) => void;
    onrename: (id: VersionId) => void;
    ondelete: (id: VersionId) => void;
    /** A copy of the open version as it is now. */
    onduplicate: () => void;
    /** A new version with other alternates shown. */
    onpromote: () => void;
    /** The open version compared with `id`. */
    oncompare: (id: VersionId) => void;
    onrestore: (rev: number, row: HistoryRow) => void;
    onbranch: (rev: number) => void;
    /** Look at a revision without restoring it; null: back to the head. */
    onpreview: (rev: number | null) => void;
    /** A revision was named (or its name taken off): said to the user. */
    onnamed: (rev: number, name: string | null) => void;
    onfold: () => void;
    onerror: (text: string) => void;
  } = $props();

  /** The newest revisions read at first; older ones on asking. */
  const PAGE = 100;
  /** The revisions read of the open version: a run from the newest down, with no gap. */
  let history = $state.raw<HistoryView | null>(null);
  /** How many of the newest revisions are held: a page, more once older ones are asked for. */
  let keep = PAGE;
  /** The run held, cut to the newest `keep` (it stays a run with no gap). */
  const kept = (h: HistoryView): HistoryView => (h.revisions.length > keep ? { head: h.head, revisions: h.revisions.slice(-keep) } : h);
  /** The named revisions older than that run, for *named only*. */
  let named = $state.raw<HistoryView | null>(null);
  let onlyNamed = $state(false);
  let naming = $state<number | null>(null);
  let nameValue = $state("");
  let menu = $state<{ id: VersionId; x: number; y: number } | null>(null);

  let tree = $derived(versionTree(project));
  let oldest = $derived(history?.revisions[0]?.rev ?? 0);
  let shown = $derived.by(() => {
    if (!history || !onlyNamed || !named) return history;
    const older = named.revisions.filter((r) => r.rev < oldest);
    return { head: history.head, revisions: [...older, ...history.revisions] };
  });
  let rows = $derived(shown ? historyRows(shown, onlyNamed) : []);
  let current = $derived(project.versions.find((v) => v.id === view.version));

  /** The version `history` is of. */
  let heldFor: VersionId | null = null;
  /** Counts the reads of what is new: one answering after a later one is dropped. */
  let reading = 0;
  const fail = (e: unknown) => onerror(String(e));

  /** What is new since the newest revision read (that one again too: the next change may
   *  have joined it), and where the head is: a page, not the whole history, after every
   *  edit, undo or redo. Another version: its newest page. */
  async function readNew() {
    const version = view.version;
    const n = ++reading;
    if (heldFor !== version || !history) {
      const page = await api.projectHistory(version, { newest: PAGE });
      if (n !== reading) return;
      history = page;
      heldFor = version;
      keep = PAGE;
      named = null;
      if (onlyNamed) await readNamed();
      return;
    }
    const newest = history.revisions.at(-1)?.rev ?? 0;
    const after = newest > 0 ? newest - 1 : null;
    const page = await api.projectHistory(version, { after, newest: PAGE });
    if (n !== reading || heldFor !== version || !history) return;
    const was = history.head.rev;
    // More new than a page: the newest page alone, as for another version.
    history = page.revisions.length >= PAGE ? page : kept(mergeHistory(history, page, (r) => after === null || r > after));
    // The head moved back or across (undo, redo, restore): which older named revisions
    // are on its path may have changed. A new revision on top changes none of them. Not
    // shown now: read again when *named only* is turned on.
    if (onlyNamed && pathMoved(was, page)) await readNamed();
  }
  /** One revision again (its name, given by a status), as it is now. */
  async function readOne(rev: number) {
    const version = view.version;
    if (heldFor !== version || !history) return;
    const page = await api.projectHistory(version, { after: rev > 0 ? rev - 1 : null, before: rev + 1 });
    if (heldFor === version && history) history = mergeHistory(history, page, (r) => r === rev);
    if (onlyNamed) await readNamed();
  }
  /** The named revisions of the whole history, for *named only*. */
  async function readNamed() {
    const version = view.version;
    const page = await api.projectHistory(version, { named: true });
    if (heldFor === version) named = page;
  }
  /** The next older revisions. */
  async function readOlder() {
    const version = view.version;
    if (!history || oldest <= 0) return;
    const before = oldest;
    try {
      const page = await api.projectHistory(version, { before, newest: PAGE * 5 });
      if (heldFor !== version || !history) return;
      keep = history.revisions.length + page.revisions.length;
      history = mergeHistory(history, page, (r) => r < before);
    } catch (e) {
      fail(e);
    }
  }

  // Every new view of the version (an edit, undo, redo, restore): what is new.
  $effect(() => {
    void view.version;
    void view.rev;
    void view;
    untrack(() => readNew().catch(fail));
  });
  // A change to the project (a status naming the head revision): that revision again.
  $effect(() => {
    void project;
    untrack(() => history && readOne(history.head.rev).catch(fail));
  });
  // Named only: the named revisions, read each time it is turned on (where the head is may
  // have moved meanwhile).
  $effect(() => {
    if (onlyNamed) untrack(() => readNamed().catch(fail));
  });
  // Another version: no name being typed.
  let shownFor = untrack(() => view.version);
  $effect(() => {
    if (view.version !== shownFor) {
      shownFor = view.version;
      naming = null;
    }
  });

  function startNaming(row: HistoryRow) {
    naming = row.rev;
    nameValue = row.name ?? "";
  }
  async function keepName(rev: number) {
    const name = nameValue.trim() || null;
    naming = null;
    try {
      const page = await api.projectNameRevision(view.version, rev, name);
      // One older than the run held (listed by *named only*) is not added to it
      // (`mergeHistory`): the run keeps no gap, and the named list is read again.
      if (heldFor === view.version && history) history = mergeHistory(history, page, (r) => r === rev);
      if (onlyNamed) await readNamed();
      onnamed(rev, name);
    } catch (e) {
      onerror(String(e));
    }
  }
  function nameKey(e: KeyboardEvent, rev: number) {
    if (e.key === "Enter") {
      e.preventDefault();
      keepName(rev);
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      naming = null;
    }
  }
  const focusIt = (el: HTMLInputElement) => {
    el.focus();
    el.select();
  };
  const stateText: Record<HistoryRow["state"], string> = {
    head: "the version as it is now",
    before: "",
    undone: "undone: Ctrl+Y brings it back",
    branch: "on another branch",
  };
  // Runs before the menu closes, while what its items read is still there.
  const act = (run: () => unknown) => () => {
    run();
    menu = null;
  };
</script>

<aside class="versions" aria-label="Versions and history">
  <div class="head">
    <button class="fold" aria-label="Hide the versions" title="Hide the versions and history" onclick={onfold}>«</button>
    <b>Versions</b>
  </div>
  <div class="tree" role="list" aria-label="Versions of the project">
    {#each tree as row (row.id)}
      <div class="vi" class:on={row.id === view.version} role="listitem" style:margin-left="{Math.min(row.depth, 4) * 12}px">
        <div class="vrow">
          <button class="vn" aria-current={row.id === view.version ? "true" : undefined} title="Open “{row.name}”" onclick={() => onopen(row.id)}>{row.name}</button>
          <button class="more" aria-label="More for “{row.name}”" title="Rename, copy, compare or delete" onclick={(e) => { const r = e.currentTarget.getBoundingClientRect(); menu = { id: row.id, x: r.left, y: r.bottom + 2 }; }}>⋯</button>
        </div>
        <div class="vrow">
          <select
            class="st {row.status}"
            aria-label="Status of “{row.name}”"
            value={row.status}
            onchange={(e) => onstatus(row.id, e.currentTarget.value as VersionStatus)}
          >
            {#each STATUSES as s}<option value={s.value}>{s.label}</option>{/each}
            {#if row.status === "unknown"}<option value="unknown" disabled>Unknown</option>{/if}
          </select>
          <small class="muted">{row.origin}</small>
        </div>
      </div>
    {/each}
  </div>
  <div class="acts">
    <button class="btn" onclick={onduplicate} title="A copy of the open version as it is now">Duplicate this version</button>
    <button class="btn" onclick={onpromote} disabled={readOnly} title="A new version in which other alternates are the ones shown">New version with alternates…</button>
  </div>

  <div class="head hist-head">
    <b>History{current ? `: ${current.meta.name}` : ""}</b>
    <label class="chk"><input type="checkbox" bind:checked={onlyNamed} /> named only</label>
  </div>
  <ol class="hist" aria-label="History of the open version, newest first">
    {#each rows as row (row.rev)}
      <li class="{row.state}" class:named={!!row.name} class:looking={previewing === row.rev}>
        <button
          class="what"
          title={row.state === "head" ? "The version as it is now" : "Look at the version as it was then, without restoring it"}
          aria-pressed={previewing === row.rev}
          onclick={() => onpreview(row.state === "head" || previewing === row.rev ? null : row.rev)}
        >
          <span class="label">{row.label}</span>
          <small class="muted">{whenText(row.at)}{row.name ? "" : ` · ${row.rev}`}{stateText[row.state] ? ` · ${stateText[row.state]}` : ""}</small>
          {#if row.name}<span class="name">{row.name}</span>{/if}
        </button>
        {#if naming === row.rev}
          <input class="nm" use:focusIt bind:value={nameValue} placeholder="Name of this revision, Enter" aria-label="Name of revision {row.rev}" onkeydown={(e) => nameKey(e, row.rev)} onblur={() => naming === row.rev && keepName(row.rev)} />
        {:else}
          <div class="ha">
            {#if row.state !== "head"}
              <button class="mini" title="Make the version as it was then the one shown; nothing is deleted, and Ctrl+Z, Ctrl+Y go on from there" onclick={() => onrestore(row.rev, row)}>Restore</button>
            {/if}
            <button class="mini" onclick={() => startNaming(row)}>{row.name ? "Rename" : "Name…"}</button>
            <button class="mini" title="A new version from the version as it was then" onclick={() => onbranch(row.rev)}>Branch from here…</button>
          </div>
        {/if}
      </li>
    {:else}
      <li class="empty muted">{onlyNamed ? "No revision has a name yet: Name… one to find it again." : "Nothing yet."}</li>
    {/each}
    {#if oldest > 0 && !onlyNamed}
      <li class="more-rows"><button class="mini" onclick={readOlder}>Show older ({oldest} more)</button></li>
    {/if}
  </ol>
</aside>

{#if menu}
  {@const m = menu}
  {@const v = project.versions.find((x) => x.id === m.id)}
  {#if v}
    <Menu x={m.x} y={m.y} title={v.meta.name} onclose={() => (menu = null)}>
      {#if v.id !== view.version}
        <button role="menuitem" onclick={act(() => onopen(v.id))}>Open</button>
        <button role="menuitem" onclick={act(() => oncompare(v.id))}>Compare with the open version</button>
      {/if}
      <button role="menuitem" onclick={act(() => onrename(v.id))}>Rename…</button>
      <div class="menu-sep" role="separator"></div>
      <button role="menuitem" class="danger" disabled={project.versions.length <= 1} title={project.versions.length <= 1 ? "A project keeps one version at least" : ""} onclick={act(() => ondelete(v.id))}>Delete “{v.meta.name}”…</button>
    </Menu>
  {/if}
{/if}

<style>
  .versions { width: 250px; flex: none; display: flex; flex-direction: column; min-height: 0; border-right: 1px solid var(--line); background: #1e1e1e; font-size: 12px; }
  .head { display: flex; align-items: center; gap: 8px; padding: 6px 10px; border-bottom: 1px solid var(--line); }
  .hist-head { border-top: 1px solid var(--line); justify-content: space-between; }
  .fold { padding: 0 6px; border-radius: 3px; color: var(--muted); }
  .fold:hover { background: var(--hover); color: var(--text); }
  .muted { color: var(--muted); }
  .tree { max-height: 40%; overflow: auto; padding: 8px; display: flex; flex-direction: column; gap: 6px; }
  .vi { border: 1px solid var(--line); border-radius: 6px; padding: 6px 8px; display: flex; flex-direction: column; gap: 4px; background: var(--panel); }
  .vi.on { border-color: var(--queued); background: #1d2533; }
  .vrow { display: flex; align-items: center; gap: 6px; min-width: 0; }
  .vn { flex: 1; min-width: 0; text-align: left; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; padding: 1px 2px; border-radius: 3px; }
  .vn:hover { background: var(--hover); }
  .more { padding: 0 6px; color: var(--muted); border-radius: 3px; }
  .more:hover { background: var(--hover); color: var(--text); }
  .vrow small { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0; }
  .st { font: inherit; font-size: 11px; border-radius: 99px; padding: 1px 6px; border: 1px solid var(--line); color: var(--text); background: #2a2a2a; flex: none; }
  .st.review { background: #4a3a14; color: #ffd99a; border-color: #6b5420; }
  .st.final { background: #163a26; color: #9ff0c0; border-color: #24583a; }
  .acts { display: flex; flex-direction: column; gap: 4px; padding: 0 8px 8px; }
  .btn { padding: 3px 8px; border: 1px solid var(--line); border-radius: 4px; text-align: left; }
  .btn:hover:not(:disabled) { background: var(--hover); }
  .btn:disabled { opacity: 0.5; cursor: default; }
  .chk { display: inline-flex; align-items: center; gap: 4px; color: var(--muted); font-weight: normal; }
  .hist { flex: 1; overflow: auto; list-style: none; margin: 0; padding: 8px; display: flex; flex-direction: column; gap: 4px; }
  .hist li { padding: 4px 6px; border-radius: 5px; background: #262626; border: 1px solid transparent; }
  .hist li.head { border-color: var(--queued); }
  .hist li.named { border-left: 3px solid #c9a227; }
  .hist li.undone, .hist li.branch { opacity: 0.65; }
  .hist li.looking { background: #2b3a4d; }
  .what { display: flex; flex-direction: column; align-items: flex-start; gap: 1px; width: 100%; text-align: left; padding: 1px 2px; border-radius: 3px; }
  .what:hover { background: var(--hover); }
  .label { overflow-wrap: anywhere; }
  .name { font-weight: 600; color: #f0d27a; overflow-wrap: anywhere; }
  .ha { display: flex; flex-wrap: wrap; gap: 4px; margin-top: 3px; }
  .mini { font-size: 11px; padding: 0 6px; border: 1px solid var(--line); border-radius: 3px; color: var(--muted); }
  .mini:hover { background: var(--hover); color: var(--text); }
  .nm { width: 100%; margin-top: 3px; font: inherit; color: var(--text); background: var(--bg); border: 1px solid var(--queued); border-radius: 3px; padding: 2px 4px; box-sizing: border-box; }
  .empty { background: none !important; }
  .more-rows { background: none !important; text-align: center; }
  button:focus-visible, select:focus-visible { outline: 2px solid var(--queued); outline-offset: 1px; }
</style>
