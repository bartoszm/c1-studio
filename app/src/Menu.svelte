<script lang="ts">
  // A context menu at a click: a shield over the window that closes it (a click or another
  // right-click outside), and the menu kept inside the window. The items are the children;
  // the look is app.css's `.menu`.
  import type { Snippet } from "svelte";
  import { fitted } from "./lib/fitted";
  import { firstItem, menuKeys } from "./lib/menu";

  let {
    x,
    y,
    onclose,
    title,
    class: extra = "",
    byKey = false,
    children,
  }: { x: number; y: number; onclose: () => void; title?: string; class?: string; /** Opened from the keyboard: its first item takes the focus. */ byKey?: boolean; children: Snippet } = $props();

  let menu = $state<HTMLElement>();
  $effect(() => {
    if (byKey) firstItem(menu)?.focus();
  });
</script>

<div class="menu-shield" role="presentation" onclick={onclose} oncontextmenu={(e) => { e.preventDefault(); onclose(); }}></div>
<!-- svelte-ignore a11y_interactive_supports_focus (its items take the focus) -->
<div class="menu {extra}" role="menu" bind:this={menu} use:fitted={{ x, y }} onkeydown={menuKeys}>
  {#if title}<div class="menu-title">{title}</div>{/if}
  {@render children()}
</div>
