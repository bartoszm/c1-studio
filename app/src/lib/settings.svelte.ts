// The app's own preferences, the same for every catalog: kept in the webview's storage
// next to the sidebar's layout.

import { neighbourGap, SESSION_GAP, sessionGap } from "./around";
import { cullSettings, type CullSettings } from "./cull";
import type { NewWall } from "./api";
import { mergeSections, type SectionPref } from "./sections";
import { newBookChoice, type NewBookChoice } from "./bookView";
import { newWall } from "./walls";
import { keepJson, readJson } from "./stored";

export type Settings = {
  /** The sidebar's sections, in order, and which are hidden. */
  sections: SectionPref[];
  /** Picking an album group shows the photos of every album under it; off, a group only opens. */
  groupPhotos: boolean;
  /** Map tiles, place search and place hints from the internet; off, nothing is asked. */
  onlineMap: boolean;
  /** The map also shows photos that have only a place (city, country), at that place. */
  approxPlaces: boolean;
  /** Positions AI Locate gave, accepted as approximate: on the map in their own colour, or not at all. */
  aiPositions: AiPositions;
  /** Photos given a position get their empty place fields filled from it, without asking. */
  fillPlaces: boolean;
  /** A gap longer than this (minutes) between two photos ends a shoot: "shoot" under Captured. */
  sessionGap: number;
  /** Placing photos from their neighbours in time: what was chosen last. */
  neighbours: Neighbours;
  /** Choosing the best of alike photos: what becomes of the rest, and how the kept are marked. */
  cull: CullSettings;
  /** New wall frames take their size as the outer edge (the face inside), else the glass's. */
  wallsOuter: boolean;
  /** What an exhibition's new walls are like (its first two, and those added). */
  newWall: NewWall;
  /** What the New book window starts from: the choice made last. */
  newBook: NewBookChoice;
};

/** How the map shows positions AI Locate gave, accepted as approximate. */
export type AiPositions = "colour" | "hide";
/** Positions from neighbours with GPS taken at most `positionGap` minutes apart; places
 *  from a neighbour within `placeGap` minutes. */
export type Neighbours = { positions: boolean; positionGap: number; places: boolean; placeGap: number };

function neighbours(saved: Partial<Neighbours> | undefined): Neighbours {
  return {
    positions: saved?.positions !== false,
    positionGap: neighbourGap(saved?.positionGap) ?? 30,
    places: saved?.places !== false,
    placeGap: neighbourGap(saved?.placeGap) ?? 15,
  };
}

function load(): Settings {
  // Not saved, or not readable: the defaults.
  const saved = readJson<Partial<Settings> | null>("settings", {}) ?? {};
  return {
    sections: mergeSections(saved.sections),
    groupPhotos: saved.groupPhotos === true,
    onlineMap: saved.onlineMap !== false,
    approxPlaces: saved.approxPlaces !== false,
    aiPositions: saved.aiPositions === "hide" ? "hide" : "colour",
    fillPlaces: saved.fillPlaces === true,
    sessionGap: typeof saved.sessionGap === "number" ? (sessionGap(saved.sessionGap) ?? SESSION_GAP) : SESSION_GAP,
    neighbours: neighbours(saved.neighbours),
    cull: cullSettings(saved.cull),
    wallsOuter: saved.wallsOuter !== false,
    newWall: newWall(saved.newWall),
    newBook: newBookChoice(saved.newBook),
  };
}

export const settings = $state<Settings>(load());

$effect.root(() => {
  // Storage unavailable: the settings last until the app closes.
  $effect(() => keepJson("settings", settings));
});
