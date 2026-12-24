import { describe, expect, it } from "vitest";
import { accepts } from "./drag.svelte";

describe("drag", () => {
  const folder = { kind: "folder", path: "/a", name: "a" } as const;
  const tray = { kind: "tray" } as const;

  it("moves onto a folder only from a writable one, copies from any", () => {
    expect(accepts(folder, true, false)).toBe(true);
    expect(accepts(folder, false, false)).toBe(false);
    expect(accepts(folder, false, true)).toBe(true);
  });

  it("takes anything onto the tray and albums, nothing without a target", () => {
    expect(accepts(tray, false, false)).toBe(true);
    expect(accepts({ kind: "album", id: "x", name: "Oma" }, false, false)).toBe(true);
    expect(accepts(null, true, false)).toBe(false);
  });
});
