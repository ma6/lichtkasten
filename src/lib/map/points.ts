/** Photos with a place on the map (#29). Pure, see points.test.ts. */

export interface MapPoint {
  path: string;
  lat: number;
  lon: number;
  taken: string | null;
  modified: number;
  /** The town (or region) it was taken in, both languages (#85). */
  place?: { en: string; de: string };
}

/** The name of its entry in a collection: its path below "/". */
export function nameOf(point: Pick<MapPoint, "path">): string {
  return point.path.replace(/^\/+/, "");
}

/** The fresh points, keeping the old list if nothing changed, so the map is not drawn again. */
export function mergePoints(old: MapPoint[] | null, fresh: MapPoint[]): MapPoint[] {
  const same =
    old !== null &&
    old.length === fresh.length &&
    fresh.every((p, i) => {
      const o = old[i];
      return p.path === o.path && p.lat === o.lat && p.lon === o.lon && p.modified === o.modified && p.taken === o.taken;
    });
  return same ? old : fresh;
}

/** The name most of the points share (#85), in `lang`; null if none has one. */
export function commonPlace(points: readonly Pick<MapPoint, "place">[], lang: string): string | null {
  const counts = new Map<string, number>();
  let best: string | null = null;
  for (const p of points) {
    if (!p.place) continue;
    const name = lang === "de" ? p.place.de : p.place.en;
    const n = (counts.get(name) ?? 0) + 1;
    counts.set(name, n);
    if (best === null || n > (counts.get(best) ?? 0)) best = name;
  }
  return best;
}

/** The points as GeoJSON for a clustered MapLibre source; `id` is the index in `points`. */
export function toGeoJSON(points: readonly MapPoint[]) {
  return {
    type: "FeatureCollection" as const,
    features: points.map((p, id) => ({
      type: "Feature" as const,
      properties: { id },
      geometry: { type: "Point" as const, coordinates: [p.lon, p.lat] },
    })),
  };
}

/** The box around all points, `[[west, south], [east, north]]`; null without any. */
export function boundsOf(points: readonly MapPoint[]): [[number, number], [number, number]] | null {
  if (points.length === 0) return null;
  let [west, south, east, north] = [180, 90, -180, -90];
  for (const p of points) {
    west = Math.min(west, p.lon);
    east = Math.max(east, p.lon);
    south = Math.min(south, p.lat);
    north = Math.max(north, p.lat);
  }
  return [
    [west, south],
    [east, north],
  ];
}

/** The points inside a box, newest first. `west` > `east` when the box crosses 180°. */
export function pointsIn(
  points: readonly MapPoint[],
  box: { west: number; south: number; east: number; north: number },
): MapPoint[] {
  const inLon = (lon: number) => (box.west <= box.east ? lon >= box.west && lon <= box.east : lon >= box.west || lon <= box.east);
  return points.filter((p) => p.lat >= box.south && p.lat <= box.north && inLon(p.lon)).sort(newestFirst);
}

/** Newest first; photos without a date last. */
export function newestFirst(a: MapPoint, b: MapPoint): number {
  if (a.taken === b.taken) return 0;
  if (a.taken === null) return 1;
  if (b.taken === null) return -1;
  return b.taken.localeCompare(a.taken);
}

/** The part of the map shown, to come back to it (#97). */
export interface MapPosition {
  center: [number, number];
  zoom: number;
}
