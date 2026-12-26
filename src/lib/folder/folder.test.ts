import { describe, expect, it } from "vitest";
import { applyTaken, baseName, flushIndexUpdates, folder, found, setQuery, onIndexUpdated, oneLine, selection, setSelection, setWithin, visible, setCaption, undoLast, byStars, commonTags, parentOf, renamed, subfolderPrefix, withTag, folderName, insertEntry, mergeEntries, sortByName, type Entry } from "./folder.svelte";

const entry = (name: string): Entry => ({
  name,
  kind: "image",
  size: 1,
  modified: null,
  hasSidecar: false,
  rating: 0,
  taken: null,
  tags: [],
  albums: [],
  edit: null,
});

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

  it("puts a photo back in its place by name", () => {
    const list = ["IMG_1.jpg", "IMG_10.jpg"].map(entry);
    expect(insertEntry(list, entry("IMG_2.jpg")).map((e) => e.name)).toEqual(["IMG_1.jpg", "IMG_2.jpg", "IMG_10.jpg"]);
    expect(insertEntry(list, entry("IMG_99.jpg")).map((e) => e.name)).toEqual(["IMG_1.jpg", "IMG_10.jpg", "IMG_99.jpg"]);
    expect(insertEntry(list, entry("IMG_1.jpg"))).toHaveLength(2);
  });

  it("keeps unchanged photos when a folder is read again", () => {
    const old = ["a.jpg", "b.jpg", "c.jpg"].map(entry);
    const fresh = [entry("a.jpg"), { ...entry("b.jpg"), modified: 5 }, entry("d.jpg")];
    const { entries, same } = mergeEntries(old, fresh);
    expect(same).toBe(false);
    expect(entries[0]).toBe(old[0]);
    expect(entries[1]).not.toBe(old[1]);
    expect(entries.map((e) => e.name)).toEqual(["a.jpg", "b.jpg", "d.jpg"]);
  });

  it("notices when nothing changed", () => {
    const old = ["a.jpg", "b.jpg"].map(entry);
    const { entries, same } = mergeEntries(old, ["a.jpg", "b.jpg"].map(entry));
    expect(same).toBe(true);
    expect(entries[1]).toBe(old[1]);
  });

  it("groups photos by their former stars for one call each", () => {
    const groups = byStars([
      ["a.jpg", 0],
      ["b.jpg", 3],
      ["c.jpg", 0],
    ]);
    expect([...groups]).toEqual([
      [0, ["a.jpg", "c.jpg"]],
      [3, ["b.jpg"]],
    ]);
  });

  it("takes capture dates from the index only where they are new", () => {
    const list = ["a.jpg", "b.jpg"].map(entry);
    const next = applyTaken(list, { folder: "/x", entries: [{ name: "b.jpg", taken: "2019-07-14T10:00:00" }] });
    expect(next?.[0]).toBe(list[0]);
    expect(next?.[1].taken).toBe("2019-07-14T10:00:00");
    expect(applyTaken(next ?? [], { folder: "/x", entries: [{ name: "b.jpg", taken: "2019-07-14T10:00:00" }] })).toBeNull();
  });

  it("puts the place the index worked out into the entry (#85)", () => {
    const place = { city: { en: "Lisbon", de: "Lissabon" }, country: "PT" };
    const next = applyTaken([entry("a.jpg")], { folder: "/x", entries: [{ name: "a.jpg", taken: null, place }] });
    expect(next?.[0].place).toEqual(place);
    expect(applyTaken(next ?? [], { folder: "/x", entries: [{ name: "a.jpg", taken: null, place: { ...place } }] })).toBeNull();
  });

  it("adds and removes tags as the sidecar does: once, without case", () => {
    expect(withTag(["Meer"], { kind: "addTag", tag: " meer " })).toEqual(["Meer"]);
    expect(withTag(["Meer"], { kind: "addTag", tag: "Strand" })).toEqual(["Meer", "Strand"]);
    expect(withTag(["Meer", "Strand"], { kind: "removeTag", tag: "MEER" })).toEqual(["Strand"]);
  });

  it("shows the tags all selected photos share", () => {
    const tagged = (tags: string[]) => ({ tags });
    expect(commonTags([tagged(["Meer", "Urlaub"]), tagged(["urlaub"])])).toEqual({ common: ["Urlaub"], partial: true });
    expect(commonTags([tagged(["A"]), tagged(["a"])])).toEqual({ common: ["A"], partial: false });
    expect(commonTags([])).toEqual({ common: [], partial: false });
  });

  it("names subfolders relative to the open folder", () => {
    expect(subfolderPrefix("/Fotos", "/Fotos")).toBe("");
    expect(subfolderPrefix("/Fotos", "/Fotos/2023/Urlaub")).toBe("2023/Urlaub/");
    expect(subfolderPrefix("/Fotos", "/Fotos2")).toBeNull();
  });

  it("keeps the extension and the subfolder when renaming", () => {
    expect(renamed("IMG_1.JPG", "Strand")).toBe("Strand.JPG");
    expect(renamed("2023/IMG_1.jpg", "Strand")).toBe("Strand.jpg");
    expect(baseName("2023/IMG_1.jpg")).toBe("IMG_1.jpg");
    expect(parentOf("/Fotos/2023/IMG_1.jpg")).toBe("/Fotos/2023");
    expect(parentOf("/a.jpg")).toBe("/");
  });
});

