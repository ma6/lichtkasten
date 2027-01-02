// App-wide settings, persisted with tauri-plugin-store and shared between all
// windows. Changes in one window reach the others through onKeyChange.
//
// A new setting: add it to Settings, validators and DEFAULT_SETTINGS. Every
// value read from the store is validated; an invalid one keeps the default.

import { isTauri } from "@tauri-apps/api/core";
import { LazyStore } from "@tauri-apps/plugin-store";
import { CELL_DEFAULT, CELL_DEFAULT_MAP, CELL_MAX, CELL_MIN } from "$lib/grid/layout";
import { PRINT_LAYOUTS, type PrintLayout } from "$lib/print/layout";

/** Light or dark; "system" follows the operating system. */
export type ColourScheme = "system" | "light" | "dark";
export const COLOUR_SCHEMES: readonly ColourScheme[] = ["system", "light", "dark"];

/** Language of the interface; "system" follows the operating system. */
export type UiLanguage = "system" | "de" | "en";
export const UI_LANGUAGES: readonly UiLanguage[] = ["system", "de", "en"];

/** What the export dialog chose last (#25). */
export interface ExportChoice {
  /** Long edge in pixels; null keeps the photo's size. */
  longEdge: number | null;
  format: "jpeg" | "heic" | "png";
  /** 1 to 100. */
  quality: number;
  stripLocation: boolean;
  /** The folder exported to last; null until there is one. */
  target: string | null;
}

export const EXPORT_FORMATS: readonly ExportChoice["format"][] = ["jpeg", "heic", "png"];

/** Seconds per photo in the slideshow (#26). */
export const SLIDE_INTERVALS: readonly number[] = [3, 5, 10];

/** The photos on the map screen (#102): in a strip below a large map, or in a grid beside a small one. */
export type MapLayout = "strip" | "grid";
export const MAP_LAYOUTS: readonly MapLayout[] = ["strip", "grid"];

/** "On This Day" (#111): only the day itself, or the days around it too. */
export type DayRange = "exact" | "around";
export const DAY_RANGES: readonly DayRange[] = ["exact", "around"];

export interface Settings {
  colourScheme: ColourScheme;
  uiLanguage: UiLanguage;
  /** Ask GitHub for a new version at launch. */
  checkForUpdates: boolean;
  /** Download a new version by itself and install it on quit; needs checkForUpdates. */
  installUpdates: boolean;
  /** Edge of a grid cell in CSS pixels; set by the slider above the grid. */
  thumbSize: number;
  /** The same for the grid beside the map (#103), which has less room. */
  mapThumbSize: number;
  /** The details panel beside the photo in the single view (#8). */
  showInfo: boolean;
  exportChoice: ExportChoice;
  slideInterval: number;
  /** What the print dialog chose last (#82). */
  printLayout: PrintLayout;
  printMargins: boolean;
  /** Captions under the photos of the slideshow (#80). */
  slideCaptions: boolean;
  /** The map may load tiles from OpenFreeMap (#29); asked the first time. */
  mapAllowed: boolean;
  mapLayout: MapLayout;
  dayRange: DayRange;
  /** Faces are looked for in the saved folders (#28); off until switched on. */
  faces: boolean;
  /** Photos are found by what is in them (#84), with Vision on the Mac; on. */
  labels: boolean;
}

const oneOf =
  <T>(values: readonly T[]) =>
  (value: unknown): value is T =>
    (values as readonly unknown[]).includes(value);

const isBoolean = (value: unknown): value is boolean => typeof value === "boolean";

const isCellSize = (value: unknown): value is number =>
  typeof value === "number" && Number.isInteger(value) && value >= CELL_MIN && value <= CELL_MAX;

