<script lang="ts">
  import * as maplibregl from "maplibre-gl";
  import "maplibre-gl/dist/maplibre-gl.css";
  // Vite bundles the worker with what it imports; maplibre's own lookup can't in dev.
  import workerUrl from "maplibre-gl/dist/maplibre-gl-worker.mjs?worker&url";
  import { onMount, tick, untrack } from "svelte";
  import * as api from "./lib/api";
  import { source } from "./lib/source.svelte";
  import type { BBox, Cluster, Filter, PlaceCluster } from "./lib/api";
  import {
    FAR_ZOOM, LEVEL_ZOOM, discSize, hitView, mapPadding, parseHits, pinMoves, pinShape, positionsText, routeStep, viewBox, wrapLon,
    type Camera, type Hit, type NominatimRow,
  } from "./lib/mapview";
  import { movingOf } from "./lib/pins";
  import { pointFor, resolveGeo } from "./lib/placeHints";
  import { parsePlusCode } from "./lib/pluscode";
  import { settings } from "./lib/settings.svelte";
  import UnplacedTray from "./UnplacedTray.svelte";
  import { BASIS, LEVELS, percent, radiusText as km } from "./lib/aiPlace";
  import { keepFlag, readFlag, readJson } from "./lib/stored";
  import {
    circle, circleBounds, guessAim, guessNote as guessText, guessPins, ownPosition, pinPicks, pointTicked, precisePin, type GuessPin,
  } from "./lib/aiGuesses";
  import { logShown } from "./lib/errors.svelte";

  let {
    filter, version, focus, dragRows, pickedRows, tile, trip, center, goTo = null, guess = null, onbox, onview, ontile, onselect, onsetgeo, onerror,
    onplace, onpromote, ondragrows, onneighbours, onunplaced, onaccepted, geoPerAsset = false,
  }: {
    /** What the grid is filtered by; the map shows those of its photos that have a position. */
    filter: Filter;
    /** Bumped when photos were edited: positions may have changed. */
    version: number;
    /** The photo the details panel shows. */
    focus: number | null;
    /** Photos being dragged from the grid, to be dropped on the map. */
    dragRows: number[] | null;
    /** The photos picked in the strip: *Put them here* places them at a searched place. */
    pickedRows: number[];
    /** The tile picked: the grid shows just its photos. */
    tile: BBox | null;
    /** The trip the grid shows: its route can be drawn and played. */
    trip: { name: string } | null;
    /** The photo to centre on (picked in the grid), a new object each time. */
    center: { row: number; lat: number; lon: number } | null;
    /** Where to go to show some photos (*Show on map*), a new object each time. */
    goTo?: Camera | null;
    /** An AI Locate card's guess to check (*Show on map* on the card), a new object each
     *  time: its pin in view with its card open (not reviewed yet), the circle its position
     *  may be off by (reviewed), or, with no position, the place it names. `count`: the
     *  card's photos, picked. */
    guess?: { row: number; place: api.PlaceGuess | null; status: api.SuggestionStatus; count: number } | null;
    /** Shift+drag picked an area: the grid shows just its photos. */
    onbox: (bounds: BBox) => void;
    /** A tile clicked (its photos' bounds, and the photo when it is one), or let go (null). */
    ontile: (bounds: BBox | null, row: number | null) => void;
    /** What the map shows now (null: not known yet); the grid can follow it. */
    onview: (bounds: BBox) => void;
    /** A photo clicked: picked in the grid too. */
    onselect: (row: number) => void;
    /** Photos moved to a place: dragged markers, or photos dropped from the grid. */
    /** Photos placed; `from` is the tile they were moved from, when a pin was dragged. */
    onsetgeo: (rows: number[], lat: number, lon: number, from?: BBox) => void;
    onerror: (text: string) => void;
    /** Show the photos at a place (a `place_tree` path) in the grid. */
    onplace: (path: string) => void;
    /** Give the photos at a place (of those with no position) the place's position. */
    onpromote: (paths: string[]) => void;
    /** Photos dragged from the tray of photos not on the map (null: let go). */
    ondragrows: (rows: number[] | null) => void;
    /** Open placing from neighbours in time. */
    onneighbours: () => void;
    /** Show the photos with no position, with a place (true) or without, in the grid. */
    onunplaced: (placed: boolean) => void;
    /** A position belongs to the image, so its variants move with it (Capture One). */
    geoPerAsset?: boolean;
    /** An AI guess was accepted from the map: the ops that undo it. */
    onaccepted: (undo: [number, api.Op][]) => void | Promise<void>;
  } = $props();

  // OpenFreeMap: free vector tiles, no key. Painted light, turned dark by a CSS filter
  // on the canvas (markers are not on it).
  const STYLE = "https://tiles.openfreemap.org/styles/positron";
  /** Without online services: a plain ground with a line every 10°, made here. */
  const OFFLINE: maplibregl.StyleSpecification = {
    version: 8,
    sources: { graticule: { type: "geojson", data: graticule(10) } },
    layers: [
      { id: "ground", type: "background", paint: { "background-color": "#e9e7e1" } },
      { id: "graticule", type: "line", source: "graticule", paint: { "line-color": "#c9c5bb", "line-width": 1 } },
    ],
  };
  function graticule(step: number): maplibregl.GeoJSONSourceSpecification["data"] {
    const lines: [number, number][][] = [];
    for (let lon = -180; lon <= 180; lon += step) lines.push([[lon, -85], [lon, 0], [lon, 85]]);
    for (let lat = -80; lat <= 80; lat += step) lines.push([[-180, lat], [0, lat], [180, lat]]);
    return { type: "Feature", properties: {}, geometry: { type: "MultiLineString", coordinates: lines } };
  }
  const START = "map-view";
  maplibregl.setWorkerUrl(workerUrl);

  let box: HTMLDivElement;
  let map: maplibregl.Map | undefined;
  let failed = $state<string | null>(null);
  logShown("Map", () => failed);
  let located = $state(0);
  let inView = $state(0);
  /** Photos given a position by AI Locate, accepted as approximate: drawn apart (Settings). */
  let aiPlaced = $state({ located: 0, inView: 0 });
  /** The note's count of photos on the map, AI-placed ones told of even when hidden. */
  let positions = $derived(positionsText({ located, inView }, aiPlaced, settings.aiPositions === "colour"));
  /** Photos placed only by their place's name: how many, in view, and hidden by the zoom. */
  let approx = $state({ located: 0, inView: 0, hidden: 0, placeOnly: 0, unresolved: 0, unplaced: 0 });
  const markers = new Map<string, { marker: maplibregl.Marker; el: HTMLElement }>();
  const approxMarkers = new Map<string, { marker: maplibregl.Marker; el: HTMLElement }>();
  /** The diameter of the dot a photo's pin stands on (matches `.pin .dot`). */
  const DOT = 10;
  let asked = 0;
  /** Thumbnails are off: every photo, place, guess and the route's head is a circle or a
   *  dot, at any zoom. */
  const numbersKept = readFlag("map-numbers");
  let numbersOnly = $state(numbersKept);
  let numbersDrawn = numbersKept;
  $effect(() => {
    keepFlag("map-numbers", numbersOnly);
    if (numbersOnly === numbersDrawn) return;
    numbersDrawn = numbersOnly;
    untrack(() => {
      refresh();
      drawAi();
      head?.remove();
      head = undefined;
      drawRoute();
    });
  });

  // What covers the map, measured: zooms and flights keep the photos clear of it. Where each
  // sits is as in the styles below: the find box 8px from the top, the note 8px, the tray
  // 32px and the route bar 30px from the bottom.
  let width = $state(0);
  let height = $state(0);
  let find: HTMLFormElement;
  let findHeight = $state(0);
  let trayHeight = $state(0);
  let routeHeight = $state(0);
  let noteHeight = $state(0);
  let padding = $derived(
    mapPadding({
      width,
      height,
      findBottom: 8 + findHeight,
      // The tray shows without a trip, the route bar with one.
      coverBottom: Math.max(8 + noteHeight, trip ? 30 + routeHeight : 32 + trayHeight),
    }),
  );

  /** The filter without the area: moving the map must not refetch what it shows by itself. */
  let key = $derived(JSON.stringify({ ...filter, within: undefined }));

  function remembered(): { center: [number, number]; zoom: number } {
    const v = readJson<{ center?: [number, number]; zoom?: number } | null>(START, null);
    // Stored unwrapped before (a centre of 499.77 after panning round the world).
    if (Array.isArray(v?.center) && typeof v.zoom === "number") return { center: [wrapLon(v.center[0]), v.center[1]], zoom: v.zoom };
    // Starts over the world instead.
    return { center: [15, 30], zoom: 1.5 };
  }

  function view(): { bounds: BBox; zoom: number } {
    const b = map!.getBounds();
    return { bounds: viewBox(b.getWest(), b.getSouth(), b.getEast(), b.getNorth()), zoom: map!.getZoom() };
  }

  async function refresh() {
    if (!map) return;
    const mine = ++asked;
    const v = view();
    try {
      const r = await api.map(untrack(() => $state.snapshot(filter)), v);
      if (mine !== asked) return;
      located = r.located;
      inView = r.in_view;
      approx = {
        located: r.approx_located,
        inView: r.approx_in_view,
        hidden: r.approx_hidden,
        placeOnly: r.place_only,
        unresolved: r.unresolved,
        unplaced: r.unplaced,
      };
      aiPlaced = { located: r.ai_located, inView: r.ai_in_view };
      draw(r.clusters, v.zoom, settings.aiPositions === "colour" ? r.ai : []);
      drawApprox(settings.approxPlaces ? r.approx : [], v.zoom);
      // Places known only coarsely (a city, for a street in it) are worth asking too.
      if (r.place_only > 0) lookUp();
    } catch (e) {
      if (mine === asked) onerror(String(e));
    }
  }

  // Places the gazetteer does not know well enough: looked up online, a few at a time
  // (Nominatim takes one request a second), once per filter. Requests failing one after
  // another (offline, blocked) stop the round; the next is tried after a pause.
  let lookedUp = "";
  let lookUpRunning = false;
  let retryAt = 0;
  const FAILS_IN_A_ROW = 3;
  const RETRY_MS = 5 * 60_000;
  /** Places still to look up, for the note. */
  let lookingUp = $state(0);
  async function lookUp() {
    const k = key;
    if (lookUpRunning || lookedUp === k || Date.now() < retryAt || !settings.onlineMap || !settings.approxPlaces) return;
    lookedUp = k;
    lookUpRunning = true;
    let done = false;
    try {
      const list = await api.unresolvedPlaces(untrack(() => ({ ...$state.snapshot(filter), within: undefined })));
      lookingUp = list.length;
      let batch: { path: string; found: api.Approx | null }[] = [];
      let fails = 0;
      for (const u of list) {
        if (k !== key || !settings.onlineMap || !map) break;
        const found = await pointFor(u.place, u.have);
        lookingUp--;
        // A failed request is asked again another time.
        if (found === undefined) {
          if (++fails >= FAILS_IN_A_ROW) {
            retryAt = Date.now() + RETRY_MS;
            break;
          }
          continue;
        }
        fails = 0;
        batch.push({ path: u.path, found });
        if (batch.length >= 5) {
          await api.setPlacePoints(batch);
          batch = [];
          refresh();
        }
      }
      if (batch.length) {
        await api.setPlacePoints(batch);
        refresh();
      }
      done = k === key && retryAt <= Date.now();
    } catch (e) {
      retryAt = Date.now() + RETRY_MS;
      onerror(String(e));
    } finally {
      lookingUp = 0;
      lookUpRunning = false;
      // Not finished for this filter (failed, or the filter changed meanwhile): the next
      // refresh asks again; a changed filter is asked at once.
      if (!done) lookedUp = "";
      if (k !== key) lookUp();
    }
  }

  const LEVEL_WORD: Record<api.Level, string> = { Country: "country", State: "region", City: "city", Location: "place" };
  /** `Poland|Malopolska|Kraków` → `Kraków, Malopolska, Poland`. */
  function placeLabel(path: string | null): string {
    return (path ?? "").split("|").filter((l) => l && l !== "—").reverse().join(", ");
  }
  const short = (n: number) => (n > 999 ? `${Math.round(n / 100) / 10}k` : String(n));

  /** Photos placed by name: hollow, dashed and marked ≈, never draggable. */
  function drawApprox(list: PlaceCluster[], zoom: number) {
    const bucket = numbersOnly || zoom < FAR_ZOOM ? "far" : "near";
    const seen = new Set<string>();
    for (const c of list) {
      const id = `${bucket}:${c.best}:${c.count}:${c.level}:${c.place ?? ""}:${c.lat.toFixed(5)}:${c.lon.toFixed(5)}`;
      seen.add(id);
      if (approxMarkers.has(id)) continue;
      const el = document.createElement("div");
      el.className = "pin approx";
      if (bucket === "far") {
        el.classList.add("disc");
        el.style.width = el.style.height = `${discSize(c.count)}px`;
        el.textContent = `≈${short(c.count)}`;
      } else {
        const card = document.createElement("div");
        card.className = "card";
        const img = document.createElement("img");
        img.src = api.thumbUrl(c.best);
        img.draggable = false;
        img.alt = "";
        const n = document.createElement("span");
        n.textContent = `≈${short(c.count)}`;
        card.append(img, n);
        el.append(card);
      }
      const atOne = !!c.place && !!c.paths?.length;
      el.title = atOne
        ? `≈ ${placeLabel(c.place)}${c.places > 1 ? ` (${c.places} places)` : ""}: ${c.count.toLocaleString()} photo${c.count === 1 ? "" : "s"} placed by name, shown at their ${LEVEL_WORD[c.level]} · click for more`
        : `≈ ${c.places} places, ${c.count.toLocaleString()} photos placed by name · click to zoom in`;
      // A card hangs below its point, so photos with GPS standing on theirs above stay in sight.
      const marker = new maplibregl.Marker({ element: el, anchor: bucket === "far" ? "center" : "top", offset: [0, bucket === "far" ? 0 : 4] })
        .setLngLat([c.lon, c.lat])
        .addTo(map!);
      el.addEventListener("click", (e) => {
        e.stopPropagation();
        if (atOne) {
          const p = map!.project([c.lon, c.lat]);
          popup = { cluster: c, x: p.x, y: p.y, confirm: false };
        } else {
          const { min_lat, max_lat, min_lon, max_lon } = c.bounds;
          map!.fitBounds([[min_lon, min_lat], [max_lon, max_lat]], { maxZoom: 11, padding, absolutePadding: true });
        }
      });
      el.addEventListener("dblclick", (e) => e.stopPropagation());
      approxMarkers.set(id, { marker, el });
    }
    for (const [id, m] of approxMarkers) {
      if (!seen.has(id)) {
        m.marker.remove();
        approxMarkers.delete(id);
      }
    }
  }

  /** A place's marker clicked: what can be done with its photos. */
  let popup = $state<{ cluster: PlaceCluster; x: number; y: number; confirm: boolean } | null>(null);
  function zoomToPlace(c: PlaceCluster) {
    popup = null;
    const next = LEVEL_ZOOM[c.level];
    map?.easeTo({ center: [c.lon, c.lat], zoom: Math.max(map.getZoom(), next), padding });
  }

  function moved(e?: maplibregl.MapMovementEvent & { padded?: boolean }) {
    // Only the padding changed: the map shows what it showed.
    if (e?.padded) return;
    // Panned round the world: back to the same place within -180..180, without a move to
    // see. The jump ends in another `moveend`, which does the rest.
    // (Not `LngLat.wrap()`: it changes the last digits of a longitude already in range.)
    const at = map!.getCenter();
    if (at.lng < -180 || at.lng > 180) {
      map!.jumpTo({ center: [wrapLon(at.lng), at.lat] });
      return;
    }
    try {
      // The middle of the whole canvas, not of the padded part: what is left free changes
      // with the tray and the find box, so the view comes back where it was.
      const c = map!.unproject([box.clientWidth / 2, box.clientHeight / 2]);
      localStorage.setItem(START, JSON.stringify({ center: [c.lng, c.lat], zoom: map!.getZoom() }));
    } catch {
      // Not remembered, that's all.
    }
    onview(view().bounds);
    refresh();
  }

  function zoomTo(c: Cluster) {
    const { min_lat, max_lat, min_lon, max_lon } = c.bounds;
    if (min_lat === max_lat && min_lon === max_lon) {
      map!.easeTo({ center: [c.lon, c.lat], zoom: Math.min(19, map!.getZoom() + 3), padding });
    } else {
      map!.fitBounds([[min_lon, min_lat], [max_lon, max_lat]], { maxZoom: 18, padding, absolutePadding: true });
    }
  }

  function pinFor(c: Cluster, zoom: number): HTMLElement {
    const el = document.createElement("div");
    el.className = "pin";
    if (pinShape(zoom, c.count, numbersOnly) === "disc") {
      // Far out, or thumbnails off: a disc, its size following the number of photos.
      el.classList.add("disc");
      el.style.width = el.style.height = `${discSize(c.count)}px`;
      el.textContent = short(c.count);
      return el;
    }
    // Near: the photo on a stem, the dot at its foot being exactly where it is.
    return stemPin(c.best, c.count > 1 ? short(c.count) : null, el);
  }

  /** A photo's thumbnail on a stem, `label` in its corner, the dot at its foot being the
   *  point: a pin of photos with GPS, and of AI guesses. Built into `el` if given. */
  function stemPin(row: number, label: string | null, el = document.createElement("div")): HTMLElement {
    el.classList.add("pin");
    const card = document.createElement("div");
    card.className = "card";
    const img = document.createElement("img");
    img.src = api.thumbUrl(row);
    img.draggable = false;
    img.alt = "";
    card.append(img);
    if (label) {
      const n = document.createElement("span");
      n.textContent = label;
      card.append(n);
    }
    const stem = document.createElement("div");
    stem.className = "stem";
    const dot = document.createElement("div");
    dot.className = "dot";
    el.append(card, stem, dot);
    return el;
  }

  /** The photos with a position, and those AI Locate gave one (`ai`, accepted as
   *  approximate): drawn the same way, the AI's in their own colour. */
  function draw(clusters: Cluster[], zoom: number, ai: Cluster[] = []) {
    const bucket = numbersOnly ? (zoom < FAR_ZOOM ? "num-far" : "num") : zoom < FAR_ZOOM ? "far" : "near";
    const seen = new Set<string>();
    const all = [...clusters.map((c) => [c, false] as const), ...ai.map((c) => [c, true] as const)];
    for (const [c, byAi] of all) {
      const id = `${byAi ? "ai:" : ""}${bucket}:${c.best}:${c.count}:${c.lat.toFixed(6)}:${c.lon.toFixed(6)}`;
      seen.add(id);
      if (markers.has(id)) continue;
      const el = pinFor(c, zoom);
      if (byAi) el.classList.add("ai-placed");
      const single = c.count === 1;
      // A disc sits on its place; a photo stands on it, its dot (DOT px) on the spot.
      const pinned = !el.classList.contains("disc");
      // One photo, or a stack of them all at one spot, moves by its pin; photos spread
      // over a tile do not, as dropping them would heap them on one spot.
      const moves = pinMoves(c, zoom, numbersOnly);
      el.title = (single
        ? moves.length
          ? `Drag to move; the ${pinned ? "dot" : "circle's centre"} is where it goes`
          : "1 photo · zoom in to move it"
        : moves.length
          ? `${c.count.toLocaleString()} photos at one spot · drag to move them together, or pick some of them below to move just those`
          : `${c.count.toLocaleString()} photos`) + (byAi ? " · placed by AI Locate, about here (≈)" : "");
      el.dataset.row = String(c.best);
      el.dataset.count = String(c.count);
      el.dataset.bounds = JSON.stringify(c.bounds);
      const marker = new maplibregl.Marker({
        element: el,
        draggable: moves.length > 0,
        anchor: pinned ? "bottom" : "center",
        offset: pinned ? [0, DOT / 2] : [0, 0],
      })
        .setLngLat([c.lon, c.lat])
        .addTo(map!);
      // A click picks the photo, or the tile of several (or lets it go); a double click
      // picks the tile and zooms in to it.
      let dragged = false;
      el.addEventListener("click", (e) => {
        e.stopPropagation();
        if (dragged) return;
        if (e.detail > 1) return;
        // The picked tile itself lets go; one of its photos, zoomed in, is picked instead.
        if (tile && sameBox(tile, c.bounds)) ontile(null, null);
        else if (single) onselect(c.best);
        else ontile(c.bounds, null);
      });
      el.addEventListener("dblclick", (e) => {
        e.stopPropagation();
        ontile(c.bounds, single ? c.best : null);
        if (!single) zoomTo(c);
      });
      if (moves.length) {
        marker.on("dragstart", () => {
          dragged = true;
          el.classList.add("moving");
        });
        marker.on("dragend", () => {
          el.classList.remove("moving");
          // The click that ends a drag comes after this; it is not a click on the tile.
          setTimeout(() => (dragged = false));
          const at = marker.getLngLat();
          // Some of the stack picked in the grid: they go, the rest stay (and so does
          // the picked tile).
          const some = movingOf(moves, pickedRows);
          onsetgeo(some, at.lat, ((at.lng + 540) % 360) - 180, some === moves ? c.bounds : undefined);
        });
      }
      markers.set(id, { marker, el });
    }
    for (const [id, m] of markers) {
      if (!seen.has(id)) {
        m.marker.remove();
        markers.delete(id);
      }
    }
    mark();
  }

  function sameBox(a: BBox, b: BBox): boolean {
    return a.min_lat === b.min_lat && a.max_lat === b.max_lat && a.min_lon === b.min_lon && a.max_lon === b.max_lon;
  }

  /** `outer` holds all of `inner`. */
  function covers(outer: BBox, inner: BBox): boolean {
    return inner.min_lat >= outer.min_lat && inner.max_lat <= outer.max_lat && inner.min_lon >= outer.min_lon && inner.max_lon <= outer.max_lon;
  }

  function mark() {
    for (const { el } of markers.values()) {
      el.classList.toggle("focus", focus !== null && el.dataset.row === String(focus) && el.dataset.count === "1");
      // Zoomed in, the picked tile's photos stand in several tiles, zoomed out in a bigger
      // one: all of them show it. (Not by their average place, which rounding can put a
      // hair outside the bounds of photos all at one spot.)
      const b = JSON.parse(el.dataset.bounds ?? "null") as BBox | null;
      el.classList.toggle("chosen", !!tile && !!b && (covers(tile, b) || covers(b, tile)));
    }
  }

  onMount(() => {
    const start = remembered();
    try {
      map = new maplibregl.Map({
        container: box,
        style: settings.onlineMap ? STYLE : OFFLINE,
        center: start.center,
        zoom: start.zoom,
        maxZoom: 19,
        attributionControl: { compact: true },
        dragRotate: false,
        pitchWithRotate: false,
        touchPitch: false,
      });
    } catch (e) {
      failed = String(e);
      return;
    }
    map.touchZoomRotate.disableRotation();
    map.boxZoom.disable();
    box.addEventListener("mousedown", startBox, true);
    map.addControl(new maplibregl.NavigationControl({ showCompass: false }), "top-right");
    map.on("moveend", moved);
    map.on("movestart", (e) => {
      popup = null;
      // Moved by the user: the pin's card goes (a pin moved stays moved), and a guess still
      // on its way to the map (*Show on map*) goes too. Moved by itself, the card follows.
      if (e.originalEvent) {
        aiPopup = null;
        guessAsked++;
      }
    });
    map.on("move", followPin);
    // The remembered centre is the canvas's: it stays where it is as the padding is set.
    pad();
    // A click on the map itself lets the picked tile go (Shift+drag draws an area instead).
    map.on("click", (e) => {
      popup = null;
      aiPopup = null;
      if (!e.originalEvent.shiftKey && untrack(() => tile)) ontile(null, null);
    });
    map.on("error", (e: unknown) => {
      // A tile or the style failing is the usual sign of no network.
      const text = String((e as { error?: Error }).error?.message ?? e);
      if (/Failed to fetch|NetworkError|style/i.test(text)) failed = "The map's tiles could not be loaded (needs a network).";
    });
    map.once("load", () => { failed = null; moved(); drawRoute(); drawAi(); loaded = true; });
    return () => {
      // Answers still on the way are for a map that is gone: they draw nothing.
      asked++;
      routeAsked++;
      box.removeEventListener("mousedown", startBox, true);
      stop();
      head = undefined;
      map?.remove();
      map = undefined;
      markers.clear();
      approxMarkers.clear();
      aiMarkers.clear();
    };
  });

  // Online services turned on or off in Settings: the ground changes, the pins stay.
  let online = settings.onlineMap;
  $effect(() => {
    if (settings.onlineMap === online) return;
    online = settings.onlineMap;
    failed = null;
    hits = [];
    searched = false;
    chosen = null;
    map?.setStyle(online ? STYLE : OFFLINE);
    // A new style drops the route's and the guesses' layers: draw them again once it is in.
    map?.once("idle", () => {
      drawRoute();
      drawAi();
    });
  });

  // The filter or an edit changed, or places by name were turned on or off: draw again.
  $effect(() => {
    void key;
    void version;
    void settings.approxPlaces;
    void settings.aiPositions;
    popup = null;
    untrack(refresh);
  });

  // ---- AI Locate's guesses -------------------------------------------------------------
  /** The guesses not yet reviewed are shown: pins with the circle they may be off by. */
  let showAi = $state(readFlag("map-ai"));
  $effect(() => keepFlag("map-ai", showAi));
  let aiPins = $state.raw<GuessPin[]>([]);
  /** Settings > AI's ticks, as fractions: what a pin's Accept takes. */
  let aiTicks = { place: 0.8, precise: 0.9 };
  /** The pins drawn, by their card's row, with what they were drawn from: one unchanged stays. */
  const aiMarkers = new Map<number, { marker: maplibregl.Marker; key: string; pin: { current: GuessPin } }>();
  /** A pin is being dragged, or was just let go. */
  let dragging = false;
  /** The pins were to be drawn again while one was dragged: they are, once it is let go. */
  let redrawLater = false;
  /** Pins moved by the user, by their card's row: where to, until accepted, rejected or put back. */
  const movedPins = new Map<number, [number, number]>();
  /** A pin clicked or dragged: its card, where the pin stands (`ll`, lon and lat) and so
   *  the card on screen, where it is moved to by the user, the position taken, and as precise. */
  let aiPopup = $state<{
    pin: GuessPin; ll: [number, number]; x: number; y: number; at: [number, number] | null; point: boolean; precise: boolean;
  } | null>(null);
  let aiWorking = $state(false);
  let aiAsked = 0;
  /** How a load of the pins ended: "set" (`aiPins` are what is stored now), "stale" (a
   *  later load is the one kept) or "failed" (told through `onerror`). */
  type AiLoad = "set" | "stale" | "failed";
  /** The latest load: what to wait for when one waited for turned out stale. */
  let aiLoad: Promise<AiLoad> = Promise.resolve("set");
  function loadAi(): Promise<AiLoad> {
    aiLoad = loadAiNow(++aiAsked);
    return aiLoad;
  }
  async function loadAiNow(mine: number): Promise<AiLoad> {
    if (!showAi) {
      aiPins = [];
      drawAi();
      return "set";
    }
    try {
      const [rows, t] = await Promise.all([api.suggestions("Proposed", "locate"), api.aiThresholds()]);
      if (mine !== aiAsked) return "stale";
      aiTicks = { place: t.place_tick / 100, precise: t.precise / 100 };
      aiPins = guessPins(rows);
      // A pin no longer shown is no longer moved.
      const shown = new Set(aiPins.map((p) => p.lead.row));
      for (const row of [...movedPins.keys()]) if (!shown.has(row)) movedPins.delete(row);
      drawAi();
      return "set";
    } catch (e) {
      if (mine !== aiAsked) return "stale";
      onerror(String(e));
      return "failed";
    }
  }
  /** The pins as stored now: a load waited for that a later one overtook waits for that one. */
  async function freshAi(): Promise<AiLoad> {
    let r = await loadAi();
    while (r === "stale") r = await aiLoad;
    return r;
  }
  $effect(() => {
    void version;
    void showAi;
    aiPopup = null;
    untrack(loadAi);
  });
  /** The circles' layers are there; like the route's, drawn again once the style takes them. */
  const ensureAiLayers = () =>
    layersReady(
      [["ai-circles", { type: "geojson", data: { type: "FeatureCollection", features: [] } }]],
      [
        { id: "ai-fill", type: "fill", source: "ai-circles", paint: { "fill-color": AI_COLOR, "fill-opacity": ["*", 0.12, ["get", "p"]] } },
        { id: "ai-line", type: "line", source: "ai-circles", paint: { "line-color": AI_COLOR, "line-width": 1.5, "line-dasharray": [3, 2] } },
      ],
      drawAi,
    );
  function drawAi() {
    if (!map) return;
    // Not under a pin being dragged: once it is let go.
    if (dragging) {
      redrawLater = true;
      return;
    }
    if (!ensureAiLayers()) {
      for (const m of aiMarkers.values()) m.marker.remove();
      aiMarkers.clear();
      return;
    }
    (map.getSource("ai-circles") as maplibregl.GeoJSONSource).setData({
      type: "FeatureCollection",
      features: aiPins.map((pin) => ({
        type: "Feature" as const,
        properties: { p: pin.p },
        geometry: { type: "Polygon" as const, coordinates: [circle(pin.lat, pin.lon, pin.radius_km)] },
      })),
    });
    // A pin drawn from the same guess stays as it is (its thumbnail too); its handlers read
    // the pin through `current`, kept up to date.
    const shown = new Set<number>();
    for (const pin of aiPins) {
      const count = pin.members.length + 1;
      const locked = ownPosition(pin.lead);
      const key = `${pin.lat}:${pin.lon}:${pin.p}:${pin.radius_km}:${count}:${locked}:${numbersOnly}`;
      shown.add(pin.lead.row);
      const had = aiMarkers.get(pin.lead.row);
      if (had?.key === key) {
        had.pin.current = pin;
        continue;
      }
      had?.marker.remove();
      let el: HTMLElement;
      if (numbersOnly) {
        // Thumbnails off: a circle on the point, with the scene's count or how sure the guess is.
        el = document.createElement("div");
        el.className = "pin disc";
        el.style.width = el.style.height = "34px";
        el.textContent = count > 1 ? String(count) : percent(pin.p);
      } else {
        el = stemPin(pin.lead.row, count > 1 ? `AI ${count}` : `AI ${percent(pin.p)}`);
      }
      el.classList.add("ai");
      el.title = `AI: ${guessLabel(pin)} · ${percent(pin.p)}, within ${km(pin.radius_km)} · click to review, drag to move`;
      const at = movedPins.get(pin.lead.row) ?? null;
      const marker = new maplibregl.Marker({ element: el, anchor: numbersOnly ? "center" : "bottom", draggable: !locked })
        .setLngLat(at ? [at[1], at[0]] : [pin.lon, pin.lat])
        .addTo(map);
      const ref = { current: pin };
      const open = () => openPin(ref.current);
      el.addEventListener("click", (e) => {
        e.stopPropagation();
        // The click that ends a drag is not one: the card the drag opened stays.
        if (dragging) {
          dragging = false;
          return;
        }
        open();
      });
      el.addEventListener("dblclick", (e) => e.stopPropagation());
      marker.on("dragstart", () => (dragging = true));
      marker.on("dragend", () => {
        // The click that follows the drop comes at once, if at all.
        setTimeout(() => (dragging = false), 300);
        const ll = marker.getLngLat().wrap();
        movedPins.set(ref.current.lead.row, [ll.lat, ll.lng]);
        open();
        if (redrawLater) {
          redrawLater = false;
          setTimeout(drawAi, 350);
        }
      });
      aiMarkers.set(pin.lead.row, { marker, key, pin: ref });
    }
    for (const [row, m] of aiMarkers) {
      if (!shown.has(row)) {
        m.marker.remove();
        aiMarkers.delete(row);
      }
    }
  }
  /** A pin's card, open where the pin is (moved: where the user put it), worked out from
   *  where the pin stands now. */
  function openPin(pin: GuessPin) {
    if (!map) return;
    const at = movedPins.get(pin.lead.row) ?? null;
    const ll: [number, number] = at ? [at[1], at[0]] : [pin.lon, pin.lat];
    const p = map.project(ll);
    const point = !!at || pointTicked(pin, aiTicks.place);
    aiPopup = { pin, ll, x: p.x, y: p.y, at, point, precise: point && (!!at || precisePin(pin, aiTicks.precise)) };
  }
  /** The open pin card follows its pin as the map moves by itself (the padding set again
   *  as what covers the map changes, a flight to a photo). */
  function followPin() {
    if (!map || !aiPopup) return;
    const p = map.project(aiPopup.ll);
    if (Math.abs(p.x - aiPopup.x) > 0.5 || Math.abs(p.y - aiPopup.y) > 0.5) aiPopup = { ...aiPopup, x: p.x, y: p.y };
  }
  /** What the map says of a guess shown from its card. */
  let guessNote = $state<string | null>(null);
  /** Bumped by every guess asked for, and by what makes one pending go: a newer one, Esc,
   *  the user moving the map, the tab left or the map gone. */
  let guessAsked = 0;
  $effect(() => {
    const g = guess;
    if (!g || !loaded) return;
    untrack(() => void showGuess(g));
    // A newer guess, none (the tab left) or the map gone: this one, if pending, is done with.
    return () => void guessAsked++;
  });
  /** How long the camera is waited for before its card opens all the same. */
  const SETTLE_MS = 8000;
  /** Calls `then` once the map stands still: a flight ended, or none made (already there,
   *  or reduced motion: no `moveend` need come). Not when `live` says it is done with. */
  function whenSettled(live: () => boolean, then: () => void) {
    const until = Date.now() + SETTLE_MS;
    const check = () => {
      if (!live()) return;
      if (map?.isMoving() && Date.now() < until) setTimeout(check, 100);
      else then();
    };
    // A frame first: a flight asked for starts moving on the next one.
    requestAnimationFrame(check);
  }
  /** The guess of a card (a scene's: any of its photos): its pin and the circle it may be
   *  off by in view, its card open; reviewed, the circle from the card itself, no card; with
   *  no position, the place it names, by the gazetteer. */
  async function showGuess(g: NonNullable<typeof guess>) {
    const mine = ++guessAsked;
    const live = () => mine === guessAsked && !!map;
    guessNote = null;
    if (g.status === "Proposed") {
      if (!showAi) {
        showAi = true;
        // The toggle's own load starts first; the one asked below is the one kept.
        await tick();
        if (!live()) return;
      }
      // Pins from a load overtaken or failed are no answer: no pin is not "no position".
      if ((await freshAi()) === "failed") return;
    }
    if (!live()) return;
    aiPopup = null;
    const aim = guessAim(g.status === "Proposed" ? aiPins : [], g.row, g.place);
    if (aim.kind === "pin") {
      guessNote = guessText(aim, g.status, g.count);
      map!.fitBounds(circleBounds(aim.pin), { maxZoom: 16, padding, absolutePadding: true });
      whenSettled(live, () => openPin(aim.pin));
      return;
    }
    if (aim.kind === "circle") {
      // Accepted or rejected: Accept and Reject are not for it, so no card.
      guessNote = guessText(aim, g.status, g.count);
      map!.fitBounds(aim.bounds, { maxZoom: 16, padding, absolutePadding: true });
      return;
    }
    const place = g.place;
    const names = place && {
      country: place.country?.name ?? null,
      state: place.state?.name ?? null,
      city: place.city?.name ?? null,
      location: place.location?.name ?? null,
      country_code: place.country_code ?? null,
    };
    let looked: "found" | "unknown" | "failed" | "none" = "none";
    let found: api.Approx | null = null;
    if (names && (names.country || names.city)) {
      try {
        found = await api.placePoint(names);
        looked = found ? "found" : "unknown";
      } catch (e) {
        if (live()) onerror(String(e));
        looked = "failed";
      }
      if (!live()) return;
    }
    if (found) map!.easeTo({ center: [found.lon, found.lat], zoom: LEVEL_ZOOM[found.level], padding });
    guessNote = guessText(aim, g.status, g.count, looked);
  }
  $effect(() => {
    void version;
    guessNote = null;
  });
  /** A guess's place, finest level first. */
  function guessLabel(pin: GuessPin): string {
    const g = pin.lead.suggestion.place;
    const names = [...LEVELS].reverse().map((l) => g?.[l]?.name).filter(Boolean);
    return names.slice(0, 2).join(", ") || "somewhere";
  }
  /** Back where the model put it. */
  function unmove(pin: GuessPin) {
    movedPins.delete(pin.lead.row);
    aiMarkers.get(pin.lead.row)?.marker.setLngLat([pin.lon, pin.lat]);
    if (aiPopup) {
      const point = pointTicked(pin, aiTicks.place);
      aiPopup = { ...aiPopup, ll: [pin.lon, pin.lat], at: null, point, precise: point && precisePin(pin, aiTicks.precise) };
      followPin();
    }
  }
  async function acceptPin() {
    if (!aiPopup) return;
    const { pin, at, point, precise } = aiPopup;
    aiWorking = true;
    try {
      const { undo } = await api.acceptSuggestions(pinPicks(pin, at, aiTicks.place, precise, point), "locate");
      aiPopup = null;
      movedPins.delete(pin.lead.row);
      await onaccepted(undo);
    } catch (e) {
      onerror(String(e));
    } finally {
      aiWorking = false;
    }
  }
  async function rejectPin() {
    if (!aiPopup) return;
    const { pin } = aiPopup;
    aiWorking = true;
    try {
      await api.setSuggestionStatus([pin.lead.row, ...pin.members.map((m) => m.row)], "Rejected", "locate");
      aiPopup = null;
      movedPins.delete(pin.lead.row);
      await loadAi();
    } catch (e) {
      onerror(String(e));
    } finally {
      aiWorking = false;
    }
  }
  $effect(() => {
    void focus;
    void tile;
    untrack(mark);
  });
  // The photo picked in the grid, in the middle; the zoom stays.
  $effect(() => {
    const c = center;
    if (c) untrack(() => map?.easeTo({ center: [c.lon, c.lat], padding }));
  });
  /** The map has drawn its first view: one asked for as it opened goes after it. */
  let loaded = $state(false);
  // Photos to show (*Show on map*): all of them in view, clear of what covers the map.
  $effect(() => {
    const a = goTo;
    if (!a || !loaded) return;
    untrack(() => {
      if (!map) return;
      if ("center" in a) map.easeTo({ center: a.center, zoom: a.zoom, padding });
      else map.fitBounds(a.bounds, { maxZoom: a.maxZoom, padding, absolutePadding: true });
    });
  });
  /** Where a short plus code is taken to be: the middle of the map, when it shows no more
   *  than a degree each way (the code repeats every degree, and is found within half of one
   *  of the middle); zoomed out, it needs its town. */
  const middle = (): [number, number] | null => {
    const b = map?.getBounds();
    if (!b || b.getNorth() - b.getSouth() > 1 || b.getEast() - b.getWest() > 1) return null;
    const c = b.getCenter();
    return [c.lat, c.lng];
  };
  // The map's padding follows what covers it: easeTo, flyTo and fitBounds centre in what is
  // left. Setting it stops a move, so while the map moves it waits for the move to end.
  let padLater = false;
  function pad() {
    if (!map) return;
    if (map.isMoving()) {
      if (!padLater) {
        padLater = true;
        map.once("moveend", () => {
          padLater = false;
          pad();
        });
      }
      return;
    }
    const p = padding;
    const was = map.getPadding();
    if (p.top === was.top && p.bottom === was.bottom && p.left === was.left && p.right === was.right) return;
    // The map stays where it is on screen: the new centre is what is under it now.
    const spot: [number, number] = [(p.left + box.clientWidth - p.right) / 2, (p.top + box.clientHeight - p.bottom) / 2];
    const at = map.unproject(spot);
    map.jumpTo({ center: at, padding: p }, { padded: true });
    // At the poles the map holds the centre back, so the view did move: that is reported.
    const now = map.project(at);
    if (Math.hypot(now.x - spot[0], now.y - spot[1]) > 0.5 && map.loaded()) moved();
  }
  $effect(() => {
    void padding;
    untrack(pad);
  });
  $effect(() => {
    // Moving the pane's box (the grid below grows or shrinks) leaves the canvas stale.
    const watch = new ResizeObserver(() => map?.resize());
    watch.observe(box);
    return () => watch.disconnect();
  });

  // A trip's route: its photos with a position joined in the order they were taken. Playing
  // moves along it photo by photo, drawing the way behind and showing each photo in turn.
  let route = $state.raw<api.RoutePoint[]>([]);
  /** How far along, in photos (a fraction is part of the way to the next). */
  let along = $state(0);
  let playing = $state(false);
  let head: maplibregl.Marker | undefined;
  let headImg: HTMLImageElement | undefined;
  let routeAsked = 0;
  /** The trip whose route is shown: only another one is fitted and played from its end. */
  let routeOf: string | null = null;
  // The canvas is painted inverted (see the style below): these read as grey and amber.
  const ROUTE_ALL = "#8a8a8a";
  const ROUTE_DONE = "#7a4f00";
  /** The guesses' circles: purple once the canvas is turned dark (it inverts colours). */
  const AI_COLOR = "#6d28d9";

  async function loadRoute() {
    const mine = ++routeAsked;
    const next = tripKey;
    if (next !== routeOf) stop();
    if (!trip) {
      routeOf = null;
      route = [];
      drawRoute();
      return;
    }
    try {
      const got = await api.route(untrack(() => $state.snapshot({ ...filter, within: undefined })));
      if (mine !== routeAsked) return;
      // After an edit the same trip is read again: the view and the playhead stay.
      const step = routeStep(routeOf, next, along, got.length);
      routeOf = next;
      route = got;
      along = step.along;
      if (got.length < 2) stop();
      drawRoute();
      if (step.fresh) {
        // Once the route bar is in (and the tray gone): the fit keeps clear of it.
        await tick();
        if (mine === routeAsked) fitRoute();
      }
    } catch (e) {
      if (mine === routeAsked) onerror(String(e));
    }
  }
  // By name: the trip object is made afresh whenever the trips are counted again.
  let tripKey = $derived(trip?.name ?? null);
  $effect(() => {
    void tripKey;
    void key;
    void version;
    untrack(loadRoute);
  });

  /** Where the way has got to: between two photos, part of the way to the next. */
  function position(): [number, number] | null {
    if (!route.length) return null;
    const i = Math.min(Math.floor(along), route.length - 1);
    const a = route[i];
    const b = route[Math.min(i + 1, route.length - 1)];
    const f = along - i;
    return [a.lon + (b.lon - a.lon) * f, a.lat + (b.lat - a.lat) * f];
  }

  function line(points: [number, number][]) {
    return { type: "Feature" as const, properties: {}, geometry: { type: "LineString" as const, coordinates: points } };
  }

  /** Whether layers drawn on the map's style (the route's, the guesses' circles) are there:
   *  added with their sources if not. Until the style can take them (adding throws only
   *  then; `isStyleLoaded` is false while tiles load too), what got added is taken off and
   *  `again` draws once the map next settles. */
  const settling = new Set<string>();
  function layersReady(
    sources: [string, maplibregl.SourceSpecification][], layers: maplibregl.LayerSpecification[], again: () => void,
  ): boolean {
    if (!map) return false;
    const first = sources[0][0];
    if (map.getSource(first)) return true;
    try {
      for (const [id, spec] of sources) map.addSource(id, spec);
      for (const layer of layers) map.addLayer(layer);
      return true;
    } catch {
      for (const layer of [...layers].reverse()) if (map.getLayer(layer.id)) map.removeLayer(layer.id);
      for (const [id] of sources) if (map.getSource(id)) map.removeSource(id);
      if (!settling.has(first)) {
        settling.add(first);
        map.once("idle", () => {
          settling.delete(first);
          again();
        });
      }
      return false;
    }
  }
  const ensureLayers = () =>
    layersReady(
      [["route", { type: "geojson", data: line([]) }], ["route-done", { type: "geojson", data: line([]) }]],
      [
        { id: "route", type: "line", source: "route", paint: { "line-color": ROUTE_ALL, "line-width": 2, "line-dasharray": [2, 2] } },
        { id: "route-done", type: "line", source: "route-done", layout: { "line-cap": "round", "line-join": "round" }, paint: { "line-color": ROUTE_DONE, "line-width": 4 } },
      ],
      drawRoute,
    );

  function drawRoute() {
    if (!ensureLayers() || !map) return;
    const all = route.map((p) => [p.lon, p.lat] as [number, number]);
    (map.getSource("route") as maplibregl.GeoJSONSource).setData(line(all.length > 1 ? all : []));
    const at = position();
    const done = at ? [...all.slice(0, Math.floor(along) + 1), at] : [];
    (map.getSource("route-done") as maplibregl.GeoJSONSource).setData(line(done.length > 1 ? done : []));
    if (!at || route.length < 2) {
      head?.remove();
      head = undefined;
      return;
    }
    if (!head) {
      const el = document.createElement("div");
      el.className = "route-head";
      headImg = undefined;
      if (numbersOnly) {
        el.classList.add("plain");
      } else {
        headImg = document.createElement("img");
        headImg.alt = "";
        el.append(headImg);
      }
      head = new maplibregl.Marker({ element: el }).setLngLat(at).addTo(map);
    }
    head.setLngLat(at);
    if (!headImg) return;
    const row = route[Math.min(Math.round(along), route.length - 1)].row;
    const src = api.thumbUrl(row);
    if (headImg && headImg.getAttribute("src") !== src) headImg.src = src;
  }

  function fitRoute() {
    if (!map || route.length < 2) return;
    const lons = route.map((p) => p.lon);
    const lats = route.map((p) => p.lat);
    map.fitBounds([[Math.min(...lons), Math.min(...lats)], [Math.max(...lons), Math.max(...lats)]], {
      maxZoom: 15,
      padding,
      absolutePadding: true,
    });
  }

  let frame = 0;
  function play() {
    if (route.length < 2) return;
    if (along >= route.length - 1) along = 0;
    playing = true;
    // About twenty seconds for the whole way, but no faster than three photos a second.
    const perMs = Math.min(3, (route.length - 1) / 20) / 1000;
    let last = performance.now();
    const step = (now: number) => {
      if (!playing) return;
      along = Math.min(route.length - 1, along + (now - last) * perMs);
      last = now;
      drawRoute();
      if (along >= route.length - 1) playing = false;
      else frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
  }
  function stop() {
    playing = false;
    cancelAnimationFrame(frame);
  }
  let alongText = $derived.by(() => {
    const p = route[Math.min(Math.round(along), route.length - 1)];
    if (!p) return "";
    const when = new Date(p.at).toLocaleString(undefined, { weekday: "short", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
    return `${when} · ${Math.round(along) + 1} of ${route.length}`;
  });

  // Shift+drag draws an area; its photos become the grid's filter.
  let rubber = $state<{ x: number; y: number; w: number; h: number } | null>(null);
  function startBox(e: MouseEvent) {
    if (!e.shiftKey || e.button !== 0 || !map) return;
    e.stopPropagation();
    e.preventDefault();
    const r = box.getBoundingClientRect();
    const [x0, y0] = [e.clientX - r.left, e.clientY - r.top];
    const at = (m: MouseEvent) => {
      const [x, y] = [Math.min(Math.max(m.clientX - r.left, 0), r.width), Math.min(Math.max(m.clientY - r.top, 0), r.height)];
      return { x: Math.min(x, x0), y: Math.min(y, y0), w: Math.abs(x - x0), h: Math.abs(y - y0) };
    };
    const move = (m: MouseEvent) => (rubber = at(m));
    const up = (m: MouseEvent) => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      const a = at(m);
      rubber = null;
      if (a.w < 6 || a.h < 6 || !map) return;
      const nw = map.unproject([a.x, a.y]);
      const se = map.unproject([a.x + a.w, a.y + a.h]);
      onbox({ min_lat: se.lat, max_lat: nw.lat, min_lon: nw.lng, max_lon: se.lng });
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  }

  // Finding a place by name (OpenStreetMap's Nominatim): to look at it, or to put photos there.
  let query = $state("");
  let hits = $state<Hit[]>([]);
  let searching = $state(false);
  let searched = $state(false);
  let chosen = $state<Hit | null>(null);
  async function search(e: Event) {
    e.preventDefault();
    const q = query.trim();
    if (!q) return;
    // Coordinates go straight there, online or not; a short plus code is taken near the
    // middle of the map, or near the town typed after it.
    const code = parsePlusCode(q);
    const at = code || /\d/.test(q) ? await resolveGeo(q, middle()) : null;
    if (code && typeof at === "string") {
      onerror(at);
      return;
    }
    if (Array.isArray(at)) {
      const [lat, lon] = at;
      chosen = { name: `${lat.toFixed(5)}, ${lon.toFixed(5)}`, lat, lon, box: null };
      hits = [];
      searched = false;
      await findSettled();
      map?.flyTo({ center: [lon, lat], zoom: Math.max(map.getZoom(), 13), padding });
      return;
    }
    if (!settings.onlineMap) {
      searched = true;
      hits = [];
      return;
    }
    searching = true;
    try {
      // jsonv2 gives each place's rank and kind (`place_rank`, `addresstype`): the zoom
      // when its box is no guide.
      const res = await fetch(`https://nominatim.openstreetmap.org/search?format=jsonv2&limit=6&q=${encodeURIComponent(q)}`);
      hits = parseHits((await res.json()) as NominatimRow[]);
      searched = true;
    } catch {
      hits = [];
      onerror("The place search needs a network.");
    } finally {
      searching = false;
    }
  }
  async function go(h: Hit) {
    chosen = h;
    hits = [];
    searched = false;
    await findSettled();
    if (!map) return;
    // The zoom fits what is left free, and the flight centres in it.
    const p = padding;
    map.flyTo({ ...hitView(h, { width: width - p.left - p.right, height: height - p.top - p.bottom }, 0), padding: p });
  }
  /** The find box's height once the list has gone (and *Put…* come), not when it is next
   *  reported: the flight that follows gets the room. */
  async function findSettled() {
    await tick();
    // Gone, when the map closed meanwhile.
    findHeight = find?.offsetHeight ?? findHeight;
  }

  let over = $state(false);
  /** Where photos dragged from the grid would land: the cursor's tip, in the pane. */
  let aim = $state<{ x: number; y: number } | null>(null);
  function aiming(e: DragEvent) {
    if (!dragRows?.length) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "copy";
    over = true;
    const r = box.getBoundingClientRect();
    aim = { x: e.clientX - r.left, y: e.clientY - r.top };
  }
  function left(e: DragEvent) {
    // Moving onto a child of the pane is not leaving it.
    const to = e.relatedTarget;
    if (to instanceof Node && e.currentTarget instanceof Node && e.currentTarget.contains(to)) return;
    over = false;
    aim = null;
  }
  function dropped(e: DragEvent) {
    over = false;
    aim = null;
    if (!dragRows?.length || !map) return;
    e.preventDefault();
    const r = box.getBoundingClientRect();
    const at = map.unproject([e.clientX - r.left, e.clientY - r.top]);
    onsetgeo(dragRows, at.lat, ((at.lng + 540) % 360) - 180);
  }
</script>

<!-- Esc: a guess still on its way to the map (*Show on map*) moves it no more. -->
<svelte:window onkeydown={(e) => { if (e.key === "Escape") guessAsked++; }} />

<div
  class="map"
  class:over
  role="application"
  aria-label="Map"
  ondragover={aiming}
  ondragleave={left}
  ondrop={dropped}
>
  <div class="canvas" bind:this={box} bind:clientWidth={width} bind:clientHeight={height}></div>
  {#if aim}<div class="aim" style:left="{aim.x}px" style:top="{aim.y}px"></div>{/if}
  {#if rubber}<div class="rubber" style:left="{rubber.x}px" style:top="{rubber.y}px" style:width="{rubber.w}px" style:height="{rubber.h}px"></div>{/if}
  <form class="find" onsubmit={search} bind:this={find} bind:offsetHeight={findHeight}>
    <input
      type="search"
      placeholder={settings.onlineMap ? "Find a place, or type 44°58′N 14°45′E" : "Type coordinates: 44°58′N 14°45′E"}
      title="A place's name (online), or coordinates: 50.0614, 19.9366 · 44°58′N 14°45′E · N44°58′ E14°45′"
      spellcheck="false"
      bind:value={query}
      oninput={() => { searched = false; hits = []; }}
      onkeydown={(e) => { if (e.key === "Escape") { query = ""; hits = []; chosen = null; e.currentTarget.blur(); } }}
    />
    {#if searching}<span class="muted">searching…</span>{/if}
    {#if hits.length}
      <ul>{#each hits as h}<li><button type="button" onclick={() => go(h)}>{h.name}</button></li>{/each}</ul>
    {:else if searched}<span class="muted">{settings.onlineMap ? "No such place." : "Offline, only coordinates can be found (Settings)."}</span>{/if}
    {#if chosen && pickedRows.length}
      <button
        type="button"
        class="put"
        title={chosen.name}
        onclick={() => { onsetgeo(pickedRows, chosen!.lat, chosen!.lon); chosen = null; }}
      >Put {pickedRows.length.toLocaleString()} picked photo{pickedRows.length === 1 ? "" : "s"} here</button>
    {/if}
  </form>
  <button
    class="ai-toggle"
    class:on={showAi}
    aria-pressed={showAi}
    title="Show the places AI Locate found that are not reviewed yet: a pin each (or each scene) with the circle it may be off by. Click one to accept or reject it, drag it to put it right."
    onclick={() => (showAi = !showAi)}
  >AI guesses{showAi && aiPins.length ? ` ${aiPins.length.toLocaleString()}` : ""}</button>
  <button
    class="numbers-toggle"
    class:on={numbersOnly}
    aria-pressed={numbersOnly}
    title="Show photos as circles with their count, without thumbnails, at every zoom."
    onclick={() => (numbersOnly = !numbersOnly)}
  >Numbers only</button>
  {#if aiPopup}
    {@const pin = aiPopup.pin}
    {@const g = pin.lead.suggestion.place}
    {@const count = pin.members.length + 1}
    <div class="popup ai" style:left="{aiPopup.x}px" style:top="{aiPopup.y}px" role="dialog" aria-label="AI guess: {guessLabel(pin)}">
      <b>{guessLabel(pin)}</b>
      <span class="muted">
        {#each LEVELS as level (level)}{#if g?.[level]}{g[level]!.name} {percent(g[level]!.p)}{level === "location" ? "" : " · "}{/if}{/each}
      </span>
      <span class="muted">
        {count > 1 ? `A scene of ${count} photos · ` : ""}within {km(pin.radius_km)} · {percent(pin.p)}{g?.basis ? ` · ${BASIS[g.basis]}` : ""}{g?.landmark ? `: ${g.landmark}` : ""}
      </span>
      {#if g?.clues?.length}<span class="muted clue">{g.clues.slice(0, 3).join(" · ")}</span>{/if}
      {#if aiPopup.at}
        <span>Moved by you: taken as {count > 1 ? "their" : "its"} own position. <button class="link" onclick={() => unmove(pin)}>Put it back</button></span>
      {:else}
        <label title="Take the position too; ticked when it is as likely as Settings > AI > Place asks">
          <input type="checkbox" bind:checked={aiPopup.point} disabled={ownPosition(pin.lead) && !pin.members.length} /> position
        </label>
        <label><input type="checkbox" bind:checked={aiPopup.precise} disabled={!aiPopup.point} /> precise: {count > 1 ? "their" : "its"} own position, not ≈</label>
      {/if}
      {#if ownPosition(pin.lead)}<span class="muted">{count > 1 ? "The first photo has" : "It has"} a position of its own: {count > 1 ? "it keeps it" : "only the place is taken"}.</span>{/if}
      <div class="buttons">
        <button class="primary" disabled={aiWorking} onclick={acceptPin}>Accept{count > 1 ? ` ${count}` : ""}</button>
        <button disabled={aiWorking} onclick={rejectPin}>Reject</button>
        <button onclick={() => { onselect(pin.lead.row); }}>Show photo</button>
        <button onclick={() => (aiPopup = null)}>Close</button>
      </div>
    </div>
  {/if}
  {#if popup}
    {@const c = popup.cluster}
    <div class="popup" style:left="{popup.x}px" style:top="{popup.y}px" role="dialog" aria-label="Photos at {placeLabel(c.place)}">
      <b>≈ {placeLabel(c.place)}</b>
      <span class="muted">
        {c.count.toLocaleString()} photo{c.count === 1 ? "" : "s"} placed by name, shown at the middle of their {LEVEL_WORD[c.level]}{#if c.places > 1}{" "}(also {(c.paths ?? []).filter((p) => p !== c.place).map((p) => p.split("|").pop()).join(", ")}, known no closer){/if}
      </span>
      {#if popup.confirm}
        <span>
          Give {c.count === 1 ? "it" : `all ${c.count.toLocaleString()}`} this position?{#if geoPerAsset} In {source.name} the position belongs to
          the image, so its variants move too.{/if} They keep showing as ≈ here, and can be undone.
        </span>
        <div class="buttons">
          <button class="primary" onclick={() => { onpromote(c.paths ?? []); popup = null; }}>Set GPS</button>
          <button onclick={() => (popup = popup && { ...popup, confirm: false })}>Cancel</button>
        </div>
      {:else}
        <div class="buttons">
          <button onclick={() => { onplace(c.place!); popup = null; }}>Show in grid</button>
          <button title="Zoom in to about how far the {LEVEL_WORD[c.level]} reaches" onclick={() => zoomToPlace(c)}>Zoom in</button>
          <button title="Set their GPS to this point, marked as approximate" onclick={() => (popup = popup && { ...popup, confirm: true })}>Give them this position…</button>
        </div>
      {/if}
    </div>
  {/if}
  {#if !trip}
    <UnplacedTray
      bind:height={trayHeight}
      {filter}
      {version}
      counts={{ none: approx.unplaced, place: approx.placeOnly }}
      {ondragrows}
      onsetgeo={(rows, lat, lon) => onsetgeo(rows, lat, lon)}
      {onneighbours}
      onshow={onunplaced}
      near={middle}
      onpick={onselect}
      {onerror}
    />
  {/if}
  {#if trip && route.length > 1}
    <div class="route" role="group" aria-label="Route of {trip.name}" bind:offsetHeight={routeHeight}>
      <button title={playing ? "Pause" : "Play the route, photo by photo"} onclick={() => (playing ? stop() : play())}>{playing ? "❚❚" : "▶"}</button>
      <input
        type="range"
        min="0"
        max={route.length - 1}
        step="0.01"
        bind:value={along}
        oninput={() => { stop(); drawRoute(); }}
        aria-label="How far along the route"
      />
      <span class="when">{alongText}</span>
      <button title="Show the whole route" onclick={fitRoute}>⤢</button>
    </div>
  {:else if trip && route.length < 2}
    <div class="route quiet" bind:offsetHeight={routeHeight}>Too few photos of “{trip.name}” have a position to draw its route.</div>
  {/if}
  <div class="note" bind:offsetHeight={noteHeight}>
    {#if failed}{failed}
    {:else if guessNote}{guessNote}
    {:else if !settings.onlineMap && !aim && !tile && (located > 0 || aiPlaced.located > 0)}Offline: no map tiles or place search (Settings) · {positions}
    {:else if aim}They go where the cross is; zoom in to place them closer.
    {:else if tile}The grid shows the picked tile's photos · pick some and drag the pin (or them) to move just those · click it again, the map or Esc to show the area
    {:else if located === 0 && !approx.located && !aiPlaced.located}No photos here have a position yet. Drag some from below onto the map.
    {:else}{positions}{#if settings.approxPlaces && approx.located}{" "}· ≈ {approx.inView.toLocaleString()} by place name{#if approx.hidden}{" "}({approx.hidden.toLocaleString()} hidden at this zoom){/if}{/if}{#if lookingUp}{" "}· looking up {lookingUp.toLocaleString()} places online…{/if} · Click a tile for its photos, double-click to zoom in · Drag a photo by its pin · Shift+drag picks an area{/if}
  </div>
</div>

<style>
  .map { position: relative; flex: 1 1 55%; min-height: 160px; background: #1b1b1b; }
  .map.over { outline: 2px solid var(--queued, #3b82f6); outline-offset: -2px; }
  .canvas { position: absolute; inset: 0; }
  /* The style is light; this turns it dark without touching the markers. */
  .canvas :global(.maplibregl-canvas) { filter: invert(1) hue-rotate(180deg) brightness(0.85) contrast(0.9); }
  .rubber { position: absolute; border: 2px dashed #3b82f6; background: rgba(59, 130, 246, 0.15); pointer-events: none; z-index: 3; }
  .find { position: absolute; left: 8px; top: 8px; width: 280px; z-index: 4; display: flex; flex-direction: column; gap: 4px; }
  .find input { width: 100%; padding: 4px 8px; border-radius: 3px; border: 1px solid var(--line, #444); background: rgba(20, 20, 20, 0.9); color: inherit; font: inherit; }
  .find ul { margin: 0; padding: 0; list-style: none; background: rgba(20, 20, 20, 0.95); border: 1px solid var(--line, #444); border-radius: 3px; }
  .find li button { display: block; width: 100%; padding: 4px 8px; text-align: left; font-size: 12px; }
  .find li button:hover { background: var(--hover, #333); }
  .find .muted { font-size: 12px; padding: 2px 8px; background: rgba(20, 20, 20, 0.8); border-radius: 3px; }
  .find .put { padding: 4px 8px; border-radius: 3px; background: var(--queued, #3b82f6); color: #fff; font-weight: 600; }
  .note {
    position: absolute; left: 8px; bottom: 8px; padding: 2px 8px; font-size: 12px;
    background: rgba(20, 20, 20, 0.8); border-radius: 3px; pointer-events: none;
    max-width: calc(100% - 16px); box-sizing: border-box; overflow: hidden; white-space: nowrap; text-overflow: ellipsis;
  }
  .popup {
    position: absolute; z-index: 6; transform: translate(-50%, calc(-100% - 22px)); width: 260px;
    display: flex; flex-direction: column; gap: 4px; padding: 8px 10px; font-size: 12px;
    background: rgba(20, 20, 20, 0.96); border: 1px dashed #fbbf24; border-radius: 4px; box-shadow: 0 4px 16px rgba(0, 0, 0, 0.6);
  }
  .popup .muted { color: var(--muted, #8a8a8a); }
  .popup .buttons { display: flex; flex-wrap: wrap; gap: 4px; margin-top: 4px; }
  .popup button { padding: 2px 8px; border-radius: 3px; border: 1px solid var(--line, #444); }
  .popup button:hover { background: var(--hover, #333); }
  .popup .primary { border: 0; background: var(--queued, #3b82f6); color: #fff; font-weight: 600; }
  .ai-toggle {
    position: absolute; right: 10px; top: 80px; z-index: 4; padding: 2px 8px; font-size: 12px; border-radius: 3px;
    background: rgba(20, 20, 20, 0.9); border: 1px dashed #c084fc; color: #e9d5ff;
  }
  .ai-toggle.on { background: #6b21a8; border-style: solid; color: #fff; }
  .numbers-toggle {
    position: absolute; right: 10px; top: 108px; z-index: 4; padding: 2px 8px; font-size: 12px; border-radius: 3px;
    background: rgba(20, 20, 20, 0.9); border: 1px solid var(--line, #444);
  }
  .numbers-toggle.on { background: #e5484d; border-color: #fff; color: #fff; }
  /* Thumbnails off: a guess is a purple dashed circle, the route's head a dot. */
  .canvas :global(.pin.disc.ai) { background: rgba(126, 34, 206, 0.85); border: 2px dashed #c084fc; font-size: 11px; }
  .canvas :global(.route-head.plain) { width: 14px; height: 14px; background: #fbbf24; border-color: #fff; box-shadow: 0 0 3px rgba(0, 0, 0, 0.9); }
  .popup.ai { border-color: #c084fc; width: 300px; }
  .popup .clue { font-style: italic; }
  .popup .link { padding: 0; border: 0; color: #c084fc; }
  /* AI guesses: purple and dashed, never mistaken for a photo's own position. */
  .canvas :global(.pin.ai .card) { border: 2px dashed #c084fc; }
  .canvas :global(.pin.ai span) { background: #7e22ce; right: auto; left: -6px; }
  .canvas :global(.pin.ai .dot) { background: #c084fc; }
  .canvas :global(.pin.ai .stem) { background: #c084fc; }
  /* Placed by AI Locate and accepted as about there: violet, solid (a guess to review is dashed). */
  .canvas :global(.pin.ai-placed .card) { border-color: #a78bfa; }
  .canvas :global(.pin.ai-placed .stem) { background: #a78bfa; }
  .canvas :global(.pin.ai-placed .dot) { background: #8b5cf6; }
  .canvas :global(.pin.ai-placed span) { background: #6d28d9; }
  .canvas :global(.pin.ai-placed.disc) { background: rgba(139, 92, 246, 0.85); border-color: #ddd6fe; }
  /* Photos placed by their place's name: dashed, see-through, never mistaken for a GPS pin. */
  .canvas :global(.pin.approx .card) { border: 2px dashed #fbbf24; opacity: 0.85; }
  .canvas :global(.pin.approx span) { background: #b7791f; }
  .canvas :global(.pin.approx.disc) { background: rgba(251, 191, 36, 0.25); border: 2px dashed #fbbf24; color: #fde68a; }
  .route {
    position: absolute; right: 8px; bottom: 30px; z-index: 4; display: flex; align-items: center; gap: 6px;
    width: min(460px, calc(100% - 16px)); padding: 4px 8px; font-size: 12px;
    background: rgba(20, 20, 20, 0.9); border: 1px solid var(--line, #444); border-radius: 4px;
  }
  .route.quiet { width: auto; color: var(--muted, #8a8a8a); }
  .route button { flex: none; min-width: 26px; padding: 2px 6px; border-radius: 3px; border: 1px solid var(--line, #444); }
  .route button:hover { background: var(--hover, #333); }
  .route input { flex: 1; min-width: 60px; accent-color: #fbbf24; }
  .route .when { flex: none; color: var(--muted, #8a8a8a); font-variant-numeric: tabular-nums; }
  .canvas :global(.route-head) {
    width: 44px; height: 44px; border: 2px solid #fbbf24; border-radius: 50%; overflow: hidden;
    background: #333; box-shadow: 0 0 0 3px rgba(251, 191, 36, 0.35), 0 1px 6px rgba(0, 0, 0, 0.7); pointer-events: none; z-index: 5;
  }
  .canvas :global(.route-head img) { width: 100%; height: 100%; object-fit: cover; }
  /* A photo stands on a stem; the dot at its foot is the place. */
  .canvas :global(.pin) { display: flex; flex-direction: column; align-items: center; cursor: pointer; }
  /* Only the photo, stem and dot catch the mouse; the room beside the stem is the map's. */
  .canvas :global(.pin:not(.disc)) { pointer-events: none; }
  .canvas :global(.pin:not(.disc) > *) { pointer-events: auto; }
  .canvas :global(.pin .card) {
    position: relative; width: 56px; height: 56px; border: 2px solid #fff; border-radius: 4px;
    background: #333; box-shadow: 0 1px 6px rgba(0, 0, 0, 0.6);
  }
  .canvas :global(.pin img) { display: block; width: 100%; height: 100%; object-fit: cover; border-radius: 2px; }
  .canvas :global(.pin span) {
    position: absolute; right: -6px; top: -8px; min-width: 20px; padding: 0 5px; border-radius: 10px;
    background: #e5484d; color: #fff; font-size: 11px; font-weight: 600; line-height: 20px; text-align: center;
  }
  .canvas :global(.pin .stem) { width: 2px; height: 10px; background: #fff; box-shadow: 0 0 2px rgba(0, 0, 0, 0.8); }
  .canvas :global(.pin .dot) {
    width: 10px; height: 10px; box-sizing: border-box; border-radius: 50%;
    background: #e5484d; border: 2px solid #fff; box-shadow: 0 0 3px rgba(0, 0, 0, 0.8);
  }
  .canvas :global(.pin.disc) {
    justify-content: center; border: 2px solid #fff; border-radius: 50%; box-shadow: 0 1px 6px rgba(0, 0, 0, 0.6);
    background: rgba(229, 72, 77, 0.85); color: #fff; font-size: 12px; font-weight: 600;
  }
  .canvas :global(.pin.focus) { z-index: 2; }
  /* The picked tile. */
  .canvas :global(.pin.chosen) { z-index: 2; }
  .canvas :global(.pin.chosen .card) { border-color: #fbbf24; box-shadow: 0 0 0 3px #fbbf24, 0 1px 6px rgba(0, 0, 0, 0.6); }
  .canvas :global(.pin.chosen .dot) { background: #fbbf24; }
  .canvas :global(.pin.disc.chosen) { border-color: #fbbf24; box-shadow: 0 0 0 3px #fbbf24; }
  .canvas :global(.pin.focus .card) { border-color: #3b82f6; box-shadow: 0 0 0 3px #3b82f6; }
  .canvas :global(.pin.focus .dot) { background: #3b82f6; }
  /* Moving: see through the photo to what is under it; the dot carries a cross. */
  .canvas :global(.pin.moving) { cursor: grabbing; z-index: 3; }
  .canvas :global(.pin.moving .card) { opacity: 0.45; }
  .canvas :global(.pin.moving .dot) { position: relative; background: #fbbf24; }
  /* A circle moved: see-through, the cross at its centre (maplibre positions it by transform). */
  .canvas :global(.pin.disc.moving) { background: rgba(229, 72, 77, 0.35); color: transparent; }
  .canvas :global(.pin.disc.focus) { border-color: #3b82f6; box-shadow: 0 0 0 3px #3b82f6; }
  .canvas :global(.pin.moving .dot::before),
  .canvas :global(.pin.moving .dot::after),
  .canvas :global(.pin.disc.moving::before),
  .canvas :global(.pin.disc.moving::after),
  .aim::before,
  .aim::after {
    content: ""; position: absolute; left: 50%; top: 50%; background: #fbbf24; box-shadow: 0 0 2px rgba(0, 0, 0, 0.9);
  }
  .canvas :global(.pin.moving .dot::before),
  .canvas :global(.pin.disc.moving::before),
  .aim::before { width: 44px; height: 1px; transform: translate(-50%, -50%); }
  .canvas :global(.pin.moving .dot::after),
  .canvas :global(.pin.disc.moving::after),
  .aim::after { width: 1px; height: 44px; transform: translate(-50%, -50%); }
  /* Photos dragged from the grid land at the cross. */
  .aim {
    position: absolute; width: 10px; height: 10px; margin: -5px 0 0 -5px; border-radius: 50%; box-sizing: border-box;
    background: #fbbf24; border: 2px solid #fff; pointer-events: none; z-index: 4; box-shadow: 0 0 3px rgba(0, 0, 0, 0.9);
  }
</style>
