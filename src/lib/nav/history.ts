// The way back (#97): the screens left behind, newest last. Pure logic;
// nav.svelte.ts keeps the list, the main window describes and restores.

import type { Collection } from "$lib/folder/folder.svelte";
import type { MapPosition } from "$lib/map/points";

/** What the content shows, apart from how. */
export type Place =
  | { kind: "start" }
  | { kind: "folder"; path: string }
  | { kind: "album"; id: string; name: string }
  | { kind: "collection"; collection: Collection }
  | { kind: "map" }
  | { kind: "people" };

/** A place, and whether as a grid, one photo large, or in "Tidy Up". */
export interface Spot {
  place: Place;
  view: "grid" | "photo" | "cleanup";
}

/** A spot as it was left, with all it takes to show it like that again. */
export interface Screen extends Spot {
  /** For the tooltip: the folder, album or photo; "" if it has no name. */
  name: string;
  selected: string | null;
  chosen: ReadonlySet<string>;
  query: string;
  /** Where the grid was scrolled. */
  top: number;
  /** The part of the map shown. */
  map: MapPosition | null;
  /** The photos in it (#103); null for all. */
  within: ReadonlySet<string> | null;
}

export const SCREENS_MAX = 50;

export function samePlace(a: Place, b: Place): boolean {
  if (a.kind === "folder" && b.kind === "folder") return a.path === b.path;
  if (a.kind === "album" && b.kind === "album") return a.id === b.id;
  if (a.kind === "collection" && b.kind === "collection") {
    // There is one timeline and one "On This Day", but many people.
    const single = a.collection.kind === "timeline" || a.collection.kind === "day";
    return single ? a.collection.kind === b.collection.kind : a.collection === b.collection;
  }
  return a.kind === b.kind;
}

/** Leafing from photo to photo is no step of its own, so the photo does not count. */
export function sameSpot(a: Spot, b: Spot): boolean {
  return a.view === b.view && samePlace(a.place, b.place);
}

/** The list with `screen` left last; the same spot twice in a row counts once. */
export function push(screens: readonly Screen[], screen: Screen): Screen[] {
  const last = screens.at(-1);
  const rest = last && sameSpot(last, screen) ? screens.slice(0, -1) : screens;
  return [...rest, screen].slice(-SCREENS_MAX);
}

/**
 * The screen to go back to from `here`, and what is left behind it. Skips
 * what is on screen already and what is gone (an album dissolved).
 */
export function pop(
  screens: readonly Screen[],
  here: Spot,
  exists: (place: Place) => boolean,
): { screen: Screen; rest: Screen[] } | null {
  for (let i = screens.length - 1; i >= 0; i--) {
    const screen = screens[i];
    if (!sameSpot(screen, here) && exists(screen.place)) return { screen, rest: screens.slice(0, i) };
  }
  return null;
}
