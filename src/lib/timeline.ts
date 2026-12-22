/**
 * The timeline (#31): photos of the saved folders by month, newest first,
 * and the years beside the grid. Pure, see timeline.test.ts.
 */
import { dateOf } from "./folder/sort";

/** The month a photo belongs to, `2024-07`; by its last change if it has no date. "" if neither. */
export function monthKey(entry: { taken: string | null; modified: number | null }): string {
  return dateOf(entry).slice(0, 7);
}

/** "Juli 2024" or "July 2024"; "" stays the heading of photos without any date. */
export function monthLabel(key: string, locale: string, unknown: string): string {
  const match = /^(\d{4})-(\d{2})$/.exec(key);
  if (!match) return unknown;
  const date = new Date(Number(match[1]), Number(match[2]) - 1, 1);
  return new Intl.DateTimeFormat(locale, { month: "long", year: "numeric" }).format(date);
}

/** The year of a month key, `2024`; "" for none. */
export function yearOf(key: string): string {
  return /^\d{4}-/.test(key) ? key.slice(0, 4) : "";
}

/** Each year once, in the order the months come, with the first month it starts at. */
export function yearMarks(keys: readonly string[]): { year: string; key: string }[] {
  const marks: { year: string; key: string }[] = [];
  for (const key of keys) {
    const year = yearOf(key);
    if (year !== "" && marks.at(-1)?.year !== year) marks.push({ year, key });
  }
  return marks;
}

/** The mark under a point of the bar: `fraction` 0 (top) to 1 (bottom). */
export function markAt<T>(marks: readonly T[], fraction: number): T | undefined {
  if (marks.length === 0) return undefined;
  const i = Math.floor(Math.min(Math.max(fraction, 0), 0.9999) * marks.length);
  return marks[i];
}
