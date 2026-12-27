import { describe, expect, it } from "vitest";
import { dayLabel, dayYearKey, daysIn, markAt, monthDayOf, monthKey, monthLabel, onThisDay, stepDay, yearMarks, yearOf } from "./timeline";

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

describe("on this day (#83)", () => {
  const photo = (name: string, taken: string | null) => ({ name, taken });
  const today = new Date(2026, 11, 24, 9, 0);

  it("groups earlier years, newest first, and leaves out this year and undated photos", () => {
    const list = [
      photo("a", "2023-12-24T18:00:00"),
      photo("b", "2025-12-24T09:00:00"),
      photo("c", "2023-12-24T08:00:00"),
      photo("d", "2026-12-24T07:00:00"),
      photo("e", "2025-12-23T23:59:59"),
      photo("f", null),
    ];
    expect(onThisDay(list, today)).toEqual([
      { year: 2025, ago: 1, entries: [list[1]] },
      { year: 2023, ago: 3, entries: [list[2], list[0]] },
    ]);
  });

  it("is empty when nothing fits", () => {
    expect(onThisDay([photo("a", "2020-01-01T00:00:00")], today)).toEqual([]);
  });

  it("brings 29 February along on the 28th of a common year", () => {
    const list = [photo("leap", "2024-02-29T12:00:00"), photo("normal", "2023-02-28T12:00:00")];
    expect(onThisDay(list, new Date(2027, 1, 28)).map((y) => y.year)).toEqual([2024, 2023]);
    expect(onThisDay(list, new Date(2028, 1, 28)).map((y) => y.year)).toEqual([2023]);
    expect(onThisDay(list, new Date(2028, 1, 29)).map((y) => y.year)).toEqual([2024]);
  });

  it("takes in three days before and after, not four, across months (#111)", () => {
    const list = ["2025-02-25", "2025-02-26", "2025-03-01", "2025-03-04", "2025-03-05"].map((d) =>
      photo(d, `${d}T23:30:00`),
    );
    const found = onThisDay(list, new Date(2026, 2, 1, 0, 5), 3);
    expect(found).toEqual([{ year: 2025, ago: 1, entries: [list[1], list[2], list[3]] }]);
    expect(onThisDay(list, new Date(2026, 2, 1))).toEqual([{ year: 2025, ago: 1, entries: [list[2]] }]);
  });

  it("counts days around New Year to the nearest anniversary (#111)", () => {
    const list = [
      photo("jan 26", "2026-01-01T12:00:00"),
      photo("dec 25", "2025-12-30T12:00:00"),
      photo("dec 26", "2026-12-30T12:00:00"),
    ];
    const december = new Date(2026, 11, 30);
    expect(onThisDay(list, december, 3)).toEqual([{ year: 2025, ago: 1, entries: [list[1], list[0]] }]);
    expect(dayYearKey(list[0], monthDayOf(december))).toBe("2025");
    const january = new Date(2027, 0, 1);
    expect(onThisDay(list, january, 3)).toEqual([{ year: 2026, ago: 1, entries: [list[1], list[0]] }]);
    expect(dayYearKey(list[1], monthDayOf(january))).toBe("2026");
    expect(dayYearKey(photo("none", null), monthDayOf(january))).toBe("");
  });

  it("leaves out this year's days around today, and finds 29 February (#111)", () => {
    const list = [photo("now", "2027-02-26T12:00:00"), photo("leap", "2024-02-29T12:00:00")];
    expect(onThisDay(list, new Date(2027, 1, 27), 3).map((y) => y.year)).toEqual([2024]);
    expect(onThisDay(list, new Date(2028, 1, 29), 3).map((y) => y.year)).toEqual([2027, 2024]);
  });

  it("shows a chosen day, with this year's photos once it is over (#112)", () => {
    const list = [
      photo("jul 26", "2026-07-15T12:00:00"),
      photo("jul 24", "2024-07-15T12:00:00"),
      photo("dec 30, 26", "2026-12-30T12:00:00"),
      photo("dec 30, 25", "2025-12-30T12:00:00"),
      photo("jan 1, 26", "2026-01-01T12:00:00"),
    ];
    expect(onThisDay(list, today, 0, { month: 7, day: 15 })).toEqual([
      { year: 2026, ago: 0, entries: [list[0]] },
      { year: 2024, ago: 2, entries: [list[1]] },
    ]);
    // Still to come this year.
    expect(onThisDay(list, today, 0, { month: 12, day: 30 })).toEqual([{ year: 2025, ago: 1, entries: [list[3]] }]);
    expect(onThisDay(list, today, 3, { month: 1, day: 1 })).toEqual([
      { year: 2026, ago: 0, entries: [list[3], list[4]] },
    ]);
  });

  it("takes a chosen 28 or 29 February as it is (#112)", () => {
    const list = [photo("leap", "2024-02-29T12:00:00"), photo("normal", "2023-02-28T12:00:00")];
    expect(onThisDay(list, today, 0, { month: 2, day: 28 }).map((y) => y.year)).toEqual([2023]);
    expect(onThisDay(list, today, 0, { month: 2, day: 29 }).map((y) => y.year)).toEqual([2024]);
  });

  it("steps through the days of the calendar (#112)", () => {
    expect(daysIn(2)).toBe(29);
    expect(stepDay({ month: 2, day: 28 }, 1)).toEqual({ month: 2, day: 29 });
    expect(stepDay({ month: 1, day: 3 }, -7)).toEqual({ month: 12, day: 27 });
    expect(stepDay({ month: 12, day: 31 }, 1)).toEqual({ month: 1, day: 1 });
    expect(dayLabel({ month: 7, day: 15 }, "de")).toBe("15. Juli");
    expect(dayLabel({ month: 2, day: 29 }, "en")).toBe("February 29");
  });
});
