import { describe, expect, it } from "vitest";
import { keyAction, visibleNodes, type Children, type FolderStat, type TreeShape } from "./tree.svelte";

const stat = (path: string, hasSubfolders: boolean): FolderStat => ({
  path,
  images: 1,
  videos: 0,
  hasSubfolders,
  readable: true,
});

// /Fotos
//   2023        (expanded)
//     Urlaub
//   2024        (has subfolders, collapsed)
//   Leer        (no subfolders)
function shape(): TreeShape {
  const children = new Map<string, Children>([
    [
      "/Fotos",
      [
        { name: "2023", path: "/Fotos/2023" },
        { name: "2024", path: "/Fotos/2024" },
        { name: "Leer", path: "/Fotos/Leer" },
      ],
    ],
    ["/Fotos/2023", [{ name: "Urlaub", path: "/Fotos/2023/Urlaub" }]],
  ]);
  return {
    roots: [{ path: "/Fotos", label: "Fotos", available: true }],
    expanded: new Set(["/Fotos", "/Fotos/2023"]),
    children,
    stats: new Map([
      ["/Fotos/2024", stat("/Fotos/2024", true)],
      ["/Fotos/Leer", stat("/Fotos/Leer", false)],
    ]),
  };
}

describe("folder tree", () => {
  it("lists expanded folders depth first with their level", () => {
    const nodes = visibleNodes(shape());
    expect(nodes.map((n) => [n.name, n.level])).toEqual([
      ["Fotos", 1],
      ["2023", 2],
      ["Urlaub", 3],
      ["2024", 2],
      ["Leer", 2],
    ]);
  });

  it("lists a folder once when it is also inside another expanded root", () => {
    const s = shape();
    s.roots = [...s.roots, { path: "/Fotos/2023", label: "2023", available: true }];
    const paths = visibleNodes(s).map((n) => n.path);
    expect(paths).toEqual(["/Fotos", "/Fotos/2023", "/Fotos/2023/Urlaub", "/Fotos/2024", "/Fotos/Leer"]);
  });

  it("knows which folders can be expanded, and when it does not know yet", () => {
    const byName = Object.fromEntries(visibleNodes(shape()).map((n) => [n.name, n.expandable]));
    expect(byName).toEqual({ Fotos: true, "2023": true, Urlaub: null, "2024": true, Leer: false });
  });

  it("treats a folder that could not be read as not expandable", () => {
    const s = shape();
    (s.children as Map<string, Children>).set("/Fotos/2024", "deniedByMacos");
    expect(visibleNodes(s).find((n) => n.name === "2024")?.expandable).toBe(false);
  });

  it("moves with the arrow keys, Home and End", () => {
    const nodes = visibleNodes(shape());
    expect(keyAction(nodes, "/Fotos/2023", "ArrowDown")).toEqual({ kind: "focus", path: "/Fotos/2023/Urlaub" });
    expect(keyAction(nodes, "/Fotos/2023", "ArrowUp")).toEqual({ kind: "focus", path: "/Fotos" });
    expect(keyAction(nodes, "/Fotos/2023", "End")).toEqual({ kind: "focus", path: "/Fotos/Leer" });
    expect(keyAction(nodes, "/Fotos/Leer", "Home")).toEqual({ kind: "focus", path: "/Fotos" });
    expect(keyAction(nodes, "/Fotos/Leer", "ArrowDown")).toBeNull();
  });

  it("expands and enters with →, collapses and climbs with ←", () => {
    const nodes = visibleNodes(shape());
    expect(keyAction(nodes, "/Fotos/2024", "ArrowRight")).toEqual({ kind: "expand", path: "/Fotos/2024" });
    expect(keyAction(nodes, "/Fotos/2023", "ArrowRight")).toEqual({ kind: "focus", path: "/Fotos/2023/Urlaub" });
    expect(keyAction(nodes, "/Fotos/Leer", "ArrowRight")).toBeNull();
    expect(keyAction(nodes, "/Fotos/2023", "ArrowLeft")).toEqual({ kind: "collapse", path: "/Fotos/2023" });
    expect(keyAction(nodes, "/Fotos/2023/Urlaub", "ArrowLeft")).toEqual({ kind: "focus", path: "/Fotos/2023" });
    expect(keyAction(nodes, "/Fotos", "ArrowLeft")).toBeNull();
  });

  it("lists several roots, and a missing one without children", () => {
    const s = {
      ...shape(),
      roots: [
        { path: "/Fotos", label: "Fotos", available: true },
        { path: "/Volumes/Karte", label: "Karte", available: false },
        { path: "/Archiv", label: "Archiv — Alt", available: true },
      ],
    };
    const nodes = visibleNodes(s);
    expect(nodes.filter((n) => n.level === 1).map((n) => [n.name, n.available, n.expandable])).toEqual([
      ["Fotos", true, true],
      ["Karte", false, false],
      ["Archiv — Alt", true, null],
    ]);
    // The keys go from the last folder of one tree to the next root.
    expect(keyAction(nodes, "/Fotos/Leer", "ArrowDown")).toEqual({ kind: "focus", path: "/Volumes/Karte" });
    expect(keyAction(nodes, "/Archiv", "ArrowLeft")).toBeNull();
  });
});
