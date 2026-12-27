// Zoom of the single view (#7), as pure functions. A zoom is either "fit"
// (the whole photo in the window) or a ratio: 1 is 100 %, one pixel of
// the photo on one pixel of the screen, as Apple Photos and Preview mean it.

export type Zoom = "fit" | number;

/** What ⌘+ and ⌘− step through. */
export const STEPS = [0.25, 0.33, 0.5, 0.67, 1, 1.5, 2, 3, 4] as const;
export const MAX = STEPS[STEPS.length - 1];
/** Steps closer than this count as equal (0.33 for a third). */
const EPSILON = 0.005;

export interface Size {
  width: number;
  height: number;
}

/**
 * The ratio at which the photo fits the view (CSS pixels). A small photo
 * is not blown up beyond its size in points, so it does not turn mushy.
 */
export function fitRatio(photo: Size, view: Size, dpr: number): number {
  if (photo.width <= 0 || photo.height <= 0 || view.width <= 0 || view.height <= 0) return 1;
  const css = Math.min(view.width / photo.width, view.height / photo.height, 1);
  return css * dpr;
}

/** The ratio a zoom stands for. */
export function ratioOf(zoom: Zoom, fit: number): number {
  return zoom === "fit" ? fit : zoom;
}

/** ⌘+: the next step above what is shown. */
export function zoomIn(zoom: Zoom, fit: number): Zoom {
  const now = ratioOf(zoom, fit);
  return STEPS.find((step) => step > now + EPSILON) ?? MAX;
}

/** ⌘−: the next step below, and "fit" once the photo would be smaller than that. */
export function zoomOut(zoom: Zoom, fit: number): Zoom {
  const now = ratioOf(zoom, fit);
  const step = [...STEPS].reverse().find((s) => s < now - EPSILON);
  return step === undefined || step <= fit + EPSILON ? "fit" : step;
}

/** Double-click: between fit and 100 %. */
export function toggle(zoom: Zoom, fit: number): Zoom {
  return zoom === "fit" && Math.abs(fit - 1) > EPSILON ? 1 : "fit";
}

/** Trackpad pinch or ⌃-scroll: multiplies, never below fit or above MAX. */
export function pinch(zoom: Zoom, fit: number, factor: number): Zoom {
  const next = Math.min(MAX, ratioOf(zoom, fit) * factor);
  return next <= fit + EPSILON ? "fit" : next;
}

/** The photo's size on screen in CSS pixels. */
export function displaySize(photo: Size, ratio: number, dpr: number): Size {
  return { width: (photo.width * ratio) / dpr, height: (photo.height * ratio) / dpr };
}

/**
 * The size of a video in the view (CSS pixels), as `object-fit: contain`
 * shows it: also blown up. null while either size is unknown.
 */
export function containSize(media: Size, view: Size): Size | null {
  if (media.width <= 0 || media.height <= 0 || view.width <= 0 || view.height <= 0) return null;
  const scale = Math.min(view.width / media.width, view.height / media.height);
  return { width: media.width * scale, height: media.height * scale };
}

/**
 * Keeps a pan offset (from the centre, CSS pixels) inside the photo: no
 * empty edge appears, and a photo smaller than the view stays centred.
 */
export function clampPan(offset: number, shown: number, view: number): number {
  const room = Math.max(0, (shown - view) / 2);
  return Math.max(-room, Math.min(room, offset));
}

/**
 * The pan offset after a zoom from `before` to `after` (ratios), so the
 * point under `at` (from the view's centre) stays where it is.
 */
export function panAfterZoom(offset: number, at: number, before: number, after: number): number {
  if (before <= 0) return 0;
  return at - ((at - offset) * after) / before;
}

/** The long edge the single view asks Rust for (lk-image), see thumbs/mod.rs. */
export const RENDITION_SIZES = [1280, 2560, 3840, 5120] as const;

/** The smallest rendition that fills a view of this size, or "full" beyond. */
export function renditionSize(view: Size, dpr: number): number | "full" {
  const needed = Math.max(view.width, view.height) * dpr;
  return RENDITION_SIZES.find((s) => s >= needed) ?? "full";
}

/** The percentage shown next to the zoom buttons. */
export function percent(ratio: number): number {
  return Math.round(ratio * 100);
}
