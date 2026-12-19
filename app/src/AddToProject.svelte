<script lang="ts">
  // "Add to project…" from the photo menu, or for an album's photos: into the pool of a
  // project's version, and at the end of its sequence if asked. The pools of the other
  // versions take them too by the project's default, which can be changed here for this
  // once. A project here is the app's own, not one of Capture One's.
  import { onMount, untrack } from "svelte";
  import * as api from "./lib/api";
  import type { Project, Scope, VersionId } from "./lib/api";
  import { backdrop } from "./lib/backdrop";
  import { keepChoice, readChoice } from "./lib/stored";
  import { reachedCount, versionNames } from "./lib/projects";
  import { logShown } from "./lib/errors.svelte";

  let { rows, what, onclose, onnote }: {
    /** The photos, or how to find them (an album's, read when added). */
    rows: number[] | (() => Promise<number[]>);
    /** What they are, in the title: "3 photos", "the photos of “Coast”". */
    what: string;
    onclose: () => void;
    /** What was done, or why not, for the footer. */
    onnote: (text: string) => void;
  } = $props();

  let projects = $state.raw<Project[]>([]);
  /** The project chosen; "" for a new one. */
  let chosen = $state("");
  let name = $state("");
  let version = $state<VersionId>("");
  let inSequence = $state(true);
  let scope = $state<"this" | "all" | "some">("all");
  let some = $state<VersionId[]>([]);
  let busy = $state(false);
  let failed = $state<string | null>(null);
  logShown("Add to project", () => failed);

  let project = $derived(projects.find((p) => p.id === chosen));
  let others = $derived(project?.versions.filter((v) => v.id !== version) ?? []);

  onMount(async () => {
    try {
      projects = await api.projectList();
      chosen = readChoice("project", projects.map((p) => p.id), projects[0]?.id ?? "");
    } catch (e) {
      failed = String(e);
    }
  });
  // A project chosen: its current version, and its default scope.
  $effect(() => {
    const p = projects.find((x) => x.id === chosen);
    untrack(() => {
      version = p?.current ?? "";
      scope = p?.meta.pool_scope ?? "all";
      some = [];
    });
  });

  async function add() {
    busy = true;
    failed = null;
    try {
      // The photos first: with none, no project is made for nothing.
      const photos = typeof rows === "function" ? await rows() : rows;
      if (!photos.length) {
        failed = "There are no photos to add.";
        return;
      }
      let target = project;
      if (!target) {
        target = await api.projectCreate(name.trim() || "Untitled project");
        // Chosen from now on: should adding fail, Add again goes to it, not to another new one.
        projects = [target, ...projects];
        chosen = target.id;
      }
      const v = target.versions.some((x) => x.id === version) ? version : target.current;
      let to: api.RowsPlace | null = null;
      if (inSequence) {
        const last = (await api.projectDoc(v)).doc.sequence.sections.at(-1);
        if (last) to = { section: last.id, after: last.slots.at(-1)?.id ?? null };
      }
      const reach: Scope = scope === "some" ? { some } : scope;
      const done = await api.projectAddRows(v, photos, to, reach);
      keepChoice("project", target.id);
      const also = reachedCount(done.versions);
      const n = photos.length;
      onnote(
        `${n.toLocaleString()} photo${n === 1 ? "" : "s"} added to “${target.meta.name}” (${versionNames(target).get(v) ?? "its version"})` +
          (also ? `, and to the pools of ${also} other version${also === 1 ? "" : "s"}` : ""),
      );
      onclose();
    } catch (e) {
      failed = String(e);
    } finally {
      busy = false;
    }
  }
  const shade = backdrop(() => !busy && onclose());
</script>

<svelte:window onkeydown={(e) => { if (e.key === "Escape" && !busy) { e.preventDefault(); onclose(); } }} />

