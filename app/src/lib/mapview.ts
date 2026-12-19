// What the map shows: where a place found by name goes, the area the grid follows, when
// a trip's route is fitted again, and the room zooms and flights leave around the photos.
import type { Area, BBox, Filter, Level } from "./api";

/** A place found by name: its point, and Nominatim's box (west, south, east, north),
 *  rank and kind of place. */
export type Hit = {
  name: string;
  lat: number;
  lon: number;
  box: [number, number, number, number] | null;
  rank?: number;
  type?: string;
};

/** A row of Nominatim's `format=jsonv2` answer, which carries `place_rank` and `addresstype`. */
export type NominatimRow = {
  display_name: string;
  lat: string;
  lon: string;
  boundingbox?: string[];
  place_rank?: number;
  addresstype?: string;
};

export function parseHits(list: NominatimRow[]): Hit[] {
  return list.map((h) => ({
    name: h.display_name,
    lat: +h.lat,
    lon: +h.lon,
    // Nominatim's order is south, north, west, east.
    box: h.boundingbox ? [+h.boundingbox[2], +h.boundingbox[0], +h.boundingbox[3], +h.boundingbox[1]] : null,
    rank: h.place_rank,
    type: h.addresstype,
  }));
}

/** The zoom that suits a kind of place. */
const TYPE_ZOOM: Record<string, number> = {
  continent: 3,
  country: 5,
  state: 7, region: 7, province: 7,
  state_district: 9, county: 9, district: 9,
  city: 10, municipality: 10,
  town: 12, borough: 12,
  village: 13, suburb: 13,
  quarter: 14, hamlet: 14, neighbourhood: 14, city_block: 14,
};
/** By Nominatim's rank, when the kind is not one of those: [highest rank, zoom]. */
const RANK_ZOOM: [number, number][] = [[4, 5], [9, 7], [12, 9], [16, 10], [18, 12], [20, 13], [22, 14], [25, 15]];
/** Roads, buildings and anything finer. */
const FINE_ZOOM = 16;
const MAX_ZOOM = 17;
/** The world is this many pixels wide at zoom 0. */
const TILE = 512;

const mercatorY = (lat: number) => {
  const s = Math.sin((Math.max(-85, Math.min(85, lat)) * Math.PI) / 180);
  return 0.5 - Math.log((1 + s) / (1 - s)) / (4 * Math.PI);
};

/** The zoom for a hit's kind, or rank; null when Nominatim gave neither. */
export function placeZoom(hit: Pick<Hit, "rank" | "type">): number | null {
  if (hit.type && hit.type in TYPE_ZOOM) return TYPE_ZOOM[hit.type];
  if (hit.rank !== undefined) return RANK_ZOOM.find(([rank]) => hit.rank! <= rank)?.[1] ?? FINE_ZOOM;
  return hit.type ? FINE_ZOOM : null;
}

/**
 * Where the map goes for a place found: always its own point. The box sets the zoom only
 * when the point lies well inside it and it doesn't reach across ±180: a place's box covers
 * all of it, far-off islands included (Tokyo's runs to Minamitorishima, France's to the
 * Pacific, Fiji's round the world), so its middle can be far from the place.
 */
export function hitView(hit: Hit, size: { width: number; height: number }, padding = 40): { center: [number, number]; zoom: number } {
  const center: [number, number] = [hit.lon, hit.lat];
  const zoom = boxZoom(hit, size, padding) ?? placeZoom(hit) ?? 14;
  return { center, zoom };
}

