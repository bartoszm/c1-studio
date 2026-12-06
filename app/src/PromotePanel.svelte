<script lang="ts">
  // A new version with alternates promoted: each slot that has alternates, with its photos
  // to pick from (the one shown now picked at first). Made, the new version is a copy of
  // this one in which the photos picked are those shown; one undo there shows the photos
  // of the version it came from.
  import type { ProjectDoc, ProjectPhoto, SlotId } from "./lib/api";
  import { pos, slotName } from "./lib/storyboard";
  import { promotable, promotePicks } from "./lib/versions";
  import * as api from "./lib/api";

  let { doc, photo, nameOf, name: initial, from, oncreate, oncancel }: {
    doc: ProjectDoc;
    photo: (key: string) => ProjectPhoto | undefined;
    nameOf: (key: string) => string;
    /** The new version's name at first. */
    name: string;
    /** The version it is made of, by name. */
    from: string;
    oncreate: (name: string, picks: { slot: SlotId; key: string }[]) => void;
    oncancel: () => void;
  } = $props();

  let slots = $derived(promotable(doc));
  let picks = $state(new Map<SlotId, string>());
  // svelte-ignore state_referenced_locally (the name typed is the user's once shown)
  let name = $state(initial);
  let chosen = $derived(promotePicks(doc, picks));

  const shownIn = (id: SlotId, fallback: string) => picks.get(id) ?? fallback;
  function choose(id: SlotId, key: string) {
    const next = new Map(picks);
    next.set(id, key);
    picks = next;
  }
  function create() {
    if (chosen.length) oncreate(name.trim() || initial, chosen);
  }
  // Focus first: select() alone does not move the focus in every webview (WebKit).
  const focusIt = (el: HTMLInputElement) => {
    el.focus();
    el.select();
  };
</script>

<section class="promote" aria-label="New version with alternates">
  <header>
    <b>New version with alternates</b>
    <span class="muted">from “{from}”: pick the photo each slot shows in it</span>
  </header>
  {#if slots.length}
    <div class="slots">
      {#each slots as p (p.slot.id)}
        {@const k = p.slot.kind}
        {#if k.type === "photo"}
          <div class="slot" role="radiogroup" aria-label="{pos(p.n)}. {slotName(p.slot, nameOf)}">
            <span class="at">{pos(p.n)}</span>
            {#each k.stack as key (key)}
              {@const on = shownIn(p.slot.id, k.chosen) === key}
              {@const row = photo(key)?.row}
              <button
                class="alt"
                class:on
                class:was={key === k.chosen}
                role="radio"
                aria-checked={on}
                aria-label="{nameOf(key)}{key === k.chosen ? ' (shown now)' : ''}"
                title="{nameOf(key)}{key === k.chosen ? ' (shown now)' : ''}"
                onclick={() => choose(p.slot.id, key)}
              >
                {#if row != null}
                  <img src={api.thumbUrl(row)} alt="" loading="lazy" decoding="async" draggable="false" />
                {:else}
                  <span class="gone">{nameOf(key)}</span>
                {/if}
              </button>
            {/each}
          </div>
        {/if}
      {/each}
    </div>
  {:else}
    <p class="muted">No slot of this version has alternates: stack photos (S) to make some.</p>
  {/if}
  <footer>
    <label>Name <input use:focusIt bind:value={name} onkeydown={(e) => e.key === "Enter" && create()} /></label>
    <button class="toggle on" disabled={!chosen.length} title={chosen.length ? "" : "Pick another photo for one slot at least"} onclick={create}>
      Make the version{chosen.length ? ` (${chosen.length} changed)` : ""}
    </button>
    <button class="toggle" onclick={oncancel}>Cancel</button>
  </footer>
</section>

<style>
  .promote { flex: none; border-bottom: 1px solid var(--line); background: #1f2329; padding: 8px 12px; display: flex; flex-direction: column; gap: 6px; font-size: 12px; }
  header { display: flex; gap: 8px; align-items: baseline; flex-wrap: wrap; }
  .muted { color: var(--muted); margin: 0; }
  .slots { overflow: auto; display: flex; flex-direction: column; gap: 4px; max-height: 34vh; }
  .slot { display: flex; align-items: center; gap: 4px; flex-wrap: wrap; }
  .at { width: 28px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .alt { width: 64px; height: 64px; display: flex; align-items: center; justify-content: center; padding: 2px; border: 2px solid transparent; border-radius: 4px; background: var(--panel); }
  .alt img { max-width: 100%; max-height: 100%; object-fit: contain; }
  .alt.was { border-style: dashed; border-color: #555; }
  .alt.on { border: 2px solid var(--queued); background: #2b3a4d; }
  .alt:focus-visible { outline: 2px solid var(--queued); outline-offset: 1px; }
  .gone { font-size: 10px; color: var(--muted); overflow-wrap: anywhere; text-align: center; }
  footer { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  footer input { font: inherit; color: var(--text); background: var(--bg); border: 1px solid var(--line); border-radius: 3px; padding: 2px 6px; width: 240px; }
  .toggle:disabled { opacity: 0.5; cursor: default; }
</style>
