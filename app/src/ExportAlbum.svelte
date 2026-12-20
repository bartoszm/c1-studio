<script lang="ts">
  // "Export to Capture One album…" from a version's menu: the version's photos, in its
  // order, as an album the catalog keeps, sorted by hand. A plan first (what goes in, what
  // is left out and why, what is in the album and not in the version); photos are taken
  // out of the album only once the user agrees to it. Then it is queued as other edits
  // are, and written with them (the Write window, or autosave).
  import { onMount, untrack } from "svelte";
  import * as api from "./lib/api";
  import type { AlbumPlan, AlbumQueued, AlbumTarget, Collection, PhotoState, VersionId } from "./lib/api";
  import { backdrop } from "./lib/backdrop";
  import { source } from "./lib/source.svelte";
  import { logShown } from "./lib/errors.svelte";

  let { version, name, onclose, onqueued, onwrite }: {
    version: VersionId;
    /** The new album's name to start from: the project's (and the version's). */
    name: string;
    onclose: () => void;
    /** Queued: the window reads the queue and the albums again. */
    onqueued: () => Promise<void> | void;
    /** Opens the Write window. */
    onwrite: () => void;
  } = $props();

  let albums = $state.raw<Collection[]>([]);
  let ordered = $state(true);
  /** Where to: the album it went to last, another one, or a new one. */
  let how = $state<"remembered" | "album" | "new">("new");
  let albumId = $state("");
  let newName = $state(untrack(() => name));
  let parent = $state("");
  let plan = $state.raw<AlbumPlan | null>(null);
  let remembered = $state.raw<AlbumPlan["remembered"]>(null);
  /** Album members not in the version: left in (after) or taken out. */
  let removing = $state(false);
  let captions = $state(false);
  /** Asking to confirm the photos taken out. */
  let confirming = $state(false);
  let done = $state.raw<AlbumQueued | null>(null);
  let busy = $state(false);
  let failed = $state<string | null>(null);
  logShown("Export an album", () => failed);

  const holds = (c: Collection) => (c.kind === "Group" || c.kind === "Project") && !c.system;
  let groups = $derived(albums.filter(holds).sort((a, b) => a.path.localeCompare(b.path)));
  let plain = $derived(albums.filter((c) => c.kind === "Album" && !c.system).sort((a, b) => a.path.localeCompare(b.path)));
  let target = $derived<AlbumTarget | null>(
    how === "new"
      ? newName.trim() ? { kind: "new", name: newName.trim(), parent: parent || null } : null
      : how === "remembered"
        ? remembered?.id ? { kind: "album", id: remembered.id } : null
        : albumId ? { kind: "album", id: albumId } : null,
  );

  const WHY: Record<PhotoState, string> = {
    Ok: "",
    Missing: "no longer in the catalog",
    Trashed: `in ${source.word}'s trash`,
    Binned: "in the app's trash",
    Hidden: "hidden",
    Offline: "its file is offline",
  };
  const plural = (n: number, word: string) => `${n.toLocaleString()} ${word}${n === 1 ? "" : "s"}`;

  onMount(async () => {
    try {
      const [status, list, first] = await Promise.all([api.status(), api.collections(), api.projectAlbumPlan(version, null)]);
      ordered = status.ordered_albums;
      albums = list;
      remembered = first.remembered;
      if (remembered?.id) {
        how = "remembered";
        plan = first;
      }
    } catch (e) {
      failed = String(e);
    }
  });

  // The plan, again whenever the target changes: a moment after the last key typed in the
  // name, and only the latest answer counts. Another target starts with nothing taken out.
  let asked = 0;
  let targetKey = $derived(target ? JSON.stringify(target) : "");
  /** The target the plan shown is for: until it is the one chosen, Export waits. */
  let planKey = $state("");
  $effect(() => {
    const key = targetKey;
    const to = target ? ($state.snapshot(target) as AlbumTarget) : null;
    const mine = ++asked;
    untrack(() => (removing = false));
    if (!to) {
      plan = null;
      planKey = "";
      return;
    }
    const wait = untrack(() => planKey) ? 250 : 0;
    const timer = setTimeout(() => {
      api.projectAlbumPlan(version, to).then(
        (p) => {
          if (mine !== asked) return;
          plan = p;
          planKey = key;
          failed = null;
        },
        (e) => {
          if (mine !== asked) return;
          plan = null;
          planKey = "";
          failed = String(e);
        },
      );
    }, wait);
    return () => clearTimeout(timer);
  });

  async function queue() {
    if (!target || !plan) return;
    if (removing && plan.remove.length && !confirming) {
      confirming = true;
      return;
    }
    busy = true;
    failed = null;
    try {
      const out = removing && plan.remove.length ? plan.remove.map((p) => p.key) : null;
      done = await api.projectAlbumQueue(version, target, out, captions);
      confirming = false;
      await onqueued();
    } catch (e) {
      failed = String(e);
    } finally {
      busy = false;
    }
  }
  const shade = backdrop(() => !busy && onclose());
  const names = (list: { name: string }[], most = 6) =>
    list.slice(0, most).map((p) => p.name).join(", ") + (list.length > most ? `, and ${list.length - most} more` : "");
