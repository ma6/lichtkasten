import { describe, expect, it } from "vitest";
import { filterEntries } from "./filter";

const e = (name: string, tags: string[] = [], taken: string | null = null) => ({
  name,
  tags,
  taken,
  modified: null,
});

describe("filter", () => {
  const list = [
    e("Strand.jpg", ["Urlaub", "Meer"], "2019-07-14T10:00:00"),
    e("IMG_2019.jpg", [], "2021-01-01T00:00:00"),
    e("Brücke.heic", ["Köln"], "2019-08-01T00:00:00"),
  ];
  const names = (query: string) => filterEntries(list, query).map((x) => x.name);

  it("shows everything for an empty search", () => {
    expect(filterEntries(list, "  ")).toBe(list);
  });

  it("finds parts of names and tags, without case or accents", () => {
    expect(names("strand")).toEqual(["Strand.jpg"]);
    expect(names("meer")).toEqual(["Strand.jpg"]);
    expect(names("brucke")).toEqual(["Brücke.heic"]);
    expect(names("KOLN")).toEqual(["Brücke.heic"]);
  });

  it("finds words of the caption, without case or accents", () => {
    const withCaption = [...list, { ...e("IMG_7.jpg"), caption: "Oma & Opa am Bodensee, Überlingen" }];
    const found = (query: string) => filterEntries(withCaption, query).map((x) => x.name);
    expect(found("bodensee")).toEqual(["IMG_7.jpg"]);
    expect(found("uberlingen oma")).toEqual(["IMG_7.jpg"]);
    expect(found("bodensee meer")).toEqual([]);
  });

  it("finds places in English and German (#85)", () => {
    const place = { city: { en: "Lisbon", de: "Lissabon" }, region: { en: "Lisbon District", de: "Distrikt Lissabon" }, country: "PT" };
    const withPlace = [...list, { ...e("IMG_8.jpg"), place }];
    const found = (query: string) => filterEntries(withPlace, query).map((x) => x.name);
    expect(found("lissabon")).toEqual(["IMG_8.jpg"]);
    expect(found("lisbon")).toEqual(["IMG_8.jpg"]);
    expect(found("portugal")).toEqual(["IMG_8.jpg"]);
    expect(found("spanien")).toEqual([]);
  });

  it("finds a section of a city by the city too (#85)", () => {
    const place = { district: { en: "Warnemünde", de: "Warnemünde" }, city: { en: "Rostock", de: "Rostock" }, country: "DE" };
    const withPlace = [...list, { ...e("IMG_9.jpg"), place }];
    const found = (query: string) => filterEntries(withPlace, query).map((x) => x.name);
    expect(found("rostock")).toEqual(["IMG_9.jpg"]);
    expect(found("warnemunde")).toEqual(["IMG_9.jpg"]);
  });

  it("finds people by name", () => {
    const people = [{ ...e("a.jpg"), people: ["Anna Müller", "Ben"] }, e("b.jpg")];
    expect(filterEntries(people, "muller").map((x) => x.name)).toEqual(["a.jpg"]);
    expect(filterEntries(people, "ben").map((x) => x.name)).toEqual(["a.jpg"]);
  });

  it("finds dates by year, month or day", () => {
    expect(names("2019")).toEqual(["Strand.jpg", "IMG_2019.jpg", "Brücke.heic"]);
    expect(names("2019-07")).toEqual(["Strand.jpg"]);
    expect(names("2019-7-14")).toEqual(["Strand.jpg"]);
    expect(names("2019-08-02")).toEqual([]);
  });

  it("needs every word to match", () => {
    expect(names("2019 urlaub")).toEqual(["Strand.jpg"]);
    expect(names("urlaub köln")).toEqual([]);
  });
});
