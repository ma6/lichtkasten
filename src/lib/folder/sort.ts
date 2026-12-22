/**
 * The order of the grid (#13): by name as the Finder sorts, by the date the
 * photo was taken, or by size, each way round. Pure, see sort.test.ts.
 */

export type SortKey = "name" | "taken" | "size";

export interface SortOrder {
  key: SortKey;
  desc: boolean;
}

export const DEFAULT_SORT: SortOrder = { key: "name", desc: false };

const KEYS: readonly SortKey[] = ["name", "taken", "size"];

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

interface Sortable {
  name: string;
  size: number;
  modified: number | null;
  taken: string | null;
}

/** A sort order as stored in `.lichtkasten`; anything odd is the default. */
export function parseSort(value: unknown): SortOrder {
  if (typeof value !== "object" || value === null) return DEFAULT_SORT;
  const { key, desc } = value as Record<string, unknown>;
  if (!KEYS.includes(key as SortKey)) return DEFAULT_SORT;
  return { key: key as SortKey, desc: desc === true };
}

export function isDefaultSort(order: SortOrder): boolean {
  return order.key === DEFAULT_SORT.key && order.desc === DEFAULT_SORT.desc;
}

const pad = (n: number, width = 2) => String(n).padStart(width, "0");

/**
 * When the photo was taken, as `2023-08-12T14:32:10` in the camera's local
 * time; without one, the file's last change in local time, so both compare
 * as text. "" when neither is known.
 */
export function dateOf(entry: Pick<Sortable, "taken" | "modified">): string {
  if (entry.taken) return entry.taken;
  if (entry.modified === null) return "";
  const d = new Date(entry.modified);
  return (
    `${pad(d.getFullYear(), 4)}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}` +
    `T${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`
  );
}

/** A new list in `order`; equal ones keep name order, so it stays stable. */
export function sortEntries<T extends Sortable>(entries: readonly T[], order: SortOrder): T[] {
  const byName = (a: T, b: T) => collator.compare(a.name, b.name);
  const primary: (a: T, b: T) => number =
    order.key === "taken"
      ? (a, b) => {
          const [x, y] = [dateOf(a), dateOf(b)];
          // Unknown dates go last either way round.
          if (x === "" || y === "") return x === y ? 0 : x === "" ? 1 : -1;
          return order.desc ? y.localeCompare(x) : x.localeCompare(y);
        }
      : order.key === "size"
        ? (a, b) => (order.desc ? b.size - a.size : a.size - b.size)
        : (a, b) => (order.desc ? -byName(a, b) : byName(a, b));
  return [...entries].sort((a, b) => primary(a, b) || byName(a, b));
}

/** The folder of a name below the open folder: "" or `2023/Urlaub` (#14). */
export function dirOf(name: string): string {
  return name.slice(0, Math.max(0, name.lastIndexOf("/")));
}

/**
 * With subfolders (#14): the folder itself first, then its subfolders by
 * name, each keeping the order it had. Stable, so the sort order holds
 * inside each folder.
 */
export function groupByDir<T extends { name: string }>(entries: readonly T[]): T[] {
  const dirs = new Map<string, number>();
  const sorted = [...new Set(entries.map((e) => dirOf(e.name)))].sort((a, b) =>
    a === "" ? -1 : b === "" ? 1 : collator.compare(a, b),
  );
  sorted.forEach((dir, i) => dirs.set(dir, i));
  return [...entries].sort((a, b) => (dirs.get(dirOf(a.name)) ?? 0) - (dirs.get(dirOf(b.name)) ?? 0));
}
