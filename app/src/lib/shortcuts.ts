// Every key the app answers to, in one table: the `?` list and the hints in menus are read
// from here. The keys themselves are handled in App.svelte's `onkey` (the Projects tab's in
// ProjectsPane.svelte's `key`, a book's spreads' in BookEditor.svelte's): a key added there goes
// here too, and in the guide's Keyboard
// section (a test checks the two agree).

export type Place = "Photos" | "Viewer" | "Compare" | "Cull" | "Projects" | "History" | "Spreads" | "Strip" | "Anywhere";

export type Shortcut = {
  /** As shown: `Ctrl+K`, `0–5`. Several ways to do it are split by " · ". */
  keys: string;
  what: string;
  where: Place;
};

export const SHORTCUTS: Shortcut[] = [
  { keys: "Arrows · Page Up/Down · Home · End", what: "Move the focus; with Shift, pick a range", where: "Photos" },
  { keys: "Click · Ctrl+click · Shift+click", what: "Focus one; add or remove one; add a range", where: "Photos" },
  { keys: "Ctrl+A", what: "Pick the whole result", where: "Photos" },
  { keys: "Ctrl+I", what: "Invert the pick: the other photos of the result", where: "Photos" },
  { keys: "Ctrl+Shift+A · Esc", what: "Back to the focused photo alone", where: "Photos" },
  { keys: "Enter · double-click", what: "Open the viewer", where: "Photos" },
  { keys: "t · Shift+T", what: "Show the focused photo's shoot; pick it among those shown", where: "Photos" },
  { keys: "v", what: "Show every variant of the focused photo's image", where: "Photos" },
  { keys: "c", what: "Compare the picked photos", where: "Photos" },
  { keys: "b", what: "Choose the best of: of the picked photos when two or more are picked, else of each series or duplicate group among the photos shown", where: "Photos" },
  { keys: "Ctrl+wheel · Ctrl+plus · Ctrl+minus · Ctrl+0", what: "Bigger, smaller, default tiles", where: "Photos" },
  { keys: "0–5", what: "Rating (0 clears)", where: "Anywhere" },
  { keys: "Alt+0–5", what: "Grade in the album shown, C1 Studio's own (0 clears)", where: "Anywhere" },
  { keys: "- · + · *", what: "Red, green, yellow tag", where: "Anywhere" },
  { keys: "h", what: "Hide the picked photos; with hidden photos shown, unhide them", where: "Anywhere" },
  { keys: "Delete", what: "Move to the trash; in an album, take out of it", where: "Anywhere" },
  { keys: "Ctrl+Delete", what: "Move to the trash, in an album too", where: "Anywhere" },
  { keys: "Backspace", what: "In an album, take the picked photos out of it", where: "Photos" },
  { keys: "Ctrl+K", what: "Add keywords (opens the details panel)", where: "Anywhere" },
  { keys: "Ctrl+F", what: "Go to the search box", where: "Photos" },
  { keys: "i", what: "Show or hide the details panel", where: "Anywhere" },
  { keys: "Ctrl+B", what: "Show or hide the sidebar", where: "Anywhere" },
  { keys: "Ctrl+C · Ctrl+Shift+C", what: "Copy… from the focused photo", where: "Anywhere" },
  { keys: "Ctrl+V · Ctrl+Alt+V · Ctrl+Shift+V", what: "Paste (overwrite), merge, Paste… (choose)", where: "Anywhere" },
  { keys: "Ctrl+Shift+S", what: "Copy the focused photo's fields onto the other picked photos", where: "Anywhere" },
  { keys: "Ctrl+Z · Ctrl+Y · Ctrl+Shift+Z", what: "Undo; redo", where: "Anywhere" },
  { keys: "Alt+← · Alt+→", what: "Back to the filter before, forward again", where: "Anywhere" },
  { keys: "? · F1", what: "This list", where: "Anywhere" },
  { keys: "← · →", what: "Previous, next photo", where: "Viewer" },
  { keys: "g · Shift+G", what: "Next, previous guide over the photo (thirds, golden ratio…)", where: "Viewer" },
  { keys: "o", what: "Turn the golden triangles or the spiral", where: "Viewer" },
  { keys: "Esc", what: "Close the viewer, a dialog or a menu", where: "Viewer" },
  { keys: "Wheel · z", what: "Zoom; 1:1 and back", where: "Compare" },
  { keys: "Enter", what: "Keep the active photo (and the ones marked), deal with the rest, go to the next group", where: "Cull" },
  { keys: "k", what: "Mark the active photo to keep it too, or unmark it", where: "Cull" },
  { keys: "↑ · ↓", what: "Previous, next group, leaving this one as it is", where: "Cull" },
  { keys: "← · → · Tab", what: "Previous, next photo of the group", where: "Cull" },
  { keys: "g", what: "Go back to the suggested photo, with the others suggested marked to keep", where: "Cull" },
  { keys: "r · Shift+R", what: "Have the local model look at this group; at every group, in the background", where: "Cull" },
  { keys: "a · Shift+A", what: "Ask AI (Claude or Gemini) which frame of this group to keep; of every group, after saying what it takes", where: "Cull" },
  { keys: "i", what: "Show the whole line of what the suggestion rests on (the AI's answer and its note), or one line again", where: "Cull" },
  { keys: "Click · Ctrl+click · Shift+click", what: "Focus a slot; add or remove one; add a range", where: "Projects" },
  { keys: "Arrows · Home · End", what: "Move the focus between slots; with Shift, pick a range. Comparing versions: between tiles, ↑ ↓ to the other strip", where: "Projects" },
  { keys: "Alt+← · Alt+→", what: "Move the picked slots one place back or on", where: "Projects" },
  { keys: "[ · ]", what: "Show the focused slot's previous, next alternate", where: "Projects" },
  { keys: "s", what: "Stack the picked photo slots into one, as alternates", where: "Projects" },
  { keys: "n", what: "Insert the pool's next unused photo after the focused slot", where: "Projects" },
  { keys: "Shift+Enter", what: "In the pool: add the picked photos as alternates of the focused slot", where: "Projects" },
  { keys: "Ctrl+Enter", what: "In the pool: add the picked photos after the focused slot", where: "Projects" },
  { keys: "Delete · Backspace", what: "Take the picked slots out of the sequence (their photos stay in the pool)", where: "Projects" },
  { keys: "Enter", what: "Open the focused slot's photo in the viewer (in the pool, the focused photo's; comparing versions, the focused tile's); Esc comes back to it", where: "Projects" },
  { keys: "Ctrl+X · Ctrl+V", what: "Cut the picked slots; put them after the focused slot", where: "Projects" },
  { keys: "Ctrl+A", what: "Pick every slot", where: "Projects" },
  { keys: "Ctrl+Z · Ctrl+Y · Ctrl+Shift+Z", what: "Undo; redo, in the version shown", where: "Projects" },
  { keys: "f", what: "Focus: only the story, a book (or two versions compared), without the sidebar, the photo strip and the pool; again to bring them back", where: "Projects" },
  { keys: "Ctrl+wheel · Ctrl+plus · Ctrl+minus · Ctrl+0", what: "Bigger, smaller tiles; tiles that fit the board. Comparing versions, the strips' tiles, a size of their own. Over the pool, fewer or more photos per row (1 to 5); Ctrl+0 back to 3", where: "Projects" },
  { keys: "Ctrl+J", what: "Browse library or hide library tools", where: "Projects" },
  { keys: "Ctrl+Alt+B", what: "Show or hide Project photos", where: "Projects" },
  { keys: "Esc", what: "Out of focus; back to the focused slot alone; close a menu", where: "Projects" },
  { keys: "↑ · ↓ · Home · End", what: "Move between the sessions (and changes shown); the board shows the one reached a moment later", where: "History" },
  { keys: "→ · Enter", what: "Show the session's changes, one by one (on a change: look at it)", where: "History" },
  { keys: "←", what: "Hide the session's changes; on a change, back to its session", where: "History" },
  { keys: "Space", what: "Look at the focused row now, read-only (again: back to now)", where: "History" },
  { keys: "Esc", what: "Back to the version as it is now", where: "History" },
  { keys: "Shift+F10", what: "The row's menu: Preview, Restore to here, Name…, New version from here…", where: "History" },
  { keys: "← · → · Page Up · Page Down · Home · End", what: "Previous, next spread; the first, the last (with a frame picked, ← → move the frame)", where: "Spreads" },
  { keys: "Click · drag", what: "Pick a frame; move it, or resize it by a corner, snapping to the margins, the middle and the other frames", where: "Spreads" },
  { keys: "Tab · Shift+Tab", what: "Pick the spread's next, previous frame (past the last, on to the captions); on a cover, its texts", where: "Spreads" },
  { keys: "Arrows · Shift+arrows", what: "Move the picked frame 1 mm, 5 mm; cropping, move the photo in its frame", where: "Spreads" },
  { keys: "Ctrl+arrows", what: "Resize the picked frame by its lower right corner, 1 mm (with Shift 5 mm)", where: "Spreads" },
  { keys: "Alt+drag · Alt+← · Alt+→", what: "Swap two photos: drop one frame onto another; the picked photo with the one before, after it", where: "Spreads" },
  { keys: "[ · ]", what: "Show the picked photo slot's previous, next alternate, in this book only", where: "Spreads" },
  { keys: "Enter · double-click", what: "Crop the picked photo, or type in a text frame; cropping, keep the crop", where: "Spreads" },
  { keys: "T", what: "Text: click where it goes and type (a double-click on an empty place types right there; Enter: in the middle of the page)", where: "Spreads" },
  { keys: "Wheel · + · -", what: "Cropping: zoom the photo in its frame", where: "Spreads" },
  { keys: "Delete · Backspace", what: "On a chapter's title page: take the chapter page out of this book; on a page of the book's own: delete it", where: "Spreads" },
  { keys: "Ctrl+click · Shift+click", what: "Pick a photo page for a layout, or let go of it; pick the pages from the last one picked to this one, across spreads", where: "Spreads" },
  { keys: "Shift+F10 · Menu", what: "The page menu of the page shown: pages and breaks of the book's own, its layout, picking pages", where: "Spreads" },
  { keys: "Esc", what: "Cancel a drag; cropping, leave the crop as it was; else let go of the picked frame, then of the picked pages; close a menu", where: "Spreads" },
  { keys: "Ctrl+Z · Ctrl+Y · Ctrl+Shift+Z", what: "Undo; redo the last change made in the book's tab (the story's or the book's, the strip's included); with none, in the book's history", where: "Spreads" },
  { keys: "Click · Ctrl+click · Shift+click", what: "Pick a tile, and the spreads show its page; add or remove one; add a range", where: "Strip" },
  { keys: "← · → · Home · End", what: "Move the focus between tiles, in the book's order; with Shift, pick a range", where: "Strip" },
  { keys: "Ctrl+← · Ctrl+→", what: "Move the picked slots one place in Shared Story and following layouts", where: "Strip" },
  { keys: "Ctrl+Shift+← · Ctrl+Shift+→", what: "Move the picked slots one place in this book or exhibition only", where: "Strip" },
  { keys: "drag · Alt+drag", what: "Move tiles or drop on Project photos to remove them. Use the selected drag scope. Alt always affects this layout only", where: "Strip" },
  { keys: "Delete · Backspace", what: "Leave the picked slots out of this book (all left out already: bring them back)", where: "Strip" },
  { keys: "[ · ]", what: "Show the focused slot's previous, next alternate, in the story", where: "Strip" },
  { keys: "Enter · double-click", what: "Open the focused slot's photo in the viewer", where: "Strip" },
  { keys: "Ctrl+A", what: "Pick every tile", where: "Strip" },
];

export const PLACES: Place[] = ["Photos", "Anywhere", "Viewer", "Compare", "Cull", "Projects", "History", "Spreads", "Strip"];

/** What the photo menu's items do, as the table above says it (its start): their key hints
 *  are found by these, and a test checks each still finds one. */
export const MENU_ITEMS = {
  keywords: "Add keywords",
  hide: "Hide the picked photos",
  compare: "Compare the picked photos",
  bestOf: "Choose the best of",
  copy: "Copy… from",
  paste: "Paste (overwrite)",
  takeOut: "Move to the trash; in an album, take out of it",
  trash: "Move to the trash; in an album",
  trashInAlbum: "Move to the trash, in an album too",
} as const;

/** The keys of the shortcut that does `what` (its start), for a menu's hint. */
export function keysFor(what: string): string {
  return SHORTCUTS.find((s) => s.what.startsWith(what))?.keys.split(" · ")[0] ?? "";
}
