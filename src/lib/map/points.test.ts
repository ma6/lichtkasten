import { describe, expect, it } from "vitest";
import { boundsOf, pointsIn, toGeoJSON, type MapPoint, commonPlace, mergePoints, nameOf } from "./points";
import { STYLE_URL } from "./style";
import conf from "../../../src-tauri/tauri.conf.json";
import { DEFAULT_SETTINGS } from "../settings.svelte";

const at = (path: string, lat: number, lon: number, taken: string | null = null): MapPoint => ({
  path,
  lat,
  lon,
  taken,
  modified: 0,
});

describe("map points", () => {
  it("become GeoJSON with longitude first", () => {
    const geo = toGeoJSON([at("/a.jpg", 52.5, 13.4)]);
    expect(geo.features[0].geometry.coordinates).toEqual([13.4, 52.5]);
    expect(geo.features[0].properties.id).toBe(0);
  });

  it("start with a view of all of them", () => {
    expect(boundsOf([])).toBeNull();
    expect(boundsOf([at("/a", 52.5, 13.4), at("/b", 48.1, 11.6)])).toEqual([
      [11.6, 48.1],
      [13.4, 52.5],
    ]);
  });

  it("are found in the part of the map shown, newest first", () => {
    const points = [at("/old", 52.5, 13.4, "2020-01-01T00:00:00"), at("/new", 52.4, 13.3, "2024-01-01T00:00:00"), at("/far", 40, -3)];
    expect(pointsIn(points, { west: 13, south: 52, east: 14, north: 53 }).map((p) => p.path)).toEqual(["/new", "/old"]);
    // Across 180°.
    expect(pointsIn([at("/fiji", -17, 179), at("/samoa", -14, -172)], { west: 170, south: -20, east: -170, north: -10 })).toHaveLength(2);
  });

  it("load nothing but from OpenFreeMap, and only after asking", () => {
    const host = new URL(STYLE_URL).host;
    expect(host).toBe("tiles.openfreemap.org");
    const csp = conf.app.security.csp;
    expect(csp).toContain(`connect-src ipc: http://ipc.localhost https://${host}`);
    expect(csp.match(/https:\/\/[^ ;]+/g)?.every((url) => url === `https://${host}`)).toBe(true);
    expect(DEFAULT_SETTINGS.mapAllowed).toBe(false);
  });
});

describe("commonPlace (#85)", () => {
  const lisbon = { place: { en: "Lisbon", de: "Lissabon" } };
  const porto = { place: { en: "Porto", de: "Porto" } };
  it("names the place most points share, in the language asked", () => {
    expect(commonPlace([lisbon, porto, lisbon, {}], "de")).toBe("Lissabon");
    expect(commonPlace([lisbon, porto, lisbon], "en")).toBe("Lisbon");
    expect(commonPlace([{}, {}], "en")).toBeNull();
  });

  it("keeps the old points when nothing changed, and names them as entries", () => {
    const old = [at("/f/a.jpg", 1, 2), at("/f/b.jpg", 3, 4)];
    expect(mergePoints(old, old.map((p) => ({ ...p })))).toBe(old);
    const moved = [old[0], { ...old[1], lat: 5 }];
    expect(mergePoints(old, moved)).toBe(moved);
    expect(mergePoints(null, moved)).toBe(moved);
    expect(nameOf(old[0])).toBe("f/a.jpg");
  });
});
