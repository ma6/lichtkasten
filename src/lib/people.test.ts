import { describe, expect, it } from "vitest";
import { changesOf, faceKey, type PhotoGroup } from "./people";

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
