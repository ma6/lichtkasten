// Geometry of the virtual photo grid (#6): which rows exist, which are on
// screen, where to scroll to show a photo, how the selection moves. Pure
// functions, so the grid component stays small and this stays tested.

/** Long edges the thumbnail cache makes (src-tauri/src/thumbs/cache.rs). */
export const CACHED_SIZES = [320, 640] as const;
export type CachedSize = (typeof CACHED_SIZES)[number];

/** Slider range and default for the cell size, in CSS pixels. */
export const CELL_MIN = 80;
export const CELL_MAX = 320;
export const CELL_DEFAULT = 160;
/** Beside the map (#102). */
export const CELL_DEFAULT_MAP = 110;

export interface GridLayout {
  /** Photos per row. */
  cols: number;
  /** Edge of a square cell; cells stretch to fill the row exactly. */
  size: number;
  gap: number;
  /** Cell plus gap. */
  rowHeight: number;
  rows: number;
  /** Height of all rows together. */
  height: number;
}

/** As many cells of about `cell` pixels as fit into `width`. */
export function gridLayout(width: number, cell: number, gap: number, count: number): GridLayout {
  const cols = Math.max(1, Math.floor((width + gap) / (cell + gap)));
  const size = Math.max(1, (width - gap * (cols - 1)) / cols);
  const rows = Math.ceil(count / cols);
  const rowHeight = size + gap;
  return { cols, size, gap, rowHeight, rows, height: rows > 0 ? rows * rowHeight - gap : 0 };
}

/** A run of photos under one heading: a subfolder (#14), "" for the folder itself. */
export interface Group {
  dir: string;
  count: number;
}

/** One row of the grid: a heading or up to `cols` photos (`start` to `end`, exclusive). */
export interface Row {
  heading: string | null;
  start: number;
  end: number;
  top: number;
  height: number;
}

export interface Sections extends GridLayout {
  /** Every row, headings included, top to bottom. */
  list: Row[];
  /** Indices into `list` of the rows with photos. */
  photoRows: number[];
}

/** Height of a folder heading, in CSS pixels. */
export const HEADING_HEIGHT = 40;
/** Height of a month heading in the timeline (#67): larger type. */
export const MONTH_HEADING_HEIGHT = 56;

/**
 * The grid with one heading per group, each group starting a new row (#14).
 * With one group and `headings` off it is the plain grid of gridLayout.
 */
export function sectionLayout(
  width: number,
  cell: number,
  gap: number,
  groups: Group[],
  headings: boolean,
  headingHeight = HEADING_HEIGHT,
): Sections {
  const base = gridLayout(width, cell, gap, 0);
  const list: Row[] = [];
  const photoRows: number[] = [];
  let top = 0;
  let index = 0;
  for (const group of groups) {
    if (headings) {
      list.push({ heading: group.dir, start: index, end: index, top, height: headingHeight });
      top += headingHeight;
    }
    for (let start = index; start < index + group.count; start += base.cols) {
      photoRows.push(list.length);
      list.push({ heading: null, start, end: Math.min(start + base.cols, index + group.count), top, height: base.size });
      top += base.rowHeight;
    }
    index += group.count;
  }
  const last = list.at(-1);
  const height = last ? last.top + last.height : 0;
  return { ...base, rows: list.length, height, list, photoRows };
}

/** The first row whose bottom is below `y`. */
function rowAt(list: Row[], y: number): number {
  let low = 0;
  let high = list.length;
  while (low < high) {
    const mid = (low + high) >> 1;
    if (list[mid].top + list[mid].height <= y) low = mid + 1;
    else high = mid;
  }
  return low;
}

/** Rows to render: on screen plus `buffer` above and below. `last` is exclusive. */
export function visibleRows(
  scrollTop: number,
  viewport: number,
  layout: Sections,
  buffer: number,
): { first: number; last: number } {
  const top = Math.max(0, scrollTop);
  const first = Math.max(0, rowAt(layout.list, top) - buffer);
  const last = Math.min(layout.list.length, rowAt(layout.list, top + viewport) + 1 + buffer);
  return { first, last: Math.max(first, last) };
}

/** Which of the photo rows holds the photo at `index`. */
export function photoRowOf(layout: Sections, index: number): number {
  const rows = layout.photoRows;
  let low = 0;
  let high = rows.length - 1;
  while (low < high) {
    const mid = (low + high + 1) >> 1;
    if (layout.list[rows[mid]].start <= index) low = mid;
    else high = mid - 1;
  }
  return low;
}

