/** Text as kept: with no blank at its end (a caption from Capture One may have one). */
export const trimEnd = (t: string) => t.replace(/\s+$/, "");

/** Words typed in place on a page (`use:editable` on a contenteditable element): kept when
 *  it is left or by Enter (Shift+Enter: a new line), as they were by Esc. */
export function editable(node: HTMLElement, o: { text: string; commit: (t: string) => void; onfocus?: () => void; onblur?: () => void }) {
  let opts = o;
  let before = trimEnd(o.text);
  node.textContent = o.text;
  const focus = () => {
    before = trimEnd(node.textContent ?? "");
    opts.onfocus?.();
  };
  const blur = () => {
    // Focused and left, or only blanks added at the end: nothing changed.
    const t = trimEnd(node.textContent ?? "");
    if (t !== before) opts.commit(t);
    opts.onblur?.();
  };
  const key = (e: KeyboardEvent) => {
    // The field's keys are its own; Ctrl+Z there undoes the typing.
    e.stopPropagation();
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      node.blur();
    } else if (e.key === "Escape") {
      e.preventDefault();
      node.textContent = before;
      node.blur();
    }
  };
  node.addEventListener("focus", focus);
  node.addEventListener("blur", blur);
  node.addEventListener("keydown", key);
  return {
    update(n: typeof o) {
      const was = opts.text;
      opts = n;
      // Words changed elsewhere (Restore from C1, undo) show at once, typed in or not.
      if (n.text !== was || document.activeElement !== node) {
        if (node.textContent !== n.text) node.textContent = n.text;
        if (n.text !== was) before = trimEnd(n.text);
      }
    },
    destroy() {
      node.removeEventListener("focus", focus);
      node.removeEventListener("blur", blur);
      node.removeEventListener("keydown", key);
    },
  };
}
