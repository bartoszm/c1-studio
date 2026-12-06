<script lang="ts">
  // A question over the window: a confirmation, or a name or a number to type. Enter
  // answers with the main button, Esc or a click outside says no. The look is app.css's
  // `.confirm`.
  import type { Snippet } from "svelte";

  let {
    text,
    note = "",
    value = $bindable(),
    label = "",
    verb,
    danger = false,
    children,
    onok,
    onclose,
  }: {
    text: string;
    note?: string;
    /** Asks for a text when given; `onok` gets it as typed. */
    value?: string;
    /** What the field is, for a screen reader. */
    label?: string;
    verb: string;
    danger?: boolean;
    /** More to choose under the text (a scope). */
    children?: Snippet;
    onok: (value: string) => unknown;
    onclose: () => void;
  } = $props();

  // Read before closing: closed, the props may no longer be there to read, and the answer
  // may ask again.
  function ok() {
    const [v, answer] = [value ?? "", onok];
    onclose();
    answer(v);
  }
  // The field (or the main button) has the focus, and keeps the keys to itself: the tab's
  // shortcuts must not act while asked.
  function key(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === "Escape") {
      e.preventDefault();
      onclose();
    } else if (e.key === "Enter" && (e.target as HTMLElement).tagName !== "BUTTON") {
      e.preventDefault();
      ok();
    }
  }
  const focus = (node: HTMLElement) => {
    node.focus();
    if (node instanceof HTMLInputElement) node.select();
  };
</script>

<div class="menu-shield confirm-shade" role="presentation" onclick={onclose}></div>
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="confirm" role="alertdialog" aria-modal="true" aria-labelledby="ask-text" tabindex="-1" onkeydown={key}>
  <p id="ask-text">{text}</p>
  {#if note}<p class="muted">{note}</p>{/if}
  {#if value !== undefined}
    <input class="tree-search ask-field" aria-label={label || text} bind:value use:focus />
  {/if}
  {@render children?.()}
  <div class="buttons">
    <button onclick={onclose}>Cancel</button>
    {#if value === undefined}
      <button class="primary" class:danger use:focus onclick={ok}>{verb}</button>
    {:else}
      <button class="primary" class:danger onclick={ok}>{verb}</button>
    {/if}
  </div>
</div>

<style>
  .ask-field { display: block; width: 100%; margin: 4px 0 8px; padding: 4px 8px; }
  .danger { background: var(--error) !important; }
</style>
