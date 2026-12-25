<!--
  The text bar: the look of the one text picked on a spread, over its kind's (Text styles),
  and the eye that hides it. It stands above the page, beside *Text*, while a text is picked.

  It keeps what you set as you set it: what the book sends back after your own changes is
  not shown again, so a field never jumps under the cursor; a change from elsewhere (Ctrl+Z)
  is. Another text picked starts again from that text.
-->
<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import TextControls from "./TextControls.svelte";
  import type { Look, TextOf, TextOwn, TextStyle } from "./lib/api";
  import { Echoes, UNSET, canon, hidesItself, patched } from "./lib/textStyle";

  let {
    of,
    own,
    look,
    label,
    hidden,
    readOnly,
    onown,
    onhide,
    onhideall,
    used = [],
    under = null,
    hidetitle,
    hidename,
  }: {
    of: TextOf;
    /** Its entry in the book, if it has one. */
    own: TextOwn | null;
    look: Look;
    label: string;
    hidden: boolean;
    readOnly: boolean;
    onown: (own: TextOwn) => void;
    /** For a text that is hidden otherwise than by its own mark (a chapter's title, a story's text). */
    onhide: () => void;
    /** For a caption: no captions in this book at all (Book settings or Text styles bring them back). */
    onhideall?: () => void;
    /** Fonts already in this book. */
    used?: readonly string[];
    /** What *Hide* does, where it is not what it does for `of`. */
    hidetitle?: string;
    /** And what it is called then. */
    hidename?: string;
    /** The box behind it with none of its own (its kind's, or a caption's on a photo). */
    under?: string | null;
  } = $props();

  let style = $state<TextStyle>(structuredClone(untrack(() => $state.snapshot(own?.style ?? {}))));
  let shownOf = untrack(() => canon(of));
  let echoes = new Echoes();
  let controls = $state<TextControls>();
  /** Hidden as last sent, until the book has it (the props lag a round trip behind). */
  let hiddenSent: boolean | null = null;
  const hiddenNow = () => hiddenSent ?? own?.hidden ?? false;
  $effect(() => {
    const key = canon(of);
    const now = (own ? $state.snapshot(own.style) : {}) as TextStyle;
    const nowHidden = own?.hidden ?? false;
    untrack(() => {
      if (hiddenSent === nowHidden) hiddenSent = null;
      if (key !== shownOf) {
        flush();
        hiddenSent = null;
        shownOf = key;
        echoes = new Echoes();
        style = structuredClone(now);
        controls?.forget();
      } else if (echoes.outside(now) && !later) {
        style = structuredClone(now);
        controls?.forget();
      }
    });
  });

  let later = 0;
  let laterOf: TextOf | null = null;
  function out(next: TextStyle, to: TextOf = of) {
    onown({ of: $state.snapshot(to) as TextOf, style: echoes.sent(next), hidden: hiddenNow() });
  }
  function flush() {
    if (!later) return;
    clearTimeout(later);
    later = 0;
    if (laterOf) out($state.snapshot(style) as TextStyle, laterOf);
  }
  function patch(p: Partial<TextStyle>, soon?: boolean) {
    style = patched(style, p);
    clearTimeout(later);
    later = 0;
    if (!soon) return out($state.snapshot(style) as TextStyle);
    laterOf = $state.snapshot(of) as TextOf;
    later = window.setTimeout(() => {
      later = 0;
      out($state.snapshot(style) as TextStyle);
    }, 200);
  }
  onDestroy(flush);

  /** The wheel moves a bar too wide for its window; it has no other way sideways by mouse. */
  function sideways(node: HTMLElement) {
    const on = (e: WheelEvent) => {
      if (e.deltaX || node.scrollWidth <= node.clientWidth) return;
      e.preventDefault();
      node.scrollLeft += e.deltaY;
    };
    node.addEventListener("wheel", on, { passive: false });
    return { destroy: () => node.removeEventListener("wheel", on) };
  }

  const hasOwn = $derived(Object.keys(style).length > 0);
  function hide() {
    if (!hidesItself(of)) return onhide();
    flush();
    hiddenSent = !hidden;
    out($state.snapshot(style) as TextStyle);
  }
</script>

<div class="textbar" use:sideways role="toolbar" aria-label="Text: {label}">
  <span class="muted name">{label}</span>
  {#if hasOwn}<span class="chip own" title="This text has a look of its own, over its kind's (Book settings ▸ Text styles…)">own</span>{/if}
  <TextControls bind:this={controls} {style} {look} {readOnly} {used} {under} compact vertical={of.type !== "caption"} onpatch={patch} />
  <span class="end">
    {#if hasOwn}
      <button class="toggle" disabled={readOnly} title="Its kind's look again (Text styles)" onclick={() => { controls?.forget(); patch(UNSET); }}>As its kind</button>
    {/if}
    <button
      class="toggle eye"
      class:on={hidden}
      aria-pressed={hidden}
      disabled={readOnly}
      title={hidetitle ? hidetitle : of.type === "section" ? "Take this chapter's title page out of this book" : of.type === "slot" ? "Leave this text out of this book (the story keeps it)" : hidden ? "Show it again" : "Hide it: it stays here, faint, and prints nowhere"}
      onclick={hide}>{hidename ?? (hidden ? "Show" : "Hide")}</button>
    {#if of.type === "caption" && onhideall}
      <button class="toggle" disabled={readOnly} title="No captions in this book, and no room kept for them (Text styles ▸ Captions brings them back)" onclick={() => { flush(); onhideall?.(); }}>Hide all captions</button>
    {/if}
  </span>
</div>

<style>
  .textbar { display: flex; align-items: center; gap: 6px 10px; min-width: 0; flex: 0 1 auto; overflow-x: auto; scrollbar-width: none; font-size: 12px; }
  .textbar > :global(*) { flex: none; white-space: nowrap; }
  .textbar > :global(.tc.more) { flex: 0 1 auto; }
  .name { font-weight: 600; }
  .chip.own { font-size: 10px; padding: 0 6px; border-radius: 8px; background: #d9902a33; color: #e8b062; }
  /* Always in sight: what does not fit goes under it, which shows there is more. */
  .end { display: flex; gap: 6px; position: sticky; right: 0; padding-left: 8px; background: var(--bg); box-shadow: -8px 0 8px -6px #000a; }
  .toggle { padding: 2px 9px; font-size: 12px; }
  .toggle.on { color: var(--text); border-color: var(--queued); }
</style>
