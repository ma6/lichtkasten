// The way back (#97) for this session: nothing of it is stored. It begins
// anew with every main screen (#98): only a jump from one screen into
// another can be taken back.

import { pop, push, type Place, type Screen, type Spot } from "./history";

let screens = $state.raw<Screen[]>([]);
/** The screen being brought back, while its folder is still read. */
let restoring = $state.raw<Screen | null>(null);
let describe: () => Screen | null = () => null;
/** Counts steps, so what a slow folder brings after the next step is dropped. */
let steps = 0;

/** The main window says how to describe what it shows; null: nothing worth going back to. */
export function describeWith(fn: () => Screen | null): void {
  describe = fn;
}

/**
 * Call before jumping from this screen into another, while it is still there.
 * Returns the number of this step, for `isCurrent`.
 */
export function leave(): number {
  const screen = restoring ?? describe();
  if (screen) screens = push(screens, screen);
  restoring = null;
  return ++steps;
}

/** Call instead for a main screen (sidebar, menu, a folder opened): no way back from there. */
export function startOver(): number {
  screens = [];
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
  return { screen: found.screen, step: ++steps };
}

export function arrived(step: number): void {
  if (isCurrent(step)) restoring = null;
}
