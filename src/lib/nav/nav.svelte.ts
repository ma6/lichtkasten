// The way back (#97) for this session: nothing of it is stored.

import { pop, push, type Place, type Screen, type Spot } from "./history";

let screens = $state.raw<Screen[]>([]);
/** The screen being brought back, while its folder is still read. */
let restoring = $state.raw<Screen | null>(null);
let describe: () => Screen | null = () => null;
/** Counts steps, so what a slow folder brings after the next step is dropped. */
let steps = 0;
/** The last step was made with the arrow keys in the folder tree. */
let browsing = false;

/** The main window says how to describe what it shows; null: nothing worth going back to. */
export function describeWith(fn: () => Screen | null): void {
  describe = fn;
}

/**
 * Call before showing another screen, while the old one is still there.
 * `browse`: the arrow keys in the folder tree; a run of them is one step.
 * Returns the number of this step, for `isCurrent`.
 */
export function leave({ browse = false } = {}): number {
  if (!(browse && browsing)) {
    const screen = restoring ?? describe();
    if (screen) screens = push(screens, screen);
  }
  browsing = browse;
  restoring = null;
  return ++steps;
}

/** Whether nothing else was opened since that step. */
export function isCurrent(step: number): boolean {
  return step === steps;
}

/** Where "Back" leads from `here`, or null. */
export function backTarget(here: Spot, exists: (place: Place) => boolean): Screen | null {
  return pop(screens, restoring ?? here, exists)?.screen ?? null;
}

/** Takes the step back; the caller shows the screen and then calls `arrived`. */
export function takeBack(here: Spot, exists: (place: Place) => boolean): { screen: Screen; step: number } | null {
  const found = pop(screens, restoring ?? here, exists);
  if (!found) return null;
  screens = found.rest;
  restoring = found.screen;
  browsing = false;
  return { screen: found.screen, step: ++steps };
}

export function arrived(step: number): void {
  if (isCurrent(step)) restoring = null;
}
