import { describe, expect, it } from "vitest";
import { dateOf, groupByDir, parseSort, sortEntries } from "./sort";

const e = (name: string, size = 1, taken: string | null = null, modified: number | null = null) => ({
  name,
  size,
  taken,
  modified,
});

describe("sort", () => {
  const list = [
    e("IMG_10.jpg", 300, "2021-05-01T10:00:00"),
    e("IMG_2.jpg", 100, null, null),
    e("img_1.jpg", 200, "2019-07-14T08:30:00"),
  ];

  it("sorts by name as the Finder does, both ways", () => {
    expect(sortEntries(list, { key: "name", desc: false }).map((x) => x.name)).toEqual([
      "img_1.jpg",
      "IMG_2.jpg",
      "IMG_10.jpg",
    ]);
    expect(sortEntries(list, { key: "name", desc: true }).map((x) => x.name)).toEqual([
      "IMG_10.jpg",
      "IMG_2.jpg",
      "img_1.jpg",
    ]);
  });

  it("sorts by date taken and puts unknown dates last", () => {
    expect(sortEntries(list, { key: "taken", desc: false }).map((x) => x.name)).toEqual([
      "img_1.jpg",
      "IMG_10.jpg",
      "IMG_2.jpg",
    ]);
    expect(sortEntries(list, { key: "taken", desc: true }).map((x) => x.name)).toEqual([
      "IMG_10.jpg",
      "img_1.jpg",
      "IMG_2.jpg",
    ]);
  });

  it("sorts by size, equal ones by name", () => {
    const same = [e("b.jpg", 5), e("a.jpg", 5), e("c.jpg", 1)];
    expect(sortEntries(same, { key: "size", desc: true }).map((x) => x.name)).toEqual(["a.jpg", "b.jpg", "c.jpg"]);
    expect(sortEntries(same, { key: "size", desc: false }).map((x) => x.name)).toEqual(["c.jpg", "a.jpg", "b.jpg"]);
  });

  it("uses the file's last change when there is no date taken", () => {
    const local = new Date(2020, 0, 2, 3, 4, 5).getTime();
    expect(dateOf({ taken: null, modified: local })).toBe("2020-01-02T03:04:05");
    expect(dateOf({ taken: "2019-07-14T08:30:00", modified: local })).toBe("2019-07-14T08:30:00");
  });

  it("reads only sort orders it knows", () => {
    expect(parseSort({ key: "taken", desc: true })).toEqual({
      key: "taken",
      desc: true,
    });
    expect(parseSort({ key: "colour" })).toEqual({ key: "name", desc: false });
    expect(parseSort(null)).toEqual({ key: "name", desc: false });
  });

  it("puts the folder itself first, then subfolders by name, keeping the order inside", () => {
    const names = ["b/2.jpg", "z.jpg", "a/1.jpg", "b/1.jpg", "a.jpg", "a/b/3.jpg"].map((name) => e(name));
    expect(groupByDir(names).map((x) => x.name)).toEqual(["z.jpg", "a.jpg", "a/1.jpg", "a/b/3.jpg", "b/2.jpg", "b/1.jpg"]);
  });
});
