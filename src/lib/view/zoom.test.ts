import { describe, expect, it } from "vitest";
import {
  clampPan,
  containSize,
  displaySize,
  fitRatio,
  panAfterZoom,
  percent,
  pinch,
  renditionSize,
  toggle,
  zoomIn,
  zoomOut,
} from "./zoom";

const photo = { width: 6000, height: 4000 };
const view = { width: 1200, height: 800 };

describe("fitRatio", () => {
  it("fits a large photo into the view, counting screen pixels", () => {
    expect(fitRatio(photo, view, 2)).toBeCloseTo(0.4);
    expect(fitRatio(photo, view, 1)).toBeCloseTo(0.2);
    expect(fitRatio({ width: 4000, height: 6000 }, view, 1)).toBeCloseTo(800 / 6000);
  });

  it("does not blow a small photo up beyond its size in points", () => {
    expect(fitRatio({ width: 300, height: 200 }, view, 2)).toBe(2);
  });

  it("survives nothing measured yet", () => {
    expect(fitRatio(photo, { width: 0, height: 0 }, 2)).toBe(1);
  });
});

describe("zoomIn and zoomOut", () => {
  it("step from fit to the next step and back to fit", () => {
    expect(zoomIn("fit", 0.4)).toBe(0.5);
    expect(zoomIn(0.5, 0.4)).toBe(0.67);
    expect(zoomOut(0.5, 0.4)).toBe("fit");
    expect(zoomOut(1, 0.4)).toBe(0.67);
  });

  it("stop at 400 %", () => {
    expect(zoomIn(4, 0.4)).toBe(4);
    expect(zoomIn(3.5, 0.4)).toBe(4);
  });

  it("skip a step that equals what is shown", () => {
    expect(zoomIn(0.33, 0.1)).toBe(0.5);
    expect(zoomIn(1 / 3, 0.1)).toBe(0.5);
  });

  it("go back to fit from below the smallest step", () => {
    expect(zoomOut(0.25, 0.1)).toBe("fit");
    expect(zoomOut("fit", 0.1)).toBe("fit");
  });
});

describe("toggle", () => {
  it("switches between fit and 100 %", () => {
    expect(toggle("fit", 0.4)).toBe(1);
    expect(toggle(1, 0.4)).toBe("fit");
    expect(toggle(2.5, 0.4)).toBe("fit");
  });

  it("stays at fit when fit already is 100 %", () => {
    expect(toggle("fit", 1)).toBe("fit");
  });
});

describe("pinch", () => {
  it("multiplies and stops at fit and at 400 %", () => {
    expect(pinch("fit", 0.4, 1.5)).toBeCloseTo(0.6);
    expect(pinch(0.6, 0.4, 0.5)).toBe("fit");
    expect(pinch(3, 0.4, 2)).toBe(4);
  });
});

describe("panning", () => {
  it("keeps the photo over the view", () => {
    expect(clampPan(500, 1600, 1000)).toBe(300);
    expect(clampPan(-500, 1600, 1000)).toBe(-300);
    expect(clampPan(100, 800, 1000)).toBe(0);
  });

  it("keeps the point under the pointer in place when zooming", () => {
    // Pointer 100 px right of centre, photo not panned, zoom × 2.
    expect(panAfterZoom(0, 100, 1, 2)).toBe(-100);
    // Zooming at the centre keeps the offset proportional.
    expect(panAfterZoom(50, 0, 1, 2)).toBe(100);
  });

  it("computes the size on screen", () => {
    expect(displaySize(photo, 1, 2)).toEqual({ width: 3000, height: 2000 });
  });
});

describe("containSize", () => {
  it("fits a video into the view, also a small one", () => {
    expect(containSize({ width: 1920, height: 1080 }, view)).toEqual({ width: 1200, height: 675 });
    expect(containSize({ width: 300, height: 400 }, view)).toEqual({ width: 600, height: 800 });
  });

  it("is null while a size is unknown", () => {
    expect(containSize({ width: 0, height: 0 }, view)).toBeNull();
    expect(containSize(photo, { width: 0, height: 0 })).toBeNull();
  });
});

describe("renditionSize", () => {
  it("picks the smallest size that fills the screen", () => {
    expect(renditionSize({ width: 1200, height: 800 }, 2)).toBe(2560);
    expect(renditionSize({ width: 1200, height: 800 }, 1)).toBe(1280);
    expect(renditionSize({ width: 3000, height: 1800 }, 2)).toBe("full");
  });
});

it("rounds the percentage", () => {
  expect(percent(0.666)).toBe(67);
});
