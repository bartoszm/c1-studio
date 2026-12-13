// The photo menu (right-click on photos): where it opens, and its album finder.

import type { Collection } from "./api";

type Size = { width: number; height: number };

/** Where a menu of `menu`'s size opens for a click at `at`: there, or moved left or up as
 *  far as it needs to stay `margin` inside the window. A menu taller than the window
 *  starts at the top (it scrolls: see `.photo-menu`). */
export function fitMenu(at: { x: number; y: number }, menu: Size, window: Size, margin = 8): { left: number; top: number } {
  return {
    left: Math.max(margin, Math.min(at.x, window.width - menu.width - margin)),
    top: Math.max(margin, Math.min(at.y, window.height - menu.height - margin)),
  };
}

/** Where the menu of an item opens: beside it on its right, or on its left when only there
 *  is there room; moved up as far as it needs to stay `margin` inside the window. */
export function fitSub(item: { left: number; right: number; top: number }, menu: Size, window: Size, margin = 8): { left: number; top: number } {
  const right = item.right - 2;
  const left = item.left - menu.width + 2;
  const at = right + menu.width + margin <= window.width || left < margin ? right : left;
  // Its first item level with the one it is of (a menu starts with 5 px of edge).
  return fitMenu({ x: at, y: item.top - 5 }, menu, window, margin);
}

const items = (menu: Element): HTMLElement[] =>
  [...menu.querySelectorAll<HTMLElement>("button:not(:disabled)")].filter((b) => b.closest(".menu") === menu);
/** The first item of a menu that can be chosen. */
export const firstItem = (menu: Element | null | undefined): HTMLElement | undefined => (menu ? items(menu)[0] : undefined);

/** ↑ ↓ in a menu with the focus in it: to the item above or below, round the ends. */
export function menuKeys(e: KeyboardEvent): void {
  if ((e.key !== "ArrowDown" && e.key !== "ArrowUp") || e.altKey || e.ctrlKey || e.metaKey) return;
  const on = e.target as HTMLElement;
  const menu = on.tagName === "BUTTON" ? on.closest(".menu") : null;
  if (!menu) return;
  const all = items(menu);
  const at = all.indexOf(on) + (e.key === "ArrowDown" ? 1 : -1);
  all[(at + all.length) % all.length]?.focus();
  e.preventDefault();
  e.stopPropagation();
}

/** The albums (not smart albums, groups or the system's) whose path holds `query`, at
 *  most `max` of them, in the catalog's order. */
export function findAlbums(collections: Collection[], query: string, max = 12): Collection[] {
  const q = query.trim().toLowerCase();
  return collections.filter((c) => c.kind === "Album" && !c.system && c.path.toLowerCase().includes(q)).slice(0, max);
}
