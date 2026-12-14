<script lang="ts">
  // "Export as PDF…" from a book's menu: the book's pages as the window shows them, as a
  // file to read on a screen or to print. What the file would be and what is wrong with it
  // (a photo the library lost, one that prints soft, a text that does not fit) is shown
  // first; then the user picks where to save it. The photos go in from their previews,
  // made now for those never shown, so a first export of a long book takes a while: the
  // window says how far it is, and Stop ends it, leaving no file.
  import { onMount, untrack } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import * as api from "./lib/api";
  import type { EditionId, PdfDone, PdfPlan, PdfPreset, PdfProgress } from "./lib/api";
  import { backdrop } from "./lib/backdrop";
  import { lineText, planText, presetFrom, problemLines, sizeText } from "./lib/exportPdf";

  let { edition, name, onclose }: {
    edition: EditionId;
    /** The book's name: the file is offered under it. */
    name: string;
    onclose: () => void;
  } = $props();

  const KEPT = "export-pdf";
  function kept(): PdfPreset {
    try {
      return presetFrom(JSON.parse(localStorage.getItem(KEPT) ?? "null"));
    } catch {
      return presetFrom(null);
    }
  }
  const first = untrack(kept);
  let imposition = $state(first.imposition);
  let bleed = $state(first.bleed);
  let folios = $state(first.folios);
  let preset = $derived<PdfPreset>({ imposition, bleed, folios });

  let plan = $state.raw<PdfPlan | null>(null);
  /** The preset `plan` was made for: Export waits for the plan of the one chosen now. */
  let planned = $state("");
  let progress = $state.raw<PdfProgress | null>(null);
  let busy = $state(false);
  let stopping = $state(false);
  let done = $state.raw<PdfDone | null>(null);
  let failed = $state<string | null>(null);

  $effect(() => {
    const p = preset;
    const key = JSON.stringify(p);
    try {
      localStorage.setItem(KEPT, key);
    } catch {
      // Not kept: the next export starts from the default.
    }
    api.projectEditionPdfPlan(edition, p).then(
      (got) => {
        if (key !== JSON.stringify(untrack(() => preset))) return;
        plan = got;
        planned = key;
        failed = null;
      },
      (e) => {
        plan = null;
        failed = String(e);
      },
    );
  });

  onMount(() => {
    const heard = listen<PdfProgress>("edition-pdf", (e) => (progress = e.payload));
    return () => void heard.then((off) => off());
  });

  async function run() {
    if (busy || !plan) return;
    failed = null;
    let path: string | null;
    try {
      path = await api.projectEditionPdfPick(plan.name || name);
    } catch (e) {
      failed = String(e);
      return;
    }
    if (!path) return;
    busy = true;
    stopping = false;
    progress = { done: 0, of: plan.sheets };
    try {
      const out = await api.projectEditionPdf(edition, preset, path);
      if (out.path) done = out;
    } catch (e) {
      failed = String(e);
    } finally {
      busy = false;
      progress = null;
    }
  }
  function stop() {
    stopping = true;
    void api.projectEditionPdfStop();
  }
  const show = (folder: boolean) => api.projectEditionPdfShow(folder).catch((e) => (failed = String(e)));

  let lines = $derived(problemLines((done ?? plan)?.problems ?? []));
  let warnings = $derived(lines.filter((l) => l.level === "warning"));
  let notes = $derived(lines.filter((l) => l.level === "note"));
  const shade = backdrop(() => !busy && onclose());
</script>

<svelte:window onkeydown={(e) => { if (e.key === "Escape" && !busy) { e.preventDefault(); onclose(); } }} />

