<script lang="ts">
  // The Projects tab's toolbar: which project is open (its menu) and which version (its
  // button opens the versions as cards: VersionsPopover), the History panel, the tile size
  // (in the Story tab), and undo and redo. The Story and the books are tabs under it
  // (EditionTabs).
  import Menu from "./Menu.svelte";
  import TileSize from "./TileSize.svelte";
  import type { Project, VersionId } from "./lib/api";
  import { statusLabel } from "./lib/projects";

  let {
    projects, project, version, story, size, max, fit, undoScope, canUndo, canRedo, readOnly, historyOn, versionsOpen, comparing,
    onopen, oncreate, onrename, ondelete, onversions, onhistory, oncompare, onsize, onundo, onredo,
  }: {
    projects: Project[];
    project: Project | null;
    version: VersionId | null;
    /** The Story tab is open (not a book's). */
    story: boolean;
    size: number;
    /** The biggest tile: one as big as the board. */
    max: number;
    /** The tile size at which the whole sequence is on screen. */
    fit: number;
    undoScope: string;
    canUndo: boolean;
    canRedo: boolean;
    /** Why the open version cannot be changed here, if it cannot. */
    readOnly: string | null;
    /** The History panel is shown. */
    historyOn: boolean;
    /** The versions popover is open. */
    versionsOpen: boolean;
    /** Two versions are compared, in place of the sequence. */
    comparing: boolean;
    onopen: (id: string) => void;
    oncreate: () => void;
    onrename: () => void;
    ondelete: () => void;
    /** Opens (or closes) the versions popover, under the button at `at`. */
    onversions: (at: { x: number; y: number }) => void;
    onhistory: () => void;
    oncompare: () => void;
    onsize: (px: number) => void;
    onundo: () => void;
    onredo: () => void;
  } = $props();

  let open = $state<{ which: "project"; x: number; y: number } | null>(null);
  let current = $derived(project?.versions.find((v) => v.id === version));
  let min = $derived(Math.min(fit, 96));

  function show(which: "project", e: MouseEvent) {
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
    <button
      class="pick version"
      aria-haspopup="dialog"
      aria-expanded={versionsOpen}
      aria-label="Version {current.meta.name}, {statusLabel(current.meta.status)}{readOnly ? ', read-only' : ''}. Show all versions"
      title="All versions as cards: open, compare, copy, rename, set the status"
      onclick={(e) => { const r = e.currentTarget.getBoundingClientRect(); onversions({ x: r.left, y: r.bottom + 4 }); }}
    >
      {#if !/^version\b/i.test(current.meta.name)}<span class="what">Version</span>{/if} <b>{current.meta.name}</b> <span class="st {current.meta.status}">{statusLabel(current.meta.status)}</span>{#if readOnly}<span class="ro"> read-only</span>{/if} ▾
    </button>
    <button class="toggle" class:on={historyOn} aria-pressed={historyOn} title="This version's history: its sessions of work, checkpoints, and any state to look back at or restore" onclick={onhistory}>History</button>
    <button
      class="toggle"
      class:on={comparing}
      aria-pressed={comparing}
      disabled={(project.versions.length < 2 || !story) && !comparing}
      title={!story ? "Versions are compared in the Story tab" : project.versions.length < 2 ? "Make a second version to compare: New version (copy of this one)" : "What another version has that this one has not, to bring over change by change"}
      onclick={oncompare}
    >Compare</button>
    <!-- Comparing, the strips have a size of their own, set in the comparison's head. -->
    {#if !comparing && story}<TileSize {size} {min} {max} {fit} what="the whole sequence" {onsize} />{/if}
    <span class="undo">
      <button class="toggle" aria-label="Undo" title="Undo in {undoScope} (Ctrl+Z)" disabled={!canUndo} onclick={onundo}>↶</button>
      <button class="toggle" aria-label="Redo" title="Redo (Ctrl+Y)" disabled={!canRedo} onclick={onredo}>↷</button>
    </span>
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
{/if}

<style>
  .bar { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; padding: 6px 12px; border-bottom: 1px solid var(--line); background: var(--panel); }
  .pick { padding: 3px 8px; border: 1px solid var(--line); border-radius: 4px; max-width: 260px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .pick:hover { background: var(--hover); }
  .what { color: var(--muted); }
  .toggle:disabled { color: #666; cursor: default; }
  .undo { display: inline-flex; gap: 4px; margin-left: auto; }
  .undo button { font-size: 15px; line-height: 1; padding: 3px 9px; }
  .undo button:disabled { opacity: 0.4; cursor: default; }
  .ro { color: #f0c674; font-size: 12px; }
  .pick.version[aria-expanded="true"] { border-color: var(--queued); background: var(--hover); }
  .st { display: inline-block; font-size: 10.5px; font-weight: 600; padding: 0 7px; border-radius: 99px; background: #ffffff14; color: #c9ced6; }
  .st.review { background: #ffc46b24; color: #ffc46b; }
  .st.final { background: #5fcf8e22; color: #5fcf8e; }
  .toggle:focus-visible, .pick:focus-visible { outline: 2px solid var(--queued); outline-offset: 1px; }
</style>
