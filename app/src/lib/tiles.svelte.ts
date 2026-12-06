// Boards of photo tiles that zoom: the Projects tab's sequence and two versions compared.
// The size kept between visits and the keys and wheel that change it (`tileZoom`), and which
// tiles are big enough to show the preview rather than the thumbnail (`sharpTiles`). Both
// are made while a component is set up: they use its effects.

import { untrack } from "svelte";
import { keepChoice, readKept } from "./stored";
import { TILE_MIN, tileSize, zoomKey, zoomStep } from "./storyboard";

/**
 * A tile size kept under `key` (`fallback` at first), shown within `min`..`max()`, the
 * biggest the board holds now: a kept size bigger than that comes back when the board
 * grows. The slider (`set`), Fit and Ctrl+0 (`fit()`), Ctrl+plus and Ctrl+minus (`byKey`)
 * and Ctrl+wheel (`wheel`) all change it, and keep it.
 */
export function tileZoom(key: string, o: { fallback: number; min?: number; max: () => number; fit: () => number }) {
  const min = o.min ?? TILE_MIN;
  let wanted = $state(Math.max(min, tileSize(readKept(key), o.fallback)));
  const size = $derived(Math.max(min, Math.min(wanted, o.max())));
  function set(px: number) {
    wanted = Math.max(min, Math.min(o.max(), Math.round(px)));
    keepChoice(key, String(wanted));
  }
  const step = (dir: 1 | -1) => set(zoomStep(size, dir, o.max()));
  return {
    get size() {
      return size;
    },
    set,
    /** Ctrl+plus, Ctrl+minus or Ctrl+0: done, and true; false for any other key. */
    byKey(e: KeyboardEvent): boolean {
      const z = zoomKey(e);
      if (z === null) return false;
      if (z === "fit") set(o.fit());
      else step(z);
      return true;
    },
    /** Ctrl+wheel over `el` scales the tiles; for an effect (it returns the cleanup). Not a
     *  passive listener: the page must not zoom. */
    wheel(el: HTMLElement) {
      const turn = (e: WheelEvent) => {
        if (!(e.ctrlKey || e.metaKey) || !e.deltaY) return;
        e.preventDefault();
        untrack(() => step(e.deltaY < 0 ? 1 : -1));
      };
      el.addEventListener("wheel", turn, { passive: false });
      return () => el.removeEventListener("wheel", turn);
    },
  };
}

/** Thumbnails are 450 px wide: a tile wider than this, in device pixels, takes the preview,
 *  as the grid's do. */
export const SHARP_OVER = 560;

/**
 * Which tiles of `board()` (its elements with `data-<key>`) show the preview: while tiles are
 * `size()` px and that is over `SHARP_OVER` device px, those on or near the screen (within
 * half the board's height and width of it), worked out once scrolling (the board's or a strip
 * in it) or resizing has stopped, and when `deps()` change. Each pass replaces the last: a
 * tile that leaves goes back to its thumbnail (the preview stays in the HTTP cache). Smaller
 * tiles read nothing of this.
 */
export function sharpTiles(o: { board: () => HTMLElement | undefined; size: () => number; deps?: () => unknown; key?: string }) {
  const key = o.key ?? "slot";
  let ids = $state.raw<ReadonlySet<string>>(new Set());
  // The window moved to a screen of another density.
  let dpr = $state(devicePixelRatio);
  $effect(() => {
    const q = matchMedia(`(resolution: ${dpr}dppx)`);
    const change = () => (dpr = devicePixelRatio);
    q.addEventListener("change", change);
    return () => q.removeEventListener("change", change);
  });
  const want = $derived(o.size() * dpr > SHARP_OVER);
  /** Bumped when the board, or a strip in it, scrolls or the board changes size. */
  let moved = $state(0);
  $effect(() => {
    const el = o.board();
    if (!el) return;
    const bump = () => moved++;
    const seen = new ResizeObserver(bump);
    seen.observe(el);
    el.addEventListener("scroll", bump, { capture: true, passive: true });
    return () => {
      seen.disconnect();
      el.removeEventListener("scroll", bump, { capture: true });
    };
  });
  $effect(() => {
    if (!want) {
      if (untrack(() => ids.size)) ids = new Set();
      return;
    }
    void moved;
    o.size();
    o.deps?.();
    const el = o.board();
    if (!el) return;
    const wait = setTimeout(() => {
      const r = el.getBoundingClientRect();
      const near = new Set<string>();
      for (const t of el.querySelectorAll<HTMLElement>(`[data-${key}]`)) {
        const b = t.getBoundingClientRect();
        const v = b.bottom > r.top - r.height / 2 && b.top < r.bottom + r.height / 2;
        const h = b.right > r.left - r.width / 2 && b.left < r.right + r.width / 2;
        if (v && h) near.add(t.dataset[key]!);
      }
      const was = untrack(() => ids);
      if (near.size !== was.size || [...near].some((id) => !was.has(id))) ids = near;
    }, 300);
    return () => clearTimeout(wait);
  });
  return {
    /** Whether tiles are big enough for the preview at all. */
    get want() {
      return want;
    },
    /** Whether the tile `id` shows the preview now. */
    has: (id: string) => want && ids.has(id),
  };
}
