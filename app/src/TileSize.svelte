<script lang="ts">
  // The tile-size slider and its Fit button: the sequence's in the project bar, the
  // comparison's in its head. At the far left (and on Fit) everything fits on screen.
  let { size, min, max, fit, what, onsize }: {
    size: number;
    min: number;
    /** The biggest tile the board holds now. */
    max: number;
    /** The size at which everything fits. */
    fit: number;
    /** What fits: "the whole sequence", "both strips". */
    what: string;
    onsize: (px: number) => void;
  } = $props();
</script>

<label class="size" title="Tile size; at the far left {what} fits on screen">
  <span aria-hidden="true">▫</span>
  <input type="range" {min} {max} step="1" value={Math.max(min, Math.min(max, size))} aria-label="Tile size" oninput={(e) => onsize(+e.currentTarget.value)} />
  <span aria-hidden="true">◻</span>
</label>
<button class="toggle fit" title="Make {what} fit on screen (Ctrl+0)" onclick={() => onsize(fit)}>Fit</button>

<style>
  .size { display: inline-flex; align-items: center; gap: 4px; color: var(--muted); }
  .size input { width: 140px; }
</style>
