<script lang="ts">
  // "Export…" from a book's bar or its tab's menu: first what it is for (a screen, paper,
  // a print shop), then how the pages go on the file's or on the paper,
  // then where to save it. For paper it asks where that is printed, at
  // home or in a copy shop, which sets the details below. The window shows each sheet's front and back, what to
  // set in the printer, and how to cut and fold it. What is wrong (a photo the library
  // lost, one that prints soft, a text that does not fit) is said before anything is
  // written. The photos go in from their previews, made now for those never shown, so a
  // first export of a long book takes a while: the window says how far it is, and Stop
  // ends it, leaving no file. Or they go in from their final files, found in a folder by
  // their originals' names: a photo with several files that look alike is chosen here from
  // cards beside its thumbnail, one with none is given its file, and nothing is exported
  // until every photo has one. A PDF, or for Online a zine to page through in a browser:
  // a folder to put on a site or one file to send, with a title, a rights line and, under
  // "More for the link…", what a link to it shows.
  import { onMount, untrack } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import * as api from "./lib/api";
  import type { Blanks, EditionId, ExportDone, ExportPlan, ExportPreset, ExportProgress, FinalFile, FinalPhoto, Imposition, Sharing } from "./lib/api";
  import { backdrop } from "./lib/backdrop";
  import ExportSheets from "./ExportSheets.svelte";
  import ExportSteps from "./ExportSteps.svelte";
  import { BLANKS, GOALS, WEIGHTS, blanksOf, HOME_LAYOUTS, PAPERS, PLACES, SCREEN_LAYOUTS, ZINE_FORMS, sharingFrom, sharingKept, sharingOf, choiceFrom, fileText, finalCounts, folds, finalsOf, finalsText, foldingSteps, lineText, onPages, placeText, planText, presetOf, printText, problemLines, runText, sizeText, sourceFrom } from "./lib/exportEdition";
  import type { Choice, PhotoSource } from "./lib/exportEdition";
  import { keepJson, readJson } from "./lib/stored";
  import { logShown } from "./lib/errors.svelte";

  let { edition, name, onclose, onpage }: {
    edition: EditionId;
    /** The book's name: the file is offered under it. */
    name: string;
    onclose: () => void;
    onpage?: (page: number) => void;
  } = $props();

  const KEPT = "export-edition";
  let choice = $state<Choice>(choiceFrom(readJson(KEPT, null)));
  let preset = $derived<ExportPreset>(presetOf(choice));
  $effect(() => keepJson(KEPT, choice));

  // Where the photos come from is kept for each book.
  const SOURCE = untrack(() => `export-photos:${edition}`);
  let source = $state<PhotoSource>(sourceFrom(readJson(SOURCE, null)));
  let finals = $derived(finalsOf(source));
  $effect(() => keepJson(SOURCE, source));
  async function chooseFolder() {
    try {
      const folder = await api.projectEditionExportFolder();
      if (folder) source = { final: true, folder, picked: folder === source.folder ? source.picked : {} };
    } catch (e) {
      failed = String(e);
    }
  }
  function fromFolder(on: boolean) {
    if (on && !source.folder) void chooseFolder();
    else source = { ...source, final: on };
  }
  const pick = (key: string, path: string) => (source = { ...source, picked: { ...source.picked, [key]: path } });
  async function findFile(photo: FinalPhoto) {
    try {
      const path = await api.projectEditionExportFile(photo.name, source.folder ?? "");
      if (path) pick(photo.key, path);
    } catch (e) {
      failed = String(e);
    }
  }

  // What a zine says of itself: the book's own, and the author and rights of every book.
  const SHARE = untrack(() => `export-share:${edition}`);
  const SHARE_ALL = "export-share";
  let sharing = $state<Sharing>(sharingFrom(readJson(SHARE, null), readJson(SHARE_ALL, null)));
  $effect(() => {
    const { book, all } = sharingKept({ ...sharing });
    keepJson(SHARE, book);
    keepJson(SHARE_ALL, all);
  });
  let online = $derived(choice.goal === "online");

  let plan = $state.raw<ExportPlan | null>(null);
  /** The preset `plan` was made for: Export waits for the plan of the one chosen now. */
  let planned = $state("");
  let progress = $state.raw<ExportProgress | null>(null);
  let busy = $state(false);
  let stopping = $state(false);
  let done = $state.raw<ExportDone | null>(null);
  let failed = $state<string | null>(null);
  logShown("Export a book", () => failed);

  /** What a plan is for: the preset and where the photos come from. */
  const asked = () => JSON.stringify([preset, finals]);
  $effect(() => {
    const p = preset;
    const f = finals;
    const key = JSON.stringify([p, f]);
    api.projectEditionExportPlan(edition, p, f).then(
      (got) => {
        if (key !== untrack(asked)) return;
        plan = got;
        planned = key;
        layout = p.layout;
        failed = null;
      },
      (e) => {
        if (key !== untrack(asked)) return;
        plan = null;
        planned = "";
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
    const title = plan.name || name;
    try {
      path = online ? await api.projectEditionExportPickZine(title, choice.form) : await api.projectEditionExportPick(title);
    } catch (e) {
      failed = String(e);
      return;
    }
    if (!path) return;
    busy = true;
    stopping = false;
    progress = { done: 0, of: plan.sheets };
    try {
      const out = online
        ? await api.projectEditionExportZine(edition, preset, finals, sharingOf(sharing, title), path)
        : await api.projectEditionExport(edition, { ...preset, cover_apart: !!paper?.cover }, finals, path);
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
  /** Whether the plan shown is of what is chosen now. */
  let current = $derived(planned === asked());
  /** The layout `plan` was made for. */
  let layout = $state<Imposition>("spreads");
  /** What the paper comes to. While a new plan is made the last one stays, so that the
   *  window does not shrink and grow under the pointer; Export waits for the new one. */
  let paper = $derived(choice.goal === "home" ? (plan?.run ?? null) : null);
  /** The final files found, while the plan is of the folder chosen now. */
  let found = $derived(current && finals ? (plan?.finals ?? null) : null);
  /** What is shown of them: while a new plan is made for the same folder, the last one, dimmed. */
  let shown = $derived(found ?? (finals && plan?.finals?.folder === finals.folder ? plan.finals : null));
  let lookedOpen = $state(false);
  let counts = $derived(found ? finalCounts(found) : null);
  /** Photos still without their file: Export waits for them. */
  let lacking = $derived(counts ? counts.choose + counts.missing : 0);
  const fileOf = (f: FinalFile) => shown?.files[f.id] ?? "";
  let warnings = $derived(lines.filter((l) => l.level === "warning"));
  let notes = $derived(lines.filter((l) => l.level === "note"));
  const shade = backdrop(() => !busy && onclose());
</script>

<svelte:window onkeydown={(e) => { if (e.key === "Escape" && !busy) { e.preventDefault(); onclose(); } }} />

{#snippet card(p: FinalPhoto, f: FinalFile)}
  {@const on = p.file?.id === f.id}
  <button class="cand" class:on aria-pressed={on} onclick={() => pick(p.key, fileOf(f))} title={fileOf(f)}>
    <img src={api.finalThumbUrl(f.tag)} alt="" loading="lazy" />
    <small class="name">{f.name}</small>
    <small>{fileText(f)}</small>
  </button>
{/snippet}

{#snippet finalPhoto(p: FinalPhoto)}
  <div class="final">
    <p class="small"><b>{p.name}</b> <span class="muted">{onPages(p.pages)}</span>
      {#if p.state === "missing"}<span class="tag">blocks the export</span>{/if}</p>
    {#if p.candidates.length}
      <div class="cards">
        <div class="from">
          {#if p.row != null}<img src={api.thumbUrl(p.row)} alt="" />{/if}
          <small>In the catalog</small>
        </div>
        {#each p.candidates as f (f.id)}{@render card(p, f)}{/each}
      </div>
    {/if}
    <p class="row small">
      {#if p.file && !p.candidates.some((c) => c.id === p.file?.id)}<span class="path">{p.file.name}</span>{/if}
      {#if p.state !== "found"}<span class="muted">{p.why}{p.candidates.length ? " Click the one to use, or" : ""}</span>{/if}
      <button class="small-btn" onclick={() => findFile(p)}>Find file…</button>
    </p>
  </div>
{/snippet}

{#snippet issue(l: import("./lib/exportEdition").ProblemLine)}
  <li>
    {lineText(l)}
    {#if onpage && !busy && !done && current && l.pages.length}
      {@const page = Math.min(...l.pages)}
      <button class="toggle" onclick={() => onpage?.(page)}>Review page {page}</button>
    {/if}
  </li>
{/snippet}

{#snippet problems()}
  {#if warnings.length}
    <div class="warn">
      <b>{warnings.length === 1 ? "One thing is" : `${warnings.length} things are`} wrong:</b>
      <ul>{#each warnings as l (l.what)}{@render issue(l)}{/each}</ul>
    </div>
  {/if}
  {#if notes.length}
    <details>
      <summary>{notes.length === 1 ? "One note" : `${notes.length} notes`}</summary>
      <ul>{#each notes as l (l.what)}{@render issue(l)}{/each}</ul>
    </details>
  {/if}
{/snippet}

<div class="backdrop" role="presentation" {...shade}>
  <div class="dialog" class:wide={!busy && choice.goal === "home"} role="dialog" aria-modal="true" aria-labelledby="export-edition-title">
    <h2 id="export-edition-title">Export “{name || "Book"}”</h2>
    {#if done}
      <p>Written: <b class="path">{done.path}</b>{#if done.cover} and the cover, <b class="path">{done.cover}</b>{/if} ({sizeText(done.bytes)}).</p>
      {#if paper}
        <p><b>{printText(paper)}</b></p>
        <ExportSteps steps={foldingSteps(preset.layout, paper)} />
      {/if}
      {@render problems()}
      {#if failed}<p class="error">{failed}</p>{/if}
      <div class="buttons">
        <button onclick={() => show(true)}>Show in folder</button>
        <button onclick={() => show(false)}>{online ? "Open in browser" : "Open"}</button>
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
          {#if online}
            <div role="radiogroup" aria-label="Written as">
              {#each ZINE_FORMS as f (f.id)}
                <label class="option"><input type="radio" name="form" bind:group={choice.form} value={f.id} /><span>{f.name}<small>{f.hint}</small></span></label>
              {/each}
            </div>
            <div class="share">
              <b>Sharing</b>
              <label class="field"><span>Title</span><input bind:value={sharing.title} placeholder={plan?.name || name} /></label>
              <label class="field"><span>Rights</span><input bind:value={sharing.rights} placeholder="© 2026 Your Name" /></label>
              <details>
                <summary>More for the link…</summary>
                <label class="field"><span>Description</span><textarea rows="2" bind:value={sharing.description} placeholder="What a link to it says"></textarea></label>
                <label class="field"><span>Author</span><input bind:value={sharing.author} /></label>
                <label class="field"><span>Web address</span><input bind:value={sharing.address} placeholder="https://example.com/zine/" /></label>
                {#if plan?.pictures.length}
                  {@const chosen = sharing.picture && plan.pictures.some((p) => p.key === sharing.picture) ? sharing.picture : plan.pictures[0].key}
                  <div class="field"><span>Link picture</span>
                    <div class="pictures" role="radiogroup" aria-label="Link picture">
                      {#each plan.pictures.slice(0, 24) as p (p.key)}
                        <button role="radio" aria-checked={p.key === chosen} class:on={p.key === chosen} onclick={() => (sharing.picture = p.key)}><img src={api.thumbUrl(p.row)} alt="" loading="lazy" /></button>
                      {/each}
                    </div>
                  </div>
                {/if}
                <p class="muted small">A link shows its picture once the folder is on a site; give the address it will have, for feeds that need it in full.</p>
              </details>
            </div>
          {:else if choice.goal === "screen"}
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
            {@const place = choice.places[choice.place]}
            {@const cover = folds(choice.home) && !!plan?.has_cover}
            <div class="edge">
              <div class="goals places" role="radiogroup" aria-label="Where it is printed">
                {#each PLACES as p (p.id)}
                  <label class:on={choice.place === p.id}>
                    <input type="radio" name="place" bind:group={choice.place} value={p.id} />
                    <b>{p.name}</b><span class="muted small">{p.hint}</span>
                  </label>
                {/each}
              </div>
              <details bind:open={choice.details}>
                <summary>Details: {placeText(place, cover, folds(choice.home))}</summary>
                <label class="field"><span>Paper</span>
                  <select bind:value={place.paper}>
                    {#each PAPERS as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
                  </select>
                </label>
                {#if cover}
                  <div role="radiogroup" aria-label="Cover">
                    <label class="option"><input type="radio" name="cover" bind:group={place.coverApart} value={false} /><span>Cover on the same paper<small>The booklet's outer sheet</small></span></label>
                    <label class="option"><input type="radio" name="cover" bind:group={place.coverApart} value={true} /><span>Cover in a file of its own<small>To print on heavier paper</small></span></label>
                  </div>
                {/if}
                <div role="radiogroup" aria-label="Edge of the paper">
                  <label class="option"><input type="radio" name="edge" bind:group={place.clearEdge} value={true} /><span>Leave 5 mm at the edge<small>Most printers at home cannot print there</small></span></label>
                  <label class="option"><input type="radio" name="edge" bind:group={place.clearEdge} value={false} /><span>Full size<small>Up to the edge, for a printer that prints without margins, or larger paper</small></span></label>
                </div>
                <label class="option"><input type="checkbox" bind:checked={place.marks} /><span>Cut marks<small>At the corners, to trim to; photos at the edge run past them</small></span></label>
                {#if folds(choice.home)}
                  <label class="field" title="Folded into one another, the inner sheets stick out by the paper's thickness. Their pages move towards the fold by as much, so that all are even once trimmed.">
                    <span>Paper weight</span>
                    <select bind:value={place.creep}>
                      <option value={null}>No correction for thickness</option>
                      {#each WEIGHTS as w (w)}<option value={w}>Correct for {w} g/m²</option>{/each}
                    </select>
                  </label>
                  {#if paper && blanksOf(paper).count}
                    {@const blanks = blanksOf(paper)}
                    <label class="field"><span>Blank pages</span>
                      <select value={blanks.at} onchange={(e) => (choice.blanks = e.currentTarget.value as Blanks)}>
                        {#each BLANKS as b (b.id)}
                          <option value={b.id} disabled={(b.id === "front" && blanks.count < 2) || (b.id === "last" && plan?.has_cover)}>{b.name}</option>
                        {/each}
                      </select>
                    </label>
                  {/if}
                {/if}
              </details>
            </div>
          {:else}
            <label class="option" title="The page is larger by the bleed on every side, and the file says where to cut: what a print shop asks for">
              <input type="checkbox" bind:checked={choice.bleed} /><span>With bleed{plan ? ` (${plan.format.bleed} mm)` : ""}<small>One page at a time; the file says where to cut</small></span>
            </label>
          {/if}
          <div class="photos" role="radiogroup" aria-label="Photos">
            <b>Photos</b>
            <label class="option"><input type="radio" name="photos" checked={!source.final} onchange={() => fromFolder(false)} /><span>From the library's previews<small>2560 px: enough for a screen, and A5 at home</small></span></label>
            <label class="option"><input type="radio" name="photos" checked={source.final} onchange={() => fromFolder(true)} /><span>Final files from a folder<small>Named as the originals (DSCF2731.jpg, DSCF2731 bw.tif), also in subfolders</small></span></label>
            {#if source.final && source.folder}
              <div class="indent">
                <p class="row"><span class="path">{source.folder}</span> <button class="small-btn" onclick={chooseFolder}>Change…</button></p>
                {#if shown}
                  {@const shownCounts = finalCounts(shown)}
                  {@const open = shown.photos.filter((p) => p.state !== "found")}
                  {@const looked = shown.photos.filter((p) => p.state === "found" && p.how !== "name")}
                  <div class:stale={!found}>
                  <p class="state"><b class:ok={!(shownCounts.choose + shownCounts.missing)} class:lack={shownCounts.choose + shownCounts.missing > 0}>{finalsText(shown)}</b></p>
                  {#if open.length}
                    <details open>
                      <summary>Needs a look ({open.length})</summary>
                      {#each open as p (p.key)}{@render finalPhoto(p)}{/each}
                    </details>
                  {/if}
                  {#if looked.length}
                    <details bind:open={lookedOpen}>
                      <summary>Chosen by look or by hand ({looked.length})</summary>
                      {#each looked as p (p.key)}{@render finalPhoto(p)}{/each}
                    </details>
                  {/if}
                  </div>
                {:else if !failed}
                  <p class="muted small">Looking in the folder…</p>
                {/if}
              </div>
            {/if}
          </div>
          {#if plan}
            <p class="plan"><b>{planText(plan)}</b></p>
            {#if current && !paper && choice.goal === "screen" && choice.screen === "spreads"}
              <p class="muted">Each PDF page shows a spread with facing pages together.</p>
            {/if}
            {#if current && lines.length}
              <p class="muted">Source for these checks: {found ? "selected final files" : "library previews"}.</p>
            {/if}
            {#if paper}
              <p>{printText(paper)} <span class="muted">{runText(paper)}</span></p>
            {/if}
            {@render problems()}
          {:else if !failed}
            <p class="muted">Looking at the book…</p>
          {/if}
        </div>
        {#if choice.goal === "home" && plan?.preview && paper}
          <div><ExportSheets preview={plan.preview} {layout} /></div>
        {/if}
      </div>
      {#if choice.goal === "home" && paper}
        <details class="steps" bind:open={choice.steps}>
          <summary>After printing</summary>
          <ExportSteps steps={foldingSteps(layout, paper)} />
        </details>
      {/if}
      {#if failed}<p class="error">{failed}</p>{/if}
      {#if online}
        <p class="muted small">The pages are shown in the reader's browser, in the fonts it has; on a phone a page at a time, its captions below it. Photos are cut to what each page shows, without location or camera data. The numbers on photos and captions, empty frames and placeholders are left out.</p>
      {:else}
        <p class="muted small">Texts are set in the fonts of this computer and may break their lines elsewhere than the window shows. The numbers on photos and captions, empty frames and placeholders are left out.</p>
      {/if}
      <div class="buttons">
        <button onclick={onclose}>Cancel</button>
        {#if lacking}<span class="waits">{lacking === 1 ? "One photo still needs" : `${lacking} photos still need`} its final file</span>{/if}
        <button class="primary" disabled={!plan || !plan.pages || !current || lacking > 0} onclick={run}>Export…</button>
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
  .goals { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 8px; margin: 10px 0 12px; }
  .goals.places { grid-template-columns: 1fr 1fr; margin: 6px 0; }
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
  .edge details > :not(summary) { color: var(--text); }
  .plan { margin-top: 10px; }
  .share { margin: 8px 0 4px; padding-top: 6px; border-top: 1px solid var(--line); }
  .field { display: grid; grid-template-columns: 96px minmax(0, 1fr); gap: 8px; align-items: start; margin: 4px 0; }
  .field > span { padding-top: 3px; color: var(--muted); font-size: 12px; }
  .field input, .field textarea { width: 100%; padding: 3px 6px; border: 1px solid var(--line); border-radius: 4px; background: var(--bg, transparent); color: inherit; font: inherit; resize: vertical; }
  .pictures { display: flex; flex-wrap: wrap; gap: 4px; }
  .pictures button { padding: 2px; border: 2px solid transparent; border-radius: 4px; }
  .pictures button.on { border-color: var(--queued); }
  .pictures img { display: block; width: 64px; height: 44px; object-fit: cover; }
  .photos { margin: 8px 0 4px; padding-top: 6px; border-top: 1px solid var(--line); }
  .indent { padding-left: 22px; }
  .row { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
  .small-btn { padding: 1px 8px; border: 1px solid var(--line); border-radius: 4px; font-size: 12px; }
  .small-btn:hover { background: var(--hover); }
  .state { font-size: 13px; }
  .state .ok { color: var(--ok, #3fa46a); }
  .state .lack { color: var(--warn, #d9a441); }
  .final { padding: 6px 8px; margin: 6px 0; border: 1px solid var(--line); border-radius: 5px; }
  .final p { margin: 2px 0; }
  .tag { margin-left: 4px; padding: 0 6px; border: 1px solid var(--error); border-radius: 8px; color: var(--error); font-size: 11px; }
  .cards { display: flex; flex-wrap: wrap; gap: 6px; align-items: flex-start; }
  .cards img { display: block; width: 96px; height: 72px; object-fit: contain; background: #000; border-radius: 3px; }
  .from { padding: 3px 10px 3px 3px; border-right: 1px dashed var(--line); text-align: center; }
  .cards small { display: block; max-width: 104px; font-size: 11px; color: var(--muted); overflow-wrap: anywhere; }
  .cards .name { color: inherit; }
  .cand { padding: 3px; border: 2px solid transparent; border-radius: 5px; text-align: center; }
  .cand:hover { background: var(--hover); }
  .cand.on { border-color: var(--queued); background: var(--on); }
  .waits { margin-right: auto; align-self: center; color: var(--warn, #d9a441); font-size: 12px; }
  .steps { padding-top: 6px; border-top: 1px solid var(--line); }
  ul { margin: 4px 0; padding-left: 20px; max-height: 140px; overflow: auto; }
  details { margin: 6px 0; color: var(--muted); }
  .stale { opacity: 0.6; pointer-events: none; }
  progress { width: 100%; height: 8px; accent-color: var(--queued); }
  .error { padding: 0; color: var(--error); }
  /* In reach in a low window too, where the rest scrolls under them. */
  .buttons { display: flex; justify-content: flex-end; gap: 8px; margin-top: 12px; position: sticky; bottom: -18px; margin-bottom: -18px; padding: 10px 0 18px; background: var(--panel); }
  .buttons button { padding: 3px 10px; border: 1px solid var(--line); border-radius: 4px; }
  .buttons button:hover:not(:disabled) { background: var(--hover); }
  button:disabled { opacity: 0.4; cursor: default; }
  .buttons .primary { border: 0; background: var(--queued); color: #fff; font-weight: 600; }
</style>
