import { describe, expect, it } from "vitest";
import { clampCell, gridLayout, moveSelection, returnScrollTop, scrollTopFor, cachedSize, sectionLayout, stickyHeading, visibleRows, HEADING_HEIGHT } from "./layout";

const plain = (width: number, cell: number, gap: number, count: number) =>
  sectionLayout(width, cell, gap, [{ dir: "", count }], false);

describe("gridLayout", () => {
  it("fits as many cells as possible and stretches them to the width", () => {
    const layout = gridLayout(1000, 160, 4, 50);
    expect(layout.cols).toBe(6);
    expect(layout.size).toBeCloseTo((1000 - 5 * 4) / 6);
    expect(layout.rows).toBe(9);
    expect(layout.height).toBeCloseTo(9 * layout.rowHeight - 4);
  });

  it("keeps at least one column and copes with no photos", () => {
    expect(gridLayout(50, 160, 4, 3).cols).toBe(1);
    expect(gridLayout(0, 160, 4, 3).size).toBe(1);
    const empty = gridLayout(1000, 160, 4, 0);
    expect(empty.rows).toBe(0);
    expect(empty.height).toBe(0);
  });
});

describe("visibleRows", () => {
  const layout = plain(1000, 160, 4, 50_000); // rowHeight ≈ 167.3

  it("renders the rows on screen plus a buffer", () => {
    expect(visibleRows(0, 600, layout, 2)).toEqual({ first: 0, last: 6 });
    const middle = visibleRows(100_000, 600, layout, 2);
    expect(middle.first).toBe(Math.floor(100_000 / layout.rowHeight) - 2);
    expect(middle.last - middle.first).toBeLessThan(12);
  });

  it("stops at the last row, also when bouncing past it", () => {
    const end = visibleRows(layout.height, 600, layout, 2);
    expect(end.last).toBe(layout.rows);
    expect(visibleRows(-50, 600, layout, 2).first).toBe(0);
  });
});

describe("scrollTopFor", () => {
  const layout = plain(1000, 160, 4, 100);

  it("scrolls only as far as needed", () => {
    expect(scrollTopFor(0, 0, 600, layout)).toBe(0);
    expect(scrollTopFor(0, 500, 600, layout)).toBe(0);
    const row10 = 10 * layout.rowHeight;
    expect(scrollTopFor(60, 0, 600, layout)).toBeCloseTo(row10 + layout.size - 600);
    expect(scrollTopFor(60, row10 - 10, 600, layout)).toBe(row10 - 10);
  });
});

describe("returnScrollTop", () => {
  const layout = plain(1000, 160, 4, 100);
  const row10 = 10 * layout.rowHeight;

  it("keeps the place when the photo shows there", () => {
    expect(returnScrollTop(60, row10 - 100, 600, layout)).toBe(row10 - 100);
  });

  it("puts the photo in the middle when it does not", () => {
    expect(returnScrollTop(60, 0, 600, layout)).toBeCloseTo(row10 - (600 - layout.size) / 2);
    expect(returnScrollTop(0, 2000, 600, layout)).toBe(0);
    expect(returnScrollTop(99, 0, 600, layout)).toBeCloseTo(layout.height - 600);
  });
});

describe("cachedSize", () => {
  it("picks the small size while its short edge is sharp, else the large one", () => {
    expect(cachedSize(100, 2)).toBe(320);
    expect(cachedSize(160, 2)).toBe(640);
    expect(cachedSize(200, 1)).toBe(320);
    expect(cachedSize(300, 1)).toBe(640);
  });
});

