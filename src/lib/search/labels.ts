/**
 * Finding photos by what is in them (#84): which of Vision's labels a
 * search word means. Each label has its German names from labels-de.txt
 * and English ones from its identifier (`sunset_sunrise`: "sunset",
 * "sunrise"). Pure, see labels.test.ts; docs/plaene/inhalt-suchen.md.
 */
import table from "./labels-de.txt?raw";
import { fold } from "$lib/folder/filter";

/** Parts of identifiers that are no name of their own. */
const NOT_NAMES = new Set(["other", "real", "regular", "processed", "natural", "single", "room"]);

/** Every label with the words of its names, folded. */
export function parseTable(text: string): Map<string, string[]> {
  const labels = new Map<string, string[]>();
  for (const line of text.split("\n")) {
    if (line.startsWith("#") || !line.includes(":")) continue;
    const [id, names] = [line.slice(0, line.indexOf(":")).trim(), line.slice(line.indexOf(":") + 1)];
    const english = id.split("_").filter((w) => !NOT_NAMES.has(w));
    const german = names.split(",").flatMap((name) => name.trim().split(/[\s-]+/));
    labels.set(id, [...new Set([...english, ...german].filter(Boolean).map(fold))]);
  }
  return labels;
}

/** Endings of plurals: Hunde, Katzen, Kinder, dogs, boxes. */
const PLURALS = new Set(["e", "n", "s", "en", "er", "es", "se"]);

/**
 * Whether `word` means `name`: a name that begins with it ("stra" for
 * Strand), or the name with a plural ending ("hunde" for Hund, "dogs" for
 * dog), so plurals find their label.
 */
export function wordMeans(word: string, name: string): boolean {
  return name.startsWith(word) || (name.length >= 3 && word.startsWith(name) && PLURALS.has(word.slice(name.length)));
}

let labels: Map<string, string[]> | null = null;
const cache = new Map<string, ReadonlySet<string>>();

/** The labels `word` (folded) means; the same set for the same word. */
export function labelsFor(word: string): ReadonlySet<string> {
  let found = cache.get(word);
  if (found === undefined) {
    labels ??= parseTable(table);
    const ids = new Set<string>();
    // One letter would mean hundreds of labels: only from two on.
    if (word.length >= 2) {
      for (const [id, names] of labels) if (names.some((name) => wordMeans(word, name))) ids.add(id);
    }
    found = ids;
    if (cache.size > 500) cache.clear();
    cache.set(word, found);
  }
  return found;
}