function boxZoom(hit: Hit, size: { width: number; height: number }, padding: number): number | null {
  if (!hit.box) return null;
  const [west, south, east, north] = hit.box;
  if (!(east > west) || east - west >= 180 || north < south) return null;
  const inside = (v: number, lo: number, hi: number) => hi === lo ? v === lo : (v - lo) / (hi - lo) >= 0.2 && (v - lo) / (hi - lo) <= 0.8;
  if (!inside(hit.lon, west, east) || !inside(hit.lat, south, north)) return null;
  // Centred on the point, the box must still fit: twice its farther side, each way.
  const dx = (2 * Math.max(hit.lon - west, east - hit.lon)) / 360;
  const y = mercatorY(hit.lat);
  const dy = 2 * Math.max(mercatorY(south) - y, y - mercatorY(north));
  const fit = (px: number, part: number) => (part > 0 ? Math.log2(Math.max(1, px - 2 * padding) / (TILE * part)) : MAX_ZOOM);
  return Math.max(0, Math.min(MAX_ZOOM, fit(size.width, dx), fit(size.height, dy)));
}

/** A longitude in -180..180. */
export const wrapLon = (lon: number) => (lon >= -180 && lon < 180 ? lon : ((((lon + 180) % 360) + 360) % 360) - 180);

/**
 * The area the map shows as one box. Panned round the world, maplibre's edges run past
 * ±180 (west 422, east 578): they are wrapped. A view across ±180 cannot be one box, so it
 * takes every longitude in its latitudes.
 */
export function viewBox(west: number, south: number, east: number, north: number): BBox {
  const lat = { min_lat: Math.max(-90, south), max_lat: Math.min(90, north) };
  const w = wrapLon(west);
  const e = w + (east - west);
  if (east - west >= 360 || e > 180) return { ...lat, min_lon: -180, max_lon: 180 };
  return { ...lat, min_lon: w, max_lon: e };
}

/** The closest zoom a place's position is shown at (as `geo::max_zoom`): further in, its
 *  marker gives way to the streets the photo may not be in. */
export const LEVEL_ZOOM: Record<Level, number> = { Country: 5, State: 8, City: 11, Location: 14 };
/** How close *Show on map* goes to photos with positions of their own. */
export const OWN_ZOOM = 16;

/** Where the map goes to show some photos: a spot, or a box to fit. */
export type Camera = { center: [number, number]; zoom: number } | { bounds: [[number, number], [number, number]]; maxZoom: number };

/**
 * The view that shows all of an area's photos: close for positions of their own, no
 * closer than the least precise place among them, so its marker stays on the map.
 * Null: none of them is anywhere known. An area across the 180th meridian (`min_lon >
 * max_lon`) gets its east edge past 180, as maplibre fits it the short way.
 */
export function focusCamera(area: Area): Camera | null {
  const b = area.bounds;
  if (!b) return null;
  const zoom = area.coarsest ? LEVEL_ZOOM[area.coarsest] : OWN_ZOOM;
  if (b.min_lat === b.max_lat && b.min_lon === b.max_lon) return { center: [b.min_lon, b.min_lat], zoom };
  const east = b.min_lon > b.max_lon ? b.max_lon + 360 : b.max_lon;
  return { bounds: [[b.min_lon, b.min_lat], [east, b.max_lat]], maxZoom: zoom };
}

/**
 * A trip's route read again: only another trip is fitted, played from its end, and stops
 * the playback; the same one (after an edit) keeps the view and the playhead, within its
 * new length.
 */
export function routeStep(shown: string | null, trip: string | null, along: number, length: number): { fresh: boolean; along: number } {
  const end = Math.max(0, length - 1);
  if (trip !== shown) return { fresh: true, along: end };
  return { fresh: false, along: Math.min(Math.max(0, along), end) };
}

/**
 * Whether the grid should take the map's view now: following is on, the Map tab is open,
 * no tile is picked, the grid doesn't show photos the map can't place (no GPS, or only
 * approximate), and it isn't held to an area already.
 */
export function shouldFollow(s: { follow: boolean; mapOn: boolean; tile: boolean; filter: Pick<Filter, "gps" | "approx" | "within"> }): boolean {
  return s.follow && s.mapOn && !s.tile && s.filter.gps !== false && !s.filter.approx && !s.filter.within;
}

