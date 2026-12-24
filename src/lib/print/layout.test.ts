import { describe, expect, it } from "vitest";
import {
  gridFor,
  orientationFor,
  paginate,
  perPage,
  printSize,
} from "./layout";

describe("print layout", () => {
  it("counts the pages of each layout", () => {
    const photos = Array.from({ length: 21 }, (_, i) => i);
    expect(paginate(photos, "full")).toHaveLength(21);
    expect(paginate(photos, "two")).toHaveLength(11);
    expect(paginate(photos, "four")).toHaveLength(6);
    expect(paginate(photos, "sheet")).toHaveLength(2);
    expect(paginate([], "four")).toEqual([]);
  });

  it("puts 20 on a contact sheet and keeps the order", () => {
    expect(perPage("sheet")).toBe(20);
    const pages = paginate(
      Array.from({ length: 23 }, (_, i) => i),
      "sheet",
    );
    expect(pages[0]).toEqual(Array.from({ length: 20 }, (_, i) => i));
    expect(pages[1]).toEqual([20, 21, 22]);
  });

  it("turns the page to suit most photos", () => {
    expect(orientationFor([1.5, 1.5, 0.66], "full")).toBe("landscape");
    expect(orientationFor([0.66, 0.66, 1.5], "four")).toBe("portrait");
    expect(orientationFor([1.5, 0.66], "full")).toBe("portrait");
    expect(orientationFor([], "full")).toBe("portrait");
    // Two landscape photos stack on a portrait page, two portrait ones sit side by side.
    expect(orientationFor([1.5, 1.5], "two")).toBe("portrait");
    expect(orientationFor([0.66, 0.66], "two")).toBe("landscape");
    expect(orientationFor([1.5, 1.5], "sheet")).toBe("portrait");
  });

  it("places the photos on the page", () => {
    expect(gridFor("two", "portrait")).toEqual({ cols: 1, rows: 2 });
    expect(gridFor("two", "landscape")).toEqual({ cols: 2, rows: 1 });
    expect(gridFor("sheet", "portrait")).toEqual({ cols: 4, rows: 5 });
    expect(printSize("full")).toBe(3840);
    expect(printSize("sheet")).toBe(640);
  });
});
