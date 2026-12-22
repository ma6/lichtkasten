import { describe, expect, it } from "vitest";
import type { Person } from "./components/PeopleView.svelte";
import { changesOf, faceKey, namesInPhoto, peopleByPath, type PhotoGroup } from "./people";

const face = (path: string, idx: number, name: string | null) => ({ path, idx, x: 0, y: 0, w: 0.1, h: 0.1, name });

describe("changesOf", () => {
  const groups: PhotoGroup[] = [
    { name: "Anna", faces: [face("/a.jpg", 0, "Anna"), face("/b.jpg", 0, null), face("/c.jpg", 0, null)], suggestion: null },
    { name: null, faces: [face("/a.jpg", 1, null)], suggestion: null },
  ];

  it("names only faces whose name differs and leaves out those taken out", () => {
    const left = new Set([faceKey(groups[0].faces[2])]);
    const changes = changesOf(groups, ["Anna", " Ben "], left);
    expect(changes).toEqual([
      { name: "Anna", faces: [groups[0].faces[1]] },
      { name: "Ben", faces: [groups[1].faces[0]] },
    ]);
  });

  it("an empty field takes a name away, an unnamed one stays as it is", () => {
    const changes = changesOf(groups, ["", ""], new Set());
    expect(changes).toEqual([{ name: null, faces: [groups[0].faces[0]] }]);
  });
});

describe("names in a photo", () => {
  const person = (name: string | null, paths: string[]): Person => ({
    id: name ?? "g",
    name,
    cover: face(paths[0], 0, null),
    faces: [],
    paths,
    suggested: 0,
    hidden: false,
  });
  const anna = person("Anna", ["/a.jpg", "/b.jpg"]);
  const nobody = person(null, ["/a.jpg"]);
  const ben = person("Ben", ["/a.jpg"]);

  it("knows each photo's named people", () => {
    const map = peopleByPath([anna, nobody, ben]);
    expect(map.get("/a.jpg")).toEqual([anna, ben]);
    expect(map.get("/b.jpg")).toEqual([anna]);
  });

  it("joins set and recognised names, each once", () => {
    expect(namesInPhoto(["Ben", "Carla"], [anna, ben])).toEqual([
      { name: "Ben", person: ben },
      { name: "Carla", person: null },
      { name: "Anna", person: anna },
    ]);
  });
});
