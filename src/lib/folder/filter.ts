/**
 * The search field (#17): narrows the grid while typing. Each word must
 * match the file name, a tag, a person's name (#28), the caption (#80), the
 * place in English or German (#85), what is in the photo (#84, "Hund",
 * "beach") or the date taken ("2019", "2019-07", "2019-07-14"). Case and accents are ignored.
 * Pure, see filter.test.ts.
 */

import { dateOf } from "./sort";
import { labelsFor } from "$lib/search/labels";

interface Searchable {
  name: string;
  tags: string[];
  people?: string[];
  caption?: string;
  place?: { district?: { en: string; de: string }; city?: { en: string; de: string }; region?: { en: string; de: string }; country: string };
  taken: string | null;
  modified: number | null;
  /** What Vision saw in it (#84), label identifiers. */
  labels?: string[];
}

const DATE = /^\d{4}(-\d{1,2}(-\d{1,2})?)?$/;

/** Lower case without accents: "Über" and "uber" are the same. */
export function fold(text: string): string {
  return text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

const countryNames = new Map<string, string>();

/** A country's names in both languages of the app, "Portugal Portugal", "Deutschland Germany". */
function countryOf(code: string): string {
  let names = countryNames.get(code);
  if (names === undefined) {
    try {
      names = ["de", "en"].map((l) => new Intl.DisplayNames([l], { type: "region" }).of(code) ?? code).join(" ");
    } catch {
      names = code;
    }
    countryNames.set(code, names);
  }
  return names;
}

/** Everything the search finds a place by. */
function placeText(place: NonNullable<Searchable["place"]>): string {
  const parts = [place.district?.en, place.district?.de, place.city?.en, place.city?.de, place.region?.en, place.region?.de, countryOf(place.country)];
  return parts.filter(Boolean).join(" ");
}

/** "2019-7-4" as "2019-07-04", the form dates are compared in. */
function dateTerm(term: string): string {
  return term
    .split("-")
    .map((part, i) => (i === 0 ? part : part.padStart(2, "0")))
    .join("-");
}

export function terms(query: string): string[] {
  return fold(query).split(/\s+/).filter(Boolean);
}

interface Haystack {
  name: string;
  tags: string[];
  more: string;
  date: string;
}

/**
 * What an entry is found by, folded once (#87): entries are replaced, never
 * changed, so the same object always has the same text. Typing in a folder
 * of 50,000 photos then only compares, it no longer folds every name again.
 */
const haystacks = new WeakMap<object, Haystack>();

function haystackOf(entry: Searchable): Haystack {
  let h = haystacks.get(entry);
  if (h === undefined) {
    h = {
      name: fold(entry.name),
      tags: [...entry.tags, ...(entry.people ?? [])].map(fold),
      more: fold(`${entry.caption ?? ""} ${entry.place ? placeText(entry.place) : ""}`),
      date: dateOf(entry),
    };
    haystacks.set(entry, h);
  }
  return h;
}

/** Whether one of `labels` is meant by `word` (#84). */
function seen(labels: readonly string[] | undefined, word: string): boolean {
  if (!labels?.length) return false;
  const meant = labelsFor(word);
  return meant.size > 0 && labels.some((id) => meant.has(id));
}

export function matches(entry: Searchable, words: readonly string[], byContent = true): boolean {
  if (words.length === 0) return true;
  const { name, tags, more, date } = haystackOf(entry);
  return words.every(
    (word) =>
      name.includes(word) ||
      tags.some((tag) => tag.includes(word)) ||
      more.includes(word) ||
      (DATE.test(word) && date.startsWith(dateTerm(word))) ||
      (byContent && seen(entry.labels, word)),
  );
}

/**
 * The entries that match `query`, in their order; all for an empty one.
 * Without `byContent` (the setting is off, #84) labels are not searched.
 */
export function filterEntries<T extends Searchable>(entries: readonly T[], query: string, byContent = true): readonly T[] {
  const words = terms(query);
  return words.length === 0 ? entries : entries.filter((e) => matches(e, words, byContent));
}