const validators: { [K in keyof Settings]: (value: unknown) => value is Settings[K] } = {
  colourScheme: oneOf<ColourScheme>(COLOUR_SCHEMES),
  uiLanguage: oneOf<UiLanguage>(UI_LANGUAGES),
  checkForUpdates: isBoolean,
  installUpdates: isBoolean,
  thumbSize: isCellSize,
  mapThumbSize: isCellSize,
  showInfo: isBoolean,
  exportChoice: (value: unknown): value is ExportChoice => {
    if (typeof value !== "object" || value === null) return false;
    const v = value as Record<string, unknown>;
    const edge = v.longEdge;
    return (
      (edge === null || (typeof edge === "number" && Number.isInteger(edge) && edge >= 16 && edge <= 50000)) &&
      oneOf(EXPORT_FORMATS)(v.format) &&
      typeof v.quality === "number" &&
      v.quality >= 1 &&
      v.quality <= 100 &&
      isBoolean(v.stripLocation) &&
      (v.target === null || typeof v.target === "string")
    );
  },
  slideInterval: oneOf(SLIDE_INTERVALS),
  printLayout: oneOf<PrintLayout>(PRINT_LAYOUTS),
  printMargins: isBoolean,
  slideCaptions: isBoolean,
  mapAllowed: isBoolean,
  mapLayout: oneOf<MapLayout>(MAP_LAYOUTS),
  dayRange: oneOf<DayRange>(DAY_RANGES),
  faces: isBoolean,
  labels: isBoolean,
};

/** Former settings, deleted from the store at launch. */
const REMOVED: readonly string[] = ["onThisDayOpen"];

/** Values theme-init.js reads before the first paint. */
const MIRRORED: readonly (keyof Settings)[] = ["colourScheme", "uiLanguage"];

/**
 * Mirrored into localStorage, because the store can only be read
 * asynchronously and theme-init.js must run before the first paint.
 */
function mirror<K extends keyof Settings>(key: K, value: Settings[K]) {
  if (!MIRRORED.includes(key)) return;
  try {
    localStorage.setItem(key, String(value));
  } catch {
    // Private mode or storage disabled: only the first paint is affected.
  }
}

export const DEFAULT_SETTINGS: Settings = {
  colourScheme: "system",
  uiLanguage: "system",
  checkForUpdates: true,
  installUpdates: true,
  thumbSize: CELL_DEFAULT,
  mapThumbSize: CELL_DEFAULT_MAP,
  showInfo: false,
  exportChoice: { longEdge: 2048, format: "jpeg", quality: 85, stripLocation: false, target: null },
  slideInterval: 5,
  printLayout: "full",
  printMargins: true,
  slideCaptions: true,
  mapAllowed: false,
  mapLayout: "grid",
  dayRange: "exact",
  faces: false,
  labels: true,
};

export const settings = $state<Settings>(structuredClone(DEFAULT_SETTINGS));

/** Whether the store was read. */
export const settingsMeta = $state({ loaded: !isTauri() });

const store = isTauri() ? new LazyStore("settings.json") : null;

export function isValid<K extends keyof Settings>(key: K, value: unknown): value is Settings[K] {
  return validators[key](value);
}

function apply<K extends keyof Settings>(key: K, value: unknown) {
  if (isValid(key, value)) {
    settings[key] = value;
    mirror(key, value);
  }
}

let loading: Promise<void> | null = null;

/** Reads the stored settings once; later calls wait for the same read. */
export function loadSettings(): Promise<void> {
  loading ??= read();
  return loading;
}

async function read(): Promise<void> {
  if (!store) return;
  await dropRemoved(store);
  for (const key of Object.keys(validators) as (keyof Settings)[]) {
    apply(key, await store.get(key));
    await store.onKeyChange(key, (v) => apply(key, v));
  }
  settingsMeta.loaded = true;
}

async function dropRemoved(s: LazyStore): Promise<void> {
  let changed = false;
  for (const key of REMOVED) {
    if (await s.delete(key)) changed = true;
    try {
      localStorage.removeItem(key);
    } catch {
      // storage disabled: nothing to remove
    }
  }
  if (changed) await s.save();
}

export async function setSetting<K extends keyof Settings>(key: K, value: Settings[K]): Promise<void> {
  apply(key, value);
  if (store) {
    await store.set(key, value);
    await store.save();
  }
}
