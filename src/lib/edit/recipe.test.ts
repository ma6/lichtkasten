import { describe, expect, it } from "vitest";
import {
  ORIGINAL,
  Steps,
  aspectOf,
  turnable,
  complete,
  coverScale,
  dragCrop,
  fitAspect,
  isOriginal,
  rotated,
  toOriginal,
  toResult,
  type Recipe,
} from "./recipe";

const near = (a: number, b: number) => expect(Math.abs(a - b)).toBeLessThan(1e-9);

describe("recipe", () => {
  it("fills what Rust leaves out", () => {
    const r = complete({ rotate: 90 });
    expect(r.exposure).toBe(0);
    expect(r.redEyes).toEqual([]);
    expect(isOriginal(complete(null))).toBe(true);
    expect(isOriginal(r)).toBe(false);
  });

  it("turns the crop with the picture, as Rust does", () => {
    const r = rotated(complete({ crop: { x: 0.1, y: 0.2, w: 0.3, h: 0.4 } }), 1);
    expect(r.rotate).toBe(90);
    near(r.crop!.x, 0.4);
    near(r.crop!.y, 0.1);
    expect([r.crop!.w, r.crop!.h]).toEqual([0.4, 0.3]);
    const back = rotated(r, -1);
    expect(back.rotate).toBe(0);
    near(back.crop!.x, 0.1);
    expect(rotated(complete({}), 4).rotate).toBe(0);
  });

  it("zooms like Rust when straightening", () => {
    expect(coverScale(4, 3, 0)).toBe(1);
    expect(coverScale(4, 3, 10)).toBeCloseTo(1.2163, 3);
    expect(coverScale(4, 3, -10)).toBe(coverScale(4, 3, 10));
  });

  it("maps points between original and result both ways", () => {
    const recipe: Recipe = { ...complete({}), rotate: 90, straighten: 7, crop: { x: 0.2, y: 0.1, w: 0.5, h: 0.6 } };
    for (const p of [
      { x: 0.3, y: 0.4 },
      { x: 0.5, y: 0.5 },
      { x: 0.9, y: 0.1 },
    ]) {
      const there = toResult(p, recipe, 0.75);
      const back = toOriginal(there, recipe, 0.75);
      near(back.x, p.x);
      near(back.y, p.y);
    }
    // A quarter turn clockwise moves the top left corner to the top right.
    const turned = toResult({ x: 0, y: 0 }, { ...ORIGINAL, rotate: 90, redEyes: [] }, 0.75);
    near(turned.x, 1);
    near(turned.y, 0);
  });

  it("picks crop shapes in the frame's units", () => {
    expect(aspectOf("free", 1.5, false)).toBeNull();
    expect(aspectOf("1:1", 1.5, false)).toBeCloseTo(1 / 1.5);
    expect(aspectOf("original", 1.5, false)).toBe(1);
    expect(aspectOf("16:9", 1, true)).toBeCloseTo(9 / 16);
    expect(aspectOf("4:5", 1, false)).toBeCloseTo(0.8);
    expect(aspectOf("4:5", 1, true)).toBeCloseTo(0.8, 5);
    expect(aspectOf("2.39:1", 1.5, true)).toBeCloseTo(2.39 / 1.5);
    expect(aspectOf("9:16", 1, false)).toBeCloseTo(9 / 16);
    expect(turnable("4:3")).toBe(true);
    expect(turnable("1:1")).toBe(false);
    expect(turnable("1.91:1")).toBe(false);
    const square = fitAspect({ x: 0, y: 0, w: 1, h: 1 }, aspectOf("1:1", 1.5, false));
    near(square.w * 1.5, square.h);
    near(square.h, 1);
    near(square.x, (1 - square.w) / 2);
  });

  it("drags edges and corners inside the frame", () => {
    const start = { x: 0.2, y: 0.2, w: 0.5, h: 0.5 };
    expect(dragCrop(start, "move", 0.5, 0, null).x).toBe(0.5);
    const free = dragCrop(start, "se", 0.1, -0.1, null);
    near(free.w, 0.6);
    near(free.h, 0.4);
    expect(free.x).toBe(0.2);
    const wide = dragCrop(start, "e", 1, 0, null);
    near(wide.w, 0.8);
    const locked = dragCrop(start, "se", 0.2, 0, 1);
    near(locked.w, 0.7);
    near(locked.h, 0.7);
    const clamped = dragCrop(start, "se", 0.9, 0.9, 1);
    near(clamped.x + clamped.w, 1);
    near(clamped.w, clamped.h);
    const fromLeft = dragCrop(start, "nw", -0.1, -0.1, 1);
    near(fromLeft.x + fromLeft.w, 0.7);
    near(fromLeft.y + fromLeft.h, 0.7);
  });

  it("keeps steps for undo and redo", () => {
    const steps = new Steps(complete({}));
    steps.push({ ...complete({}), exposure: 0.5 });
    steps.push({ ...complete({}), exposure: 0.5 });
    expect(steps.canUndo).toBe(true);
    expect(steps.undo().exposure).toBe(0);
    expect(steps.canUndo).toBe(false);
    expect(steps.redo().exposure).toBe(0.5);
    steps.undo();
    steps.push({ ...complete({}), mono: true });
    expect(steps.canRedo).toBe(false);
  });
});