describe("moveSelection", () => {
  // 4 columns: width for 4 cells of 100 with gap 0.
  const layout = plain(400, 100, 0, 10);
  const move = (index: number, key: string) => moveSelection(index, key, layout, 10, 2);

  it("moves by one, by a row and by a page", () => {
    expect(move(5, "ArrowLeft")).toBe(4);
    expect(move(5, "ArrowRight")).toBe(6);
    expect(move(5, "ArrowUp")).toBe(1);
    expect(move(1, "ArrowDown")).toBe(5);
    expect(move(1, "PageDown")).toBe(9);
    expect(move(9, "PageUp")).toBe(1);
    expect(move(5, "Home")).toBe(0);
    expect(move(5, "End")).toBe(9);
  });

  it("stays inside the photos", () => {
    expect(move(0, "ArrowLeft")).toBe(0);
    expect(move(9, "ArrowRight")).toBe(9);
    expect(move(2, "ArrowUp")).toBe(2);
    expect(move(9, "ArrowDown")).toBe(9);
    // From a full row above a short last row, down goes to the last photo.
    expect(move(6, "ArrowDown")).toBe(9);
  });

  it("starts at the first photo and ignores other keys", () => {
    expect(move(-1, "ArrowRight")).toBe(0);
    expect(move(3, "a")).toBeNull();
    expect(moveSelection(0, "ArrowRight", plain(400, 100, 0, 0), 0, 2)).toBeNull();
  });
});

describe("sectionLayout", () => {
  // 4 columns; folder itself 5 photos, "2023" 2 photos.
  const layout = sectionLayout(400, 100, 0, [{ dir: "", count: 5 }, { dir: "2023", count: 2 }], true);

  it("starts each folder on a new row under its heading", () => {
    expect(layout.list.map((r) => r.heading ?? `${r.start}-${r.end}`)).toEqual(["", "0-4", "4-5", "2023", "5-7"]);
    expect(layout.list[3].top).toBe(HEADING_HEIGHT + 200);
    expect(layout.height).toBe(2 * HEADING_HEIGHT + 300);
  });

  it("keeps the column when moving up and down across a heading", () => {
    expect(moveSelection(4, "ArrowDown", layout, 7, 2)).toBe(5);
    expect(moveSelection(6, "ArrowUp", layout, 7, 2)).toBe(4);
    expect(moveSelection(2, "ArrowDown", layout, 7, 2)).toBe(4);
  });

  it("scrolls a group's first row into view with its heading", () => {
    expect(scrollTopFor(5, 1000, 200, layout)).toBe(HEADING_HEIGHT + 200);
  });

  it("finds the rows on screen by their height", () => {
    expect(visibleRows(0, 50, layout, 0)).toEqual({ first: 0, last: 2 });
    expect(visibleRows(HEADING_HEIGHT + 210, 10, layout, 0)).toEqual({ first: 3, last: 4 });
  });

  it("keeps a later row clear of a heading that stays at the top", () => {
    expect(scrollTopFor(4, 1000, 200, layout, HEADING_HEIGHT)).toBe(100);
    expect(scrollTopFor(0, 1000, 200, layout, HEADING_HEIGHT)).toBe(0);
  });

  it("keeps the heading above at the top until the next one pushes it up", () => {
    const headings = layout.list.filter((r) => r.heading !== null);
    expect(stickyHeading(headings, 0)).toBeNull();
    expect(stickyHeading(headings, 100)).toEqual({ heading: "", offset: 0 });
    expect(stickyHeading(headings, 220)).toEqual({ heading: "", offset: -20 });
    expect(stickyHeading(headings, 240)).toBeNull();
    expect(stickyHeading(headings, 300)).toEqual({ heading: "2023", offset: 0 });
  });

  it("makes room for larger headings", () => {
    const months = sectionLayout(400, 100, 0, [{ dir: "a", count: 1 }, { dir: "b", count: 1 }], true, 56);
    expect(months.list.map((r) => r.top)).toEqual([0, 56, 156, 212]);
  });
});

describe("clampCell", () => {
  it("keeps the size in the slider's range", () => {
    expect(clampCell(10)).toBe(80);
    expect(clampCell(999)).toBe(320);
    expect(clampCell(160.4)).toBe(160);
  });
});