{#snippet problems()}
  {#if warnings.length}
    <div class="warn">
      <b>{warnings.length === 1 ? "One thing is" : `${warnings.length} things are`} wrong:</b>
      <ul>{#each warnings as l (l.what)}<li>{lineText(l)}</li>{/each}</ul>
    </div>
  {/if}
  {#if notes.length}
    <details>
      <summary>{notes.length === 1 ? "One note" : `${notes.length} notes`}</summary>
      <ul>{#each notes as l (l.what)}<li>{lineText(l)}</li>{/each}</ul>
    </details>
  {/if}
{/snippet}

<div class="backdrop" role="presentation" {...shade}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="export-pdf-title">
    <h2 id="export-pdf-title">Export “{name || "Book"}” as a PDF</h2>
    {#if done}
      <p>Written: <b class="path">{done.path}</b> ({sizeText(done.bytes)}).</p>
      {@render problems()}
      {#if failed}<p class="error">{failed}</p>{/if}
      <div class="buttons">
        <button onclick={() => show(true)}>Show in folder</button>
        <button onclick={() => show(false)}>Open</button>
        <button class="primary" onclick={onclose}>Close</button>
      </div>
    {:else if busy}
      {@const p = progress ?? { done: 0, of: plan?.sheets ?? 0 }}
      <p>{stopping ? "Stopping…" : `Page ${Math.min(p.done + 1, p.of)} of ${p.of}`}</p>
      <progress max={Math.max(1, p.of)} value={p.done}></progress>
      <p class="muted small">Photos shown for the first time take longer: their previews are made now.</p>
      <div class="buttons"><button onclick={stop} disabled={stopping}>Stop</button></div>
    {:else}
      <p class="muted">The book's pages as this window shows them, with the photos from their previews: for reading on a screen or printing at home.</p>
      <fieldset>
        <legend>Pages</legend>
        <label><input type="radio" bind:group={imposition} value="spreads" /> Facing pages side by side, as the book lies open</label>
        <label><input type="radio" bind:group={imposition} value="singles" /> One page at a time</label>
      </fieldset>
      <label class="check" title="The page is larger by the bleed on every side, and the file says where to cut: what a print shop asks for">
        <input type="checkbox" bind:checked={bleed} /> With bleed{plan ? ` (${plan.format.bleed} mm)` : ""}, for a print shop
      </label>
      <label class="check"><input type="checkbox" bind:checked={folios} /> Page numbers</label>
      {#if plan}
        <p class="plan"><b>{planText(plan, preset)}</b></p>
        {@render problems()}
      {:else if !failed}
        <p class="muted">Looking at the book…</p>
      {/if}
      {#if failed}<p class="error">{failed}</p>{/if}
      <p class="muted small">Texts are set in the fonts of this computer and may break their lines elsewhere than the window shows. The numbers on photos and captions, empty frames and placeholders are left out.</p>
      <div class="buttons">
        <button onclick={onclose}>Cancel</button>
        <button class="primary" disabled={!plan || !plan.pages || planned !== JSON.stringify(preset)} onclick={run}>Export…</button>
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
  .path { overflow-wrap: anywhere; font-weight: 600; }
  .warn { color: var(--warn, #d9a441); margin: 8px 0; }
  fieldset { margin: 8px 0; padding: 6px 10px; border: 1px solid var(--line); border-radius: 4px; }
  label { display: block; padding: 2px 0; }
  .check { margin: 4px 0; }
  .plan { margin-top: 10px; }
  ul { margin: 4px 0; padding-left: 20px; max-height: 140px; overflow: auto; }
  details { margin: 6px 0; color: var(--muted); }
  progress { width: 100%; height: 8px; accent-color: var(--queued); }
  .error { padding: 0; color: var(--error); }
  .buttons { display: flex; justify-content: flex-end; gap: 8px; margin-top: 12px; }
  .buttons button { padding: 3px 10px; border: 1px solid var(--line); border-radius: 4px; }
  .buttons button:hover:not(:disabled) { background: var(--hover); }
  button:disabled { opacity: 0.4; cursor: default; }
  .buttons .primary { border: 0; background: var(--queued); color: #fff; font-weight: 600; }
</style>
