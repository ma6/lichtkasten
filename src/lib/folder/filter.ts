/**
 * The search field (#17): narrows the grid while typing. Each word must
 * match the file name, a tag, a person's name (#28), the caption (#80) or the
 * date taken ("2019", "2019-07", "2019-07-14"). Case and accents are ignored.
 * Pure, see filter.test.ts.
 */

import { dateOf } from "./sort";

interface Searchable {
  name: string;
  tags: string[];
  people?: string[];
  caption?: string;
  taken: string | null;
  modified: number | null;
}

const DATE = /^\d{4}(-\d{1,2}(-\d{1,2})?)?$/;

/** Lower case without accents: "Über" and "uber" are the same. */
export function fold(text: string): string {
  return text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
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

export function matches(entry: Searchable, words: readonly string[]): boolean {
  if (words.length === 0) return true;
  const name = fold(entry.name);
  const tags = [...entry.tags, ...(entry.people ?? [])].map(fold);
  const caption = fold(entry.caption ?? "");
  const date = dateOf(entry);
  return words.every(
    (word) =>
      name.includes(word) ||
      tags.some((tag) => tag.includes(word)) ||
      caption.includes(word) ||
      (DATE.test(word) && date.startsWith(dateTerm(word))),
  );
}

/** The entries that match `query`, in their order; all for an empty one. */
export function filterEntries<T extends Searchable>(entries: readonly T[], query: string): readonly T[] {
  const words = terms(query);
  return words.length === 0 ? entries : entries.filter((e) => matches(e, words));
}