<div class="backdrop" role="presentation" {...shade}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="add-project-title">
    <h2 id="add-project-title">Add {what} to a project</h2>
    <p class="muted">Projects are this app's own (books, exhibitions, stories), not Capture One's. Nothing here changes the catalog.</p>
    <label class="row">
      <span>Project</span>
      <select bind:value={chosen}>
        {#each projects as p (p.id)}<option value={p.id}>{p.meta.name || "Untitled"}</option>{/each}
        <option value="">New project…</option>
      </select>
    </label>
    {#if !project}
      <!-- Enter in the name adds, as the button does. -->
      <form onsubmit={(e) => { e.preventDefault(); if (!busy && name.trim()) void add(); }}>
        <label class="row">
          <span>Name</span>
          <!-- svelte-ignore a11y_autofocus -->
          <input class="tree-search" bind:value={name} placeholder="The new project's name" autofocus />
        </label>
      </form>
    {:else}
      {#if project.versions.length > 1}
        <label class="row">
          <span>Version</span>
          <select bind:value={version} onchange={() => (some = [])}>
            {#each project.versions as v (v.id)}<option value={v.id}>{v.meta.name}</option>{/each}
          </select>
        </label>
      {/if}
    {/if}
    <label class="check"><input type="checkbox" bind:checked={inSequence} /> Also at the end of its sequence</label>
    {#if project && project.versions.length > 1}
      <fieldset>
        <legend>The pools of the other versions</legend>
        <label><input type="radio" bind:group={scope} value="all" /> every version taking pool updates ({others.filter((v) => v.meta.receives_pool_updates).length})</label>
        <label><input type="radio" bind:group={scope} value="this" /> none: this version only</label>
        <label><input type="radio" bind:group={scope} value="some" /> these:</label>
        {#if scope === "some"}
          <div class="some">
            {#each others as v (v.id)}
              <label><input type="checkbox" bind:group={some} value={v.id} /> {v.meta.name}</label>
            {/each}
          </div>
        {/if}
        <p class="muted small">Only their pools: their sequences stay as they are.</p>
      </fieldset>
    {/if}
    {#if failed}<p class="error">{failed}</p>{/if}
    <div class="buttons">
      <button onclick={onclose} disabled={busy}>Cancel</button>
      <button class="primary" disabled={busy || (!project && !name.trim())} onclick={add}>{busy ? "Adding…" : "Add"}</button>
    </div>
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; z-index: 20; display: grid; place-items: center; padding: 16px; background: rgb(0 0 0 / 55%); }
  .dialog { width: min(460px, 100%); max-height: calc(100vh - 32px); overflow: auto; padding: 18px 20px; background: var(--panel); border: 1px solid var(--line); border-radius: 6px; box-shadow: 0 12px 40px rgb(0 0 0 / 50%); }
  h2 { margin: 0 0 6px; font-size: 16px; font-weight: 600; }
  p { margin: 6px 0; }
  .muted { color: var(--muted); }
  .small { font-size: 12px; }
  .row { display: grid; grid-template-columns: 70px 1fr; align-items: center; gap: 8px; margin: 8px 0; }
  .row select, .row input { font: inherit; color: var(--text); background: var(--bg); border: 1px solid var(--line); border-radius: 3px; padding: 3px 6px; }
  .check { display: block; margin: 8px 0; }
  fieldset { margin: 8px 0; padding: 6px 10px; border: 1px solid var(--line); border-radius: 4px; }
  fieldset label { display: block; padding: 2px 0; }
  .some { padding-left: 22px; }
  .error { padding: 0; color: var(--error); }
  .buttons { display: flex; justify-content: flex-end; gap: 8px; margin-top: 12px; }
  .buttons button { padding: 3px 10px; border: 1px solid var(--line); border-radius: 4px; }
  .buttons button:hover:not(:disabled) { background: var(--hover); }
  button:disabled { opacity: 0.4; cursor: default; }
  .buttons .primary { border: 0; background: var(--queued); color: #fff; font-weight: 600; }
</style>
