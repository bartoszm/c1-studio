<script lang="ts">
  // What fills a slot, as its tile shows it: the photo's thumbnail (lazy; the `thumb` layer
  // only), the name kept with it when the library no longer has it, a placeholder or a text.
  // The storyboard's tiles, the comparison's strips and the promote panel share it; each
  // sizes the box it is put in (positioned, for the preview). A big tile (`sharp`, see
  // `sharpTiles`) has the preview laid over the thumbnail, shown once it has arrived.
  import * as api from "./lib/api";
  import type { ProjectPhoto, Slot } from "./lib/api";
  import { PLACEHOLDERS, slotName } from "./lib/storyboard";

  let { slot, photo, nameOf, sharp = false }: {
    slot: Slot;
    /** What the library has of a photo, once read. */
    photo: (key: string) => ProjectPhoto | undefined;
    /** A photo's name: its file's now, or the one kept when it was added. */
    nameOf: (key: string) => string;
    /** The tile is big and on or near the screen: the preview over the thumbnail. */
    sharp?: boolean;
  } = $props();

  let k = $derived(slot.kind);
  let shown = $derived(k.type === "photo" ? photo(k.chosen) : undefined);
</script>

{#if k.type === "photo"}
  {#if shown?.row != null}
    <img src={api.thumbUrl(shown.row)} alt="" loading="lazy" decoding="async" draggable="false" />
    {#if sharp}
      <!-- Another photo chosen: a new image, not yet ready, not the last one's preview. -->
      {#key shown.row}
        <img class="sharp" src={api.previewUrl(shown.row)} alt="" decoding="async" draggable="false" onload={(e) => e.currentTarget.classList.add("ready")} />
      {/key}
    {/if}
  {:else}
    <span class="gone">{slotName(slot, nameOf)}</span>
  {/if}
{:else if k.type === "placeholder"}
  <span class="hold">{k.kind === "unknown" ? "?" : PLACEHOLDERS[k.kind]}{#if k.label}<small>{k.label}</small>{/if}</span>
{:else if k.type === "text"}
  <span class="words">{k.text || "Text"}</span>
{:else}
  <span class="hold">?</span>
{/if}

<style>
  /* The thumbnail scaled to the box, bigger than it too; the preview over it, faded in once
     it has arrived. Until then it is hidden whatever the box's own rules set its images'
     opacity to (a tile faded: removed, missing), hence !important; once in, those apply. */
  img { width: 100%; height: 100%; object-fit: contain; }
  img.sharp { position: absolute; inset: 0; transition: opacity 0.15s; }
  img.sharp:not(:global(.ready)) { opacity: 0 !important; }
  .gone { padding: 4px; font-size: 11px; color: var(--muted); text-align: center; overflow-wrap: anywhere; }
  .hold { display: flex; flex-direction: column; align-items: center; gap: 2px; width: 100%; height: 100%; justify-content: center; border: 1px dashed #555; border-radius: 3px; color: var(--muted); font-size: 12px; text-align: center; }
  .hold small { font-size: 11px; color: var(--text); overflow-wrap: anywhere; }
  .words { padding: 6px; font-size: 12px; line-height: 1.3; overflow: hidden; white-space: pre-wrap; overflow-wrap: anywhere; color: var(--text); background: #2a2a2a; width: 100%; height: 100%; }
</style>
