import { describe, expect, it } from "vitest";
import { markAt, monthKey, monthLabel, yearMarks, yearOf } from "./timeline";

describe("timeline", () => {
  it("puts a photo into the month it was taken, else the month it was changed", () => {
    expect(monthKey({ taken: "2024-07-14T10:00:00", modified: 0 })).toBe("2024-07");
    expect(monthKey({ taken: null, modified: new Date(2021, 2, 5).getTime() })).toBe("2021-03");
    expect(monthKey({ taken: null, modified: null })).toBe("");
  });

  it("names months in the language of the app", () => {
    expect(monthLabel("2024-07", "de", "?")).toBe("Juli 2024");
    expect(monthLabel("2024-07", "en", "?")).toBe("July 2024");
    expect(monthLabel("", "de", "Ohne Datum")).toBe("Ohne Datum");
  });

  it("lists each year once where it starts", () => {
    expect(yearOf("2024-07")).toBe("2024");
    expect(yearMarks(["2024-07", "2024-03", "2023-12", "2021-01", ""])).toEqual([
      { year: "2024", key: "2024-07" },
      { year: "2023", key: "2023-12" },
      { year: "2021", key: "2021-01" },
    ]);
  });

  it("finds the year under the pointer", () => {
    const marks = ["2024", "2023", "2022", "2021"];
    expect(markAt(marks, 0)).toBe("2024");
    expect(markAt(marks, 0.3)).toBe("2023");
    expect(markAt(marks, 1)).toBe("2021");
    expect(markAt(marks, -2)).toBe("2024");
    expect(markAt([], 0.5)).toBeUndefined();
  });
});
