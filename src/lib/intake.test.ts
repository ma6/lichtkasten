import { describe, expect, it } from "vitest";
import { DEFAULT_INTAKE, exampleTarget, folderName } from "./intake.svelte";

describe("sorting in", () => {
  const date = new Date(2026, 11, 13, 9, 56, 20);

  it("shows where a photo goes for every choice", () => {
    expect(exampleTarget("ym", "date", date)).toBe("2026/12/IMG_20261213-095620.jpg");
    expect(exampleTarget("ymd", "date", date)).toBe("2026/2026-12-13/IMG_20261213-095620.jpg");
    expect(exampleTarget("y", "original", date)).toBe("2026/DSC_0042.jpg");
    expect(exampleTarget("flat", "original", date, "IMG_7", "heic")).toBe("IMG_7.heic");
  });

  it("keeps the originals unless chosen otherwise", () => {
    expect(DEFAULT_INTAKE.trashOriginals).toBe(false);
    expect(DEFAULT_INTAKE.watching).toBe(false);
  });

  it("names a folder by its last part", () => {
    expect(folderName("/Volumes/EOS_DIGITAL/DCIM/")).toBe("DCIM");
    expect(folderName("/Users/a/Bilder")).toBe("Bilder");
  });
});
