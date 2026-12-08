<script lang="ts">
  // The Projects tab's toolbar: which project and version is open (each with its menu),
  // the view over it, the tile size, pairs, and undo and redo.
  import Menu from "./Menu.svelte";
  import TileSize from "./TileSize.svelte";
  import type { ChapterStart, FirstPage, Project, VersionId, VersionStatus } from "./lib/api";
  import { STATUSES, statusLabel, type View } from "./lib/projects";

  let {
    projects, project, version, view, pairs, size, max, fit, canUndo, canRedo, readOnly, versionsOn, comparing,
    onopen, oncreate, onrename, ondelete, onversion, onfork, onrenameversion, onstatus, onreceives,
    onpromote, ondeleteversion, onexport, onversions, oncompare, onpairs, onchapterstart, onfirstpage, onsize, onundo, onredo, onview,
  }: {
    projects: Project[];
    project: Project | null;
    version: VersionId | null;
    view: View;
    pairs: boolean;
    size: number;
    /** The biggest tile: one as big as the board. */
    max: number;
    /** The tile size at which the whole sequence is on screen. */
    fit: number;
    canUndo: boolean;
    canRedo: boolean;
    readOnly: boolean;
    /** The versions and history panel is shown. */
    versionsOn: boolean;
    /** Two versions are compared, in place of the sequence. */
    comparing: boolean;
    onopen: (id: string) => void;
    oncreate: () => void;
    onrename: () => void;
    ondelete: () => void;
    onversion: (id: VersionId) => void;
    onfork: () => void;
    onrenameversion: () => void;
    /** A new version with other alternates shown. */
    onpromote: () => void;
    ondeleteversion: () => void;
    /** Export this version as an album of the source (Capture One), in its order. */
    onexport: () => void;
    onversions: () => void;
    oncompare: () => void;
    onstatus: (status: VersionStatus) => void;
    onreceives: (on: boolean) => void;
    onpairs: () => void;
    /** Where chapters start in pairs: a project setting. */
    onchapterstart: (start: ChapterStart) => void;
    /** Which page of the first spread the sequence starts on, in pairs: a project setting. */
    onfirstpage: (page: FirstPage) => void;
    onsize: (px: number) => void;
    onundo: () => void;
    onredo: () => void;
    /** Another view over the version: its sequence, or a book's spreads. */
    onview: (view: View) => void;
  } = $props();

  let open = $state<{ which: "project" | "version"; x: number; y: number } | null>(null);
  let current = $derived(project?.versions.find((v) => v.id === version));
  let min = $derived(Math.min(fit, 96));

  function show(which: "project" | "version", e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    open = { which, x: r.left, y: r.bottom + 2 };
  }
  // Runs before the menu closes, while what its items read is still there.
  const act = (run: () => unknown) => () => {
    run();
    open = null;
  };
</script>

