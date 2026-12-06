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
