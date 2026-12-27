import { describe, expect, it } from "vitest";
import { DEFAULT_SETTINGS, isValid } from "./settings.svelte";

describe("settings", () => {
  it("accepts thumbnail sizes inside the slider's range only", () => {
    expect(isValid("thumbSize", DEFAULT_SETTINGS.thumbSize)).toBe(true);
    expect(isValid("thumbSize", 80)).toBe(true);
    expect(isValid("thumbSize", 320)).toBe(true);
    expect(isValid("thumbSize", 79)).toBe(false);
    expect(isValid("thumbSize", 321)).toBe(false);
    expect(isValid("thumbSize", 150.5)).toBe(false);
    expect(isValid("thumbSize", "160")).toBe(false);
    expect(isValid("mapThumbSize", DEFAULT_SETTINGS.mapThumbSize)).toBe(true);
    expect(isValid("mapThumbSize", 79)).toBe(false);
  });

  it("accepts export choices and slideshow intervals it can use", () => {
    expect(isValid("exportChoice", DEFAULT_SETTINGS.exportChoice)).toBe(true);
    expect(isValid("exportChoice", { ...DEFAULT_SETTINGS.exportChoice, longEdge: null, target: "/Bilder" })).toBe(true);
    expect(isValid("exportChoice", { ...DEFAULT_SETTINGS.exportChoice, format: "gif" })).toBe(false);
    expect(isValid("exportChoice", { ...DEFAULT_SETTINGS.exportChoice, quality: 0 })).toBe(false);
    expect(isValid("exportChoice", null)).toBe(false);
    expect(isValid("slideInterval", 5)).toBe(true);
    expect(isValid("slideInterval", 7)).toBe(false);
  });

  it("knows the two layouts of the map and starts with the grid", () => {
    expect(DEFAULT_SETTINGS.mapLayout).toBe("grid");
    expect(isValid("mapLayout", "strip")).toBe(true);
    expect(isValid("mapLayout", "list")).toBe(false);
  });

  it("starts On This Day with the exact day (#111)", () => {
    expect(DEFAULT_SETTINGS.dayRange).toBe("exact");
    expect(isValid("dayRange", "around")).toBe(true);
    expect(isValid("dayRange", 3)).toBe(false);
  });
});
