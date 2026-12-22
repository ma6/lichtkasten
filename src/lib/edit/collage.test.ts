import { describe, expect, it } from "vitest";
import { collageCells, layoutsFor, mosaicRows, swapped, today, type Cell } from "./collage";

const rounded = (cells: Cell[]) => cells.map((c) => [c.x, c.y, c.w, c.h].map(Math.round));

// The same numbers as the tests in src-tauri/src/edit/collage.rs.
describe("collage", () => {
  it("has the same gap between photos as at the edge", () => {
    expect(rounded(collageCells("row", 2, 1000, 500, 20))).toEqual([
      [20, 20, 470, 460],
      [510, 20, 470, 460],
    ]);
    expect(rounded(collageCells("column", 2, 1000, 500, 0))).toEqual([
      [0, 0, 1000, 250],
      [0, 250, 1000, 250],
    ]);
  });

  it("spreads a shorter last row of the grid", () => {
    expect(rounded(collageCells("grid", 5, 900, 600, 0))).toEqual([
      [0, 0, 300, 300],
      [300, 0, 300, 300],
      [600, 0, 300, 300],
      [0, 300, 450, 300],
      [450, 300, 450, 300],
    ]);
  });

  it("puts one photo large and the rest beside or below", () => {
    expect(rounded(collageCells("bigLeft", 3, 1000, 1000, 0))).toEqual([
      [0, 0, 620, 1000],
      [620, 0, 380, 500],
      [620, 500, 380, 500],
    ]);
    expect(rounded(collageCells("bigTop", 2, 1000, 1000, 0))).toEqual([
      [0, 0, 1000, 500],
      [0, 500, 1000, 500],
    ]);
  });

  it("never leaves a photo alone in a mosaic row", () => {
    expect(mosaicRows(7)).toEqual([2, 3, 2]);
    expect(mosaicRows(5)).toEqual([2, 3]);
    expect(mosaicRows(4)).toEqual([2, 2]);
    expect(mosaicRows(3)).toEqual([3]);
    expect(mosaicRows(6)).toEqual([2, 4]);
    expect(mosaicRows(9)).toEqual([2, 3, 2, 2]);
  });

  it("offers the layouts that suit the number of photos", () => {
    expect(layoutsFor(2)).toEqual(["grid", "row", "column", "bigLeft", "bigTop"]);
    expect(layoutsFor(9)).toEqual(["grid", "mosaic"]);
  });

  it("swaps photos and names the day", () => {
    expect(swapped(["a", "b", "c"], 0, 2)).toEqual(["c", "b", "a"]);
    expect(swapped(["a", "b"], 0, 5)).toEqual(["a", "b"]);
    expect(today(new Date(2026, 11, 22))).toBe("2026-12-22");
  });
});
