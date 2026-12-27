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

/** Photos of one earlier year taken on or around today's day (#83), oldest first. */
export interface DayYear<T> {
  year: number;
  /** How many years ago: 1, 2, …; 0 for a chosen day of this year (#112). */
  ago: number;
  entries: T[];
}

/** A day of the year without the year, both from 1 (#112). */
export interface MonthDay {
  month: number;
  day: number;
}

export function monthDayOf(date: Date): MonthDay {
  return { month: date.getMonth() + 1, day: date.getDate() };
}

/** 2000 was a leap year, so 29 February is a day like any other. */
const ANY_YEAR = 2000;

export function daysIn(month: number): number {
  return new Date(ANY_YEAR, month, 0).getDate();
}

/** So many days on or back, from 31 December on to 1 January. */
export function stepDay(from: MonthDay, days: number): MonthDay {
  return monthDayOf(new Date(ANY_YEAR, from.month - 1, from.day + days));
}

/** "15. Juli" or "July 15". */
export function dayLabel({ month, day }: MonthDay, locale: string): string {
  return new Intl.DateTimeFormat(locale, { day: "numeric", month: "long" }).format(new Date(ANY_YEAR, month - 1, day));
}

export function monthName(month: number, locale: string): string {
  return new Intl.DateTimeFormat(locale, { month: "long" }).format(new Date(ANY_YEAR, month - 1, 1));
}

/** Days before and after today's day that come along with "± 3 Days" (#111). */
export const DAYS_AROUND = 3;

const DAY_MS = 86_400_000;

function isLeap(year: number): boolean {
  return (year % 4 === 0 && year % 100 !== 0) || year % 400 === 0;
}

/**
 * The anniversary of `on` a capture date is nearest to: its year and
 * how many days lie between. Around New Year that can be the year before or
 * after the photo's own. Whole days in UTC, so summer time does not matter.
 */
function nearestDay(taken: string | null, on: MonthDay): { year: number; days: number } | null {
  const match = taken && /^(\d{4})-(\d{2})-(\d{2})T/.exec(taken);
  if (!match) return null;
  const own = Number(match[1]);
  const at = Date.UTC(own, Number(match[2]) - 1, Number(match[3]));
  return [own - 1, own, own + 1]
    .map((year) => ({ year, days: Math.abs(at - Date.UTC(year, on.month - 1, on.day)) / DAY_MS }))
    .reduce((best, next) => (next.days < best.days ? next : best));
}

/** The year a photo of "On This Day" is shown under, `2024`; "" without a capture date. */
export function dayYearKey(entry: { taken: string | null }, on: MonthDay): string {
  return String(nearestDay(entry.taken, on)?.year ?? "");
}

/**
 * "On This Day" (#83): photos taken on today's month and day in earlier
 * years, by year, newest year first, each year in the order of the day.
 * Only photos with a capture date count; a changed file says nothing about
 * when it was taken. On 28 February of a year without 29 February, photos
 * of the 29th come along, so they are not left out for three years.
 * `spread` takes in that many days before and after as well (#111).
 * `chosen` is another day than today (#112); if it is over this year, this
 * year's photos come along.
 */
export function onThisDay<T extends { taken: string | null }>(
  entries: readonly T[],
  today: Date,
  spread = 0,
  chosen?: MonthDay,
): DayYear<T>[] {
  const year = today.getFullYear();
  const now = monthDayOf(today);
  const on = chosen ?? now;
  const { month, day } = on;
  const over = month < now.month || (month === now.month && day < now.day);
  const last = over ? year : year - 1;
  const pad = (n: number) => String(n).padStart(2, "0");
  const days = new Set([`${pad(month)}-${pad(day)}`]);
  if (!chosen && month === 2 && day === 28 && !isLeap(year)) days.add("02-29");
  const byYear = new Map<number, T[]>();
  for (const entry of entries) {
    const near = nearestDay(entry.taken, on);
    if (!near || near.year > last) continue;
    if (spread > 0 ? near.days > spread : !days.has(entry.taken?.slice(5, 10) ?? "")) continue;
    byYear.set(near.year, [...(byYear.get(near.year) ?? []), entry]);
  }
  return [...byYear.entries()]
    .sort(([a], [b]) => b - a)
    .map(([y, list]) => ({
      year: y,
      ago: year - y,
      entries: [...list].sort((a, b) => (a.taken ?? "").localeCompare(b.taken ?? "")),
    }));
}