/** What covers the map, in px: the find box's bottom edge, from the canvas's top, and the
 *  highest of what lies along the bottom (the note, the tray, the route bar), from its bottom. */
export type Covers = { width: number; height: number; findBottom: number; coverBottom: number };
export type Padding = { top: number; bottom: number; left: number; right: number };

/** A photo stands above its point: card 56, stem 10 and dot 10, less the half dot below the
 *  point, and its count 8 over the card's top (79, see `.pin` in MapPane). */
const PIN_ABOVE = 80;
/** A ≈ card hangs below its point: 4 down, then 56. */
const CARD_BELOW = 60;
/** Half a card, and the count past its right edge. */
const PIN_SIDE = 34;
/** Between a photo and what covers the map. */
const MARGIN = 8;
/** The share of the map's height and width always left to fit photos in. */
const FREE = 0.25;

/**
 * The map's padding: zooms and flights put the photos in what is left, so their pins clear the
 * find box and their cards the tray, the route bar and the note. On a small map it shrinks
 * so a quarter of each side is still free.
 */
export function mapPadding(c: Covers): Padding {
  const top = Math.max(0, c.findBottom) + PIN_ABOVE + MARGIN;
  const bottom = Math.max(0, c.coverBottom) + CARD_BELOW + MARGIN;
  const side = PIN_SIDE + MARGIN;
  const scale = (taken: number, size: number) => Math.min(1, (Math.max(0, size) * (1 - FREE)) / taken);
  const v = scale(top + bottom, c.height);
  const h = scale(2 * side, c.width);
  return { top: Math.floor(top * v), bottom: Math.floor(bottom * v), left: Math.floor(side * h), right: Math.floor(side * h) };
}

/** Below this zoom photos spread over a tile are a circle with their count. */
export const FAR_ZOOM = 5;

/** A circle's diameter in px, following the number of photos in it. */
export const discSize = (count: number) => Math.round(22 + 9 * Math.log10(Math.max(1, count)));

/** How photos are drawn: a circle with their count far out, or at any zoom with thumbnails
 *  turned off (`numbersOnly`); else the photo on a stem. */
export function pinShape(zoom: number, count: number, numbersOnly: boolean): "disc" | "photo" {
  return numbersOnly || (zoom < FAR_ZOOM && count > 1) ? "disc" : "photo";
}

/**
 * The photos a pin moves when dragged: one photo, or a stack all at one spot (`rows`) once
 * zoomed in. Photos spread over a tile move none, as dropping them would heap them on one
 * spot. Far out a circle moves none either, not even of one photo (`numbersOnly`): a slip
 * of the hand there is tens of kilometres, and a circle has no thumbnail to say what moved.
 */
export function pinMoves(c: { count: number; best: number; rows?: number[] | null }, zoom: number, numbersOnly: boolean): number[] {
  if (zoom < FAR_ZOOM) return c.count === 1 && !numbersOnly ? [c.best] : [];
  return c.count === 1 ? [c.best] : (c.rows ?? []);
}

/** How many photos are where: all of them, and those in view. */
export type Counted = { located: number; inView: number };

/**
 * The map's note on the photos it shows: those with a position of their own, and those AI
 * Locate placed, accepted as approximate (`aiShown`: drawn in their own colour; else hidden
 * by Settings, but still told of).
 */
export function positionsText(own: Counted, ai: Counted, aiShown: boolean): string {
  const mine = own.located || !ai.located
    ? `${own.inView.toLocaleString()} of ${own.located.toLocaleString()} photos with a position in view`
    : "No photos here have a position of their own";
  if (!ai.located) return mine;
  const placed = aiShown ? `${ai.inView.toLocaleString()} placed by AI` : `${ai.located.toLocaleString()} placed by AI, not shown (Settings)`;
  return `${mine} · ${placed}`;
}