<div class="bar" role="toolbar" aria-label="Project">
  <button class="pick" aria-haspopup="menu" title="Open, make, rename or delete a project" onclick={(e) => show("project", e)}>
    <span class="what">Project</span> <b>{project?.meta.name || "None"}</b> ▾
  </button>
  {#if project && current}
    <button class="pick" aria-haspopup="menu" title="Switch versions, copy this one, rename it, set its status" onclick={(e) => show("version", e)}>
      <b>{current.meta.name}</b> <span class="what">· {statusLabel(current.meta.status)}</span> ▾
    </button>
    <button class="toggle" class:on={versionsOn} aria-pressed={versionsOn} title="The versions, each under the one it was made from, and this version's history" onclick={onversions}>Versions</button>
    <button
      class="toggle"
      class:on={comparing}
      aria-pressed={comparing}
      disabled={(project.versions.length < 2 || view === "spreads") && !comparing}
      title={view === "spreads" ? "Versions are compared in the Sequence view" : project.versions.length < 2 ? "Make a second version to compare: New version (copy of this one)" : "What another version has that this one has not, to bring over change by change"}
      onclick={oncompare}
    >Compare</button>
    <nav class="tabs" aria-label="View of the project">
      <button class:on={view === "sequence"} aria-pressed={view === "sequence"} onclick={() => onview("sequence")}>Sequence</button>
      <button class:on={view === "spreads"} aria-pressed={view === "spreads"} title="Books: the sequence laid out as spreads" onclick={() => onview("spreads")}>Spreads</button>
      <button disabled title="Exhibition walls to scale: in a later version">Walls</button>
    </nav>
    {#if view === "sequence"}<button class="toggle" class:on={pairs} aria-pressed={pairs} title="Show the sequence as facing pages, the first on the right (P)" onclick={onpairs}>Pairs</button>{/if}
    {#if (pairs || view === "spreads") && project}
      {@const own = (project.meta.chapter_start ?? "new_spread") !== "continuous"}
      <button
        class="toggle"
        class:on={own}
        aria-pressed={own}
        title="Each chapter starts on a spread of its own, a blank page before it when needed; off, chapters run on (a setting of the project)"
        onclick={() => onchapterstart(own ? "continuous" : "new_spread")}
      >Chapters on new spreads</button>
      {@const left = project.meta.first_page === "left"}
      <span class="seg" role="group" aria-label="First page" title="Which page of the first spread the sequence starts on: right, as a book opens (a blank page facing it), or left (a setting of the project)">
        <span class="muted">First page</span>
        <button class="toggle" class:on={left} aria-pressed={left} onclick={() => !left && onfirstpage("left")}>Left</button>
        <button class="toggle" class:on={!left} aria-pressed={!left} onclick={() => left && onfirstpage("right")}>Right</button>
      </span>
    {/if}
    <!-- Comparing, the strips have a size of their own, set in the comparison's head. -->
    {#if !comparing && view === "sequence"}<TileSize {size} {min} {max} {fit} what="the whole sequence" {onsize} />{/if}
    <span class="undo">
      <button class="toggle" aria-label="Undo" title="Undo (Ctrl+Z)" disabled={!canUndo} onclick={onundo}>↶</button>
      <button class="toggle" aria-label="Redo" title="Redo (Ctrl+Y)" disabled={!canRedo} onclick={onredo}>↷</button>
    </span>
    {#if readOnly}<span class="ro" title="This version was saved by a newer C1 Studio">read-only</span>{/if}
  {/if}
</div>

{#if open?.which === "project"}
  <Menu x={open.x} y={open.y} title="Projects (this app's, not Capture One's)" onclose={() => (open = null)}>
    {#each projects as p (p.id)}
      <button role="menuitemradio" aria-checked={p.id === project?.id} onclick={act(() => onopen(p.id))}>
        {p.id === project?.id ? "✓ " : ""}{p.meta.name || "Untitled"}<span class="key">{p.versions.length} version{p.versions.length === 1 ? "" : "s"}</span>
      </button>
    {/each}
    {#if projects.length}<div class="menu-sep" role="separator"></div>{/if}
    <button role="menuitem" onclick={act(oncreate)}>New project…</button>
    {#if project}
      <button role="menuitem" onclick={act(onrename)}>Rename “{project.meta.name}”…</button>
      <button role="menuitem" class="danger" onclick={act(ondelete)}>Delete “{project.meta.name}”…</button>
    {/if}
  </Menu>
{:else if open?.which === "version" && project && current}
  <Menu x={open.x} y={open.y} title="Versions of “{project.meta.name}”" onclose={() => (open = null)}>
    {#each project.versions as v (v.id)}
      <button role="menuitemradio" aria-checked={v.id === version} onclick={act(() => onversion(v.id))}>
        {v.id === version ? "✓ " : ""}{v.meta.name}<span class="key">{statusLabel(v.meta.status)}{v.meta.receives_pool_updates ? "" : " · own pool"}</span>
      </button>
    {/each}
    <div class="menu-sep" role="separator"></div>
    <button role="menuitem" onclick={act(onfork)}>New version (copy of this one)…</button>
    <button role="menuitem" disabled={readOnly} onclick={act(onpromote)}>New version with alternates…</button>
    <button role="menuitem" onclick={act(onrenameversion)}>Rename “{current.meta.name}”…</button>
    <button role="menuitem" title="Its photos, in its order, as an album the catalog keeps" onclick={act(onexport)}>Export to Capture One album…</button>
    <button
      role="menuitem"
      class="danger"
      disabled={project.versions.length <= 1}
      title={project.versions.length <= 1 ? "A project keeps one version at least" : ""}
      onclick={act(ondeleteversion)}
    >Delete “{current.meta.name}”…</button>
    <div class="menu-note">Status</div>
    {#each STATUSES as s}
      <button role="menuitemradio" aria-checked={current.meta.status === s.value} onclick={act(() => onstatus(s.value))}>
        {current.meta.status === s.value ? "● " : "○ "}{s.label}
      </button>
    {/each}
    <div class="menu-sep" role="separator"></div>
    <button
      role="menuitemcheckbox"
      aria-checked={current.meta.receives_pool_updates}
      title="Photos added to (or taken out of) another version's pool for every version reach this one's too"
      onclick={act(() => onreceives(!current.meta.receives_pool_updates))}
    >
      {current.meta.receives_pool_updates ? "☑" : "☐"} Receives pool updates
    </button>
  </Menu>
{/if}

<style>
  .bar { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; padding: 6px 12px; border-bottom: 1px solid var(--line); background: var(--panel); }
  .pick { padding: 3px 8px; border: 1px solid var(--line); border-radius: 4px; max-width: 260px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .pick:hover { background: var(--hover); }
  .what { color: var(--muted); }
  .tabs button:disabled, .toggle:disabled { color: #666; cursor: default; }
  .undo { display: inline-flex; gap: 4px; margin-left: auto; }
  .undo button { font-size: 15px; line-height: 1; padding: 3px 9px; }
  .undo button:disabled { opacity: 0.4; cursor: default; }
  .ro { color: #f0c674; font-size: 12px; }
  .seg { display: inline-flex; align-items: center; gap: 4px; }
  .seg .muted { color: var(--muted); font-size: 12px; }
  .toggle:focus-visible, .pick:focus-visible { outline: 2px solid var(--queued); outline-offset: 1px; }
</style>
