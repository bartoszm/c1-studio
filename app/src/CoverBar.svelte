<!--
  The layout bar of a page of the cover: what it shows (a photo, words, both, nothing) and
  which photo. It stands where the layout bar stands while a page of the cover is picked.
-->
<script lang="ts">
  import { tick } from "svelte";
  import * as api from "./lib/api";
  import type { BookPhoto, CoverKey, CoverLayout, CoverPage } from "./lib/api";
  import { COVER_LAYOUTS, coverIndex, coverName } from "./lib/cover";

  let {
    of,
    page,
    keys,
    photos,
    nameOf,
    beside,
    onlayout,
    onphoto,
    oncrop,
    onaddtext,
    onread,
  }: {
    of: CoverKey;
    page: CoverPage;
    /** The project's photos, those of the book first. */
    keys: string[];
    photos: ReadonlyMap<string, BookPhoto>;
    nameOf: (key: string) => string;
    /** Goes to the book's page beside it; none: nothing is beside it. */
    beside?: () => void;
    onlayout: (layout: Exclude<CoverLayout, "unknown">) => void;
    /** Null: the book's first photo, or its last, again. */
    onphoto: (key: string | null) => void;
    oncrop: () => void;
    /** Puts another text on the page, to be moved anywhere on it. */
    onaddtext: () => void;
    /** Reads the details of `keys`, to show them. */
    onread: (keys: string[]) => void;
  } = $props();

  let shows = $derived(COVER_LAYOUTS.find((l) => l.id === page.layout) ?? null);
  let around = $derived(page.layout === "around");
  let atFront = $derived(coverIndex(of) < 2 || around);
  let name = $derived(around ? "cover" : coverName(of).toLowerCase());
  /** Only the outside of the cover has two pages side by side. */
  let layouts = $derived(COVER_LAYOUTS.filter((l) => l.id !== "around" || of === "front" || of === "back"));
  let choosing = $state(false);
  let button = $state<HTMLButtonElement>();
  let list = $state<HTMLElement>();
  async function choose() {
    choosing = !choosing;
    if (!choosing) return;
    onread(keys);
    await tick();
    (list?.querySelector<HTMLElement>("[aria-pressed=true]") ?? list?.querySelector("button"))?.focus();
  }
  function shut() {
    choosing = false;
    button?.focus();
  }
  // Another page, or a layout with no photo: nothing to choose for.
  $effect(() => {
    void of;
    if (!shows?.photo) choosing = false;
  });
</script>

{#if choosing}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions (Esc shuts it from any of its buttons) -->
  <div class="photos" role="dialog" tabindex="-1" aria-label="Photo of the {name}" bind:this={list} onkeydown={(e) => { if (e.key === "Escape") { e.stopPropagation(); shut(); } }}>
    <div class="head">
      <b>Photo of the {name}</b>
      <button class="toggle" class:on={!page.photo} aria-pressed={!page.photo} onclick={() => { onphoto(null); shut(); }}>{atFront ? "The book's first photo" : "The book's last photo"}</button>
      <button class="toggle" onclick={shut}>Close</button>
    </div>
    <div class="grid">
      {#each keys as key (key)}
        {@const p = photos.get(key)}
        <button class="pick" class:on={page.photo === key} aria-pressed={page.photo === key} title={nameOf(key)} aria-label={nameOf(key)} onclick={() => { onphoto(key); shut(); }}>
          {#if p?.row != null}<img src={api.thumbUrl(p.row)} alt="" loading="lazy" decoding="async" draggable="false" />{/if}
        </button>
      {/each}
    </div>
  </div>
{/if}
<div class="bar" role="toolbar" aria-label="Layout of the {coverName(of).toLowerCase()}">
  <span class="muted">{coverName(of)}</span>
  {#each layouts as l (l.id)}
    <button class="tp" class:on={page.layout === l.id} aria-pressed={page.layout === l.id} title={l.id === "around" ? "One photo across the back and the front: whole on the outer sheet of a booklet" : undefined} onclick={() => onlayout(l.id)}>
      {#if l.id === "around"}
        <svg viewBox="0 0 60 38" width="60" height="38" aria-hidden="true">
          <rect width="60" height="38" fill="#8d97a6" />
          <path d="M30 0v38" stroke="#fff" stroke-width="1" stroke-dasharray="3 2" />
          <rect x="36" y="6" width="18" height="2.5" fill="#fff" />
        </svg>
      {:else}
      <svg viewBox="0 0 30 38" width="30" height="38" aria-hidden="true">
        <rect width="30" height="38" fill="#ece8e1" />
        {#if l.photo === "full"}<rect width="30" height="38" fill="#8d97a6" />{:else if l.photo}<rect x="4" y="9" width="22" height="15" fill="#8d97a6" />{/if}
        {#if l.words}<rect x="6" y={l.words === "top" ? 6 : 18} width="18" height="2.5" fill={l.photo ? "#fff" : "#6b655c"} />{/if}
      </svg>
      {/if}
      <span>{l.name}</span>
    </button>
  {/each}
  {#if shows?.photo}
    <button class="toggle" bind:this={button} aria-haspopup="dialog" aria-expanded={choosing} onclick={choose}>Choose photo…</button>
    {#if shows.photo === "full"}<button class="toggle" title="Move or scale the photo on the page" onclick={oncrop}>Crop</button>{/if}
  {/if}
  <button class="toggle" title="Put a text on this page and drag it where you want it" onclick={onaddtext}>Add text box</button>
  {#if beside}<button class="toggle" onclick={beside}>The page beside it</button>{/if}
</div>

<style>
  .bar { flex: none; display: flex; align-items: center; gap: 6px; padding: 5px 12px; border-top: 1px solid var(--line); background: var(--panel); overflow-x: auto; }
  .bar > * { flex: none; }
  .muted { color: var(--muted); }
  .toggle { padding: 2px 9px; font-size: 12px; }
  .tp { display: flex; flex-direction: column; align-items: center; gap: 2px; padding: 3px 5px; border: 1px solid var(--line); border-radius: 4px; font-size: 11px; color: var(--muted); min-width: 52px; }
  .tp.on { border-color: var(--queued); color: var(--text); }
  .tp:hover { background: var(--hover); }
  .photos { flex: none; max-height: 170px; overflow-y: auto; padding: 8px 12px; border-top: 1px solid var(--line); background: var(--panel); }
  .head { display: flex; align-items: center; gap: 8px; margin-bottom: 8px; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(84px, 1fr)); gap: 6px; }
  .pick { padding: 0; height: 64px; border: 2px solid transparent; border-radius: 4px; overflow: hidden; background: #0003; }
  .pick.on { border-color: var(--queued); }
  .pick img { width: 100%; height: 100%; object-fit: contain; display: block; }
  .tp:focus-visible, .toggle:focus-visible, .pick:focus-visible { outline: 2px solid var(--queued); outline-offset: 1px; }
</style>
