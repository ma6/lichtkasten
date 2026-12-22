/**
 * Collage (#30): the cells of a layout, the same numbers as
 * src-tauri/src/edit/collage.rs (`cells`), for the live preview. Pure,
 * see collage.test.ts.
 */

export type CollageLayout = "grid" | "row" | "column" | "bigLeft" | "bigTop" | "mosaic";

export interface Cell {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** The share of the large photo in `bigLeft` and `bigTop`. */
const BIG = 0.62;

export const COLLAGE_MIN = 2;
export const COLLAGE_MAX = 9;

/** The formats on offer, width / height. */
export const COLLAGE_FORMATS = [
  { id: "square", aspect: 1 },
  { id: "4_3", aspect: 4 / 3 },
  { id: "3_2", aspect: 3 / 2 },
  { id: "16_9", aspect: 16 / 9 },
  { id: "4_5", aspect: 4 / 5 },
] as const;

export type CollageFormat = (typeof COLLAGE_FORMATS)[number]["id"];

/** The layouts that suit `n` photos. */
export function layoutsFor(n: number): CollageLayout[] {
  const all: [CollageLayout, boolean][] = [
    ["grid", true],
    ["row", n <= 4],
    ["column", n <= 4],
    ["bigLeft", n <= 5],
    ["bigTop", n <= 5],
    ["mosaic", n >= 4],
  ];
  return all.filter(([, ok]) => ok).map(([layout]) => layout);
}

/** How many photos sit in each row of a mosaic: 2, 3, 2 … and never a row of one. */
export function mosaicRows(n: number): number[] {
  const rows: number[] = [];
  let left = n;
  let next = 2;
  while (left > 0) {
    let take = Math.min(next, left);
    if (left - take === 1) take += 1;
    rows.push(take);
    left -= take;
    next = next === 2 ? 3 : 2;
  }
  return rows;
}

function gridRows(n: number): number[] {
  const cols = Math.ceil(Math.sqrt(n));
  const rows: number[] = Array(Math.floor(n / cols)).fill(cols);
  if (n % cols > 0) rows.push(n % cols);
  return rows;
}

function rowsIn(rows: readonly number[], x: number, y: number, w: number, h: number): Cell[] {
  const cells: Cell[] = [];
  const rowH = h / rows.length;
  rows.forEach((count, r) => {
    const cellW = w / count;
    for (let c = 0; c < count; c++) cells.push({ x: x + c * cellW, y: y + r * rowH, w: cellW, h: rowH });
  });
  return cells;
}

/** The cells of `layout` for `n` photos on a `width` × `height` picture with `gap` pixels between and around. */
export function collageCells(layout: CollageLayout, n: number, width: number, height: number, gap: number): Cell[] {
  if (n <= 0) return [];
  const ones = (k: number) => Array<number>(k).fill(1);
  let unit: Cell[];
  if ((layout === "bigLeft" || layout === "bigTop") && n === 1) unit = rowsIn([1], 0, 0, 1, 1);
  else if (layout === "grid") unit = rowsIn(gridRows(n), 0, 0, 1, 1);
  else if (layout === "row") unit = rowsIn([n], 0, 0, 1, 1);
  else if (layout === "column") unit = rowsIn(ones(n), 0, 0, 1, 1);
  else if (layout === "mosaic") unit = rowsIn(mosaicRows(n), 0, 0, 1, 1);
  else {
    const big = n === 2 ? 0.5 : BIG;
    unit =
      layout === "bigLeft"
        ? [{ x: 0, y: 0, w: big, h: 1 }, ...rowsIn(ones(n - 1), big, 0, 1 - big, 1)]
        : [{ x: 0, y: 0, w: 1, h: big }, ...rowsIn([n - 1], 0, big, 1, 1 - big)];
  }
  const half = gap / 2;
  const areaW = Math.max(0, width - gap);
  const areaH = Math.max(0, height - gap);
  return unit.map((c) => ({
    x: half + c.x * areaW + half,
    y: half + c.y * areaH + half,
    w: Math.max(1, c.w * areaW - gap),
    h: Math.max(1, c.h * areaH - gap),
  }));
}

/** `photos` with the ones at `from` and `to` swapped (dragging in the preview). */
export function swapped<T>(photos: readonly T[], from: number, to: number): T[] {
  const next = [...photos];
  if (from < 0 || to < 0 || from >= next.length || to >= next.length) return next;
  [next[from], next[to]] = [next[to], next[from]];
  return next;
}

/** Today as `2026-12-22`, for the proposed name. */
export function today(now = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}
