/**
 * Measurement for large folders (#87), not run by `npm test`:
 * `LK_PERF=1 npx vitest run src/lib/perf.test.ts`, see docs/entwicklung.md.
 * Replays with 50,000 entries what the grid does on opening, while the
 * index sends capture dates, and on every key press in the search field.
 */
import { describe, expect, it } from "vitest";
import { applyTaken, flushIndexUpdates, folder, onIndexUpdated, visible, type Entry } from "$lib/folder/folder.svelte";
import { filterEntries } from "$lib/folder/filter";
import { groupByDir, sortEntries } from "$lib/folder/sort";
import { sectionLayout } from "$lib/grid/layout";

const COUNT = 50_000;
const BATCH = 200;

function entries(count: number): Entry[] {
  return Array.from({ length: count }, (_, i) => ({
    name: `IMG_${String(i).padStart(5, "0")}.jpg`,
    kind: "image",
    size: 100_000 + i,
    modified: 1_600_000_000_000 + i * 60_000,
    hasSidecar: i % 10 === 0,
    rating: i % 6,
    taken: null,
    tags: i % 10 === 0 ? ["Urlaub", "Meer"] : [],
    albums: [],
    edit: null,
    place: i % 4 === 0 ? undefined : { city: { en: "Lisbon", de: "Lissabon" }, region: { en: "Lisbon", de: "Lissabon" }, country: "PT" },
  }));
}

/** Milliseconds `f` takes, the best of `runs`. */
function time(f: () => unknown, runs = 3): number {
  let best = Infinity;
  for (let i = 0; i < runs; i++) {
    const start = performance.now();
    f();
    best = Math.min(best, performance.now() - start);
  }
  return Math.round(best * 10) / 10;
}

describe.skipIf(!process.env.LK_PERF)("50,000 entries (#87)", () => {
  const list = entries(COUNT);
  const sorted = sortEntries(list, { key: "name", desc: false });
  const report: Record<string, number> = {};

  it("measures", () => {
    report["sort by name"] = time(() => sortEntries(list, { key: "name", desc: false }));
    report["sort by date"] = time(() => sortEntries(list, { key: "taken", desc: false }));
    report["subfolders"] = time(() => groupByDir(sorted));
    report["search, one letter"] = time(() => filterEntries(sorted, "i"));
    report["search, a word"] = time(() => filterEntries(sorted, "urlaub"));
    report["search, a place"] = time(() => filterEntries(sorted, "lissabon"));
    report["search, a year"] = time(() => filterEntries(sorted, "2021"));
    report["layout"] = time(() => sectionLayout(1200, 160, 4, [{ dir: "", count: COUNT }], false));

    // What the grid recomputes for one batch of capture dates from the index.
    const update = { folder: "/f", entries: sorted.slice(0, BATCH).map((e, i) => ({ name: e.name, taken: `2020-01-01T00:00:${String(i % 60).padStart(2, "0")}` })) };
    report["one index batch: apply"] = time(() => applyTaken(sorted, update));
    report["one index batch: apply, sort, search, layout"] = time(() => {
      const next = applyTaken(sorted, update) ?? sorted;
      const shown = filterEntries(sortEntries(next, { key: "name", desc: false }), "");
      sectionLayout(1200, 160, 4, [{ dir: "", count: shown.length }], false);
    });
    report["all index batches (×250)"] = Math.round(report["one index batch: apply, sort, search, layout"] * (COUNT / BATCH));

    // The same through the app's state, as the grid sees it.
    report["state: open, first visible"] = time(() => {
      folder.entries = [];
      visible();
      folder.entries = sorted;
      return visible().length;
    }, 1);
    folder.path = "/f";
    const heap = process.memoryUsage().heapUsed;
    const start = performance.now();
    for (let b = 0; b < COUNT / BATCH; b++) {
      onIndexUpdated({ folder: "/f", entries: sorted.slice(b * BATCH, (b + 1) * BATCH).map((e) => ({ name: e.name, taken: "2021-05-05T10:00:00" })) });
      // The grid takes them every 250 ms; the index reads about 2,000 in that time.
      if (b % 10 === 9) {
        flushIndexUpdates();
        visible();
      }
    }
    report["state: all index batches (×250)"] = Math.round(performance.now() - start);
    report["state: heap growth, MB"] = Math.round((process.memoryUsage().heapUsed - heap) / 1e6);
    report["state: search, a word"] = time(() => {
      folder.query = folder.query === "urlaub" ? "meer" : "urlaub";
      return visible().length;
    });

    console.table(report);
    expect(Object.keys(report).length).toBeGreaterThan(0);
  });
});