/**
 * The smallest scroll that shows the photo at `index` whole, with its heading
 * if it is in the group's first row. `covered` is the height a heading that
 * stays at the top hides (#67): a later row keeps clear of it.
 */
export function scrollTopFor(index: number, scrollTop: number, viewport: number, layout: Sections, covered = 0): number {
  if (layout.photoRows.length === 0) return scrollTop;
  const at = layout.photoRows[photoRowOf(layout, index)];
  const row = layout.list[at];
  const above = layout.list[at - 1];
  const top = above?.heading !== null && above !== undefined ? above.top : Math.max(0, row.top - covered);
  const bottom = row.top + row.height;
  if (top < scrollTop) return top;
  if (bottom > scrollTop + viewport) return Math.max(0, bottom - viewport);
  return scrollTop;
}

/**
 * Where to scroll when the grid comes back (from the single view): `scrollTop`
 * as it was if the photo's row shows there in full, else with the row in the
 * middle of the viewport.
 */
export function returnScrollTop(index: number, scrollTop: number, viewport: number, layout: Sections): number {
  if (layout.photoRows.length === 0) return scrollTop;
  const row = layout.list[layout.photoRows[photoRowOf(layout, index)]];
  if (row.top >= scrollTop && row.top + row.height <= scrollTop + viewport) return scrollTop;
  const max = Math.max(0, layout.height - viewport);
  return Math.min(max, Math.max(0, row.top - (viewport - row.height) / 2));
}

/** Keys that move the selection, as Apple Photos and Finder do; up and down keep the column across headings. */
export function moveSelection(index: number, key: string, layout: Sections, count: number, pageRows: number): number | null {
  if (count === 0) return null;
  if (key === "Home") return 0;
  if (key === "End") return count - 1;
  const rowsBy: Record<string, number> = {
    ArrowUp: -1,
    ArrowDown: 1,
    PageUp: -Math.max(1, pageRows),
    PageDown: Math.max(1, pageRows),
  };
  if (key === "ArrowLeft" || key === "ArrowRight") {
    if (index < 0) return 0;
    return Math.min(count - 1, Math.max(0, index + (key === "ArrowLeft" ? -1 : 1)));
  }
  if (!(key in rowsBy)) return null;
  if (index < 0) return 0;
  const rows = layout.photoRows.map((i) => layout.list[i]);
  const from = photoRowOf(layout, index);
  const col = index - rows[from].start;
  let to = from + rowsBy[key];
  // Up from the first row or down from the last stays put, like Finder.
  if ((key === "ArrowUp" || key === "ArrowDown") && (to < 0 || to >= rows.length)) return index;
  to = Math.min(rows.length - 1, Math.max(0, to));
  return rows[to].start + Math.min(col, rows[to].end - rows[to].start - 1);
}

/**
 * The cached size that is sharp for this cell on this screen. Cells show
 * square crops, so the short edge counts: a 3:2 photo at 320 px long has
 * 213 px short, enough only for cells up to that many screen pixels.
 */
export function cachedSize(cell: number, devicePixelRatio: number): CachedSize {
  const shortEdge = (CACHED_SIZES[0] * 2) / 3;
  return cell * devicePixelRatio <= shortEdge ? CACHED_SIZES[0] : CACHED_SIZES[1];
}

/** Clamps a stored or dragged cell size to the slider's range. */
export function clampCell(value: number): number {
  return Math.round(Math.min(CELL_MAX, Math.max(CELL_MIN, value)));
}

/**
 * The heading that stays at the top of the grid (#67), from the heading
 * rows in order: the last one above `scrollTop`, moved up as the next one
 * arrives (`offset` ≤ 0). None while the first is still in its place.
 */
export function stickyHeading(headings: readonly Row[], scrollTop: number): { heading: string; offset: number } | null {
  let low = 0;
  let high = headings.length;
  while (low < high) {
    const mid = (low + high) >> 1;
    if (headings[mid].top <= scrollTop) low = mid + 1;
    else high = mid;
  }
  const current = headings[low - 1];
  if (current === undefined || current.top === scrollTop) return null;
  const next = headings[low];
  const offset = next === undefined ? 0 : Math.min(0, next.top - scrollTop - current.height);
  return { heading: current.heading as string, offset };
}
