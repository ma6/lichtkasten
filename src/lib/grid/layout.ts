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

/** Rows to render: on screen plus `buffer` above and below. `last` is exclusive. */
export function visibleRows(
  scrollTop: number,
  viewport: number,
  layout: GridLayout,
  buffer: number,
): { first: number; last: number } {
  const top = Math.max(0, scrollTop);
  const first = Math.max(0, Math.floor(top / layout.rowHeight) - buffer);
  const last = Math.min(layout.rows, Math.ceil((top + viewport) / layout.rowHeight) + buffer);
  return { first, last: Math.max(first, last) };
}

/** The smallest scroll that shows the photo at `index` whole. */
export function scrollTopFor(index: number, scrollTop: number, viewport: number, layout: GridLayout): number {
  const top = Math.floor(index / layout.cols) * layout.rowHeight;
  const bottom = top + layout.size;
  if (top < scrollTop) return top;
  if (bottom > scrollTop + viewport) return Math.max(0, bottom - viewport);
  return scrollTop;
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

/** Keys that move the selection, as Apple Photos and Finder do. */
export function moveSelection(
  index: number,
  key: string,
  cols: number,
  count: number,
  pageRows: number,
): number | null {
  if (count === 0) return null;
  const step: Record<string, number> = {
    ArrowLeft: -1,
    ArrowRight: 1,
    ArrowUp: -cols,
    ArrowDown: cols,
    PageUp: -cols * Math.max(1, pageRows),
    PageDown: cols * Math.max(1, pageRows),
  };
  if (key === "Home") return 0;
  if (key === "End") return count - 1;
  if (!(key in step)) return null;
  if (index < 0) return 0;
  const next = index + step[key];
  // Up from the first row or down from the last stays put, like Finder.
  if ((key === "ArrowUp" || key === "ArrowDown") && (next < 0 || next >= count)) {
    return key === "ArrowDown" && Math.floor(index / cols) < Math.floor((count - 1) / cols) ? count - 1 : index;
  }
  return Math.min(count - 1, Math.max(0, next));
}

/** Clamps a stored or dragged cell size to the slider's range. */
export function clampCell(value: number): number {
  return Math.round(Math.min(CELL_MAX, Math.max(CELL_MIN, value)));
}
