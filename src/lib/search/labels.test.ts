import { describe, expect, it } from "vitest";
import { labelsFor, parseTable, wordMeans } from "./labels";
import { filterEntries } from "$lib/folder/filter";

describe("labels (#84)", () => {
  it("names each label in German and English", () => {
    const table = parseTable("# comment\nsunset_sunrise: Sonnenuntergang, Sonnenaufgang\nchair_other: Stuhl\nformula_one_car: Formel-1-Wagen\n");
    expect(table.get("sunset_sunrise")).toEqual(["sunset", "sunrise", "sonnenuntergang", "sonnenaufgang"]);
    expect(table.get("chair_other")).toEqual(["chair", "stuhl"]);
    expect(table.get("formula_one_car")).toContain("wagen");
  });

  it("takes the beginning of a name and plurals, nothing else", () => {
    expect(wordMeans("stra", "strand")).toBe(true);
    expect(wordMeans("hunde", "hund")).toBe(true);
    expect(wordMeans("katzen", "katze")).toBe(true);
    expect(wordMeans("dogs", "dog")).toBe(true);
    expect(wordMeans("card", "car")).toBe(false);
    expect(wordMeans("hundert", "hund")).toBe(false);
  });

  it("finds the labels of the real table", () => {
    expect(labelsFor("hund")).toContain("dog");
    expect(labelsFor("hunde")).toContain("dog");
    expect(labelsFor("dog")).toContain("dog");
    expect(labelsFor("strand")).toContain("beach");
    expect(labelsFor("schnee")).toContain("snow");
    expect(labelsFor("meer")).toContain("ocean");
    expect(labelsFor("sonnenuntergang")).toContain("sunset_sunrise");
    expect(labelsFor("h").size).toBe(0);
  });

  it("finds photos by what is in them", () => {
    const e = (name: string, labels?: string[]) => ({ name, tags: [], taken: null, modified: null, labels });
    const list = [e("IMG_1.jpg", ["dog", "canine", "animal", "grass"]), e("IMG_2.jpg", ["beach", "sand", "ocean"]), e("IMG_3.jpg")];
    const names = (query: string) => filterEntries(list, query).map((x) => x.name);
    expect(names("Hund")).toEqual(["IMG_1.jpg"]);
    expect(names("hunde wiese")).toEqual(["IMG_1.jpg"]);
    expect(names("Strand")).toEqual(["IMG_2.jpg"]);
    expect(names("beach")).toEqual(["IMG_2.jpg"]);
    expect(names("Schnee")).toEqual([]);
  });
});
