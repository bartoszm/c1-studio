// Drag and drop helpers shared by the photo grid and the project storyboard.

/** A small copy of the photo as the drag image, above and right of the cursor, so the
 *  cursor's tip (where a map drop lands) stays in sight. */
export function ghost(transfer: DataTransfer, img: HTMLImageElement) {
  // A thumbnail still loading, or one that failed, keeps the browser's own drag image.
  if (!img.complete || !img.naturalWidth) return;
  const size = 64;
  const scale = size / Math.max(img.naturalWidth || 1, img.naturalHeight || 1);
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round((img.naturalWidth || size) * scale));
  canvas.height = Math.max(1, Math.round((img.naturalHeight || size) * scale));
  try {
    canvas.getContext("2d")?.drawImage(img, 0, 0, canvas.width, canvas.height);
  } catch {
    return;
  }
  // Only drawn while in the document; gone once the browser has its picture.
  canvas.style.cssText = "position:fixed;left:-1000px;top:0;border:2px solid #fff;border-radius:3px";
  document.body.append(canvas);
  transfer.setDragImage(canvas, -14, canvas.height + 14);
  setTimeout(() => canvas.remove());
}

/** The one drop target marked while dragging, by a class on it. Set from `dragover` with
 *  plain DOM calls, so dragging over a list re-renders nothing. */
export function dropMarker() {
  let at: [Element, string] | null = null;
  /** Classes on other elements that go with the mark (neighbours moved aside). */
  let also: [Element, string][] = [];
  return {
    set(el: Element | null, cls = "", ...more: [Element, string][]) {
      if (at && (at[0] !== el || at[1] !== cls)) at[0].classList.remove(at[1]);
      for (const [e, c] of also) if (!more.some(([m, k]) => m === e && k === c)) e.classList.remove(c);
      also = el && cls ? more : [];
      for (const [e, c] of also) e.classList.add(c);
      if (el && cls) {
        el.classList.add(cls);
        at = [el, cls];
      } else at = null;
    },
    get: () => at,
  };
}

/** The words a drag shows beside the pointer for what a drop there would do: one label for
 *  the window, moved with plain DOM calls from `dragover` (the drag image is fixed when the
 *  drag starts). `local`: a change of this book only, drawn apart from the story's. */
export function dropHint() {
  let el: HTMLElement | null = null;
  return {
    show(text: string, x: number, y: number, local: boolean) {
      if (!el) {
        el = document.createElement("div");
        el.className = "drop-hint";
        el.setAttribute("aria-hidden", "true");
        document.body.append(el);
      }
      if (el.textContent !== text) el.textContent = text;
      el.classList.toggle("local", local);
      el.style.transform = `translate(${Math.min(x + 16, innerWidth - 360)}px, ${y > innerHeight - 60 ? y - 40 : y + 18}px)`;
    },
    hide() {
      el?.remove();
      el = null;
    },
  };
}
