// Selecting photos in the grid (#37), as in the Finder and Apple Photos:
// click selects one, ⌘-click adds or removes, ⇧-click selects a range from
// the anchor, ⇧ with the arrow keys drags the range along, ⌘A selects all.
// Pure functions over names, so selections survive sorting and deletion.

export interface Selection {
  /** The current photo: keyboard focus, single view, range end. */
  selected: string | null;
  /** Every selected photo; contains `selected` whenever it is set. */
  chosen: ReadonlySet<string>;
  /** Where a ⇧ range starts. */
  anchor: string | null;
}

export const EMPTY: Selection = { selected: null, chosen: new Set(), anchor: null };

/** Only this photo. */
export function only(name: string | null): Selection {
  return name === null ? EMPTY : { selected: name, chosen: new Set([name]), anchor: name };
}

function range(names: readonly string[], from: string | null, to: number): string[] {
  const start = from === null ? -1 : names.indexOf(from);
  if (start < 0) return [names[to]];
  return names.slice(Math.min(start, to), Math.max(start, to) + 1);
}

/** A click on the photo at `index`; `toggle` is ⌘, `extend` is ⇧. */
export function click(
  selection: Selection,
  names: readonly string[],
  index: number,
  { toggle = false, extend = false } = {},
): Selection {
  const name = names[index];
  if (name === undefined) return selection;
  if (extend && selection.anchor !== null) {
    const span = range(names, selection.anchor, index);
    const chosen = toggle ? new Set([...selection.chosen, ...span]) : new Set(span);
    return { selected: name, chosen, anchor: selection.anchor };
  }
  if (toggle) {
    const chosen = new Set(selection.chosen);
    if (chosen.has(name)) {
      chosen.delete(name);
      // The current photo left the selection: the nearest chosen one in
      // grid order takes over.
      const rest = names.filter((n) => chosen.has(n));
      const after = rest.find((n) => names.indexOf(n) > index);
      const current = selection.selected === name ? (after ?? rest.at(-1) ?? null) : selection.selected;
      return { selected: current, chosen, anchor: current };
    }
    chosen.add(name);
    return { selected: name, chosen, anchor: name };
  }
  return only(name);
}

/** An arrow key (or Home, End, Page) moved to `index`; ⇧ extends the range. */
export function moveTo(selection: Selection, names: readonly string[], index: number, extend: boolean): Selection {
  const name = names[index];
  if (name === undefined) return selection;
  if (!extend) return only(name);
  const anchor = selection.anchor ?? selection.selected ?? name;
  return { selected: name, chosen: new Set(range(names, anchor, index)), anchor };
}

/** ⌘A. */
export function all(selection: Selection, names: readonly string[]): Selection {
  if (names.length === 0) return EMPTY;
  const current = selection.selected ?? names[0];
  return { selected: current, chosen: new Set(names), anchor: current };
}

/** The chosen photos in grid order. */
export function chosenInOrder(selection: Selection, names: readonly string[]): string[] {
  return names.filter((n) => selection.chosen.has(n));
}

/**
 * After photos left the folder: what remains selected, or else the photo
 * that followed the last one that left (else the one before).
 */
export function afterRemoval(selection: Selection, before: readonly string[], after: readonly string[]): Selection {
  const remaining = after.filter((n) => selection.chosen.has(n));
  if (remaining.length > 0) {
    const current = selection.selected !== null && after.includes(selection.selected) ? selection.selected : remaining[0];
    return { selected: current, chosen: new Set(remaining), anchor: current };
  }
  const kept = new Set(after);
  const lastGone = before.reduce((last, n, i) => (kept.has(n) ? last : i), -1);
  const next = before.slice(lastGone + 1).find((n) => kept.has(n)) ?? after.at(-1) ?? null;
  return only(next);
}

/**
 * A right-click on `name` (#38): inside the selection it keeps the
 * selection and makes `name` the current photo; outside it selects only
 * `name`, as in the Finder. The menu then acts on everything chosen.
 */
export function forMenu(selection: Selection, name: string): Selection {
  if (!selection.chosen.has(name)) return only(name);
  return { ...selection, selected: name };
}
