<script lang="ts">
  import { backdrop } from "./lib/backdrop";
  import { onMount } from "svelte";
  import { source } from "./lib/source.svelte";
  import { defaultSections } from "./lib/sections";
  import { changesNothing, dropSide, insertionAt, moveMany, step } from "./lib/reorder";
  import { settings } from "./lib/settings.svelte";
  import { SESSION_GAP_MAX, sessionGap } from "./lib/around";
  import { KEEPER_CHOICES, REST_CHOICES, SUGGEST_CHOICES, type KeeperChoice, type RestChoice, type SuggestChoice } from "./lib/cull";
  import { COLOR_NAMES } from "./lib/format";
  import { appVersion, type AppVersion } from "./lib/api";

  const REST_WORDS: Record<RestChoice, string> = {
    trash: "go to the trash",
    hide: "are hidden",
    rating: "get the rating",
    colour: "get the colour tag",
    nothing: "stay as they are",
  };
  const KEEPER_WORDS: Record<KeeperChoice, string> = {
    nothing: "stay as they are",
    rating: "get the rating",
    colour: "get the colour tag",
  };
  const SUGGEST_WORDS: Record<SuggestChoice, string> = {
    best: "the best only",
    two: "the best two",
    three: "the best three",
    auto: "as many as are as good (up to three)",
  };
  import ClassSettings from "./ClassSettings.svelte";
  import AiProviderSettings from "./AiProviderSettings.svelte";
  import ArrangeFields from "./ArrangeFields.svelte";
  import CmInput from "./CmInput.svelte";
  import { WALL_LIMITS } from "./lib/walls";

  /** Why a size typed for new walls was put back. */
  let badWall = $state("");

  // The app's preferences, applied as they are changed: the sidebar's sections (which,
  // in what order), whether the map may use the internet, how photos are described. The
  // analysis lines are the exception: they are applied on request, and `onclasses` is
  // told when they are. The History tab is the open catalog's own setting, kept with it:
  // `onhistory` sets it.
  let {
    titles,
    initial = "sidebar",
    history,
    onhistory,
    onclose,
    onclasses,
  }: {
    titles: Record<string, string>;
    initial?: Tab;
    history: boolean;
    onhistory: (on: boolean) => void;
    onclose: () => void;
    onclasses: () => void;
  } = $props();

  /** Which build this is, for About. */
  let build = $state<AppVersion | null>(null);
  onMount(() => {
    appVersion().then((v) => (build = v), () => {});
  });
  let copiedVersion = $state(false);
  /** Copies the version, for a bug report. */
  async function copyVersion() {
    if (!build) return;
    try {
      await navigator.clipboard.writeText(`C1 Studio ${build.version}${build.commit && !build.version.endsWith(build.commit) ? ` (${build.commit})` : ""}`);
      copiedVersion = true;
      setTimeout(() => (copiedVersion = false), 1500);
    } catch {
      // No clipboard: the version is there to read.
    }
  }

  /** The row being dragged, and the row it would land before. */
  let from = $state<number | null>(null);
  let over = $state<number | null>(null);

  function moveBy(i: number, dir: -1 | 1) {
    settings.sections = step(settings.sections, i, dir);
  }
  function drop(to: number) {
    if (from !== null && !changesNothing([from], to)) settings.sections = moveMany(settings.sections, [from], to);
    from = over = null;
  }
  let isDefault = $derived(
    JSON.stringify(settings.sections) === JSON.stringify(defaultSections()),
  );
  const title = (key: string) => titles[key] ?? key;

  const TABS = [
    { key: "sidebar", label: "Sidebar" },
    { key: "map", label: "Map & places" },
    { key: "analysis", label: "Analysis" },
    { key: "cull", label: "Culling" },
    { key: "history", label: "History" },
    { key: "walls", label: "Walls" },
    { key: "ai", label: "AI" },
    { key: "about", label: "About" },
  ] as const;
  type Tab = (typeof TABS)[number]["key"];
  // svelte-ignore state_referenced_locally
  let tab = $state<Tab>(initial);
  /** Arrow keys move between the categories, as in any tab list. */
  function tabKey(e: KeyboardEvent, key: Tab) {
    const step = e.key === "ArrowDown" || e.key === "ArrowRight" ? 1 : e.key === "ArrowUp" || e.key === "ArrowLeft" ? -1 : 0;
    if (!step) return;
    const i = TABS.findIndex((t) => t.key === key);
    tab = TABS[(i + step + TABS.length) % TABS.length].key;
    e.preventDefault();
    queueMicrotask(() => dialog.querySelector<HTMLElement>(`#tab-${tab}`)?.focus());
  }
  /** What can take focus now: not in a category that is not shown. */
  const focusable = () =>
    [...dialog.querySelectorAll<HTMLElement>("input, select, button:not(:disabled)")].filter((el) => !el.closest("[hidden]"));

  // Focus goes into the dialog, stays in it, and goes back where it was on closing.
  let dialog: HTMLDivElement;
  onMount(() => {
    const before = document.activeElement;
    focusable()[0]?.focus();
    return () => { if (before instanceof HTMLElement) before.focus(); };
  });
  function onkey(e: KeyboardEvent) {
    if (e.key === "Escape") return onclose();
    if (e.key !== "Tab") return;
    const all = focusable();
    if (!all.length) return;
    const at = all.indexOf(document.activeElement as HTMLElement);
    const next = e.shiftKey ? (at <= 0 ? all.length - 1 : at - 1) : (at < 0 || at === all.length - 1 ? 0 : at + 1);
    all[next].focus();
    e.preventDefault();
  }
  /** Closes on a click wholly on the backdrop, not one that ends a drag from inside. */
  const shade = backdrop(() => onclose());
