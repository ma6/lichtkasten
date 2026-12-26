import { beforeEach, describe, expect, it, vi } from "vitest";
import { SCREENS_MAX, pop, push, sameSpot, type Place, type Screen } from "./history";

const screen = (place: Place, view: Screen["view"] = "grid", selected: string | null = null): Screen => ({
  place, view, selected, name: "", chosen: new Set(), query: "", top: 0, map: null, within: null,
});
const folder = (path: string, view: Screen["view"] = "grid", selected: string | null = null) =>
  screen({ kind: "folder", path }, view, selected);
const all = () => true;

describe("history", () => {
  it("goes back step by step", () => {
    const map = screen({ kind: "map" });
    const list = [folder("/a"), folder("/a", "photo"), map].reduce(push, [] as Screen[]);
    const first = pop(list, folder("/b"), all);
    expect(first?.screen).toBe(map);
    const second = pop(first!.rest, map, all);
    expect(second?.screen.view).toBe("photo");
    const third = pop(second!.rest, second!.screen, all);
    expect(third?.screen.view).toBe("grid");
    expect(pop(third!.rest, third!.screen, all)).toBeNull();
  });

  it("keeps a spot left twice in a row once, as it was last", () => {
    const list = push(push([], folder("/a", "photo", "1")), folder("/a", "photo", "2"));
    expect(list.map((s) => s.selected)).toEqual(["2"]);
  });

  it("skips what is on screen already and what is gone", () => {
    const album = screen({ kind: "album", id: "x", name: "X" });
    const list = [folder("/a"), album, folder("/b")].reduce(push, [] as Screen[]);
    expect(pop(list, folder("/b"), (p) => p.kind !== "album")?.screen.place).toEqual({ kind: "folder", path: "/a" });
  });

  it("keeps no more than the limit", () => {
    let list: Screen[] = [];
    for (let i = 0; i < SCREENS_MAX + 5; i++) list = push(list, folder(`/${i}`));
    expect(list).toHaveLength(SCREENS_MAX);
    expect(list[0].place).toEqual({ kind: "folder", path: "/5" });
  });

  it("knows one timeline but many people", () => {
    const of = (kind: "timeline" | "person") => screen({ kind: "collection", collection: { kind, name: "" } });
    expect(sameSpot(of("timeline"), of("timeline"))).toBe(true);
    expect(sameSpot(of("person"), of("person"))).toBe(false);
  });
});

describe("nav", () => {
  let nav: typeof import("./nav.svelte");
  let here: Screen;
  beforeEach(async () => {
    vi.resetModules();
    nav = await import("./nav.svelte");
    here = folder("/a");
    nav.describeWith(() => here);
  });
  const path = (s: Screen | null | undefined) => (s?.place.kind === "folder" ? s.place.path : null);

  it("has no way back from a main screen, only from jumps after it", () => {
    nav.leave();
    here = folder("/b");
    nav.startOver();
    here = folder("/c");
    expect(nav.backTarget(here, all)).toBeNull();
    nav.leave();
    here = folder("/c", "photo");
    expect(path(nav.takeBack(here, all)?.screen)).toBe("/c");
    expect(nav.backTarget(folder("/c"), all)).toBeNull();
  });

  it("drops a screen still being brought back when a main screen is opened", () => {
    nav.leave();
    const taken = nav.takeBack(folder("/b"), all)!;
    nav.startOver();
    expect(nav.isCurrent(taken.step)).toBe(false);
  });

  it("goes on from the screen being brought back, not from the one half read", () => {
    nav.leave();
    here = folder("/b");
    nav.leave();
    here = folder("/c");
    const first = nav.takeBack(here, all)!;
    const second = nav.takeBack(here, all)!;
    expect(path(second.screen)).toBe("/a");
    expect(nav.isCurrent(first.step)).toBe(false);
    nav.arrived(first.step);
    // Still on the way to /a: leaving now remembers /a.
    nav.leave();
    expect(path(nav.backTarget(folder("/x"), all))).toBe("/a");
  });
});
