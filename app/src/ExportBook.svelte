<script lang="ts">
  // "Export…" in the book editor: the book as a folder of HTML: an online zine, the pages to
  // print and a stapled booklet, which a browser saves as PDF (`c1publish`). The pictures
  // are cut from the large previews, at the size picked. Writing into a folder holding
  // anything an export did not make is refused, and replacing another book's export is asked.
  import { onMount } from "svelte";
  import * as api from "./lib/api";
  import type { EditionId, ExportReport } from "./lib/api";
  import { backdrop } from "./lib/backdrop";
  import {
    EXPORT_SIZES, dialogKey, exportOptions, exportProblem, folderName, keepFolder, keepSize, keptFolder, keptSize, replaceQuestion, resultText, warningLines, warningsTitle,
    type ExportSize,
  } from "./lib/exportBook";

  let { edition, name, onclose }: {
    edition: EditionId;
    /** The book's name. */
    name: string;
    onclose: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally (the book is fixed while the dialog is open)
  let dir = $state(keptFolder(edition));
  let size = $state<ExportSize>(keptSize());
  let busy = $state(false);
  let failed = $state<string | null>(null);
  let done = $state.raw<ExportReport | null>(null);
  let box = $state<HTMLElement | null>(null);
  /** The title of the other book whose export is in the folder, while we ask about it. */
  let asking = $state<string | null>(null);

  let problem = $derived(exportProblem(dir));
  const shade = backdrop(() => !busy && onclose());

  async function choose() {
    try {
      const picked = await api.projectExportPickFolder();
      if (picked) {
        dir = picked;
        failed = null;
        asking = null;
      }
    } catch (e) {
      failed = String(e);
    }
  }

  async function run(replace = false) {
    if (busy || problem) return;
    busy = true;
    failed = null;
    try {
      if (!replace) {
        const other = await api.projectExportHolds(dir, edition);
        if (other !== null) {
          asking = other;
          return;
        }
      }
      asking = null;
      done = await api.projectEditionExport(edition, dir, replace, exportOptions(size));
      keepFolder(edition, dir);
      keepSize(size);
    } catch (e) {
      failed = String(e);
    } finally {
      busy = false;
    }
  }

  async function open(file?: string) {
    try {
      await api.projectExportOpen(dir, file);
    } catch (e) {
      failed = String(e);
    }
  }

  // Focus goes into the dialog, stays in it, and goes back where it was on closing.
  const focusable = () => [...(box?.querySelectorAll<HTMLElement>("input, button:not(:disabled)") ?? [])];
  onMount(() => {
    const before = document.activeElement;
    focusable()[0]?.focus();
    return () => {
      if (before instanceof HTMLElement) before.focus();
    };
  });
  // The step changed and took the focused button with it.
  $effect(() => {
    void [done, asking];
    queueMicrotask(() => {
      if (box && !box.contains(document.activeElement)) focusable()[0]?.focus();
    });
  });

  // While the dialog is open no key reaches the book behind it. Esc closes, Tab goes round
  // the dialog, Enter does what the dialog is for (never replacing another book's export
  // unasked); buttons and radios keep their own keys.
  function keys(e: KeyboardEvent) {
    e.stopPropagation();
    const what = dialogKey(e.key, !!(e.target as Element | null)?.closest?.("button"), { busy, asking: asking !== null, done: !!done });
    if (what === "none") return;
    e.preventDefault();
    if (what === "tab") {
      const all = focusable();
      const at = all.indexOf(document.activeElement as HTMLElement);
      const last = all.length - 1;
      if (all.length) all[e.shiftKey ? (at <= 0 ? last : at - 1) : at < 0 || at === last ? 0 : at + 1].focus();
    } else if (what === "back") asking = null;
    else if (what === "close") onclose();
    else void run();
  }
</script>

<svelte:window onkeydowncapture={keys} />

<div class="backdrop" role="presentation" {...shade}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="export-book-title" bind:this={box}>
    <h2 id="export-book-title">Export “{name || "Untitled"}”</h2>
    {#if done}
      <p>{resultText(done)}</p>
      {#if done.warnings.length}
        <details open>
          <summary>{warningsTitle(done.warnings.length)}</summary>
          <ul>{#each warningLines(done.warnings) as w}<li>{w}</li>{/each}</ul>
        </details>
      {/if}
      <p class="muted small">In a browser, open <b>print.html</b> or <b>booklet.html</b> and save it as PDF (booklet: print double-sided, flip on the short edge, at 100% scale).</p>
      {#if failed}<p class="error">{failed}</p>{/if}
      <div class="buttons">
        <button onclick={() => open("index.html")}>Open the zine</button>
        <button onclick={() => open("booklet.html")}>Open the booklet</button>
        <button onclick={() => open()}>Open the folder</button>
        <button class="primary" onclick={onclose}>Close</button>
      </div>
    {:else}
      <p class="muted">The book as an online zine to page through, the pages to print, and a booklet to staple, in one folder. Walls cannot be exported yet.</p>
      <fieldset>
        <legend>Folder</legend>
        <div class="where">
          <span class="path" title={dir}>{dir ? folderName(dir) : "none picked"}</span>
          <button onclick={choose} disabled={busy}>Choose…</button>
        </div>
        <p class="muted small">An empty folder, or one an export made before. Only the files of the old export are replaced.</p>
      </fieldset>
      <fieldset>
        <legend>Pictures</legend>
        {#each EXPORT_SIZES as s (s.id)}
          <label title={s.title}><input type="radio" bind:group={size} value={s.id} disabled={busy} /> {s.name}</label>
        {/each}
      </fieldset>
      {#if failed}<p class="error">{failed}</p>{/if}
      {#if asking !== null}
        <p class="error">{replaceQuestion(asking)}</p>
        <div class="buttons">
          <button onclick={() => (asking = null)} disabled={busy}>Cancel</button>
          <button class="primary" disabled={busy} onclick={() => run(true)}>{busy ? "Exporting…" : "Replace"}</button>
        </div>
      {:else}
        <div class="buttons">
          <button onclick={onclose} disabled={busy}>Cancel</button>
          <button class="primary" disabled={busy || !!problem} title={problem ?? undefined} onclick={() => run()}>{busy ? "Exporting…" : "Export"}</button>
        </div>
      {/if}
    {/if}
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; z-index: 60; display: grid; place-items: center; padding: 16px; background: rgb(0 0 0 / 55%); }
  .dialog { width: min(500px, 100%); max-height: calc(100vh - 32px); overflow: auto; padding: 18px 20px; background: var(--panel); border: 1px solid var(--line); border-radius: 6px; box-shadow: 0 12px 40px rgb(0 0 0 / 50%); }
  h2 { margin: 0 0 6px; font-size: 16px; font-weight: 600; }
  p { margin: 6px 0; }
  .muted { color: var(--muted); }
  .small { font-size: 12px; }
  fieldset { margin: 8px 0; padding: 6px 10px; border: 1px solid var(--line); border-radius: 4px; }
  label { display: block; padding: 2px 0; }
  .where { display: flex; align-items: center; gap: 8px; }
  .path { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  details ul { margin: 4px 0; padding-left: 20px; max-height: 160px; overflow: auto; }
  .error { color: var(--error); }
  .buttons { display: flex; justify-content: flex-end; flex-wrap: wrap; gap: 8px; margin-top: 12px; }
  button { padding: 3px 10px; border: 1px solid var(--line); border-radius: 4px; }
  button:hover:not(:disabled) { background: var(--hover); }
  button:disabled { opacity: 0.4; cursor: default; }
  .buttons .primary { border: 0; background: var(--queued); color: #fff; font-weight: 600; }
</style>
