import { describe, expect, it } from "vitest";
import {
  NNBSP,
  formatAperture,
  formatCoordinates,
  formatDateTime,
  formatExposure,
  formatFileSize,
  formatFocalLength,
  formatMegapixels,
  formatNumber,
  formatPercent, formatPlace } from "./format";

describe("format", () => {
  it("uses locale separators", () => {
    expect(formatNumber(1234.56, "de")).toBe("1.234,6");
    expect(formatNumber(1234.56, "en")).toBe("1,234.6");
  });

  it("formats a ratio as percent with a narrow no-break space", () => {
    expect(formatPercent(0.42, "de")).toBe(`42${NNBSP}%`);
    expect(formatPercent(0.195, "en")).toBe(`20${NNBSP}%`);
  });

  it("formats file sizes with decimal units", () => {
    expect(formatFileSize(512, "de")).toBe(`512${NNBSP}B`);
    expect(formatFileSize(1_620_000_000, "de")).toBe(`1,6${NNBSP}GB`);
    expect(formatFileSize(1_620_000_000, "en")).toBe(`1.6${NNBSP}GB`);
  });

  it("shows the time taken as the camera's clock said, in any time zone", () => {
    const de = formatDateTime("2023-08-12T14:32:10", "de");
    expect(de).toContain("12. August 2023");
    expect(de).toContain("14:32");
    expect(formatDateTime("2023-08-12T14:32:10", "en")).toContain("12 August 2023");
    expect(formatDateTime("not a date", "de")).toBe("not a date");
  });

  it("formats aperture, exposure and focal length as cameras show them", () => {
    expect(formatAperture(2.8, "de")).toBe("f/2,8");
    expect(formatAperture(8, "en")).toBe("f/8");
    expect(formatExposure(0.004, "de")).toBe(`1/250${NNBSP}s`);
    expect(formatExposure(1 / 3, "en")).toBe(`1/3${NNBSP}s`);
    expect(formatExposure(2, "de")).toBe(`2${NNBSP}s`);
    expect(formatExposure(0.6, "en")).toBe(`0.6${NNBSP}s`);
    expect(formatExposure(1 / 8000, "de")).toBe(`1/8000${NNBSP}s`);
    expect(formatFocalLength(5.7, "de")).toBe(`5,7${NNBSP}mm`);
  });

  it("formats megapixels", () => {
    expect(formatMegapixels(4032, 3024, "de")).toBe(`12${NNBSP}MP`);
    expect(formatMegapixels(1600, 1067, "en")).toBe(`1.7${NNBSP}MP`);
  });

  it("formats coordinates with the compass letters of the language", () => {
    expect(formatCoordinates(52.52, 13.405, "de")).toBe(`52,5200°${NNBSP}N, 13,4050°${NNBSP}O`);
    expect(formatCoordinates(-33.8688, -151.2093, "en")).toBe(`33.8688°${NNBSP}S, 151.2093°${NNBSP}W`);
  });
});

describe("formatPlace (#85)", () => {
  const place = { city: { en: "Munich", de: "München" }, region: { en: "Bavaria", de: "Bayern" }, country: "DE" };
  it("names town, region and country in the language of the app", () => {
    expect(formatPlace(place, "de")).toBe("München, Bayern, Deutschland");
    expect(formatPlace(place, "en")).toBe("Munich, Bavaria, Germany");
  });
  it("puts the section before its city", () => {
    const section = { district: { en: "Warnemünde", de: "Warnemünde" }, city: { en: "Rostock", de: "Rostock" }, country: "DE" };
    expect(formatPlace(section, "de")).toBe("Warnemünde, Rostock, Deutschland");
  });
  it("says each name once and leaves out what is missing", () => {
    expect(formatPlace({ city: { en: "Porto", de: "Porto" }, region: { en: "Porto", de: "Porto" }, country: "PT" }, "de")).toBe("Porto, Portugal");
    expect(formatPlace({ country: "PT" }, "en")).toBe("Portugal");
  });
});
