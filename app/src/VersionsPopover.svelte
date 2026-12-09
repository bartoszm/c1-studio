<script lang="ts">
  // The project's versions as cards, in a popover under the version button: each with its
  // cover, name, status, photos, when it was last changed and where it came from, under the
  // version it was made from (guide lines). The open one stands out. A card opens its
  // version; its ⋯ opens, compares, duplicates, renames, sets the status or deletes. Below:
  // a new version, and the open version's own settings (pool updates, export).
  import Menu from "./Menu.svelte";
  import * as api from "./lib/api";
  import type { Project, VersionCard, VersionId, VersionStatus } from "./lib/api";
  import { fitted } from "./lib/fitted";
  import { STATUSES, statusLabel } from "./lib/projects";
  import { agoText, originText } from "./lib/timeline";
  import { latestOnly, versionTree } from "./lib/versions";

  let {
    project, current, x, y, readOnly, onopen, oncompare, onduplicate, onrename, onstatus, ondelete, onnew, onpromote, onexport, onreceives, onclose, onerror,
  }: {
    project: Project;
    current: VersionId;
    /** Where it opens: under the version button. */
    x: number;
    y: number;
    /** Why the open version cannot be changed here, if it cannot. */
    readOnly: string | null;
    onopen: (id: VersionId) => void;
    oncompare: (id: VersionId) => void;
    onduplicate: (id: VersionId) => void;
    onrename: (id: VersionId) => void;
    onstatus: (id: VersionId, status: VersionStatus) => void;
    ondelete: (id: VersionId) => void;
    onnew: () => void;
    onpromote: () => void;
    onexport: () => void;
    onreceives: (on: boolean) => void;
    /** `back`: the focus goes back to the version button. */
    onclose: (back: boolean) => void;
    onerror: (text: string) => void;
  } = $props();

  let cards = $state.raw<Map<VersionId, VersionCard>>(new Map());
  let menu = $state.raw<{ id: VersionId; x: number; y: number; page: "main" | "status"; from: HTMLElement } | null>(null);
  let box = $state<HTMLElement>();

  let tree = $derived(versionTree(project));
  let open = $derived(project.versions.find((v) => v.id === current));

  // Read each time it opens, and when the project changes under it: only the last read
  // asked counts (an older one coming back later would show the cards of before).
  const cardsRead = latestOnly(api.projectVersionCards);
  $effect(() => {
    const id = project.id;
    void project;
    cardsRead
      .run(id, 1)
      .then((read) => {
        if (read && project.id === id) cards = new Map(read.map((c) => [c.id, c]));
      })
      .catch((e) => onerror(String(e)));
  });
  $effect(() => () => cardsRead.drop());
  // The open version's card has the focus at first.
  $effect(() => {
    queueMicrotask(() => box?.querySelector<HTMLElement>(`[data-version="${current}"]`)?.focus());
  });

  function key(e: KeyboardEvent) {
    if (menu) {
      const list = [...document.querySelectorAll<HTMLButtonElement>(".versions-menu button:not(:disabled)")];
      const i = list.indexOf(document.activeElement as HTMLButtonElement);
      if (e.key === "Escape" || e.key === "Tab") {
        const from = menu.from;
        menu = null;
        from.focus();
      } else if (e.key === "ArrowDown") list[(i + 1) % list.length]?.focus();
      else if (e.key === "ArrowUp") list[(i - 1 + list.length) % list.length]?.focus();
      else if (e.key === "ArrowLeft" && menu.page === "status") menu = { ...menu, page: "main" };
      else return;
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      onclose(true);
      return;
    }
    // A dialog: Tab goes round its own buttons, not out behind it.
    if (e.key === "Tab" && box) {
      const all = [...box.querySelectorAll<HTMLElement>("button:not(:disabled), [href], input:not(:disabled), [tabindex]:not([tabindex='-1'])")];
      const at = all.indexOf(document.activeElement as HTMLElement);
      const next = at < 0 ? (e.shiftKey ? all.at(-1) : all[0]) : e.shiftKey ? (at === 0 ? all.at(-1) : null) : at === all.length - 1 ? all[0] : null;
      if (next) {
        e.preventDefault();
        e.stopPropagation();
        next.focus();
      }
      return;
    }
    const mains = [...(box?.querySelectorAll<HTMLElement>(".vmain") ?? [])];
    const i = mains.indexOf(document.activeElement as HTMLElement);
    if (i >= 0 && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
      e.preventDefault();
      e.stopPropagation();
      mains[Math.max(0, Math.min(mains.length - 1, i + (e.key === "ArrowDown" ? 1 : -1)))]?.focus();
    }
  }
  $effect(() => {
    if (menu) queueMicrotask(() => document.querySelector<HTMLButtonElement>(".versions-menu button:not(:disabled)")?.focus());
  });
  // Runs before the menu closes, while what its items read is still there.
  const act = (run: () => unknown) => () => {
    run();
    menu = null;
    onclose(false);
  };
  function more(id: VersionId, e: MouseEvent) {
    const el = e.currentTarget as HTMLElement;
    const r = el.getBoundingClientRect();
    menu = { id, x: r.left, y: r.bottom + 2, page: "main", from: el };
  }
