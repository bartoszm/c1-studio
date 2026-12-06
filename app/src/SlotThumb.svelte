<script lang="ts">
  // What fills a slot, as its tile shows it: the photo's thumbnail (lazy; the `thumb` layer
  // only), the name kept with it when the library no longer has it, a placeholder or a text.
  // The storyboard's tiles, the comparison's strips and the promote panel share it; each
  // sizes the box it is put in.
  import * as api from "./lib/api";
  import type { ProjectPhoto, Slot } from "./lib/api";
  import { PLACEHOLDERS, slotName } from "./lib/storyboard";

  let { slot, photo, nameOf }: {
    slot: Slot;
    /** What the library has of a photo, once read. */
    photo: (key: string) => ProjectPhoto | undefined;
    /** A photo's name: its file's now, or the one kept when it was added. */
    nameOf: (key: string) => string;
  } = $props();

  let k = $derived(slot.kind);
  let shown = $derived(k.type === "photo" ? photo(k.chosen) : undefined);
</script>

{#if k.type === "photo"}
  {#if shown?.row != null}
    <img src={api.thumbUrl(shown.row)} alt="" loading="lazy" decoding="async" draggable="false" />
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
  /* The thumbnail scaled to the box, bigger than it too. */
  img { width: 100%; height: 100%; object-fit: contain; }
  .gone { padding: 4px; font-size: 11px; color: var(--muted); text-align: center; overflow-wrap: anywhere; }
  .hold { display: flex; flex-direction: column; align-items: center; gap: 2px; width: 100%; height: 100%; justify-content: center; border: 1px dashed #555; border-radius: 3px; color: var(--muted); font-size: 12px; text-align: center; }
  .hold small { font-size: 11px; color: var(--text); overflow-wrap: anywhere; }
  .words { padding: 6px; font-size: 12px; line-height: 1.3; overflow: hidden; white-space: pre-wrap; overflow-wrap: anywhere; color: var(--text); background: #2a2a2a; width: 100%; height: 100%; }
</style>
