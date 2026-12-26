<script lang="ts">
  // What to do with the printed paper, as small pictures with a line of words each: print,
  // cut, stack, fold, staple, trim.
  import type { StepId } from "./lib/exportEdition";

  let { steps }: { steps: { id: StepId; text: string }[] } = $props();
</script>

{#snippet sheet(x: number, y: number, w: number, h: number, under = false)}
  <rect {x} {y} width={w} height={h} class="paper" class:under />
{/snippet}

<ol>
  {#each steps as s (s.id)}
    <li>
      <svg viewBox="0 0 120 92" aria-hidden="true">
        {#if s.id === "print"}
          {@render sheet(30, 8, 52, 74, true)}{@render sheet(37, 13, 52, 74)}
        {:else if s.id === "cut"}
          {@render sheet(32, 6, 56, 38)}{@render sheet(32, 48, 56, 38, true)}
          <path d="M18 46H102" class="cut" />
        {:else if s.id === "trim"}
          {@render sheet(30, 8, 60, 76, true)}<rect x="30" y="16" width="52" height="60" class="paper" />
          <path d="M26 16H98M26 76H98M82 4V88" class="cut" />
        {:else if s.id === "stack"}
          {@render sheet(24, 40, 70, 46, true)}{@render sheet(31, 22, 70, 46)}
          <path d="M66 3v13m-5-5 5 6 5-6" class="move" />
        {:else if s.id === "cover"}
          <rect x="24" y="16" width="72" height="54" class="paper heavy" /><path d="M60 16V70" class="fold" />
        {:else if s.id === "wrap"}
          <rect x="18" y="38" width="84" height="48" class="paper heavy" />{@render sheet(25, 22, 70, 46)}
          <path d="M60 3v13m-5-5 5 6 5-6" class="move" />
        {:else if s.id === "fold"}
          <path d="M60 14 14 24V80L60 70Z" class="paper" /><path d="M60 14 106 24V80L60 70Z" class="paper under" />
          <path d="M60 14V70" class="fold" />
        {:else}
          {@render sheet(32, 8, 56, 76)}
          <path d={s.id === "bind" ? "M32 20h8M32 46h8M32 72h8" : "M32 26h8M32 66h8"} class="move" />
        {/if}
      </svg>
      {s.text}
    </li>
  {/each}
</ol>

<style>
  ol { display: grid; grid-template-columns: repeat(auto-fit, minmax(110px, 1fr)); gap: 10px; margin: 8px 0 0; padding: 0; list-style: none; font-size: 12px; }
  svg { display: block; height: 70px; margin-bottom: 4px; }
  .paper { fill: #f4f2ec; stroke: #777; }
  .heavy { fill: #d9b98a; }
  .under { fill: #d5d1c6; }
  .cut, .fold, .move { fill: none; stroke-width: 2; stroke-dasharray: 5 4; }
  .cut { stroke: #d63b3b; }
  .fold { stroke: #1f86d1; }
  .move { stroke: var(--queued); stroke-width: 3; stroke-dasharray: none; }
</style>
