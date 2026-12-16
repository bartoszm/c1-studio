/** What `typingIn` looks at: an element's tag, input type and editability. */
type Target = { tagName?: string; type?: string; isContentEditable?: boolean };

/** Keys typed into a text field belong to the field, not to the shortcuts. */
export function typingIn(e: { target: EventTarget | null }): boolean {
  const t = e.target as Target | null;
  if (!t?.tagName) return false;
  if (t.tagName === "INPUT") return t.type !== "checkbox";
  return t.tagName === "TEXTAREA" || t.tagName === "SELECT" || !!t.isContentEditable;
}

/** The keys a focused control answers itself: Enter or Space presses a button, the arrows
 *  move within a select or a slider. */
const CONTROL_KEYS = new Set(["Enter", " ", "Delete", "Backspace", "ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End"]);

/** Whether a list's shortcuts (the storyboard's, the pool's) leave `e` to the control that
 *  has the focus: a button, a link, a field, a checkbox or a menu item, within the list or
 *  around it. Enter on the button inside a tile presses that button, not the tile's Enter. */
export function leftToControl(e: { key: string; target: EventTarget | null }): boolean {
  if (!CONTROL_KEYS.has(e.key)) return false;
  return !!(e.target as Element | null)?.closest?.("button, a[href], input, select, textarea, [role^=menuitem]");
}

/** Enter or Space on a grid cell (`.cell` in Grid.svelte). A clicked cell keeps DOM focus while
 *  the arrows move the focused photo, so if the browser activated it, the clicked photo would be
 *  picked again: `onkey` in App.svelte prevents that. */
export function activatesCell(e: { key: string; target: EventTarget | null }): boolean {
  if (e.key !== "Enter" && e.key !== " ") return false;
  return !!(e.target as Element | null)?.closest?.(".cell");
}

/** What a key does in the viewer: close it, step by one, show the next (`g`) or the previous
 *  (Shift+G) grid, turn the grid (`o`), or nothing: typed into a field, handled already, or a dialog or menu is
 *  open over it (`blocked`). A held arrow keeps stepping; a held `g` or `o` acts once. */
export function viewerKey(
  e: { key: string; target: EventTarget | null; defaultPrevented: boolean; ctrlKey?: boolean; metaKey?: boolean; altKey?: boolean; shiftKey?: boolean; repeat?: boolean },
  blocked: boolean,
): "close" | 1 | -1 | "grid" | "grid-back" | "turn" | null {
  if (blocked || e.defaultPrevented || typingIn(e)) return null;
  if (e.key === "Escape") return "close";
  if (e.key === "ArrowRight") return 1;
  if (e.key === "ArrowLeft") return -1;
  if (e.ctrlKey || e.metaKey || e.altKey || e.repeat) return null;
  // The letter whatever Caps Lock says; Shift alone steps back.
  const k = e.key.toLowerCase();
  if (k === "g") return e.shiftKey ? "grid-back" : "grid";
  if (k === "o") return "turn";
  return null;
}

/** Whether a key pressed on the Projects tab is the tab's rather than the photo grid's: its
 *  target is inside the tab, or nothing has the focus (the page body, as after the focused
 *  tile went). The grid's own cells and the strip under the sequence stay the grid's. */
export function projectsKey(tab: string, target: EventTarget | null): boolean {
  if (tab !== "projects") return false;
  const t = target as (Element & { closest?: (s: string) => unknown }) | null;
  if (!t || t.tagName === "BODY" || t.tagName === "HTML") return true;
  return !!t.closest?.(".projects");
}

/** Whether Ctrl+Z, Ctrl+Y on the Projects tab belong to the project: anywhere but a grid cell
 *  (the strip under the sequence), so the focus left on a header button or the page body
 *  never reaches the library's undo from this tab. */
export function projectsHistory(tab: string, target: EventTarget | null): boolean {
  if (tab !== "projects") return false;
  const t = target as (Element & { closest?: (s: string) => unknown }) | null;
  return !t?.closest?.(".cell");
}
