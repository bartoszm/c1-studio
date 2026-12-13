<script lang="ts">
  // An item of a `Menu` with a menu of its own, beside it: opened by the pointer over it, a
  // click, or → (which goes into it); closed by ← or once the pointer has left both for a
  // moment (so a slanted way into it, over the items between, does not lose it).
  import { onDestroy, tick, type Snippet } from "svelte";
  import { firstItem, fitSub } from "./lib/menu";

  let { label, disabled = false, children }: { label: string; disabled?: boolean; children: Snippet } = $props();

  let open = $state(false);
  let item = $state<HTMLButtonElement>();
  let sub = $state<HTMLElement>();
  let leaving: ReturnType<typeof setTimeout> | undefined;

  function show() {
    clearTimeout(leaving);
    if (!disabled) open = true;
  }
  function left() {
    leaving = setTimeout(() => (open = false), 250);
  }
  onDestroy(() => clearTimeout(leaving));

  async function keys(e: KeyboardEvent) {
    if (e.key === "ArrowRight" && e.target === item && !disabled) {
      e.preventDefault();
      e.stopPropagation();
      show();
      await tick();
      firstItem(sub)?.focus();
    } else if (e.key === "ArrowLeft" && open) {
      e.preventDefault();
      e.stopPropagation();
      open = false;
      item?.focus();
    }
  }
  function beside(node: HTMLElement) {
    if (!item) return;
    const { width, height } = node.getBoundingClientRect();
    const { left, top } = fitSub(item.getBoundingClientRect(), { width, height }, { width: window.innerWidth, height: window.innerHeight });
    node.style.left = `${left}px`;
    node.style.top = `${top}px`;
  }
</script>

<div class="submenu" role="none" onpointerenter={show} onpointerleave={left} onkeydown={keys}>
  <button bind:this={item} role="menuitem" aria-haspopup="menu" aria-expanded={open} {disabled} onclick={show}>{label}<span class="key">▸</span></button>
  {#if open}
    <div class="menu long" role="menu" aria-label={label} bind:this={sub} use:beside>{@render children()}</div>
  {/if}
</div>

<style>
  .submenu { display: grid; }
  button[aria-expanded="true"] { background: var(--hover); }
</style>