</script>

<svelte:window onkeydown={(e) => { if (e.key === "Escape" && !busy) { e.preventDefault(); if (confirming) confirming = false; else onclose(); } }} />

<div class="backdrop" role="presentation" {...shade}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="export-album-title">
    <h2 id="export-album-title">Export to a {source.name} album</h2>
    {#if done}
      <p>
        Queued for “{done.path}”: {plural(done.ordered, "photo")} in this version's order{done.added ? `, ${done.added.toLocaleString()} put in` : ""}{done.removed ? `, ${done.removed.toLocaleString()} taken out` : ""}{done.captions ? `, ${plural(done.captions, "caption")}` : ""}.
      </p>
      <p class="muted">Nothing changes in {source.word} until the queue is written{source.owner ? `, with ${source.owner} closed` : ""}. The album is then sorted by hand (Sort: Manual); dragging there later changes only {source.word}'s order, not this version's.</p>
      <div class="buttons">
        <button onclick={onclose}>Close</button>
        <button class="primary" onclick={() => { onclose(); onwrite(); }}>Write to {source.word}…</button>
      </div>
    {:else if !ordered}
      <p>{source.name} does not keep an order of an album's photos that this app can write{source.word === "Capture One" ? " in this catalog's version" : ""}.</p>
      <p class="muted">Albums are put in order in Capture One 16.8 and 16.9 catalogs.</p>
      <div class="buttons"><button onclick={onclose}>Close</button></div>
    {:else if confirming && plan}
      <p>Take {plural(plan.remove.length, "photo")} out of “{plan.path}”?</p>
      <p class="muted small">{names(plan.remove, 12)}</p>
      <p class="muted">They are in the album and not in this version. They stay in the catalog; only the album loses them. Until the queue is written, the Write window can drop this.</p>
      {#if failed}<p class="error">{failed}</p>{/if}
      <div class="buttons">
        <button onclick={() => (confirming = false)} disabled={busy}>Back</button>
        <button class="primary danger" onclick={queue} disabled={busy}>{busy ? "Queuing…" : `Take them out and export`}</button>
      </div>
    {:else}
      <p class="muted">The photos of this version, in its order, as an album sorted by hand. Placeholders and texts are left out; a slot with alternates gives the photo shown.</p>
      <fieldset>
        <legend>Album</legend>
        {#if remembered}
          <label class:gone={!remembered.id}>
            <input type="radio" bind:group={how} value="remembered" disabled={!remembered.id} />
            the one it went to last: “{remembered.path}”{remembered.id ? "" : ": not found (deleted, renamed or moved since): choose again"}
          </label>
        {/if}
        <label><input type="radio" bind:group={how} value="album" /> an album there already</label>
        {#if how === "album"}
          <select class="indent" bind:value={albumId}>
            <option value="" disabled>Choose an album…</option>
            {#each plain as a (a.id)}<option value={a.id}>{a.path}</option>{/each}
          </select>
        {/if}
        <label><input type="radio" bind:group={how} value="new" /> a new album</label>
        {#if how === "new"}
          <div class="indent new">
            <!-- svelte-ignore a11y_autofocus -->
            <input bind:value={newName} placeholder="The album's name" aria-label="The new album's name" autofocus />
            <select bind:value={parent} aria-label="Where the album goes">
              <option value="">at the top level</option>
              {#each groups as g (g.id)}<option value={g.id}>in {g.path}</option>{/each}
            </select>
          </div>
        {/if}
      </fieldset>
      {#if plan}
        <div class="plan">
          <p>
            <b>{plural(plan.order.length, "photo")}</b> in this order{plan.new
              ? ", all put in"
              : `: ${plan.add.length.toLocaleString()} put in, ${plan.kept.toLocaleString()} there already`}.
          </p>
          {#if plan.skipped.length}
            <details>
              <summary>{plural(plan.skipped.length, "photo")} left out</summary>
              <ul>{#each plan.skipped as s (s.photo.key)}<li>{s.photo.name}: {WHY[s.why]}</li>{/each}</ul>
            </details>
          {/if}
          {#if plan.shared.length}
            <p class="warn">
              {plan.shared.length === 1 ? "Two photos are" : `${plan.shared.length} pairs of photos are`} variants of one image ({plan.shared.map(([a, b]) => `${a} and ${b}`).join("; ")}): {source.word} keeps one place for an image's variants, so they stay together where the first goes.
            </p>
          {/if}
          {#if plan.remove.length}
            <p>{plural(plan.remove.length, "photo")} in the album {plan.remove.length === 1 ? "is" : "are"} not in this version:</p>
            <label class="indent"><input type="radio" bind:group={removing} value={false} /> leave them in, after this version's photos</label>
            <label class="indent"><input type="radio" bind:group={removing} value={true} /> take them out of the album</label>
          {/if}
          {#if plan.notes}
            <label class="check" title="The project has no caption of its own yet: the slots' notes stand for one">
              <input type="checkbox" bind:checked={captions} />
              Also write captions: the notes of {plural(plan.notes, "slot")}, as those photos' captions in {source.word}{plan.notes_replace
                ? ` (replacing ${plan.notes_replace.toLocaleString()} caption${plan.notes_replace === 1 ? "" : "s"} there)`
                : ""}
            </label>
          {/if}
          {#if plan.notes_same}<p class="muted small indent">{plural(plan.notes_same, "photo")} already {plan.notes_same === 1 ? "has its" : "have their"} slot's note as caption.</p>{/if}
        </div>
      {/if}
      {#if failed}<p class="error">{failed}</p>{/if}
      <p class="muted small">The order is written as Capture One 16.9.1 was seen to read it; 16.8 catalogs have the same tables and are written the same way, not yet checked in 16.8 itself.</p>
      <div class="buttons">
        <button onclick={onclose} disabled={busy}>Cancel</button>
        <button class="primary" disabled={busy || !plan || !target || !plan.order.length || planKey !== targetKey} onclick={queue}>
          {busy ? "Queuing…" : removing && plan?.remove.length ? "Next…" : "Export"}
        </button>
      </div>
    {/if}
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; z-index: 20; display: grid; place-items: center; padding: 16px; background: rgb(0 0 0 / 55%); }
  .dialog { width: min(520px, 100%); max-height: calc(100vh - 32px); overflow: auto; padding: 18px 20px; background: var(--panel); border: 1px solid var(--line); border-radius: 6px; box-shadow: 0 12px 40px rgb(0 0 0 / 50%); }
  h2 { margin: 0 0 6px; font-size: 16px; font-weight: 600; }
  p { margin: 6px 0; }
  .muted { color: var(--muted); }
  .small { font-size: 12px; }
  .warn { color: var(--warn, #d9a441); }
  fieldset { margin: 8px 0; padding: 6px 10px; border: 1px solid var(--line); border-radius: 4px; }
  label { display: block; padding: 2px 0; }
  .gone { color: var(--muted); }
  .indent { margin-left: 22px; }
  .new { display: flex; gap: 6px; }
  .new input { flex: 1; }
  select, input:not([type]) { font: inherit; color: var(--text); background: var(--bg); border: 1px solid var(--line); border-radius: 3px; padding: 3px 6px; }
  .plan { margin: 8px 0; }
  details ul { margin: 4px 0; padding-left: 20px; max-height: 120px; overflow: auto; }
  .check { margin: 8px 0; }
  .error { padding: 0; color: var(--error); }
  .buttons { display: flex; justify-content: flex-end; gap: 8px; margin-top: 12px; }
  .buttons button { padding: 3px 10px; border: 1px solid var(--line); border-radius: 4px; }
  .buttons button:hover:not(:disabled) { background: var(--hover); }
  button:disabled { opacity: 0.4; cursor: default; }
  .buttons .primary { border: 0; background: var(--queued); color: #fff; font-weight: 600; }
  .buttons .primary.danger { background: var(--error); }
</style>