</script>

<svelte:window onkeydown={key} />

<div class="pop-shield" role="presentation" onclick={() => onclose(false)}></div>
<div class="pop" role="dialog" aria-label="Versions of {project.meta.name}" bind:this={box} use:fitted={{ x, y }}>
  <h5>Versions <span class="muted">of {project.meta.name} · {project.versions.length}</span></h5>
  <div class="vlist" role="list">
    {#each tree as row (row.id)}
      {@const c = cards.get(row.id)}
      {@const cover = c?.shown.find((p) => p.row != null)}
      {@const isCur = row.id === current}
      {@const from = c ? originText(c.from, c.made) : row.origin}
      <div class="vrow" role="listitem" style:padding-left="{Math.min(row.depth, 5) * 20}px">
        {#each Array(Math.min(row.depth, 5)) as _, d (d)}<span class="gl" style:left="{d * 20 + 9}px"></span>{/each}
        {#if row.depth}<span class="ge" style:left="{(Math.min(row.depth, 5) - 1) * 20 + 9}px"></span>{/if}
        <div class="vc" class:cur={isCur}>
          <button
            class="vmain"
            data-version={row.id}
            aria-current={isCur ? "true" : undefined}
            aria-label="{row.name}, {statusLabel(row.status)}{c ? `, ${c.glance.photos} photos, edited ${agoText(c.edited)}` : ''}, {from}{isCur ? ', open' : ''}{c?.read_only ? ', read-only' : ''}"
            title={isCur ? "The version open" : `Open “${row.name}”`}
            onclick={() => (isCur ? onclose(true) : (onopen(row.id), onclose(false)))}
          >
            <span class="cov">{#if cover?.row != null}<img src={api.thumbUrl(cover.row)} alt="" decoding="async" />{/if}</span>
            <span class="vt">
              <span class="vn"><b>{row.name}</b><span class="st {row.status}">{statusLabel(row.status)}</span>{#if isCur}<span class="curk">open</span>{/if}{#if c?.read_only}<span class="lock" title="Read-only: {c.read_only}">read-only</span>{/if}</span>
              <span class="muted">{c ? `${c.glance.photos} photo${c.glance.photos === 1 ? "" : "s"} · edited ${agoText(c.edited)}` : " "}</span>
              <span class="muted">{from}</span>
            </span>
          </button>
          <button class="more" aria-label="More for “{row.name}”" aria-haspopup="menu" title="Open, compare, duplicate, rename, status, delete" onclick={(e) => more(row.id, e)}>⋯</button>
        </div>
      </div>
    {/each}
  </div>
  <div class="foot">
    <button class="btn" onclick={() => { onclose(false); onnew(); }} title="A copy of the open version as it is now, going its own way">+ New version</button>
    <button class="btn" disabled={!!readOnly} title={readOnly ? `Read-only: ${readOnly}` : "A new version in which other alternates are the ones shown"} onclick={() => { onclose(false); onpromote(); }}>New version with alternates…</button>
  </div>
  {#if open}
    <div class="thisv">
      <span class="muted">This version:</span>
      <button class="btn" title="Its photos, in its order, as an album the catalog keeps" onclick={() => { onclose(false); onexport(); }}>Export to Capture One album…</button>
      <label title="Photos added to (or taken out of) another version's pool for every version reach this one's too">
        <input type="checkbox" checked={open.meta.receives_pool_updates} onchange={(e) => onreceives(e.currentTarget.checked)} /> Receives pool updates
      </label>
    </div>
  {/if}
</div>

{#if menu}
  {@const m = menu}
  {@const v = project.versions.find((x) => x.id === m.id)}
  {@const c = cards.get(m.id)}
  {#if v}
    {@const isCur = v.id === current}
    {@const ro = c?.read_only ?? null}
    {@const one = project.versions.length <= 1}
    <Menu x={m.x} y={m.y} class="versions-menu" title={v.meta.name} onclose={() => { const from = m.from; menu = null; from.focus(); }}>
      {#if m.page === "status"}
        {#each STATUSES as s (s.value)}
          <button role="menuitemradio" aria-checked={v.meta.status === s.value} onclick={act(() => onstatus(v.id, s.value))}>{v.meta.status === s.value ? "● " : "○ "}{s.label}</button>
        {/each}
        <div class="menu-sep" role="separator"></div>
        <button role="menuitem" onclick={() => (menu = { ...m, page: "main" })}>◂ Back</button>
      {:else}
        <button role="menuitem" disabled={isCur} onclick={act(() => onopen(v.id))}>Open{#if isCur}<span class="key">open now</span>{/if}</button>
        <button role="menuitem" disabled={isCur} title={isCur ? "This is the open version" : "What it has that the open version has not, change by change"} onclick={act(() => oncompare(v.id))}>Compare with the open version{#if isCur}<span class="key">open now</span>{/if}</button>
        <button role="menuitem" title="A copy of it as it is now" onclick={act(() => onduplicate(v.id))}>Duplicate</button>
        <button role="menuitem" disabled={!!ro} title={ro ? `Read-only: ${ro}` : ""} onclick={act(() => onrename(v.id))}>Rename…{#if ro}<span class="key">read-only</span>{/if}</button>
        <button role="menuitem" aria-haspopup="menu" onclick={() => (menu = { ...m, page: "status" })}>Set status<span class="key">{statusLabel(v.meta.status)} ▸</span></button>
        <div class="menu-sep" role="separator"></div>
        <button role="menuitem" class="danger" disabled={one || !!ro} title={one ? "A project keeps one version at least" : ro ? `Read-only: ${ro}` : ""} onclick={act(() => ondelete(v.id))}>Delete…{#if one}<span class="key">the only one</span>{:else if ro}<span class="key">read-only</span>{/if}</button>
      {/if}
    </Menu>
  {/if}
{/if}

<style>
  .pop-shield { position: fixed; inset: 0; z-index: 28; }
  .pop { position: fixed; z-index: 29; width: 440px; max-height: 78vh; overflow: auto; padding: 10px; background: var(--panel); border: 1px solid #444; border-radius: 9px; box-shadow: 0 18px 40px #000b; font-size: 12px; }
  h5 { margin: 0 0 8px; font-size: 13px; display: flex; gap: 8px; align-items: baseline; }
  h5 .muted { font-weight: 400; font-size: 12px; }
  .muted { color: var(--muted); }
  .vlist { display: flex; flex-direction: column; }
  .vrow { position: relative; padding-bottom: 6px; }
  .gl { position: absolute; width: 2px; background: #5b6170; top: -6px; bottom: 0; }
  .ge { position: absolute; height: 2px; background: #5b6170; width: 11px; top: 30px; }
  .vc { display: flex; align-items: stretch; gap: 2px; border: 1px solid var(--line); background: #2a2c30; border-radius: 8px; padding: 2px; position: relative; }
  .vc:hover { border-color: #4a4d55; }
  .vc.cur { border-color: var(--queued); background: #1d2533; }
  .vmain { flex: 1; min-width: 0; display: flex; gap: 10px; align-items: center; text-align: left; padding: 5px 6px; border-radius: 6px; }
  .vmain:hover { background: #ffffff08; }
  .cov { width: 64px; height: 43px; border-radius: 3px; flex: none; overflow: hidden; background: #3a3d44; box-shadow: 0 2px 6px #0007; }
  .cov img { width: 100%; height: 100%; object-fit: cover; }
  .vt { display: flex; flex-direction: column; gap: 1px; white-space: nowrap; overflow: hidden; min-width: 0; }
  .vn { display: flex; align-items: center; gap: 7px; }
  .vn b { font-size: 13px; overflow: hidden; text-overflow: ellipsis; }
  .vt .muted { overflow: hidden; text-overflow: ellipsis; font-size: 11.5px; }
  .st { display: inline-block; font-size: 10.5px; font-weight: 600; padding: 1px 7px; border-radius: 99px; white-space: nowrap; background: #ffffff14; color: #c9ced6; }
  .st.review { background: #ffc46b24; color: #ffc46b; }
  .st.final { background: #5fcf8e22; color: #5fcf8e; }
  .curk { font-size: 10px; font-weight: 700; color: var(--queued); text-transform: uppercase; letter-spacing: 0.05em; }
  .lock { font-size: 10.5px; color: #ffb0b0; }
  .more { align-self: center; width: 24px; height: 24px; border-radius: 4px; margin-right: 4px; color: var(--muted); }
  .more:hover { background: var(--hover); color: var(--text); }
  .foot { display: flex; gap: 8px; align-items: center; margin-top: 4px; padding-top: 9px; border-top: 1px solid var(--line); flex-wrap: wrap; }
  .thisv { display: flex; gap: 10px; align-items: center; margin-top: 8px; padding-top: 8px; border-top: 1px solid var(--line); flex-wrap: wrap; }
  .thisv label { display: flex; gap: 6px; align-items: center; cursor: pointer; }
  .btn { border: 1px solid var(--line); border-radius: 4px; padding: 2px 9px; white-space: nowrap; }
  .btn:hover:not(:disabled) { background: var(--hover); }
  .btn:disabled { opacity: 0.45; cursor: default; }
  button:focus-visible, input:focus-visible { outline: 2px solid var(--queued); outline-offset: 1px; }
</style>