describe("news from the index (#87)", () => {
  it("is gathered and put into the grid in one go", () => {
    folder.path = "/f";
    folder.deep = false;
    folder.collection = null;
    const before = ["a.jpg", "b.jpg"].map(entry);
    folder.entries = before;
    onIndexUpdated({ folder: "/f", entries: [{ name: "a.jpg", taken: "2019-07-14T10:00:00" }] });
    onIndexUpdated({ folder: "/f", entries: [{ name: "b.jpg", taken: "2020-01-01T00:00:00" }] });
    onIndexUpdated({ folder: "/other", entries: [{ name: "a.jpg", taken: "1999-01-01T00:00:00" }] });
    expect(folder.entries).toBe(before);
    flushIndexUpdates();
    expect(folder.entries.map((e) => e.taken)).toEqual(["2019-07-14T10:00:00", "2020-01-01T00:00:00"]);
  });

  it("is dropped when another folder opened meanwhile", () => {
    folder.path = "/f";
    folder.entries = [entry("a.jpg")];
    onIndexUpdated({ folder: "/f", entries: [{ name: "a.jpg", taken: "2019-07-14T10:00:00" }] });
    folder.path = "/g";
    const other = [entry("a.jpg")];
    folder.entries = other;
    flushIndexUpdates();
    expect(folder.entries).toBe(other);
  });
});

describe("caption (#80)", () => {
  const photo = (name: string, kind: Entry["kind"] = "image"): Entry => ({
    name,
    kind,
    size: 1,
    modified: null,
    hasSidecar: false,
    rating: 0,
    taken: null,
    tags: [],
    albums: [],
    edit: null,
  });

  it("sets it as one line, takes it back and leaves videos alone", async () => {
    Object.assign(folder, { status: "done", path: "/Fotos", writable: true, entries: [photo("a.jpg"), photo("b.mov", "video")] });
    expect(oneLine("  Oma &\n Opa  ")).toBe("Oma & Opa");
    expect(await setCaption("a.jpg", " Am  Hafen ")).toEqual({ ok: true, changed: true });
    expect(folder.entries[0].caption).toBe("Am Hafen");
    expect(await setCaption("a.jpg", "Am Hafen")).toEqual({ ok: true, changed: false });
    expect(await setCaption("b.mov", "x")).toEqual({ ok: false, error: "nothing" });
    expect(await undoLast()).toEqual({ kind: "caption", ok: true });
    expect(folder.entries[0].caption).toBeUndefined();
    folder.writable = false;
    expect(await setCaption("a.jpg", "x")).toEqual({ ok: false, error: "readOnly" });
  });
});

describe("the part of the map shown (#103)", () => {
  it("narrows the grid and keeps only what is still shown selected", () => {
    folder.collection = { kind: "map", name: "" };
    folder.entries = ["a.jpg", "b.jpg", "c.jpg"].map(entry);
    folder.within = null;
    setSelection({ selected: "a.jpg", chosen: new Set(["a.jpg", "b.jpg"]), anchor: "a.jpg" });
    expect(setWithin(new Set(["b.jpg", "c.jpg"]))).toBe(true);
    expect(visible().map((e) => e.name).sort()).toEqual(["b.jpg", "c.jpg"]);
    expect(selection()).toEqual({ selected: "b.jpg", chosen: new Set(["b.jpg"]), anchor: "b.jpg" });
    expect(setWithin(new Set(["c.jpg", "b.jpg"]))).toBe(false);
    setWithin(new Set());
    expect(selection()).toEqual({ selected: null, chosen: new Set(), anchor: null });
    setWithin(new Set(["a.jpg", "b.jpg"]));
    setQuery("b");
    expect(visible().map((e) => e.name)).toEqual(["b.jpg"]);
    setQuery("c");
    expect(visible()).toHaveLength(0);
    expect(found().map((e) => e.name)).toEqual(["c.jpg"]);
    setQuery("");
    setWithin(null);
    expect(visible()).toHaveLength(3);
    folder.collection = null;
  });
});
