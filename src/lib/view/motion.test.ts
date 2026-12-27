import { describe, expect, it } from "vitest";
import { playsOnSelect } from "./motion";

describe("playsOnSelect", () => {
  const calm = { reduced: false, hovered: false };

  it("plays Live and Motion Photos, nothing else", () => {
    expect(playsOnSelect({ live: "IMG_1.MOV" }, calm)).toBe(true);
    expect(playsOnSelect({ motion: true }, calm)).toBe(true);
    expect(playsOnSelect({}, calm)).toBe(false);
  });

  it("stays still with Reduce Motion", () => {
    expect(playsOnSelect({ motion: true }, { ...calm, reduced: true })).toBe(false);
  });

  it("does not start again what the resting pointer started", () => {
    expect(playsOnSelect({ motion: true }, { ...calm, hovered: true })).toBe(false);
  });
});