</script>

<svelte:window onkeydown={onkey} />

<div class="backdrop" role="presentation" {...shade}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="settings-title" bind:this={dialog}>
    <h2 id="settings-title">Settings</h2>

    <div class="body">
    <div class="tabs" role="tablist" aria-orientation="vertical" aria-label="Settings categories">
      {#each TABS as t (t.key)}
        <button
          role="tab"
          id="tab-{t.key}"
          aria-selected={tab === t.key}
          aria-controls="panel-{t.key}"
          tabindex={tab === t.key ? 0 : -1}
          class:active={tab === t.key}
          onclick={() => (tab = t.key)}
          onkeydown={(e) => tabKey(e, t.key)}
        >{t.label}</button>
      {/each}
    </div>
    <div class="pane">

    <div role="tabpanel" id="panel-sidebar" aria-labelledby="tab-sidebar" hidden={tab !== "sidebar"}>
    <h3>Sidebar sections</h3>
    <p class="muted">Untick a section to hide it; drag one, or use the arrows, to change the order.</p>
    <ul ondragleave={(e) => { if (e.currentTarget === e.target) over = null; }}>
      {#each settings.sections as s, i (s.key)}
        <li
          draggable="true"
          class:dragging={from === i}
          class:over={over === i && from !== null && from !== i && from !== i - 1}
          ondragstart={(e) => { from = i; e.dataTransfer?.setData("text/plain", s.key); }}
          ondragend={() => (from = over = null)}
          ondragover={(e) => { if (from === null) return; e.preventDefault(); over = insertionAt(i, dropSide(e.currentTarget.getBoundingClientRect(), e.clientX, e.clientY)); }}
          ondrop={(e) => { e.preventDefault(); if (over !== null) drop(over); }}
        >
          <span class="grip" aria-hidden="true">⋮⋮</span>
          <label>
            <input type="checkbox" checked={!s.hidden} onchange={(e) => (s.hidden = !e.currentTarget.checked)} />
            <span class:hidden={s.hidden}>{title(s.key)}</span>
          </label>
          <button aria-label="Move {title(s.key)} up" disabled={i === 0} onclick={() => moveBy(i, -1)}>↑</button>
          <button aria-label="Move {title(s.key)} down" disabled={i === settings.sections.length - 1} onclick={() => moveBy(i, 1)}>↓</button>
        </li>
      {/each}
      <li
        class="end"
        class:over={over === settings.sections.length && from !== null && from !== settings.sections.length - 1}
        ondragover={(e) => { if (from === null) return; e.preventDefault(); over = settings.sections.length; }}
        ondrop={(e) => { e.preventDefault(); drop(settings.sections.length); }}
      ></li>
    </ul>
    <p class="muted small">Main colour lists the colours the analysis found; it shows once photos are measured.</p>

    <h3>Albums</h3>
    <label class="option">
      <input type="checkbox" bind:checked={settings.groupPhotos} />
      <span>
        Clicking an album group shows the photos of all its albums
        <small class="muted">
          Albums and smart albums at any depth under the group, as one pick: Ctrl+click adds it, Alt+click leaves its albums
          out. Off, clicking a group only opens it.
        </small>
      </span>
    </label>

    <div class="reset"><button disabled={isDefault} onclick={() => (settings.sections = defaultSections())}>Reset sidebar</button></div>
    </div>

    <div role="tabpanel" id="panel-map" aria-labelledby="tab-map" hidden={tab !== "map"}>
    <h3>Map</h3>
    <label class="option">
      <input type="checkbox" bind:checked={settings.onlineMap} />
      <span>
        Use online map services
        <small class="muted">
          Map tiles come from OpenFreeMap; place search and place hints from OpenStreetMap's Nominatim. Off, the map shows your
          photos on a plain background and nothing is asked over the internet.
        </small>
      </span>
    </label>
    <label class="option">
      <input type="checkbox" bind:checked={settings.approxPlaces} />
      <span>
        Show photos that have only a place
        <small class="muted">
          Photos with a city, region or country but no GPS show at that place, marked ≈, while the map is zoomed out about as far
          as the name reaches. Places come from GeoNames (built in); with online services on, the rest are looked up once.
        </small>
      </span>
    </label>
    <div class="option">
      <span>
        Positions from AI Locate, accepted as approximate
        <select bind:value={settings.aiPositions} aria-label="Positions from AI Locate, accepted as approximate">
          <option value="colour">shown in their own colour</option>
          <option value="hide">not shown</option>
        </select>
        <small class="muted">
          Photos given the position AI Locate guessed show like those with GPS, in violet, at every zoom. Not shown, they are
          left off the map (the footer counts them); positions accepted as precise always show as the photo's own.
        </small>
      </span>
    </div>
    <label class="option">
      <input type="checkbox" bind:checked={settings.fillPlaces} />
      <span>
        Fill in the place of photos I put on the map
        <small class="muted">
          Empty city, region and country fields are filled from the new position without asking. Off, the app offers to.
        </small>
      </span>
    </label>
    <h3>Photos around a photo</h3>
    <label class="option">
      <input
        type="number"
        min="1"
        max={SESSION_GAP_MAX}
        value={settings.sessionGap}
        onchange={(e) => {
          // Kept within 1 to 1440; the box shows what was kept, also when the text was not a number.
          settings.sessionGap = sessionGap(e.currentTarget.value) ?? settings.sessionGap;
          e.currentTarget.value = String(settings.sessionGap);
        }}
      />
      <span>
        Minutes between two photos that end a shoot
        <small class="muted">
          "shoot" under Captured in the details panel shows the photos taken one after another around the photo, with no gap
          longer than this between two of them.
        </small>
      </span>
    </label>
    <p class="muted small">
      Place names and positions: <a href="https://www.geonames.org/" target="_blank" rel="noreferrer">GeoNames</a>, CC BY 4.0.
    </p>

    </div>

    <div role="tabpanel" id="panel-analysis" aria-labelledby="tab-analysis" hidden={tab !== "analysis"}>
      <ClassSettings onapplied={onclasses} />
    </div>

    <div role="tabpanel" id="panel-cull" aria-labelledby="tab-cull" hidden={tab !== "cull"}>
    <h3>Choosing the best of alike photos</h3>
    <p class="muted small">
      <em>Best of…</em> in the header (or <kbd>b</kbd>) goes through the series and duplicate groups among the photos shown, one
      group at a time. Enter keeps the active photo, and the ones marked with <kbd>k</kbd>; this is what happens to the others
      of the group, and to the ones kept. Every pick is one step to undo.
    </p>
    <div class="option">
      <span>
        Suggest keeping
        <select bind:value={settings.cull.suggest} aria-label="How many of a group to suggest keeping">
          {#each SUGGEST_CHOICES as choice (choice)}
            <option value={choice}>{SUGGEST_WORDS[choice]}</option>
          {/each}
        </select>
        <small class="muted">
          The photos suggested are marked to keep when a group is shown; <kbd>k</kbd> marks or unmarks one, <kbd>g</kbd> goes back
          to the suggestion. <em>As many as are as good</em> adds up to two to the best where they are other pictures (framed
          otherwise, another moment), never a blurry one or one rated lower.
        </small>
      </span>
    </div>
    <div class="option">
      <span>
        The photos not kept
        <select bind:value={settings.cull.rest} aria-label="The photos not kept">
          {#each REST_CHOICES as choice (choice)}
            <option value={choice}>{REST_WORDS[choice]}</option>
          {/each}
        </select>
        {#if settings.cull.rest === "rating"}
          <select bind:value={settings.cull.restRating} aria-label="Rating for the photos not kept">
            {#each [1, 2, 3, 4, 5] as n (n)}<option value={n}>{"★".repeat(n)}</option>{/each}
          </select>
        {:else if settings.cull.rest === "colour"}
          <select bind:value={settings.cull.restColour} aria-label="Colour tag for the photos not kept">
            {#each COLOR_NAMES as c (c)}<option value={c}>{c.toLowerCase()}</option>{/each}
          </select>
        {/if}
        <small class="muted">
          The trash is the app's own: nothing is deleted until you empty it. Where a trashed image takes all its variants along
          (Capture One), a variant of a photo you keep is left alone. A source with no trash hides them instead. A rating or a
          colour tag is queued like any other edit.
        </small>
      </span>
    </div>
    <div class="option">
      <span>
        The photos kept
        <select bind:value={settings.cull.keeper} aria-label="The photos kept">
          {#each KEEPER_CHOICES as choice (choice)}
            <option value={choice}>{KEEPER_WORDS[choice]}</option>
          {/each}
        </select>
        {#if settings.cull.keeper === "rating"}
          <select bind:value={settings.cull.keeperRating} aria-label="Rating for the photos kept">
            {#each [1, 2, 3, 4, 5] as n (n)}<option value={n}>{"★".repeat(n)}</option>{/each}
          </select>
        {:else if settings.cull.keeper === "colour"}
          <select bind:value={settings.cull.keeperColour} aria-label="Colour tag for the photos kept">
            {#each COLOR_NAMES as c (c)}<option value={c}>{c.toLowerCase()}</option>{/each}
          </select>
        {/if}
        <small class="muted">
          Whatever is chosen here, a photo you keep stands for its group when <em>Stack</em> is on, in place of the sharpest.
        </small>
      </span>
    </div>
    </div>

    <div role="tabpanel" id="panel-history" aria-labelledby="tab-history" hidden={tab !== "history"}>
    <h3>History</h3>
    <label class="option">
      <input type="checkbox" checked={history} onchange={(e) => onhistory(e.currentTarget.checked)} />
      <span>
        Show the History tab
        <small class="muted">
          The {source.noun} over time: two dates compared, the change log in groups, photos imported per day. For it, the change log
          also keeps what a change replaced (a removed photo, an album as it was, the keywords a keyword tree change rewrote).
          Off, the tab is hidden and the log keeps only the changes themselves, as before; a photo's own history in the details
          panel stays. What was logged so far is kept either way. Changes made while it is off are not fully counted when
          compared later (a keyword tree change or an album delete then counts as a change, not by the photos it touched);
          the History tab says when the dates it compares include such a time.
        </small>
      </span>
    </label>
    <p class="muted small">Kept with this {source.noun}'s index, so the command line (c1cat) follows it too; another {source.noun} has its own.</p>
    </div>

    <div role="tabpanel" id="panel-walls" aria-labelledby="tab-walls" hidden={tab !== "walls"}>
    <h3>Walls</h3>
    <label class="option">
      <input type="checkbox" bind:checked={settings.wallsOuter} />
      <span>
        A frame's size includes its face (the outer edge)
        <small class="muted">
          New frames you make (in a show's Frames ▾, or saved from a print's Adjust) take their size as the frame's outer edge,
          the face (moulding) inside it, so 50 × 70 cm is what hangs on the wall. Off, a size is the glass's, and the face goes
          round it. Each frame keeps what it was made with, so a show never changes size when this is changed.
        </small>
      </span>
    </label>
    <h3>New walls</h3>
    <p class="new-wall">
      <CmInput value={settings.newWall.width_mm} range={WALL_LIMITS.width} label="New wall width" onset={(v) => { settings.newWall.width_mm = v; badWall = ""; }} onbad={(why) => (badWall = why)} />
      ×
      <CmInput value={settings.newWall.height_mm} range={WALL_LIMITS.height} label="New wall height" onset={(v) => { settings.newWall.height_mm = v; badWall = ""; }} onbad={(why) => (badWall = why)} />
      cm, wide × high
    </p>
    <p class="new-wall">
      <ArrangeFields kind={settings.newWall.arrange.kind} onset={(kind) => (settings.newWall.arrange.kind = kind)} />
      <CmInput value={settings.newWall.arrange.gap_mm} range={WALL_LIMITS.gap} label="New wall gap" onset={(v) => { settings.newWall.arrange.gap_mm = v; badWall = ""; }} onbad={(why) => (badWall = why)} />
      cm gap between prints
    </p>
    <p class="bad-wall small" role="status">{badWall}</p>
    <p class="muted small">The walls a new exhibition starts with, and each one <b>+ Wall</b> adds. Walls there are already stay as they are.</p>
    </div>

    <div role="tabpanel" id="panel-ai" aria-labelledby="tab-ai" hidden={tab !== "ai"}>
      <!-- Mounted when shown: on a plan it asks Claude Code, which takes a moment. -->
      {#if tab === "ai"}<AiProviderSettings />{/if}
    </div>

    <div role="tabpanel" id="panel-about" aria-labelledby="tab-about" hidden={tab !== "about"}>
    <h3>C1 Studio</h3>
    <dl class="about">
      <dt>Version</dt>
      <dd>{build?.version ?? "…"}</dd>
      {#if build?.commit}
        <dt>Commit</dt>
        <dd>{build.commit}</dd>
      {/if}
      <dt>Source</dt>
      <dd>github.com/bartoszm/c1-studio</dd>
      <dt>Licence</dt>
      <dd>MIT</dd>
    </dl>
    <p>
      <button onclick={copyVersion} disabled={!build}>Copy version</button>
      <span class="muted small" role="status">{copiedVersion ? "Copied" : ""}</span>
    </p>
    <p class="muted small">Give the version when you report a problem: it says exactly which build you run.</p>
    </div>
    </div>
    </div>

    <div class="buttons">
      <button onclick={onclose}>Close</button>
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 20;
    display: grid;
    place-items: center;
    padding: 16px;
    background: rgb(0 0 0 / 55%);
  }
  .dialog {
    width: min(900px, 100%);
    height: min(640px, calc(100vh - 32px));
    display: flex;
    flex-direction: column;
    padding: 18px 20px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 6px;
    box-shadow: 0 12px 40px rgb(0 0 0 / 50%);
  }
  h2 { margin: 0 0 10px; font-size: 16px; font-weight: 600; }
  h3 { margin: 16px 0 4px; font-size: 13px; font-weight: 600; }
  [role="tabpanel"] > h3:first-child { margin-top: 0; }
  .body { flex: 1; min-height: 0; display: flex; gap: 18px; }
  .tabs { flex: none; width: 150px; display: flex; flex-direction: column; gap: 2px; padding-right: 12px; border-right: 1px solid var(--line); }
  .tabs button { padding: 6px 10px; text-align: left; border-radius: 4px; }
  .tabs button:hover { background: var(--hover); }
  .tabs button.active { background: var(--hover); font-weight: 600; box-shadow: inset 2px 0 0 var(--queued); }
  .pane { flex: 1; min-width: 0; overflow: auto; padding-right: 4px; }
  .reset { margin-top: 8px; }
  .reset button { padding: 3px 10px; border: 1px solid var(--line); border-radius: 4px; }
  .reset button:hover:not(:disabled) { background: var(--hover); }
  p { margin: 4px 0 8px; }
  .muted { color: var(--muted); }
  .small { font-size: 12px; }
  .about { display: grid; grid-template-columns: max-content 1fr; gap: 4px 16px; margin: 8px 0 12px; }
  .about dt { color: var(--muted); }
  .about dd { margin: 0; user-select: text; font-variant-numeric: tabular-nums; }
  ul { margin: 0; padding: 0; list-style: none; }
  li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 6px;
    border-top: 2px solid transparent;
    border-radius: 3px;
    cursor: grab;
  }
  li:hover { background: var(--hover); }
  li.dragging { opacity: 0.4; }
  li.over { border-top-color: var(--queued); }
  li.end { height: 6px; padding: 0; cursor: default; }
  li.end:hover { background: none; }
  .grip { color: var(--muted); font-size: 11px; letter-spacing: -2px; }
  li label { flex: 1; display: flex; align-items: center; gap: 8px; cursor: pointer; }
  li .hidden { color: var(--muted); text-decoration: line-through; }
  li button { width: 24px; padding: 1px 0; border: 1px solid var(--line); border-radius: 3px; }
  li button:hover:not(:disabled) { background: var(--panel); }
  button:disabled { opacity: 0.35; cursor: default; }
  .bad-wall { margin: 0; color: var(--error); }
  .bad-wall:empty { display: none; }
  .new-wall { display: flex; align-items: center; flex-wrap: wrap; gap: 6px; margin: 6px 0; }
  .option { display: flex; align-items: flex-start; gap: 8px; cursor: pointer; }
  .option input { margin-top: 3px; }
  .option small { display: block; margin-top: 2px; font-size: 12px; }
  .buttons { display: flex; justify-content: flex-end; gap: 8px; margin-top: 16px; }
  .buttons button { padding: 3px 10px; border: 1px solid var(--line); border-radius: 4px; }
  .buttons button:hover:not(:disabled) { background: var(--hover); }
</style>
