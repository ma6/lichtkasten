import { describe, expect, it } from "vitest";
import { clampCell, gridLayout, moveSelection, scrollTopFor, cachedSize, visibleRows } from "./layout";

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
  const layout = gridLayout(1000, 160, 4, 50_000); // rowHeight ≈ 167.3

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
  const layout = gridLayout(1000, 160, 4, 100);

  it("scrolls only as far as needed", () => {
    expect(scrollTopFor(0, 0, 600, layout)).toBe(0);
    expect(scrollTopFor(0, 500, 600, layout)).toBe(0);
    const row10 = 10 * layout.rowHeight;
    expect(scrollTopFor(60, 0, 600, layout)).toBeCloseTo(row10 + layout.size - 600);
    expect(scrollTopFor(60, row10 - 10, 600, layout)).toBe(row10 - 10);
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
  const move = (index: number, key: string) => moveSelection(index, key, 4, 10, 2);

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
    expect(moveSelection(0, "ArrowRight", 4, 0, 2)).toBeNull();
  });
});

describe("clampCell", () => {
  it("keeps the size in the slider's range", () => {
    expect(clampCell(10)).toBe(80);
    expect(clampCell(999)).toBe(320);
    expect(clampCell(160.4)).toBe(160);
  });
});
