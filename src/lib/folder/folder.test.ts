import { describe, expect, it } from "vitest";
import { folderName, insertEntry, removeEntry, sortByName, type Entry } from "./folder.svelte";

const entry = (name: string): Entry => ({ name, kind: "image", size: 1, modified: null, hasSidecar: false });

describe("folder", () => {
  it("sorts by name as Finder does: numbers by value, case ignored", () => {
    const sorted = sortByName(["IMG_10.jpg", "img_2.jpg", "IMG_1.jpg", "Łucja.jpg", "Anna.heic"].map(entry));
    expect(sorted.map((e) => e.name)).toEqual(["Anna.heic", "IMG_1.jpg", "img_2.jpg", "IMG_10.jpg", "Łucja.jpg"]);
  });

  it("names a folder by the last part of its path", () => {
    expect(folderName("/Users/søren/Bilder/Urlaub 2024")).toBe("Urlaub 2024");
    expect(folderName("/Volumes/Karte/")).toBe("Karte");
    expect(folderName("/")).toBe("/");
  });

  it("removes a photo and picks the next one, or the one before at the end", () => {
    const list = ["a.jpg", "b.jpg", "c.jpg"].map(entry);
    expect(removeEntry(list, "b.jpg")).toEqual({ entries: [list[0], list[2]], next: "c.jpg" });
    expect(removeEntry(list, "c.jpg").next).toBe("b.jpg");
    expect(removeEntry([list[0]], "a.jpg")).toEqual({ entries: [], next: null });
    expect(removeEntry(list, "x.jpg")).toEqual({ entries: list, next: null });
  });

  it("puts a photo back in its place by name", () => {
    const list = ["IMG_1.jpg", "IMG_10.jpg"].map(entry);
    expect(insertEntry(list, entry("IMG_2.jpg")).map((e) => e.name)).toEqual(["IMG_1.jpg", "IMG_2.jpg", "IMG_10.jpg"]);
    expect(insertEntry(list, entry("IMG_99.jpg")).map((e) => e.name)).toEqual(["IMG_1.jpg", "IMG_10.jpg", "IMG_99.jpg"]);
    expect(insertEntry(list, entry("IMG_1.jpg"))).toHaveLength(2);
  });
});
