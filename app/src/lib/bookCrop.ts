// A photo cropped in a book frame, as `c1projects::crop` has it: the same numbers here,
// checked against the vectors both sides read (crates/c1projects/crop_vectors.json).
//
// A crop is a zoom (1: the photo just covers the frame; less: it fits inside, more: it
// is enlarged) and the point of the photo at the frame's centre (cx, cy, 0..1 of the photo).
// Frames are given by their shape: width / height, in mm (or in any one unit).

export type Crop = { zoom: number; cx: number; cy: number };
/** Where the photo is drawn, in fractions of its frame: its size, and its top left corner. */
export type Placement = { w: number; h: number; left: number; top: number };
/** The part of the photo shown, as the catalog keeps a crop: offset of its centre from the
 *  photo's (fractions), and its size (fractions of the photo). */
export type Visible = { dx: number; dy: number; width: number; height: number };

/** The most a photo is enlarged in its frame. */
export const MAX_ZOOM = 4;

/** The zoom at which a photo of shape `aspect` fits inside a frame of shape `frame`. */
export const fitZoom = (aspect: number, frame: number) => Math.min(aspect / frame, frame / aspect);

/** The photo's size at zoom 1 in fractions of the frame: one side matches, the other is longer. */
function cover(aspect: number, frame: number): [number, number] {
  return aspect > frame ? [aspect / frame, 1] : [1, frame / aspect];
}

/** A crop centred on the subject (its centre for none), covering the frame. */
export const centred = (subject?: [number, number] | null): Crop => ({
  zoom: 1,
  cx: subject ? subject[0] : 0.5,
  cy: subject ? subject[1] : 0.5,
});

/** Whether a frame can keep it: what the backend accepts. */
export const isValid = (c: Crop) =>
  Number.isFinite(c.zoom) && c.zoom > 0 && c.zoom <= MAX_ZOOM && c.cx >= 0 && c.cx <= 1 && c.cy >= 0 && c.cy <= 1;

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));

/** The crop kept within bounds: zoom from fitting to `MAX_ZOOM`; the centre so the photo
 *  leaves no gap along a side it overfills, and centred along one it does not. */
export function clamped(c: Crop, aspect: number, frame: number): Crop {
  const zoom = clamp(c.zoom, fitZoom(aspect, frame), MAX_ZOOM);
  const [w0, h0] = cover(aspect, frame);
  const along = (size: number, v: number) => (size <= 1 ? 0.5 : clamp(v, 0.5 / size, 1 - 0.5 / size));
  return { zoom, cx: along(w0 * zoom, c.cx), cy: along(h0 * zoom, c.cy) };
}

/** Where the photo is drawn in its frame. */
export function placement(c: Crop, aspect: number, frame: number): Placement {
  const [w0, h0] = cover(aspect, frame);
  const w = w0 * c.zoom;
  const h = h0 * c.zoom;
  return { w, h, left: 0.5 - c.cx * w, top: 0.5 - c.cy * h };
}

/** The part of the photo the frame shows. */
export function visible(c: Crop, aspect: number, frame: number): Visible {
  const p = placement(c, aspect, frame);
  return { dx: c.cx - 0.5, dy: c.cy - 0.5, width: Math.min(1, 1 / p.w), height: Math.min(1, 1 / p.h) };
}

/** How sharp it prints: pixels per inch, for a photo `px` wide in a frame `frameMm` wide. */
export const ppi = (c: Crop, aspect: number, frame: number, px: number, frameMm: number) =>
  px / ((placement(c, aspect, frame).w * frameMm) / 25.4);

/** The crop after dragging the photo by (dx, dy), in fractions of the frame. */
export function panned(c: Crop, aspect: number, frame: number, dx: number, dy: number): Crop {
  const p = placement(c, aspect, frame);
  return clamped({ zoom: c.zoom, cx: c.cx - dx / p.w, cy: c.cy - dy / p.h }, aspect, frame);
}

/** The crop after scaling by `factor` (a corner dragged away from the centre, or towards it). */
export const scaled = (c: Crop, aspect: number, frame: number, factor: number): Crop =>
  clamped({ ...c, zoom: c.zoom * factor }, aspect, frame);
