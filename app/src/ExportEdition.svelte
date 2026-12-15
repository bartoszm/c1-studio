<script lang="ts">
  // "Export…" from a book's bar or its tab's menu: first what it is for (a screen, the
  // printer at home, a print shop), then how the pages go on the file's or on the paper,
  // then where to save it. For paper the window shows each sheet's front and back, what to
  // set in the printer, and how to cut and fold it. What is wrong (a photo the library
  // lost, one that prints soft, a text that does not fit) is said before anything is
  // written. The photos go in from their previews, made now for those never shown, so a
  // first export of a long book takes a while: the window says how far it is, and Stop
  // ends it, leaving no file. A PDF is the one format so far.
  import { onMount, untrack } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import * as api from "./lib/api";
  import type { EditionId, ExportDone, ExportPlan, ExportPreset, ExportProgress } from "./lib/api";
  import { backdrop } from "./lib/backdrop";
  import ExportSheets from "./ExportSheets.svelte";
  import ExportSteps from "./ExportSteps.svelte";
  import { GOALS, HOME_LAYOUTS, SCREEN_LAYOUTS, choiceFrom, foldingSteps, lineText, planText, presetOf, printText, problemLines, runText, sizeText } from "./lib/exportEdition";
  import type { Choice } from "./lib/exportEdition";

  let { edition, name, onclose }: {
    edition: EditionId;
    /** The book's name: the file is offered under it. */
    name: string;
    onclose: () => void;
  } = $props();

  const KEPT = "export-edition";
  function kept(): Choice {
    try {
      return choiceFrom(JSON.parse(localStorage.getItem(KEPT) ?? "null"));
    } catch {
      return choiceFrom(null);
    }
  }
  let choice = $state(kept());
  let preset = $derived<ExportPreset>(presetOf(choice));
  $effect(() => {
    const now = JSON.stringify(choice);
    try {
      localStorage.setItem(KEPT, now);
    } catch {
      // Not kept: the next export starts from the default.
    }
  });

  let plan = $state.raw<ExportPlan | null>(null);
  /** The preset `plan` was made for: Export waits for the plan of the one chosen now. */
  let planned = $state("");
  let progress = $state.raw<ExportProgress | null>(null);
  let busy = $state(false);
  let stopping = $state(false);
  let done = $state.raw<ExportDone | null>(null);
  let failed = $state<string | null>(null);

  $effect(() => {
    const p = preset;
    const key = JSON.stringify(p);
    api.projectEditionExportPlan(edition, p).then(
      (got) => {
        if (key !== JSON.stringify(untrack(() => preset))) return;
        plan = got;
        planned = key;
        failed = null;
      },
      (e) => {
        if (key !== JSON.stringify(untrack(() => preset))) return;
        plan = null;
        failed = String(e);
      },
    );
  });

  onMount(() => {
    const heard = listen<ExportProgress>("edition-export", (e) => (progress = e.payload));
    return () => void heard.then((off) => off());
  });

  async function run() {
    if (busy || !plan) return;
    failed = null;
    let path: string | null;
    try {
      path = await api.projectEditionExportPick(plan.name || name);
    } catch (e) {
      failed = String(e);
      return;
    }
    if (!path) return;
    busy = true;
    stopping = false;
    progress = { done: 0, of: plan.sheets };
    try {
      const out = await api.projectEditionExport(edition, preset, path);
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
    void api.projectEditionExportStop();
  }
  const show = (folder: boolean) => api.projectEditionExportShow(folder).catch((e) => (failed = String(e)));

  let lines = $derived(problemLines((done ?? plan)?.problems ?? []));
  /** What the paper comes to, while it is of the layout chosen now. */
  let paper = $derived(planned === JSON.stringify(preset) ? (plan?.run ?? null) : null);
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
  <div class="dialog" class:wide={!busy && choice.goal === "home"} role="dialog" aria-modal="true" aria-labelledby="export-edition-title">
    <h2 id="export-edition-title">Export “{name || "Book"}”</h2>
    {#if done}
      <p>Written: <b class="path">{done.path}</b> ({sizeText(done.bytes)}).</p>
      {#if paper}
        <p><b>{printText(paper)}</b></p>
        <ExportSteps steps={foldingSteps(preset.layout, paper)} />
      {/if}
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
      <div class="goals" role="radiogroup" aria-label="What it is for">
        {#each GOALS as g (g.id)}
          <label class:on={choice.goal === g.id}>
            <input type="radio" name="goal" bind:group={choice.goal} value={g.id} />
            <b>{g.name}</b><span class="muted small">{g.hint}</span>
          </label>
        {/each}
      </div>
      <div class="body">
        <div>
          {#if choice.goal === "screen"}
            <div role="radiogroup" aria-label="Pages">
              {#each SCREEN_LAYOUTS as l (l.id)}
                <label class="option"><input type="radio" name="screen" bind:group={choice.screen} value={l.id} /><span>{l.name}<small>{l.hint}</small></span></label>
              {/each}
            </div>
          {:else if choice.goal === "home"}
            <div role="radiogroup" aria-label="Pages on the paper">
              {#each HOME_LAYOUTS as l (l.id)}
                <label class="option"><input type="radio" name="home" bind:group={choice.home} value={l.id} /><span>{l.name}<small>{l.hint}</small></span></label>
              {/each}
            </div>
            <div class="edge" role="radiogroup" aria-label="Edge of the paper">
              <label class="option"><input type="radio" name="edge" bind:group={choice.clearEdge} value={true} /><span>Leave 5 mm at the edge<small>Most printers at home cannot print there</small></span></label>
              <label class="option"><input type="radio" name="edge" bind:group={choice.clearEdge} value={false} /><span>Full size<small>Up to the edge, for a printer that prints without margins</small></span></label>
            </div>
          {:else}
            <label class="option" title="The page is larger by the bleed on every side, and the file says where to cut: what a print shop asks for">
              <input type="checkbox" bind:checked={choice.bleed} /><span>With bleed{plan ? ` (${plan.format.bleed} mm)` : ""}<small>One page at a time; the file says where to cut</small></span>
            </label>
          {/if}
          <label class="option"><input type="checkbox" bind:checked={choice.folios} /><span>Page numbers</span></label>
          {#if plan}
            <p class="plan"><b>{planText(plan)}</b></p>
            {#if paper}
              <p>{printText(paper)} <span class="muted">{runText(paper)}</span></p>
            {/if}
            {@render problems()}
          {:else if !failed}
            <p class="muted">Looking at the book…</p>
          {/if}
        </div>
        {#if choice.goal === "home" && plan?.preview && paper}
          <div><ExportSheets preview={plan.preview} layout={preset.layout} /></div>
        {/if}
      </div>
      {#if choice.goal === "home" && paper}
        <details class="steps" bind:open={choice.steps}>
          <summary>After printing</summary>
          <ExportSteps steps={foldingSteps(preset.layout, paper)} />
        </details>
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
  .dialog.wide { width: min(800px, 100%); }
  h2 { margin: 0 0 6px; font-size: 16px; font-weight: 600; }
  p { margin: 6px 0; }
  .muted { color: var(--muted); }
  .small { font-size: 12px; }
  .path { overflow-wrap: anywhere; font-weight: 600; }
  .warn { color: var(--warn, #d9a441); margin: 8px 0; }
  .goals { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; margin: 10px 0 12px; }
  .goals label { display: block; padding: 8px 10px; border: 1px solid var(--line); border-radius: 5px; cursor: pointer; }
  .goals label:hover { background: var(--hover); }
  .goals label.on { border-color: var(--queued); background: var(--on); }
  .goals label:focus-within { outline: 2px solid var(--queued); outline-offset: 1px; }
  .goals input { position: absolute; opacity: 0; pointer-events: none; }
  .goals b, .goals span { display: block; }
  .wide .body { display: grid; grid-template-columns: minmax(0, 1fr) 290px; gap: 20px; }
  .option { display: flex; gap: 8px; align-items: flex-start; padding: 4px 0; cursor: pointer; }
  .option input { margin: 2px 0 0; }
  .option small { display: block; color: var(--muted); font-size: 12px; }
  .edge { margin: 6px 0; padding: 4px 0; border: solid var(--line); border-width: 1px 0; }
  .plan { margin-top: 10px; }
  .steps { padding-top: 6px; border-top: 1px solid var(--line); }
  ul { margin: 4px 0; padding-left: 20px; max-height: 140px; overflow: auto; }
  details { margin: 6px 0; color: var(--muted); }
  progress { width: 100%; height: 8px; accent-color: var(--queued); }
  .error { padding: 0; color: var(--error); }
  /* In reach in a low window too, where the rest scrolls under them. */
  .buttons { display: flex; justify-content: flex-end; gap: 8px; margin-top: 12px; position: sticky; bottom: -18px; margin-bottom: -18px; padding: 10px 0 18px; background: var(--panel); }
  .buttons button { padding: 3px 10px; border: 1px solid var(--line); border-radius: 4px; }
  .buttons button:hover:not(:disabled) { background: var(--hover); }
  button:disabled { opacity: 0.4; cursor: default; }
  .buttons .primary { border: 0; background: var(--queued); color: #fff; font-weight: 600; }
</style>
