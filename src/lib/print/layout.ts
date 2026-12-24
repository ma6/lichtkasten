// "Print…" (#82): how the photos are spread over the pages. Pure, so the
// dialog's preview and the printed pages use the same numbers.

export const PRINT_LAYOUTS = ["full", "two", "four", "sheet"] as const;
export type PrintLayout = (typeof PRINT_LAYOUTS)[number];
export type Orientation = "portrait" | "landscape";

/** Columns and rows of photos on one page. */
export interface Grid {
  cols: number;
  rows: number;
}

/** Contact sheet: 4 across, 5 down, with the file names. */
export const SHEET: Grid = { cols: 4, rows: 5 };

export function perPage(layout: PrintLayout): number {
  return layout === "full"
    ? 1
    : layout === "two"
      ? 2
      : layout === "four"
        ? 4
        : SHEET.cols * SHEET.rows;
}

/** The photos page by page, in the order given. */
export function paginate<T>(photos: readonly T[], layout: PrintLayout): T[][] {
  const n = perPage(layout);
  const pages: T[][] = [];
  for (let i = 0; i < photos.length; i += n) pages.push(photos.slice(i, i + n));
  return pages;
}

/**
 * The page orientation that suits most photos (width / height each).
 * One and four to a page: the page follows the photos. Two to a page sit
 * one above the other on a portrait page when they are landscape, so the
 * page turns the other way. The contact sheet is always portrait. A tie
 * or no known shape gives portrait.
 */
export function orientationFor(
  aspects: readonly number[],
  layout: PrintLayout,
): Orientation {
  if (layout === "sheet") return "portrait";
  const wide = aspects.filter((a) => a > 1).length;
  const tall = aspects.filter((a) => a < 1).length;
  const photos: Orientation = wide > tall ? "landscape" : "portrait";
  if (layout !== "two") return photos;
  return wide > tall ? "portrait" : wide < tall ? "landscape" : "portrait";
}

/** Where the photos sit on a page of this layout and orientation. */
export function gridFor(layout: PrintLayout, orientation: Orientation): Grid {
  if (layout === "full") return { cols: 1, rows: 1 };
  if (layout === "four") return { cols: 2, rows: 2 };
  if (layout === "sheet") return SHEET;
  return orientation === "portrait"
    ? { cols: 1, rows: 2 }
    : { cols: 2, rows: 1 };
}

/** The long edge asked of lk-image for one photo of this layout. */
export function printSize(layout: PrintLayout): number {
  return layout === "full" ? 3840 : layout === "sheet" ? 640 : 2560;
}
