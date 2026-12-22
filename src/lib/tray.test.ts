import { describe, expect, it } from "vitest";
import { withPaths } from "./tray.svelte";

describe("tray", () => {
  it("adds each photo once, at the end", () => {
    expect(withPaths(["/a.jpg"], ["/b.jpg", "/a.jpg", "/b.jpg"])).toEqual(["/a.jpg", "/b.jpg"]);
  });
});
