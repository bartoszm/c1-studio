<script lang="ts">
  // A context menu at a click: a shield over the window that closes it (a click or another
  // right-click outside), and the menu kept inside the window. The items are the children;
  // the look is app.css's `.menu`.
  import type { Snippet } from "svelte";
  import { fitted } from "./lib/fitted";

  let {
    x,
    y,
    onclose,
    title,
    class: extra = "",
    children,
  }: { x: number; y: number; onclose: () => void; title?: string; class?: string; children: Snippet } = $props();
</script>

<div class="menu-shield" role="presentation" onclick={onclose} oncontextmenu={(e) => { e.preventDefault(); onclose(); }}></div>
<div class="menu {extra}" role="menu" use:fitted={{ x, y }}>
  {#if title}<div class="menu-title">{title}</div>{/if}
  {@render children()}
</div>
