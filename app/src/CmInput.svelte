<script lang="ts">
  // A length typed in cm, kept in mm: taken when the field is left or on Enter. One it cannot
  // be (no number, or out of `range`) puts back the value there was, and `onbad` is told.
  import { cm, parseCm0 } from "./lib/walls";

  let {
    value,
    range,
    label,
    disabled = false,
    onset,
    onbad,
  }: {
    /** mm. */
    value: number;
    /** mm, both ends in. */
    range: readonly [number, number];
    label: string;
    disabled?: boolean;
    onset: (mm: number) => void;
    onbad?: (why: string) => void;
  } = $props();

  let limits = $derived(`${cm(range[0])} to ${cm(range[1])} cm`);

  function taken(e: Event & { currentTarget: HTMLInputElement }) {
    const mm = parseCm0(e.currentTarget.value);
    const ok = mm != null && mm >= range[0] && mm <= range[1];
    e.currentTarget.value = cm(ok ? mm : value);
    if (!ok) onbad?.(`${label}: ${limits}`);
    else if (mm !== value) onset(mm);
  }
</script>

<input
  value={cm(value)}
  {disabled}
  aria-label="{label}, cm"
  title={limits}
  onchange={taken}
/>

<style>
  input { width: 46px; }
</style>
